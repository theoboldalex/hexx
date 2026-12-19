//! Edits to a [`Song`] as values, so every edit can be undone (ARCHITECTURE §8).
//!
//! Almost every command swaps a new value into the song, and its inverse carries the old
//! value back. Insert and remove are each other's inverse. A command moves its payload in
//! (patterns, instruments and samples are boxed), so the engine can later take one over a
//! queue without allocating on the audio thread.

use crate::{Cell, FrequencyTable, Instrument, LimitError, Name, Pattern, Sample, Song};
use crate::{MAX_CHANNELS, MAX_INSTRUMENTS, MAX_ORDERS, MAX_PATTERNS, MAX_SAMPLES_PER_INSTRUMENT};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    SetCell {
        pattern: usize,
        row: u16,
        channel: u8,
        cell: Cell,
    },
    /// Replaces a whole pattern: resizing, inserting or deleting rows, pasting a block.
    SetPattern {
        index: usize,
        pattern: Box<Pattern>,
    },
    InsertPattern {
        index: usize,
        pattern: Box<Pattern>,
    },
    RemovePattern {
        index: usize,
    },
    /// Changes the channel count, with every pattern rebuilt to match; see [`Command::set_channels`].
    SetChannels {
        channels: u8,
        patterns: Vec<Pattern>,
    },
    SetOrders {
        orders: Vec<u8>,
        restart: u8,
    },
    SetSettings {
        name: Name<20>,
        frequency_table: FrequencyTable,
        speed: u8,
        bpm: u8,
    },
    /// Instruments are numbered from 0 here; cells number them from 1. Removing one doesn't
    /// renumber the cells that use later instruments; do that in the same [`Command::Batch`].
    InsertInstrument {
        index: usize,
        instrument: Box<Instrument>,
    },
    RemoveInstrument {
        index: usize,
    },
    /// Replaces an instrument's settings. Its samples stay, so `instrument.samples` is ignored.
    SetInstrument {
        index: usize,
        instrument: Box<Instrument>,
    },
    InsertSample {
        instrument: usize,
        index: usize,
        sample: Box<Sample>,
    },
    RemoveSample {
        instrument: usize,
        index: usize,
    },
    SetSample {
        instrument: usize,
        index: usize,
        sample: Box<Sample>,
    },
    /// Several commands undone and redone as one, applied in order.
    Batch(Vec<Command>),
}

/// Fails unless `index` is below `len`.
fn index(field: &str, index: usize, len: usize) -> Result<(), LimitError> {
    if index < len {
        Ok(())
    } else {
        Err(LimitError::new(
            field,
            index,
            format!("0..{len} (an existing index)"),
        ))
    }
}

