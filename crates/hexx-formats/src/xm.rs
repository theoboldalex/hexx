//! Reading `.xm` files (FastTracker 2 Extended Module, version 0x0104).
//!
//! Layout as documented in OpenMPT's XM notes and the "Complete XM format spec v0.81".
//! Values FT2 or OpenMPT tolerate but the model can't hold are fixed and reported as
//! [`Warning`]s; anything the model can't hold without losing data is an [`Error`].

use hexx_model::{
    Cell, Envelope, EnvelopePoint, FrequencyTable, Instrument, Loop, MidiOut, Name, Pattern,
};
use hexx_model::{MAX_CHANNELS, MAX_INSTRUMENTS, MAX_PATTERNS, Sample, SampleData, Song, Vibrato};
use std::fmt;

/// A song read from a file, with anything the reader had to change or leave out.
#[derive(Debug)]
pub struct Loaded {
    pub song: Song,
    /// The tracker that wrote the file, from its header.
    pub tracker: String,
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// The file carries OpenMPT's extra settings after the XM data. Hexx doesn't load them,
    /// so saving drops them (D20).
    OpenMptData,
    /// A value was outside what XM allows, or the file was cut short, and was fixed.
    Fixed(String),
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::OpenMptData => {
                f.write_str("this file has OpenMPT-only settings, which saving will drop")
            }
            Warning::Fixed(what) => f.write_str(what),
        }
    }
}

/// Why a file couldn't be read, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Byte offset in the file.
    pub offset: usize,
    pub reason: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.reason, self.offset)
    }
}

impl std::error::Error for Error {}

fn error<T>(offset: usize, reason: impl Into<String>) -> Result<T, Error> {
    Err(Error {
        offset,
        reason: reason.into(),
    })
}

/// FourCC codes that start OpenMPT's extension chunks after the XM data.
const OPENMPT_CHUNKS: [&[u8; 4]; 8] = [
    b"text", b"MIDI", b"PNAM", b"CNAM", b"CHFX", b"FX00", b"XTPM", b"STPM",
];
/// FT2's instrument header is 263 bytes; files may store less, and the rest reads as zero.
const INSTRUMENT_HEADER: usize = 263;
/// FT2 always uses 40-byte sample headers, whatever size the file states.
const SAMPLE_HEADER: usize = 40;

/// Little-endian reads that fail with the offset where the file ran out.
struct Bytes<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8], Error> {
        match self.data.get(self.pos..self.pos.saturating_add(n)) {
            Some(s) => {
                self.pos += n;
                Ok(s)
            }
            None => error(self.pos, format!("the file ends inside the {what}")),
        }
    }

    fn u8(&mut self, what: &str) -> Result<u8, Error> {
        Ok(self.take(1, what)?[0])
    }

    fn u16(&mut self, what: &str) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.take(2, what)?.try_into().unwrap()))
    }

    fn u32(&mut self, what: &str) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.take(4, what)?.try_into().unwrap()))
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// Names are fixed-size fields, so they always fit.
fn name<const N: usize>(b: &[u8]) -> Name<N> {
    Name::new(&b[..N]).expect("a fixed-size field fits its name")
}

struct Reader<'a> {
    bytes: Bytes<'a>,
    warnings: Vec<Warning>,
}

impl Reader<'_> {
    fn fix(&mut self, what: String) {
        self.warnings.push(Warning::Fixed(what));
    }

    /// `value` limited to `max`, with a warning when it was larger.
    fn at_most<T: PartialOrd + fmt::Display + Copy>(
        &mut self,
        what: impl FnOnce() -> String,
        value: T,
        max: T,
    ) -> T {
        if value > max {
            self.fix(format!("{} was {value}; set to {max}", what()));
            max
        } else {
            value
        }
    }
}

