//! XM-shaped song model and the Command type for edits and undo.
//!
//! The types mirror what an XM file can hold (ARCHITECTURE §2). Fields are public so the
//! file readers and edit commands can build songs directly; both call [`Song::validate`]
//! before handing a song on, so every song the rest of Hexx sees is within these limits.

use std::fmt;

mod command;
pub use command::{Command, History};

/// Channels in a song. FT2 offers even counts only, but files with odd counts load and save.
pub const MAX_CHANNELS: u8 = 32;
pub const MAX_PATTERNS: usize = 256;
pub const MAX_ROWS: u16 = 256;
pub const MAX_ORDERS: usize = 256;
pub const MAX_INSTRUMENTS: usize = 128;
pub const MAX_SAMPLES_PER_INSTRUMENT: usize = 16;
/// Notes C-0 to B-7.
pub const NOTES: usize = 96;
pub const MAX_ENVELOPE_POINTS: usize = 12;

/// A song, as one XM file holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub name: Name<20>,
    pub frequency_table: FrequencyTable,
    /// 1 to [`MAX_CHANNELS`]. Every pattern has this many channels.
    pub channels: u8,
    /// Ticks per row, 1 to 31.
    pub speed: u8,
    /// FT2 tempo, 32 to 255.
    pub bpm: u8,
    /// Pattern numbers to play, in order: 1 to [`MAX_ORDERS`] entries. An entry may name a
    /// pattern the song doesn't have; it plays as an empty 64-row pattern, as in FT2.
    pub orders: Vec<u8>,
    /// Order entry to jump to when the song ends. FT2 restarts at 0 if this is past the end.
    pub restart: u8,
    /// Up to [`MAX_PATTERNS`].
    pub patterns: Vec<Pattern>,
    /// Up to [`MAX_INSTRUMENTS`]. Cells number instruments from 1.
    pub instruments: Vec<Instrument>,
}

/// How note pitches turn into playback rates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrequencyTable {
    #[default]
    Linear,
    Amiga,
}

/// A grid of cells, `rows` × the song's channel count, stored row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    /// 1 to [`MAX_ROWS`].
    pub rows: u16,
    pub cells: Vec<Cell>,
}

/// One channel on one row: note, instrument, volume column and effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// [`Cell::NO_NOTE`], 1 (C-0) to 96 (B-7), or [`Cell::KEY_OFF`].
    pub note: u8,
    /// 0 for none, or 1 to 128.
    pub instrument: u8,
    /// The volume-column byte exactly as FT2 stores it: 0 for none, 0x10–0x50 sets the
    /// volume, and 0x60–0xFF are slides, vibrato, panning and portamento.
    pub volume: u8,
    /// 0 to 35: `0`–`9` then `A`–`Z`.
    pub effect: u8,
    pub param: u8,
}