impl Command {
    /// Applies the command and returns its inverse. On error the song is unchanged.
    pub fn apply(self, song: &mut Song) -> Result<Command, LimitError> {
        Ok(match self {
            Command::SetCell {
                pattern,
                row,
                channel,
                cell,
            } => {
                index("pattern index", pattern, song.patterns.len())?;
                let channels = song.channels;
                let p = &mut song.patterns[pattern];
                index("row", usize::from(row), usize::from(p.rows))?;
                index("channel", usize::from(channel), usize::from(channels))?;
                cell.validate()?;
                let old = std::mem::replace(p.cell_mut(row, channel, channels), cell);
                Command::SetCell {
                    pattern,
                    row,
                    channel,
                    cell: old,
                }
            }
            Command::SetPattern { index: i, pattern } => {
                index("pattern index", i, song.patterns.len())?;
                pattern.validate(song.channels)?;
                let old = std::mem::replace(&mut song.patterns[i], *pattern);
                Command::SetPattern {
                    index: i,
                    pattern: Box::new(old),
                }
            }
            Command::InsertPattern { index: i, pattern } => {
                index("pattern index", i, song.patterns.len() + 1)?;
                index("pattern count", song.patterns.len(), MAX_PATTERNS)?;
                pattern.validate(song.channels)?;
                song.patterns.insert(i, *pattern);
                Command::RemovePattern { index: i }
            }
            Command::RemovePattern { index: i } => {
                index("pattern index", i, song.patterns.len())?;
                Command::InsertPattern {
                    index: i,
                    pattern: Box::new(song.patterns.remove(i)),
                }
            }
            Command::SetChannels { channels, patterns } => {
                crate::check("channels", channels, 1..=MAX_CHANNELS)?;
                crate::check("pattern count", patterns.len(), 0..=MAX_PATTERNS)?;
                for (i, p) in patterns.iter().enumerate() {
                    p.validate(channels)
                        .map_err(|e| e.within(&format!("pattern {i}")))?;
                }
                let old = std::mem::replace(&mut song.patterns, patterns);
                Command::SetChannels {
                    channels: std::mem::replace(&mut song.channels, channels),
                    patterns: old,
                }
            }
            Command::SetOrders { orders, restart } => {
                crate::check("order list length", orders.len(), 1..=MAX_ORDERS)?;
                Command::SetOrders {
                    orders: std::mem::replace(&mut song.orders, orders),
                    restart: std::mem::replace(&mut song.restart, restart),
                }
            }
            Command::SetSettings {
                name,
                frequency_table,
                speed,
                bpm,
            } => {
                crate::check("speed", speed, 1..=31)?;
                crate::check("BPM", bpm, 32..=255)?;
                Command::SetSettings {
                    name: std::mem::replace(&mut song.name, name),
                    frequency_table: std::mem::replace(&mut song.frequency_table, frequency_table),
                    speed: std::mem::replace(&mut song.speed, speed),
                    bpm: std::mem::replace(&mut song.bpm, bpm),
                }
            }
            Command::InsertInstrument {
                index: i,
                instrument,
            } => {
                index("instrument index", i, song.instruments.len() + 1)?;
                index("instrument count", song.instruments.len(), MAX_INSTRUMENTS)?;
                instrument.validate()?;
                song.instruments.insert(i, *instrument);
                Command::RemoveInstrument { index: i }
            }
            Command::RemoveInstrument { index: i } => {
                index("instrument index", i, song.instruments.len())?;
                Command::InsertInstrument {
                    index: i,
                    instrument: Box::new(song.instruments.remove(i)),
                }
            }
            Command::SetInstrument {
                index: i,
                instrument,
            } => {
                index("instrument index", i, song.instruments.len())?;
                let slot = &mut song.instruments[i];
                let mut incoming = *instrument;
                incoming.samples = std::mem::take(&mut slot.samples);
                if let Err(e) = incoming.validate() {
                    slot.samples = incoming.samples;
                    return Err(e);
                }
                // The old settings go into the inverse with an empty sample list; the samples
                // moved across to `incoming` above, so they stay in the song.
                let old = std::mem::replace(slot, incoming);
                Command::SetInstrument {
                    index: i,
                    instrument: Box::new(old),
                }
            }
            Command::InsertSample {
                instrument,
                index: i,
                sample,
            } => {
                index("instrument index", instrument, song.instruments.len())?;
                let samples = &mut song.instruments[instrument].samples;
                index("sample index", i, samples.len() + 1)?;
                index("sample count", samples.len(), MAX_SAMPLES_PER_INSTRUMENT)?;
                sample.validate()?;
                samples.insert(i, *sample);
                Command::RemoveSample {
                    instrument,
                    index: i,
                }
            }
            Command::RemoveSample {
                instrument,
                index: i,
            } => {
                index("instrument index", instrument, song.instruments.len())?;
                let samples = &mut song.instruments[instrument].samples;
                index("sample index", i, samples.len())?;
                Command::InsertSample {
                    instrument,
                    index: i,
                    sample: Box::new(samples.remove(i)),
                }
            }
            Command::SetSample {
                instrument,
                index: i,
                sample,
            } => {
                index("instrument index", instrument, song.instruments.len())?;
                let samples = &mut song.instruments[instrument].samples;
                index("sample index", i, samples.len())?;
                sample.validate()?;
                Command::SetSample {
                    instrument,
                    index: i,
                    sample: Box::new(std::mem::replace(&mut samples[i], *sample)),
                }
            }
            Command::Batch(commands) => {
                let mut inverses = Vec::with_capacity(commands.len());
                for command in commands {
                    match command.apply(song) {
                        Ok(inverse) => inverses.push(inverse),
                        Err(e) => {
                            // Undo what this batch already did, newest first.
                            for inverse in inverses.into_iter().rev() {
                                inverse.apply(song).expect("an inverse always applies");
                            }
                            return Err(e);
                        }
                    }
                }
                inverses.reverse();
                Command::Batch(inverses)
            }
        })
    }

    /// A command that changes the channel count. Channels past the new count are dropped;
    /// new channels start empty.
    pub fn set_channels(song: &Song, channels: u8) -> Command {
        let patterns = song
            .patterns
            .iter()
            .map(|p| p.with_channels(song.channels, channels))
            .collect();
        Command::SetChannels { channels, patterns }
    }
}