/// Reads an `.xm` file.
pub fn read(data: &[u8]) -> Result<Loaded, Error> {
    let mut r = Reader {
        bytes: Bytes { data, pos: 0 },
        warnings: Vec::new(),
    };
    let header = r.bytes.take(60, "header")?;
    if !header[..17].eq_ignore_ascii_case(b"Extended Module: ") {
        return error(
            0,
            "not an XM file: it doesn't start with \"Extended Module: \"",
        );
    }
    let tracker = String::from_utf8_lossy(&header[38..58])
        .trim_end_matches([' ', '\0'])
        .to_string();
    let version = u16_at(header, 58);
    if version < 0x0104 {
        // shortcut: XM 1.02 and 1.03 (1994 and earlier) order the file differently; add them if real files turn up.
        return error(
            58,
            format!(
                "XM version {}.{:02} isn't supported; only 1.04 is",
                version >> 8,
                version & 0xFF
            ),
        );
    }

    // The header's size counts from offset 60; short headers carry a shorter order list.
    let header_size = r.bytes.u32("header")? as usize;
    let fields = r.bytes.take(16, "header")?;
    let [
        song_length,
        restart,
        channels,
        patterns,
        instruments,
        flags,
        speed,
        bpm,
    ] = std::array::from_fn(|i| u16_at(fields, i * 2));
    if channels == 0 || channels > u16::from(MAX_CHANNELS) {
        return error(
            68,
            format!("{channels} channels; XM allows 1 to {MAX_CHANNELS}"),
        );
    }
    if usize::from(patterns) > MAX_PATTERNS {
        return error(
            70,
            format!("{patterns} patterns; XM allows up to {MAX_PATTERNS}"),
        );
    }
    if usize::from(instruments) > MAX_INSTRUMENTS {
        return error(
            72,
            format!("{instruments} instruments; XM allows up to {MAX_INSTRUMENTS}"),
        );
    }
    let order_bytes = header_size.saturating_sub(20).min(256);
    let order_table = r.bytes.take(order_bytes, "order list")?;
    let mut length = usize::from(song_length);
    if length == 0 || length > 256 {
        length = length.clamp(1, 256);
        r.fix(format!("song length was {song_length}; set to {length}"));
    }
    let mut orders: Vec<u8> = order_table
        .iter()
        .copied()
        .chain(std::iter::repeat(0))
        .take(length)
        .collect();
    orders.truncate(length);
    let restart = u8::try_from(restart).unwrap_or_else(|_| {
        r.fix(format!("restart position was {restart}; set to 0"));
        0
    });
    let speed = if speed == 0 {
        r.fix("speed was 0; set to 1".into());
        1
    } else {
        r.at_most(|| "speed".into(), speed, 31) as u8
    };
    let bpm = if bpm < 32 {
        r.fix(format!("BPM was {bpm}; set to 32"));
        32
    } else {
        r.at_most(|| "BPM".into(), bpm, 255) as u8
    };
    r.bytes.pos = 60usize.saturating_add(header_size);

    let channels = channels as u8;
    let patterns = (0..patterns)
        .map(|i| read_pattern(&mut r, i, channels))
        .collect::<Result<_, _>>()?;
    let instruments = (0..instruments)
        .map(|i| read_instrument(&mut r, usize::from(i) + 1))
        .collect::<Result<_, _>>()?;

    let rest = &data[r.bytes.pos.min(data.len())..];
    if OPENMPT_CHUNKS.iter().any(|c| rest.starts_with(*c)) {
        r.warnings.push(Warning::OpenMptData);
    } else if !rest.is_empty() {
        r.fix(format!("ignored {} bytes after the song", rest.len()));
    }

    let song = Song {
        name: name(&header[17..]),
        frequency_table: if flags & 1 == 1 {
            FrequencyTable::Linear
        } else {
            FrequencyTable::Amiga
        },
        channels,
        speed,
        bpm,
        orders,
        restart,
        patterns,
        instruments,
    };
    song.validate()
        .or_else(|e| error(0, format!("the song is outside XM's limits: {e}")))?;
    Ok(Loaded {
        song,
        tracker,
        warnings: r.warnings,
    })
}