/// An instrument: up to 16 samples, which sample each note plays, and its envelopes.
#[derive(Clone, Debug, PartialEq)]
pub struct Instrument {
    pub name: Name<22>,
    /// The sample (0 to 15) each of the 96 notes plays.
    pub keymap: [u8; NOTES],
    pub volume_envelope: Envelope,
    pub panning_envelope: Envelope,
    /// How fast the volume falls after key-off, 0 to 0xFFF.
    pub fadeout: u16,
    pub vibrato: Vibrato,
    /// FT2's per-instrument MIDI output settings.
    pub midi: MidiOut,
    /// Up to [`MAX_SAMPLES_PER_INSTRUMENT`].
    pub samples: Vec<Sample>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Envelope {
    /// Up to [`MAX_ENVELOPE_POINTS`].
    pub points: Vec<EnvelopePoint>,
    pub enabled: bool,
    pub sustain: Option<u8>,
    /// First and last point of the loop.
    pub loop_points: Option<(u8, u8)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnvelopePoint {
    /// Ticks from the note start. FT2 uses 0 to 255; the file allows up to 65535.
    pub tick: u16,
    /// 0 to 64.
    pub value: u8,
}

/// Automatic vibrato applied to every note of an instrument.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vibrato {
    /// 0 sine, 1 square, 2 ramp down, 3 ramp up.
    pub waveform: u8,
    /// Ticks until full depth.
    pub sweep: u8,
    /// 0 to 15.
    pub depth: u8,
    /// 0 to 63.
    pub rate: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MidiOut {
    pub enabled: bool,
    /// 0 to 15.
    pub channel: u8,
    /// 0 to 127.
    pub program: u8,
    /// Pitch-bend range in semitones, 0 to 36.
    pub bend_range: u8,
    pub mute: bool,
}

/// A mono sample. Stereo samples are a Hexx-only feature, not in XM.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub name: Name<22>,
    /// 0 to 64.
    pub volume: u8,
    /// 0 (left) to 255 (right).
    pub panning: u8,
    /// In 1/128ths of a semitone.
    pub finetune: i8,
    /// Semitones added to the played note, -96 to 95.
    pub relative_note: i8,
    pub looping: Loop,
    pub data: SampleData,
}

/// Loop positions are in sample frames, not bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Loop {
    #[default]
    None,
    Forward {
        start: u32,
        length: u32,
    },
    PingPong {
        start: u32,
        length: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SampleData {
    Bits8(Vec<i8>),
    Bits16(Vec<i16>),
}

/// A name stored as the bytes the file holds (often code page 437, not UTF-8), at most `N`
/// of them, with trailing spaces and zero padding removed.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Name<const N: usize>(Vec<u8>);

impl Default for Song {
    /// A new FT2 song: 8 channels, speed 6, BPM 125, one empty 64-row pattern.
    fn default() -> Self {
        Song {
            name: Name::default(),
            frequency_table: FrequencyTable::Linear,
            channels: 8,
            speed: 6,
            bpm: 125,
            orders: vec![0],
            restart: 0,
            patterns: vec![Pattern::new(64, 8)],
            instruments: Vec::new(),
        }
    }
}

impl Pattern {
    /// An empty pattern.
    pub fn new(rows: u16, channels: u8) -> Self {
        Pattern {
            rows,
            cells: vec![Cell::default(); usize::from(rows) * usize::from(channels)],
        }
    }

    /// The cell at `row` and `channel` of a pattern with `channels` channels.
    pub fn cell(&self, row: u16, channel: u8, channels: u8) -> &Cell {
        &self.cells[usize::from(row) * usize::from(channels) + usize::from(channel)]
    }

    pub fn cell_mut(&mut self, row: u16, channel: u8, channels: u8) -> &mut Cell {
        &mut self.cells[usize::from(row) * usize::from(channels) + usize::from(channel)]
    }
}

impl Cell {
    pub const NO_NOTE: u8 = 0;
    pub const KEY_OFF: u8 = 97;
}

impl Default for Instrument {
    fn default() -> Self {
        Instrument {
            name: Name::default(),
            keymap: [0; NOTES],
            volume_envelope: Envelope::default(),
            panning_envelope: Envelope::default(),
            fadeout: 0,
            vibrato: Vibrato::default(),
            midi: MidiOut::default(),
            samples: Vec::new(),
        }
    }
}

impl Default for Sample {
    fn default() -> Self {
        Sample {
            name: Name::default(),
            volume: 64,
            panning: 128,
            finetune: 0,
            relative_note: 0,
            looping: Loop::None,
            data: SampleData::Bits8(Vec::new()),
        }
    }
}

impl SampleData {
    /// Length in sample frames.
    pub fn len(&self) -> usize {
        match self {
            SampleData::Bits8(d) => d.len(),
            SampleData::Bits16(d) => d.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<const N: usize> Name<N> {
    /// Trims trailing spaces and zero bytes, then fails if more than `N` bytes are left.
    pub fn new(bytes: &[u8]) -> Result<Self, LimitError> {
        let end = bytes
            .iter()
            .rposition(|&b| b != b' ' && b != 0)
            .map_or(0, |i| i + 1);
        let bytes = &bytes[..end];
        if bytes.len() > N {
            return Err(LimitError::new(
                "name",
                format!("{} bytes", bytes.len()),
                format!("at most {N} bytes"),
            ));
        }
        Ok(Name(bytes.to_vec()))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// For display: code page 437 and other non-UTF-8 bytes become replacement characters.
    pub fn to_string_lossy(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }
}

impl<const N: usize> fmt::Debug for Name<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.to_string_lossy())
    }
}

/// A value outside the limits XM allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitError {
    /// Where the value is, such as "instrument 3, sample 2, volume".
    pub field: String,
    pub value: String,
    pub allowed: String,
}

impl LimitError {
    fn new(field: impl Into<String>, value: impl ToString, allowed: impl Into<String>) -> Self {
        LimitError {
            field: field.into(),
            value: value.to_string(),
            allowed: allowed.into(),
        }
    }

    fn within(self, place: &str) -> Self {
        LimitError {
            field: format!("{place}, {}", self.field),
            ..self
        }
    }
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is {}; allowed: {}",
            self.field, self.value, self.allowed
        )
    }
}