impl Pattern {
    /// A copy with `count` empty rows inserted before `at`, keeping at most `MAX_ROWS` rows.
    pub fn with_rows_inserted(&self, at: u16, count: u16, channels: u8) -> Pattern {
        let width = usize::from(channels);
        let at = usize::from(at.min(self.rows)) * width;
        let mut cells = self.cells[..at].to_vec();
        cells.extend(std::iter::repeat_n(
            Cell::default(),
            usize::from(count) * width,
        ));
        cells.extend_from_slice(&self.cells[at..]);
        let rows = (usize::from(self.rows) + usize::from(count)).min(usize::from(crate::MAX_ROWS));
        cells.truncate(rows * width);
        Pattern {
            rows: rows as u16,
            cells,
        }
    }

    /// A copy with `count` rows removed from `at` on, keeping at least one row.
    pub fn with_rows_deleted(&self, at: u16, count: u16, channels: u8) -> Pattern {
        let width = usize::from(channels);
        let start = at.min(self.rows);
        let removed = count.min(self.rows - start).min(self.rows - 1);
        let mut cells = self.cells.clone();
        cells.drain(usize::from(start) * width..usize::from(start + removed) * width);
        Pattern {
            rows: self.rows - removed,
            cells,
        }
    }

    /// A copy with `rows` rows: cut at the end, or padded with empty rows.
    pub fn resized(&self, rows: u16, channels: u8) -> Pattern {
        let mut cells = self.cells.clone();
        cells.resize(usize::from(rows) * usize::from(channels), Cell::default());
        Pattern { rows, cells }
    }

    /// A copy with `to` channels instead of `from`.
    pub fn with_channels(&self, from: u8, to: u8) -> Pattern {
        let mut out = Pattern::new(self.rows, to);
        for row in 0..self.rows {
            for channel in 0..from.min(to) {
                *out.cell_mut(row, channel, to) = *self.cell(row, channel, from);
            }
        }
        out
    }
}

/// Applied commands, so they can be undone and redone.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Command>,
    redo: Vec<Command>,
}

impl History {
    /// Applies `command` and records it. A new edit clears the redo list.
    pub fn apply(&mut self, song: &mut Song, command: Command) -> Result<(), LimitError> {
        self.undo.push(command.apply(song)?);
        self.redo.clear();
        Ok(())
    }

    /// Undoes the last edit. Returns false if there was nothing to undo.
    pub fn undo(&mut self, song: &mut Song) -> bool {
        Self::step(&mut self.undo, &mut self.redo, song)
    }

