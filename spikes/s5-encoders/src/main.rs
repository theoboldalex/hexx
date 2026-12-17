//! Spike S5: encode a 2-second stereo test tone to every v1 bounce format.
//! Usage: s5-encoders <out-dir>

use std::{fs, num::NonZeroU8, num::NonZeroU32, path::Path};

const RATE: u32 = 48_000;
const FRAMES: usize = 2 * RATE as usize;

fn main() {
    let out = std::env::args()
        .nth(1)
        .expect("usage: s5-encoders <out-dir>");
    let out = Path::new(&out);
    fs::create_dir_all(out).unwrap();

    // 440 Hz left, 660 Hz right, at -6 dBFS.
    let tone =
        |hz: f32, i: usize| 0.5 * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin();
    let left: Vec<f32> = (0..FRAMES).map(|i| tone(440.0, i)).collect();
    let right: Vec<f32> = (0..FRAMES).map(|i| tone(660.0, i)).collect();
    let interleaved: Vec<f32> = left
        .iter()
        .zip(&right)
        .flat_map(|(l, r)| [*l, *r])
        .collect();
    let to_i16 = |s: f32| (s * i16::MAX as f32).round() as i16;

    let files = [
        ("tone.wav", wav(&interleaved)),
        (
            "tone.aiff",
            aiff(&interleaved.iter().map(|s| to_i16(*s)).collect::<Vec<_>>()),
        ),
        ("tone.flac", flac(&interleaved)),
        (
            "tone.mp3",
            mp3(
                &left.iter().map(|s| to_i16(*s)).collect::<Vec<_>>(),
                &right.iter().map(|s| to_i16(*s)).collect::<Vec<_>>(),
            ),
        ),
        ("tone.ogg", vorbis(&left, &right)),
        ("tone.opus", opus(&interleaved)),
    ];
    for (name, bytes) in files {
        assert!(!bytes.is_empty(), "{name} is empty");
        fs::write(out.join(name), &bytes).unwrap();
        println!("{name:10} {:>8} bytes", bytes.len());
    }
    println!("LAME {}", mp3lame_encoder::mp3lame_version());
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut w = hound::WavWriter::new(&mut buf, spec).unwrap();
    for s in samples {
        w.write_sample((s * 8_388_607.0).round() as i32).unwrap();
    }
    w.finalize().unwrap();
    buf.into_inner()
}

/// 16-bit stereo AIFF: FORM header, COMM chunk (with an 80-bit extended sample rate) and SSND chunk.
fn aiff(samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::new();
    v.extend(b"FORM");
    v.extend((4 + 26 + 16 + data_len).to_be_bytes());
    v.extend(b"AIFFCOMM");
    v.extend(18u32.to_be_bytes());
    v.extend(2u16.to_be_bytes());
    v.extend(((samples.len() / 2) as u32).to_be_bytes());
    v.extend(16u16.to_be_bytes());
    v.extend(extended(RATE));
    v.extend(b"SSND");
    v.extend((8 + data_len).to_be_bytes());
    v.extend([0u8; 8]); // offset and block size
    for s in samples {
        v.extend(s.to_be_bytes());
    }
    v
}

/// An integer as an IEEE 754 80-bit extended float, as AIFF stores the sample rate.
fn extended(n: u32) -> [u8; 10] {
    let shift = n.leading_zeros();
    let exponent = (16383 + 31 - shift) as u16;
    let mantissa = (u64::from(n) << shift) << 32;
    let mut b = [0u8; 10];
    b[..2].copy_from_slice(&exponent.to_be_bytes());
    b[2..].copy_from_slice(&mantissa.to_be_bytes());
    b
}

fn flac(samples: &[f32]) -> Vec<u8> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;
    let ints: Vec<i32> = samples
        .iter()
        .map(|s| (s * 8_388_607.0).round() as i32)
        .collect();
    let config = flacenc::config::Encoder::default().into_verified().unwrap();
    let source = flacenc::source::MemSource::from_samples(&ints, 2, 24, RATE as usize);
    let stream = flacenc::encode_with_fixed_block_size(&config, source, config.block_size).unwrap();
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).unwrap();
    sink.as_slice().to_vec()
}