impl std::error::Error for LimitError {}

/// Fails with a [`LimitError`] when `value` is outside `range`.
fn check<T: PartialOrd + fmt::Display>(
    field: &str,
    value: T,
    range: std::ops::RangeInclusive<T>,
) -> Result<(), LimitError>
where
    std::ops::RangeInclusive<T>: fmt::Debug,
{
    if range.contains(&value) {
        Ok(())
    } else {
        Err(LimitError::new(field, value, format!("{range:?}")))
    }
}

impl Song {
    /// Checks every value against the limits XM allows. Numbering in errors starts at 1 for
    /// instruments and samples, as trackers show them, and at 0 for patterns and orders.
    pub fn validate(&self) -> Result<(), LimitError> {
        check("channels", self.channels, 1..=MAX_CHANNELS)?;
        check("speed", self.speed, 1..=31)?;
        check("BPM", self.bpm, 32..=255)?;
        check("order list length", self.orders.len(), 1..=MAX_ORDERS)?;
        check("pattern count", self.patterns.len(), 0..=MAX_PATTERNS)?;
        check(
            "instrument count",
            self.instruments.len(),
            0..=MAX_INSTRUMENTS,
        )?;
        for (i, pattern) in self.patterns.iter().enumerate() {
            pattern
                .validate(self.channels)
                .map_err(|e| e.within(&format!("pattern {i}")))?;
        }
        for (i, instrument) in self.instruments.iter().enumerate() {
            instrument
                .validate()
                .map_err(|e| e.within(&format!("instrument {}", i + 1)))?;
        }
        Ok(())
    }
}

impl Pattern {
    fn validate(&self, channels: u8) -> Result<(), LimitError> {
        check("rows", self.rows, 1..=MAX_ROWS)?;
        let expected = usize::from(self.rows) * usize::from(channels);
        if self.cells.len() != expected {
            return Err(LimitError::new(
                "cell count",
                self.cells.len(),
                format!("{expected} (rows × channels)"),
            ));
        }
        for (i, cell) in self.cells.iter().enumerate() {
            let place = format!(
                "row {}, channel {}",
                i / usize::from(channels),
                i % usize::from(channels)
            );
            cell.validate().map_err(|e| e.within(&place))?;
        }
        Ok(())
    }
}

impl Cell {
    fn validate(&self) -> Result<(), LimitError> {
        check("note", self.note, 0..=Cell::KEY_OFF)?;
        check("instrument", self.instrument, 0..=128)?;
        check("effect", self.effect, 0..=35)
    }
}

impl Instrument {
    fn validate(&self) -> Result<(), LimitError> {
        check(
            "sample count",
            self.samples.len(),
            0..=MAX_SAMPLES_PER_INSTRUMENT,
        )?;
        if let Some(&s) = self
            .keymap
            .iter()
            .find(|&&s| usize::from(s) >= MAX_SAMPLES_PER_INSTRUMENT)
        {
            return Err(LimitError::new("keymap sample", s, "0..=15"));
        }
        self.volume_envelope
            .validate()
            .map_err(|e| e.within("volume envelope"))?;
        self.panning_envelope
            .validate()
            .map_err(|e| e.within("panning envelope"))?;
        check("fadeout", self.fadeout, 0..=0xFFF)?;
        check("vibrato waveform", self.vibrato.waveform, 0..=3)?;
        check("vibrato depth", self.vibrato.depth, 0..=15)?;
        check("vibrato rate", self.vibrato.rate, 0..=63)?;
        check("MIDI channel", self.midi.channel, 0..=15)?;
        check("MIDI program", self.midi.program, 0..=127)?;
        check("MIDI bend range", self.midi.bend_range, 0..=36)?;
        for (i, sample) in self.samples.iter().enumerate() {
            sample
                .validate()
                .map_err(|e| e.within(&format!("sample {}", i + 1)))?;
        }
        Ok(())
    }
}