    /// Redoes the last undone edit. Returns false if there was nothing to redo.
    pub fn redo(&mut self, song: &mut Song) -> bool {
        Self::step(&mut self.redo, &mut self.undo, song)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn step(from: &mut Vec<Command>, to: &mut Vec<Command>, song: &mut Song) -> bool {
        let Some(command) = from.pop() else {
            return false;
        };
        to.push(command.apply(song).expect("an inverse always applies"));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Envelope, Loop, SampleData};
    use proptest::prelude::*;

    /// Cells, some outside the limits so commands get rejected too.
    fn cell() -> impl Strategy<Value = Cell> {
        (0..=99u8, 0..=130u8, any::<u8>(), 0..=37u8, any::<u8>()).prop_map(
            |(note, instrument, volume, effect, param)| Cell {
                note,
                instrument,
                volume,
                effect,
                param,
            },
        )
    }

    fn valid_cell() -> impl Strategy<Value = Cell> {
        cell().prop_filter("within limits", |c| c.validate().is_ok())
    }

    fn pattern(channels: u8, cells: BoxedStrategy<Cell>) -> impl Strategy<Value = Pattern> {
        (1..=6u16).prop_flat_map(move |rows| {
            proptest::collection::vec(cells.clone(), usize::from(rows) * usize::from(channels))
                .prop_map(move |cells| Pattern { rows, cells })
        })
    }

    /// Samples, some with a volume or loop outside the limits.
    fn sample() -> impl Strategy<Value = Sample> {
        (
            0..=70u8,
            any::<i8>(),
            proptest::collection::vec(any::<i8>(), 0..6),
            0..3u8,
            0..4u32,
            0..4u32,
        )
            .prop_map(|(volume, finetune, data, kind, start, length)| {
                let looping = match kind {
                    0 => Loop::None,
                    1 => Loop::Forward { start, length },
                    _ => Loop::PingPong { start, length },
                };
                Sample {
                    volume,
                    finetune,
                    looping,
                    data: SampleData::Bits8(data),
                    ..Sample::default()
                }
            })
    }

    fn valid_sample() -> impl Strategy<Value = Sample> {
        sample().prop_filter("within limits", |s| s.validate().is_ok())
    }

    /// Instruments, some with a fadeout outside the limits.
    fn instrument(samples: BoxedStrategy<Sample>) -> impl Strategy<Value = Instrument> {
        (
            any::<u8>(),
            0..=0x1001u16,
            0..=16u8,
            proptest::collection::vec(samples, 0..3),
        )
            .prop_map(|(name, fadeout, depth, samples)| Instrument {
                name: Name::new(&[name]).unwrap(),
                fadeout,
                volume_envelope: Envelope {
                    enabled: depth % 2 == 0,
                    ..Envelope::default()
                },
                vibrato: crate::Vibrato {
                    depth,
                    ..Default::default()
                },
                samples,
                ..Instrument::default()
            })
    }

    fn valid_instrument() -> impl Strategy<Value = Instrument> {
        instrument(valid_sample().boxed()).prop_filter("within limits", |i| i.validate().is_ok())
    }

    /// Small valid songs.
    fn song() -> impl Strategy<Value = Song> {
        (1..=4u8).prop_flat_map(|channels| {
            (
                proptest::collection::vec(pattern(channels, valid_cell().boxed()), 1..4),
                proptest::collection::vec(0..4u8, 1..4),
                proptest::collection::vec(valid_instrument(), 0..3),
                1..=31u8,
            )
                .prop_map(move |(patterns, orders, instruments, speed)| Song {
                    channels,
                    speed,
                    orders,
                    patterns,
                    instruments,
                    ..Song::default()
                })
        })
    }

    /// Commands with small indexes, so some point past the end and get rejected.
    fn command() -> impl Strategy<Value = Command> {
        let i = || 0..4usize;
        prop_oneof![
            (i(), 0..7u16, 0..5u8, cell()).prop_map(|(pattern, row, channel, cell)| {
                Command::SetCell {
                    pattern,
                    row,
                    channel,
                    cell,
                }
            }),
            (i(), 1..=4u8).prop_flat_map(move |(index, ch)| pattern(ch, cell().boxed()).prop_map(
                move |p| Command::SetPattern {
                    index,
                    pattern: Box::new(p)
                }
            )),
            (i(), 1..=4u8).prop_flat_map(move |(index, ch)| pattern(ch, cell().boxed()).prop_map(
                move |p| Command::InsertPattern {
                    index,
                    pattern: Box::new(p)
                }
            )),
            i().prop_map(|index| Command::RemovePattern { index }),
            (0..=5u8).prop_flat_map(|ch| proptest::collection::vec(
                pattern(ch.max(1), valid_cell().boxed()),
                0..3
            )
            .prop_map(move |patterns| Command::SetChannels {
                channels: ch,
                patterns
            })),
            (proptest::collection::vec(any::<u8>(), 0..4), any::<u8>())
                .prop_map(|(orders, restart)| Command::SetOrders { orders, restart }),
            (any::<u8>(), any::<bool>(), 0..=32u8, 30..=255u8).prop_map(
                |(n, amiga, speed, bpm)| Command::SetSettings {
                    name: Name::new(&[n]).unwrap(),
                    frequency_table: if amiga {
                        FrequencyTable::Amiga
                    } else {
                        FrequencyTable::Linear
                    },
                    speed,
                    bpm
                }
            ),
            (i(), instrument(sample().boxed())).prop_map(|(index, ins)| {
                Command::InsertInstrument {
                    index,
                    instrument: Box::new(ins),
                }
            }),
            i().prop_map(|index| Command::RemoveInstrument { index }),
            (i(), instrument(sample().boxed())).prop_map(|(index, ins)| Command::SetInstrument {
                index,
                instrument: Box::new(ins)
            }),
            (i(), i(), sample()).prop_map(|(instrument, index, s)| Command::InsertSample {
                instrument,
                index,
                sample: Box::new(s)
            }),
            (i(), i()).prop_map(|(instrument, index)| Command::RemoveSample { instrument, index }),
            (i(), i(), sample()).prop_map(|(instrument, index, s)| Command::SetSample {
                instrument,
                index,
                sample: Box::new(s)
            }),
        ]
    }

    fn command_or_batch() -> impl Strategy<Value = Command> {
        prop_oneof![4 => command(), 1 => proptest::collection::vec(command(), 0..4).prop_map(Command::Batch)]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        #[test]
        fn inverse_restores_the_song(original in song(), command in command_or_batch()) {
            let mut song = original.clone();
            match command.apply(&mut song) {
                Ok(inverse) => {
                    prop_assert!(song.validate().is_ok(), "an applied command left the song invalid");
                    inverse.apply(&mut song).unwrap();
                    prop_assert_eq!(song, original);
                }
                Err(_) => prop_assert_eq!(song, original, "a rejected command changed the song"),
            }
        }

        #[test]
        fn undo_and_redo_walk_the_whole_history(
            original in song(),
            commands in proptest::collection::vec(command_or_batch(), 0..8),
        ) {
            let mut song = original.clone();
            let mut history = History::default();
            for command in commands {
                let _ = history.apply(&mut song, command);
            }
            let edited = song.clone();
            while history.undo(&mut song) {}
            prop_assert_eq!(&song, &original);
            while history.redo(&mut song) {}
            prop_assert_eq!(&song, &edited);
        }
    }

    /// A 3-row, 2-channel pattern whose cells hold their own row and channel numbers.
    fn numbered() -> Pattern {
        let mut p = Pattern::new(3, 2);
        for row in 0..3 {
            for ch in 0..2 {
                p.cell_mut(row, ch, 2).param = (row * 10) as u8 + ch;
            }
        }
        p
    }

    fn params(p: &Pattern) -> Vec<u8> {
        p.cells.iter().map(|c| c.param).collect()
    }

    #[test]
    fn row_helpers() {
        let p = numbered();
        assert_eq!(
            params(&p.with_rows_inserted(1, 1, 2)),
            [0, 1, 0, 0, 10, 11, 20, 21]
        );
        assert_eq!(
            params(&p.with_rows_inserted(9, 1, 2)),
            [0, 1, 10, 11, 20, 21, 0, 0]
        );
        assert_eq!(p.with_rows_inserted(0, 300, 2).rows, 256);
        assert_eq!(params(&p.with_rows_deleted(1, 1, 2)), [0, 1, 20, 21]);
        assert_eq!(params(&p.with_rows_deleted(1, 9, 2)), [0, 1]);
        assert_eq!(
            params(&p.with_rows_deleted(0, 9, 2)),
            [20, 21],
            "keeps one row"
        );
        assert_eq!(params(&p.resized(2, 2)), [0, 1, 10, 11]);
        assert_eq!(params(&p.resized(4, 2)), [0, 1, 10, 11, 20, 21, 0, 0]);
        assert_eq!(params(&p.with_channels(2, 1)), [0, 10, 20]);
        assert_eq!(
            params(&p.with_channels(2, 3)),
            [0, 1, 0, 10, 11, 0, 20, 21, 0]
        );
    }

    #[test]
    fn set_channels_rebuilds_every_pattern() {
        let mut song = Song {
            channels: 2,
            patterns: vec![numbered(), numbered()],
            ..Song::default()
        };
        let inverse = Command::set_channels(&song, 3).apply(&mut song).unwrap();
        assert_eq!(song.channels, 3);
        assert!(song.validate().is_ok());
        inverse.apply(&mut song).unwrap();
        assert_eq!(song.patterns, vec![numbered(), numbered()]);
    }

    #[test]
    fn set_instrument_keeps_the_samples_out_of_the_inverse() {
        let sample = Sample {
            data: SampleData::Bits16(vec![1; 1000]),
            ..Sample::default()
        };
        let mut song = Song {
            instruments: vec![Instrument {
                samples: vec![sample.clone()],
                ..Instrument::default()
            }],
            ..Song::default()
        };
        let new = Instrument {
            fadeout: 100,
            ..Instrument::default()
        };
        let inverse = Command::SetInstrument {
            index: 0,
            instrument: Box::new(new),
        }
        .apply(&mut song)
        .unwrap();
        assert_eq!(song.instruments[0].fadeout, 100);
        assert_eq!(song.instruments[0].samples, vec![sample]);
        let Command::SetInstrument { instrument, .. } = &inverse else {
            panic!("wrong inverse")
        };
        assert!(
            instrument.samples.is_empty(),
            "the inverse shouldn't copy sample data"
        );
    }

    #[test]
    fn failed_batch_rolls_back() {
        let mut song = Song::default();
        let batch = Command::Batch(vec![
            Command::SetOrders {
                orders: vec![0, 0],
                restart: 1,
            },
            Command::SetCell {
                pattern: 0,
                row: 0,
                channel: 0,
                cell: Cell {
                    note: 200,
                    ..Cell::default()
                },
            },
        ]);
        assert!(batch.apply(&mut song).is_err());
        assert_eq!(song, Song::default());
    }
}