fn read_pattern(r: &mut Reader, index: u16, channels: u8) -> Result<Pattern, Error> {
    let start = r.bytes.pos;
    let header_length = r.bytes.u32("pattern header")? as usize;
    let _packing = r.bytes.u8("pattern header")?;
    let rows = r.bytes.u16("pattern header")?;
    let packed_size = r.bytes.u16("pattern header")?;
    if rows == 0 || rows > 256 {
        return error(
            start + 5,
            format!("pattern {index} has {rows} rows; XM allows 1 to 256"),
        );
    }
    r.bytes.pos = start.saturating_add(header_length);
    let packed = r.bytes.take(
        usize::from(packed_size),
        &format!("data of pattern {index}"),
    )?;

    let mut pattern = Pattern::new(rows, channels);
    let (mut bytes, mut cleared) = (packed.iter().copied(), 0);
    // Cells run row by row; packed data that stops early leaves the remaining cells empty.
    for cell in pattern.cells.iter_mut() {
        let Some(first) = bytes.next() else { break };
        let flags = if first & 0x80 != 0 { first } else { 0x1F };
        let mut field = |bit: u8, first_is_note: bool| {
            if flags & bit == 0 {
                0
            } else if first_is_note && first & 0x80 == 0 {
                first
            } else {
                bytes.next().unwrap_or(0)
            }
        };
        let raw = Cell {
            note: field(0x01, true),
            instrument: field(0x02, false),
            volume: field(0x04, false),
            effect: field(0x08, false),
            param: field(0x10, false),
        };
        *cell = raw;
        if raw.note > Cell::KEY_OFF {
            cell.note = 0;
        }
        if raw.instrument > 128 {
            cell.instrument = 0;
        }
        if raw.effect > 35 {
            (cell.effect, cell.param) = (0, 0);
        }
        if *cell != raw {
            cleared += 1;
        }
    }
    if cleared > 0 {
        r.fix(format!(
            "pattern {index}: cleared out-of-range values in {cleared} cells"
        ));
    }
    Ok(pattern)
}

fn read_instrument(r: &mut Reader, number: usize) -> Result<Instrument, Error> {
    let start = r.bytes.pos;
    let size = r.bytes.u32(&format!("header of instrument {number}"))? as usize;
    r.bytes.pos = start;
    let stored = r.bytes.take(
        size.clamp(4, INSTRUMENT_HEADER),
        &format!("header of instrument {number}"),
    )?;
    let mut h = [0u8; INSTRUMENT_HEADER];
    h[..stored.len()].copy_from_slice(stored);
    r.bytes.pos = start.saturating_add(size);

    let sample_count = usize::from(u16_at(&h, 27));
    let mut instrument = Instrument {
        name: name(&h[4..]),
        ..Instrument::default()
    };
    if sample_count == 0 {
        return Ok(instrument);
    }
    if sample_count > 16 {
        return error(
            start + 27,
            format!("instrument {number} has {sample_count} samples; XM allows up to 16"),
        );
    }
    let what = |field: &'static str| move || format!("instrument {number} {field}");
    for (note, &sample) in h[33..129].iter().enumerate() {
        instrument.keymap[note] = if sample < 16 { sample } else { 0 };
    }
    if h[33..129].iter().any(|&s| s >= 16) {
        r.fix(format!(
            "instrument {number}: keymap named samples above 16; set to sample 1"
        ));
    }
    instrument.volume_envelope = read_envelope(
        r,
        &h,
        129,
        225,
        227,
        233,
        &format!("instrument {number} volume envelope"),
    );
    instrument.panning_envelope = read_envelope(
        r,
        &h,
        177,
        226,
        230,
        234,
        &format!("instrument {number} panning envelope"),
    );
    instrument.vibrato = Vibrato {
        waveform: r.at_most(what("vibrato waveform"), h[235], 3),
        sweep: h[236],
        depth: r.at_most(what("vibrato depth"), h[237], 15),
        rate: r.at_most(what("vibrato rate"), h[238], 63),
    };
    instrument.fadeout = u16_at(&h, 239);
    instrument.midi = MidiOut {
        enabled: h[241] != 0,
        channel: r.at_most(what("MIDI channel"), h[242], 15),
        program: r.at_most(what("MIDI program"), u16_at(&h, 243), 127) as u8,
        bend_range: r.at_most(what("MIDI bend range"), u16_at(&h, 245), 36) as u8,
        mute: h[247] != 0,
    };

    // All the sample headers come first, then all the sample data.
    let headers = r.bytes.take(
        sample_count * SAMPLE_HEADER,
        &format!("sample headers of instrument {number}"),
    )?;
    for (i, s) in headers.chunks(SAMPLE_HEADER).enumerate() {
        let sample = read_sample(r, s, &format!("instrument {number} sample {}", i + 1));
        instrument.samples.push(sample);
    }
    Ok(instrument)
}