impl Envelope {
    fn validate(&self) -> Result<(), LimitError> {
        check("point count", self.points.len(), 0..=MAX_ENVELOPE_POINTS)?;
        for (i, p) in self.points.iter().enumerate() {
            check(&format!("point {i} value"), p.value, 0..=64)?;
        }
        let last = self.points.len().saturating_sub(1);
        let index_ok = |i: u8| usize::from(i) <= last;
        if let Some(s) = self.sustain.filter(|&s| !index_ok(s)) {
            return Err(LimitError::new(
                "sustain point",
                s,
                format!("0..={last} (a point index)"),
            ));
        }
        if let Some((a, b)) = self
            .loop_points
            .filter(|&(a, b)| !index_ok(a) || !index_ok(b) || a > b)
        {
            return Err(LimitError::new(
                "loop",
                format!("{a}..{b}"),
                format!("point indexes 0..={last}, start ≤ end"),
            ));
        }
        Ok(())
    }
}

impl Sample {
    fn validate(&self) -> Result<(), LimitError> {
        check("volume", self.volume, 0..=64)?;
        check("relative note", self.relative_note, -96..=95)?;
        if let Loop::Forward { start, length } | Loop::PingPong { start, length } = self.looping {
            let end = u64::from(start) + u64::from(length);
            if length == 0 || end > self.data.len() as u64 {
                return Err(LimitError::new(
                    "loop",
                    format!("start {start}, length {length}"),
                    format!(
                        "length ≥ 1, ending within the sample's {} frames",
                        self.data.len()
                    ),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid song with one instrument holding one looped 16-bit sample.
    fn song() -> Song {
        let sample = Sample {
            looping: Loop::PingPong {
                start: 2,
                length: 6,
            },
            data: SampleData::Bits16(vec![0; 8]),
            ..Sample::default()
        };
        let envelope = Envelope {
            points: vec![
                EnvelopePoint { tick: 0, value: 64 },
                EnvelopePoint {
                    tick: 300,
                    value: 0,
                },
            ],
            enabled: true,
            sustain: Some(0),
            loop_points: Some((0, 1)),
        };
        let instrument = Instrument {
            volume_envelope: envelope,
            samples: vec![sample],
            ..Instrument::default()
        };
        Song {
            instruments: vec![instrument],
            ..Song::default()
        }
    }

    /// Breaks one field and returns the error's field description.
    fn error(change: impl FnOnce(&mut Song)) -> String {
        let mut s = song();
        change(&mut s);
        s.validate().expect_err("should be rejected").field
    }

    fn i(s: &mut Song) -> &mut Instrument {
        &mut s.instruments[0]
    }

    fn e(s: &mut Song) -> &mut Envelope {
        &mut s.instruments[0].volume_envelope
    }

    fn smp(s: &mut Song) -> &mut Sample {
        &mut s.instruments[0].samples[0]
    }

    #[test]
    fn valid_songs_pass() {
        Song::default().validate().unwrap();
        song().validate().unwrap();
    }

    #[test]
    fn song_limits() {
        assert_eq!(error(|s| s.channels = 0), "channels");
        assert_eq!(error(|s| s.channels = 33), "channels");
        assert_eq!(error(|s| s.speed = 0), "speed");
        assert_eq!(error(|s| s.speed = 32), "speed");
        assert_eq!(error(|s| s.bpm = 31), "BPM");
        assert_eq!(error(|s| s.orders.clear()), "order list length");
        assert_eq!(error(|s| s.orders = vec![0; 257]), "order list length");
        assert_eq!(
            error(|s| s.patterns = vec![Pattern::new(1, 8); 257]),
            "pattern count"
        );
        assert_eq!(
            error(|s| s.instruments = vec![Instrument::default(); 129]),
            "instrument count"
        );
    }

    #[test]
    fn odd_channel_counts_are_allowed() {
        let mut s = song();
        s.channels = 3;
        s.patterns = vec![Pattern::new(64, 3)];
        s.validate().unwrap();
    }

    #[test]
    fn pattern_limits() {
        assert_eq!(
            error(|s| s.patterns[0] = Pattern::new(0, 8)),
            "pattern 0, rows"
        );
        assert_eq!(
            error(|s| s.patterns[0] = Pattern::new(257, 8)),
            "pattern 0, rows"
        );
        assert_eq!(
            error(|s| s.patterns[0].cells.pop().map(drop).unwrap()),
            "pattern 0, cell count"
        );
        assert_eq!(
            error(|s| s.patterns[0].cell_mut(5, 2, 8).note = 98),
            "pattern 0, row 5, channel 2, note"
        );
        assert_eq!(
            error(|s| s.patterns[0].cell_mut(0, 0, 8).instrument = 129),
            "pattern 0, row 0, channel 0, instrument"
        );
        assert_eq!(
            error(|s| s.patterns[0].cell_mut(0, 7, 8).effect = 36),
            "pattern 0, row 0, channel 7, effect"
        );
    }

    #[test]
    fn instrument_limits() {
        assert_eq!(
            error(|s| i(s).samples = vec![Sample::default(); 17]),
            "instrument 1, sample count"
        );
        assert_eq!(
            error(|s| i(s).keymap[95] = 16),
            "instrument 1, keymap sample"
        );
        assert_eq!(error(|s| i(s).fadeout = 0x1000), "instrument 1, fadeout");
        assert_eq!(
            error(|s| i(s).vibrato.waveform = 4),
            "instrument 1, vibrato waveform"
        );
        assert_eq!(
            error(|s| i(s).vibrato.depth = 16),
            "instrument 1, vibrato depth"
        );
        assert_eq!(
            error(|s| i(s).vibrato.rate = 64),
            "instrument 1, vibrato rate"
        );
        assert_eq!(
            error(|s| i(s).midi.channel = 16),
            "instrument 1, MIDI channel"
        );
        assert_eq!(
            error(|s| i(s).midi.program = 128),
            "instrument 1, MIDI program"
        );
        assert_eq!(
            error(|s| i(s).midi.bend_range = 37),
            "instrument 1, MIDI bend range"
        );
    }

    #[test]
    fn envelope_limits() {
        assert_eq!(
            error(|s| e(s).points = vec![EnvelopePoint::default(); 13]),
            "instrument 1, volume envelope, point count"
        );
        assert_eq!(
            error(|s| e(s).points[1].value = 65),
            "instrument 1, volume envelope, point 1 value"
        );
        assert_eq!(
            error(|s| e(s).sustain = Some(2)),
            "instrument 1, volume envelope, sustain point"
        );
        assert_eq!(
            error(|s| e(s).loop_points = Some((1, 0))),
            "instrument 1, volume envelope, loop"
        );
        assert_eq!(
            error(|s| e(s).loop_points = Some((0, 2))),
            "instrument 1, volume envelope, loop"
        );
    }

    #[test]
    fn sample_limits() {
        assert_eq!(
            error(|s| smp(s).volume = 65),
            "instrument 1, sample 1, volume"
        );
        assert_eq!(
            error(|s| smp(s).relative_note = 96),
            "instrument 1, sample 1, relative note"
        );
        assert_eq!(
            error(|s| smp(s).relative_note = -97),
            "instrument 1, sample 1, relative note"
        );
        assert_eq!(
            error(|s| smp(s).looping = Loop::Forward {
                start: 4,
                length: 5
            }),
            "instrument 1, sample 1, loop"
        );
        assert_eq!(
            error(|s| smp(s).looping = Loop::Forward {
                start: 0,
                length: 0
            }),
            "instrument 1, sample 1, loop"
        );
        assert_eq!(
            error(|s| smp(s).looping = Loop::Forward {
                start: u32::MAX,
                length: u32::MAX
            }),
            "instrument 1, sample 1, loop"
        );
    }

    #[test]
    fn names_trim_padding_and_keep_raw_bytes() {
        let name = Name::<20>::new(b"bass \xB0\xB1   \0\0").unwrap();
        assert_eq!(name.as_bytes(), b"bass \xB0\xB1");
        assert_eq!(Name::<20>::new(&[b' '; 30]).unwrap().as_bytes(), b"");
        assert!(Name::<4>::new(b"hello").is_err());
    }

    #[test]
    fn error_messages_read_well() {
        let mut s = song();
        s.instruments[0].samples[0].volume = 70;
        assert_eq!(
            s.validate().unwrap_err().to_string(),
            "instrument 1, sample 1, volume is 70; allowed: 0..=64"
        );
    }
}