fn mp3(left: &[i16], right: &[i16]) -> Vec<u8> {
    use mp3lame_encoder::{Bitrate, Builder, DualPcm, FlushNoGap, Id3Tag, Quality};
    let tag = Id3Tag {
        title: b"Spike S5 tone",
        artist: b"Hexx",
        album: b"",
        album_art: &[],
        year: b"",
        comment: b"",
    };
    let mut enc = Builder::new()
        .unwrap()
        .with_num_channels(2)
        .unwrap()
        .with_sample_rate(RATE)
        .unwrap()
        .with_brate(Bitrate::Kbps320)
        .unwrap()
        .with_quality(Quality::Best)
        .unwrap()
        .with_id3_tag(tag)
        .unwrap()
        .build()
        .unwrap();
    let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(left.len()));
    enc.encode_to_vec(DualPcm { left, right }, &mut out)
        .unwrap();
    enc.flush_to_vec::<FlushNoGap>(&mut out).unwrap();
    out
}

fn vorbis(left: &[f32], right: &[f32]) -> Vec<u8> {
    let mut enc = vorbis_rs::VorbisEncoderBuilder::new(
        NonZeroU32::new(RATE).unwrap(),
        NonZeroU8::new(2).unwrap(),
        Vec::new(),
    )
    .unwrap()
    .build()
    .unwrap();
    for (l, r) in left.chunks(4096).zip(right.chunks(4096)) {
        enc.encode_audio_block([l, r]).unwrap();
    }
    enc.finish().unwrap()
}

/// Opus packets muxed into Ogg (RFC 7845): OpusHead, OpusTags, then 20 ms audio packets.
fn opus(interleaved: &[f32]) -> Vec<u8> {
    const FRAME: usize = 960; // 20 ms at 48 kHz
    const SERIAL: u32 = 0x4845_5858;
    let mut enc =
        opus::Encoder::new(RATE, opus::Channels::Stereo, opus::Application::Audio).unwrap();
    enc.set_bitrate(opus::Bitrate::Bits(160_000)).unwrap();
    let pre_skip = enc.get_lookahead().unwrap() as u16;

    let mut head = b"OpusHead".to_vec();
    head.push(1); // version
    head.push(2); // channels
    head.extend(pre_skip.to_le_bytes());
    head.extend(RATE.to_le_bytes());
    head.extend(0i16.to_le_bytes()); // output gain
    head.push(0); // channel mapping family
    let mut tags = b"OpusTags".to_vec();
    let vendor = b"hexx spike";
    tags.extend((vendor.len() as u32).to_le_bytes());
    tags.extend(vendor);
    tags.extend(0u32.to_le_bytes()); // no comments

    let mut w = ogg::PacketWriter::new(Vec::new());
    use ogg::PacketWriteEndInfo::{EndPage, EndStream, NormalPacket};
    w.write_packet(head, SERIAL, EndPage, 0).unwrap();
    w.write_packet(tags, SERIAL, EndPage, 0).unwrap();

    let frames: Vec<&[f32]> = interleaved.chunks(FRAME * 2).collect();
    let mut granule = u64::from(pre_skip);
    let mut packet = [0u8; 4000];
    for (i, chunk) in frames.iter().enumerate() {
        let mut pcm = chunk.to_vec();
        pcm.resize(FRAME * 2, 0.0);
        let n = enc.encode_float(&pcm, &mut packet).unwrap();
        granule += FRAME as u64;
        let last = i + 1 == frames.len();
        // The final granule position marks where the real audio ends, trimming the padding.
        let pos = if last {
            u64::from(pre_skip) + (interleaved.len() / 2) as u64
        } else {
            granule
        };
        w.write_packet(
            packet[..n].to_vec(),
            SERIAL,
            if last { EndStream } else { NormalPacket },
            pos,
        )
        .unwrap();
    }
    w.into_inner()
}