/// Reads an envelope: its 12 points at `points`, then the count, sustain/loop and flag bytes.
fn read_envelope(
    r: &mut Reader,
    h: &[u8],
    points: usize,
    count: usize,
    sustain: usize,
    flags: usize,
    what: &str,
) -> Envelope {
    let n = usize::from(r.at_most(|| format!("{what} point count"), h[count], 12));
    let mut clamped = false;
    let points = (0..n)
        .map(|i| {
            let value = u16_at(h, points + i * 4 + 2);
            clamped |= value > 64;
            EnvelopePoint {
                tick: u16_at(h, points + i * 4),
                value: value.min(64) as u8,
            }
        })
        .collect();
    if clamped {
        r.fix(format!("{what}: point values above 64 set to 64"));
    }
    let (flags, last) = (h[flags], n.saturating_sub(1));
    let (s, ls, le) = (h[sustain], h[sustain + 1], h[sustain + 2]);
    let sustain = (flags & 2 != 0).then_some(s);
    let loop_points = (flags & 4 != 0).then_some((ls, le));
    let sustain = sustain.filter(|&s| usize::from(s) <= last);
    let loop_points = loop_points.filter(|&(a, b)| a <= b && usize::from(b) <= last);
    if (flags & 2 != 0 && sustain.is_none()) || (flags & 4 != 0 && loop_points.is_none()) {
        r.fix(format!(
            "{what}: sustain or loop named a missing point; turned off"
        ));
    }
    Envelope {
        points,
        enabled: flags & 1 != 0,
        sustain,
        loop_points,
    }
}

/// Reads one 40-byte sample header and its data, which follows at the reader's position.
fn read_sample(r: &mut Reader, s: &[u8], what: &str) -> Sample {
    let (length, loop_start, loop_length) = (u32_at(s, 0) as usize, u32_at(s, 4), u32_at(s, 8));
    let kind = s[14];
    let sixteen = kind & 0x10 != 0;
    let stereo = kind & 0x20 != 0;
    // ModPlug's 4-bit ADPCM: a 16-entry delta table, then two samples per byte.
    let adpcm = s[17] == 0xAD && !sixteen && !stereo;
    let stored = if adpcm {
        16 + length.div_ceil(2)
    } else {
        length
    };
    let available = r.bytes.data.len().saturating_sub(r.bytes.pos);
    if stored > available {
        r.fix(format!(
            "{what}: the file ends {} bytes into its {stored} bytes of data; kept what's there",
            available
        ));
    }
    let raw = &r.bytes.data[r.bytes.pos.min(r.bytes.data.len())..][..stored.min(available)];
    r.bytes.pos += raw.len();

    let mut data = if adpcm {
        let (table, nibbles) = raw.split_at(raw.len().min(16));
        let mut acc = 0i8;
        let out: Vec<i8> = nibbles
            .iter()
            .flat_map(|b| [b & 0x0F, b >> 4])
            .take(length)
            .map(|n| {
                acc = acc.wrapping_add(*table.get(usize::from(n)).unwrap_or(&0) as i8);
                acc
            })
            .collect();
        SampleData::Bits8(out)
    } else if sixteen {
        let mut acc = 0i16;
        SampleData::Bits16(
            raw.as_chunks::<2>()
                .0
                .iter()
                .map(|b| {
                    acc = acc.wrapping_add(i16::from_le_bytes(*b));
                    acc
                })
                .collect(),
        )
    } else {
        let mut acc = 0i8;
        SampleData::Bits8(
            raw.iter()
                .map(|&b| {
                    acc = acc.wrapping_add(b as i8);
                    acc
                })
                .collect(),
        )
    };
    let mut frame_bytes = if sixteen { 2 } else { 1 };
    if stereo {
        // ModPlug stereo: all left, then all right. XM is mono, so mix the two halves.
        frame_bytes *= 2;
        data = match data {
            SampleData::Bits8(d) => {
                let (left, right) = d.split_at(d.len() / 2);
                SampleData::Bits8(
                    left.iter()
                        .zip(right)
                        .map(|(&a, &b)| ((i16::from(a) + i16::from(b)) / 2) as i8)
                        .collect(),
                )
            }
            SampleData::Bits16(d) => {
                let (left, right) = d.split_at(d.len() / 2);
                SampleData::Bits16(
                    left.iter()
                        .zip(right)
                        .map(|(&a, &b)| ((i32::from(a) + i32::from(b)) / 2) as i16)
                        .collect(),
                )
            }
        };
        r.fix(format!("{what}: stereo sample mixed to mono"));
    }

    let frames = data.len() as u64;
    let (start, len) = (
        u64::from(loop_start / frame_bytes),
        u64::from(loop_length / frame_bytes),
    );
    let looping = match kind & 3 {
        0 => Loop::None,
        _ if len == 0 => Loop::None,
        _ if start >= frames => {
            r.fix(format!(
                "{what}: loop starts past the end of the sample; turned off"
            ));
            Loop::None
        }
        k => {
            let length = len.min(frames - start);
            if length < len {
                r.fix(format!(
                    "{what}: loop ran past the end of the sample; shortened"
                ));
            }
            let (start, length) = (start as u32, length as u32);
            if k == 1 {
                Loop::Forward { start, length }
            } else {
                Loop::PingPong { start, length }
            }
        }
    };
    let relative_note = s[16] as i8;
    let clamped_note = relative_note.clamp(-96, 95);
    if clamped_note != relative_note {
        r.fix(format!(
            "{what}: relative note was {relative_note}; set to {clamped_note}"
        ));
    }
    Sample {
        name: name(&s[18..]),
        volume: r.at_most(|| format!("{what} volume"), s[12], 64),
        finetune: s[13] as i8,
        panning: s[15],
        relative_note: clamped_note,
        looping,
        data,
    }
}

/// Writes `song` as an XM 1.04 file in the layout FT2 itself writes. Only XM data is
/// written, never OpenMPT's extensions (D20). Fails if the song is outside XM's limits.
pub fn write(song: &Song) -> Result<Vec<u8>, hexx_model::LimitError> {
    song.validate()?;
    let mut v = Vec::new();
    let put16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let put32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    let put_name = |v: &mut Vec<u8>, name: &[u8], width: usize| {
        v.extend_from_slice(name);
        v.resize(v.len() + width - name.len(), 0);
    };

    v.extend_from_slice(b"Extended Module: ");
    put_name(&mut v, song.name.as_bytes(), 20);
    v.push(0x1A);
    v.extend_from_slice(b"Hexx                ");
    put16(&mut v, 0x0104);
    put32(&mut v, 276); // FT2's header size: the fields below and a full 256-entry order list
    let linear = u16::from(song.frequency_table == FrequencyTable::Linear);
    for x in [
        song.orders.len(),
        usize::from(song.restart),
        usize::from(song.channels),
        song.patterns.len(),
        song.instruments.len(),
        usize::from(linear),
        usize::from(song.speed),
        usize::from(song.bpm),
    ] {
        put16(&mut v, x as u16); // validate keeps every count within u16
    }
    put_name(&mut v, &song.orders, 256);

    for pattern in &song.patterns {
        put32(&mut v, 9);
        v.push(0);
        put16(&mut v, pattern.rows);
        let packed = pack(pattern);
        put16(&mut v, packed.len() as u16); // at most 256 rows × 32 channels × 6 bytes
        v.extend_from_slice(&packed);
    }

    for instrument in &song.instruments {
        let mut h = [0u8; INSTRUMENT_HEADER];
        h[..4].copy_from_slice(&(INSTRUMENT_HEADER as u32).to_le_bytes());
        h[4..4 + instrument.name.as_bytes().len()].copy_from_slice(instrument.name.as_bytes());
        h[27..29].copy_from_slice(&(instrument.samples.len() as u16).to_le_bytes());
        h[29..33].copy_from_slice(&(SAMPLE_HEADER as u32).to_le_bytes());
        h[33..129].copy_from_slice(&instrument.keymap);
        write_envelope(&mut h, &instrument.volume_envelope, 129, 225, 227, 233);
        write_envelope(&mut h, &instrument.panning_envelope, 177, 226, 230, 234);
        let vib = &instrument.vibrato;
        h[235..239].copy_from_slice(&[vib.waveform, vib.sweep, vib.depth, vib.rate]);
        h[239..241].copy_from_slice(&instrument.fadeout.to_le_bytes());
        let midi = &instrument.midi;
        h[241..243].copy_from_slice(&[u8::from(midi.enabled), midi.channel]);
        h[243..245].copy_from_slice(&u16::from(midi.program).to_le_bytes());
        h[245..247].copy_from_slice(&u16::from(midi.bend_range).to_le_bytes());
        h[247] = u8::from(midi.mute);
        v.extend_from_slice(&h);

        // All the sample headers, then all the sample data, delta-coded.
        for s in &instrument.samples {
            let width = if matches!(s.data, SampleData::Bits16(_)) {
                2
            } else {
                1
            };
            let (kind, start, length) = match s.looping {
                Loop::None => (0, 0, 0),
                Loop::Forward { start, length } => (1, start, length),
                Loop::PingPong { start, length } => (2, start, length),
            };
            put32(&mut v, s.data.len() as u32 * width);
            put32(&mut v, start * width);
            put32(&mut v, length * width);
            v.extend_from_slice(&[
                s.volume,
                s.finetune as u8,
                kind | if width == 2 { 0x10 } else { 0 },
            ]);
            v.extend_from_slice(&[s.panning, s.relative_note as u8, 0]);
            put_name(&mut v, s.name.as_bytes(), 22);
        }
        for s in &instrument.samples {
            match &s.data {
                SampleData::Bits8(d) => {
                    let mut prev = 0i8;
                    v.extend(
                        d.iter()
                            .map(|&x| (x.wrapping_sub(std::mem::replace(&mut prev, x))) as u8),
                    );
                }
                SampleData::Bits16(d) => {
                    let mut prev = 0i16;
                    for &x in d {
                        v.extend_from_slice(
                            &x.wrapping_sub(std::mem::replace(&mut prev, x))
                                .to_le_bytes(),
                        );
                    }
                }
            }
        }
    }
    Ok(v)
}

/// FT2's pattern packing: a full cell is written as its five bytes; any other cell as a
/// flag byte (0x80 plus a bit per field present) and the fields it names. An empty
/// pattern is stored as no data at all.
fn pack(pattern: &Pattern) -> Vec<u8> {
    if pattern.cells.iter().all(|c| *c == Cell::default()) {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(pattern.cells.len() * 2);
    for c in &pattern.cells {
        let fields = [c.note, c.instrument, c.volume, c.effect, c.param];
        if fields.iter().all(|&f| f != 0) {
            out.extend_from_slice(&fields);
        } else {
            let flags = fields
                .iter()
                .enumerate()
                .filter(|(_, f)| **f != 0)
                .fold(0x80, |m, (i, _)| m | 1 << i);
            out.push(flags);
            out.extend(fields.iter().filter(|&&f| f != 0));
        }
    }
    out
}

/// The inverse of [`read_envelope`].
fn write_envelope(
    h: &mut [u8],
    e: &Envelope,
    points: usize,
    count: usize,
    sustain: usize,
    flags: usize,
) {
    for (i, p) in e.points.iter().enumerate() {
        h[points + i * 4..][..2].copy_from_slice(&p.tick.to_le_bytes());
        h[points + i * 4 + 2..][..2].copy_from_slice(&u16::from(p.value).to_le_bytes());
    }
    h[count] = e.points.len() as u8;
    let (start, end) = e.loop_points.unwrap_or_default();
    h[sustain..sustain + 3].copy_from_slice(&[e.sustain.unwrap_or(0), start, end]);
    h[flags] = u8::from(e.enabled)
        | u8::from(e.sustain.is_some()) << 1
        | u8::from(e.loop_points.is_some()) << 2;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put16(v: &mut Vec<u8>, x: u16) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    fn put32(v: &mut Vec<u8>, x: u32) {
        v.extend_from_slice(&x.to_le_bytes());
    }

    /// A 2-channel, 2-row song: one pattern, one instrument with a 16-bit ping-pong sample.
    /// `edit` changes the instrument header before it's written.
    fn file(edit: impl FnOnce(&mut [u8; INSTRUMENT_HEADER])) -> Vec<u8> {
        let mut v = format!(
            "Extended Module: {:<20}\x1a{:<20}",
            "My Song", "FastTracker v2.00"
        )
        .into_bytes();
        assert_eq!(v.len(), 58);
        put16(&mut v, 0x0104);
        put32(&mut v, 20 + 3); // header size: three orders stored
        for x in [2, 1, 2, 1, 1, 1, 6, 125] {
            put16(&mut v, x); // length, restart, channels, patterns, instruments, flags, speed, BPM
        }
        v.extend_from_slice(&[0, 0, 9]); // the third order is past the song length

        // Row 0: C-4 instrument 1 uncompressed, then key-off with effect F06 packed.
        // Row 1: an empty packed cell, then nothing (the rest of the pattern is empty).
        let cells = [
            49,
            1,
            0x10,
            0,
            0,
            0x80 | 0x01 | 0x08 | 0x10,
            97,
            0x0F,
            6,
            0x80,
        ];
        put32(&mut v, 9);
        v.push(0);
        put16(&mut v, 2);
        put16(&mut v, cells.len() as u16);
        v.extend_from_slice(&cells);

        let mut h = [0u8; INSTRUMENT_HEADER];
        h[..4].copy_from_slice(&(INSTRUMENT_HEADER as u32).to_le_bytes());
        h[4..9].copy_from_slice(b"Piano");
        h[27] = 1; // one sample
        h[29] = 40;
        h[33 + 60] = 0; // keymap entries all sample 1 (index 0)
        h[129..137].copy_from_slice(&[0, 0, 64, 0, 10, 0, 32, 0]); // volume points (0,64) (10,32)
        h[225] = 2;
        h[227..230].copy_from_slice(&[1, 0, 1]); // sustain at point 1, loop 0..1
        h[233] = 1 | 2 | 4;
        h[239..241].copy_from_slice(&0x1000u16.to_le_bytes());
        edit(&mut h);
        v.extend_from_slice(&h);

        // Sample header: 4 frames of 16-bit audio, ping-pong loop over frames 1..3 (bytes 2..6).
        put32(&mut v, 8);
        put32(&mut v, 2);
        put32(&mut v, 4);
        v.extend_from_slice(&[48, (-5i8) as u8, 0x10 | 2, 200, (-12i8) as u8, 0]);
        v.extend_from_slice(b"Piano C4\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        for delta in [100i16, 100, -300, 50] {
            v.extend_from_slice(&delta.to_le_bytes());
        }
        v
    }

    #[test]
    fn reads_a_small_song() {
        let loaded = read(&file(|_| {})).unwrap();
        assert_eq!(loaded.tracker, "FastTracker v2.00");
        assert_eq!(loaded.warnings, []);
        let song = loaded.song;
        assert_eq!(song.name.to_string_lossy(), "My Song");
        assert_eq!(
            (song.channels, song.speed, song.bpm, song.restart),
            (2, 6, 125, 1)
        );
        assert_eq!(song.frequency_table, FrequencyTable::Linear);
        assert_eq!(song.orders, [0, 0]);

        let p = &song.patterns[0];
        assert_eq!(
            *p.cell(0, 0, 2),
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x10,
                effect: 0,
                param: 0
            }
        );
        assert_eq!(
            *p.cell(0, 1, 2),
            Cell {
                note: Cell::KEY_OFF,
                effect: 0x0F,
                param: 6,
                ..Cell::default()
            }
        );
        assert_eq!(p.cells[2..], [Cell::default(); 2]);

        let i = &song.instruments[0];
        assert_eq!(i.name.to_string_lossy(), "Piano");
        assert_eq!(i.fadeout, 0x1000);
        let v = &i.volume_envelope;
        assert_eq!(
            v.points,
            [
                EnvelopePoint { tick: 0, value: 64 },
                EnvelopePoint {
                    tick: 10,
                    value: 32
                }
            ]
        );
        assert_eq!(
            (v.enabled, v.sustain, v.loop_points),
            (true, Some(1), Some((0, 1)))
        );

        let s = &i.samples[0];
        assert_eq!(s.name.to_string_lossy(), "Piano C4");
        assert_eq!(
            (s.volume, s.finetune, s.panning, s.relative_note),
            (48, -5, 200, -12)
        );
        assert_eq!(
            s.looping,
            Loop::PingPong {
                start: 1,
                length: 2
            }
        );
        assert_eq!(s.data, SampleData::Bits16(vec![100, 200, -100, -50]));
    }

    #[test]
    fn fixes_out_of_range_values_with_warnings() {
        let data = file(|h| {
            h[237] = 20; // vibrato depth
            h[131] = 99; // first volume point's value
            h[227] = 5; // sustain on a point that doesn't exist
        });
        let loaded = read(&data).unwrap();
        let warnings: Vec<_> = loaded.warnings.iter().map(Warning::to_string).collect();
        assert_eq!(
            warnings,
            [
                "instrument 1 volume envelope: point values above 64 set to 64",
                "instrument 1 volume envelope: sustain or loop named a missing point; turned off",
                "instrument 1 vibrato depth was 20; set to 15",
            ]
        );
        let i = &loaded.song.instruments[0];
        assert_eq!(
            (
                i.vibrato.depth,
                i.volume_envelope.points[0].value,
                i.volume_envelope.sustain
            ),
            (15, 64, None)
        );
    }

    #[test]
    fn reports_openmpt_data_and_cut_samples() {
        let mut data = file(|_| {});
        data.extend_from_slice(b"STPM\0\0");
        assert_eq!(read(&data).unwrap().warnings, [Warning::OpenMptData]);

        let mut data = file(|_| {});
        data.truncate(data.len() - 3);
        let loaded = read(&data).unwrap();
        assert_eq!(
            loaded.song.instruments[0].samples[0].data,
            SampleData::Bits16(vec![100, 200])
        );
        assert_eq!(
            loaded.song.instruments[0].samples[0].looping,
            Loop::PingPong {
                start: 1,
                length: 1
            }
        );
        assert_eq!(
            loaded.warnings.len(),
            2,
            "the cut data and the shortened loop: {:?}",
            loaded.warnings
        );
    }

    #[test]
    fn refuses_what_it_cannot_hold() {
        assert_eq!(
            read(b"MThd").unwrap_err().reason,
            "the file ends inside the header"
        );
        let mut data = file(|_| {});
        data[0] = b'X';
        assert!(
            read(&data)
                .unwrap_err()
                .reason
                .starts_with("not an XM file")
        );

        let mut data = file(|_| {});
        data[68] = 33;
        assert_eq!(
            read(&data).unwrap_err(),
            Error {
                offset: 68,
                reason: "33 channels; XM allows 1 to 32".into()
            }
        );

        let data = file(|h| h[27] = 17);
        assert!(read(&data).unwrap_err().reason.contains("17 samples"));
    }

    #[test]
    fn never_panics_on_a_cut_file() {
        let data = file(|_| {});
        for len in 0..data.len() {
            let _ = read(&data[..len]);
        }
    }

    #[test]
    fn writes_what_it_reads() {
        let song = read(&file(|_| {})).unwrap().song;
        let saved = write(&song).unwrap();
        assert_eq!(&saved[38..58], b"Hexx                ");
        assert_eq!(u32_at(&saved, 60), 276, "FT2's header size");
        let again = read(&saved).unwrap();
        assert_eq!((again.song, again.warnings), (song, vec![]));
    }

    #[test]
    fn packs_like_ft2() {
        let full = Cell {
            note: 49,
            instrument: 1,
            volume: 0x40,
            effect: 0x0F,
            param: 6,
        };
        let mut p = Pattern::new(1, 3);
        p.cells = vec![
            full,
            Cell {
                note: Cell::KEY_OFF,
                param: 3,
                ..Cell::default()
            },
            Cell::default(),
        ];
        assert_eq!(
            pack(&p),
            [49, 1, 0x40, 0x0F, 6, 0x80 | 0x01 | 0x10, 97, 3, 0x80]
        );
        assert_eq!(
            pack(&Pattern::new(64, 8)),
            [],
            "an empty pattern stores no data"
        );
    }

    #[test]
    fn refuses_songs_outside_xm() {
        let song = Song {
            bpm: 20,
            ..Song::default()
        };
        assert_eq!(
            write(&song).unwrap_err().to_string(),
            "BPM is 20; allowed: 32..=255"
        );
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(5000))]

        /// Corrupted files read or fail, but never panic, and whatever reads is valid.
        #[test]
        fn never_panics_on_corrupt_bytes(edits in proptest::collection::vec((0..400usize, proptest::prelude::any::<u8>()), 1..8)) {
            let mut data = file(|_| {});
            for (at, byte) in edits {
                let at = at % data.len();
                data[at] = byte;
            }
            if let Ok(loaded) = read(&data) {
                // Whatever reads is valid, and saves and re-reads unchanged.
                let again = read(&write(&loaded.song).unwrap()).unwrap();
                proptest::prop_assert_eq!(again.song, loaded.song);
            }
        }
    }
}
