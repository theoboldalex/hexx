# Spike S5 — encoder crates and vendored C libraries

**Question:** do the encoder crates in ARCHITECTURE §3a exist, are they maintained, do they have the licences we listed, and do the C libraries build on all three OSes? (issue #7)

**Recommendation: go for all six formats.** Each one builds and encodes on macOS, Windows and Linux, and the files decode correctly. Four details below need handling in Phase 5; none blocks.

## What was tested

`spikes/s5-encoders/` is a throwaway crate. It encodes a 2-second stereo test tone (440 Hz left, 660 Hz right, 48 kHz) to every format. The **Spike S5 encoders** workflow builds and runs it on `macos-15`, `windows-2022` and `ubuntu-22.04`. On Linux it decodes each file back with `ffmpeg`. Locally on macOS, Apple's own decoder (`afinfo`) also read back every format except Opus.

| Format | Crate(s) | Licence | Latest release | Build | Decodes back |
|---|---|---|---|---|---|
| WAV, 24-bit | `hound` 3.5.1 | Apache-2.0 | Sep 2023 | ✅ all 3 OSes | ✅ ffmpeg, afinfo: 48 kHz, 2 ch, 2.000 s |
| AIFF, 16-bit | own writer (about 30 lines) | ours | — | ✅ | ✅ ffmpeg, afinfo: 2.000 s |
| FLAC, 24-bit | `flacenc` 0.5.1 (pure Rust) | Apache-2.0 | Dec 2025 | ✅ | ✅ ffmpeg, afinfo: 2.000 s |
| MP3, 320 kbps | `mp3lame-encoder` 0.3.0 → `mp3lame-sys` 0.2.1 (bundles LAME 4.1, built with `cc`) | LGPL-3.0 (declared) | Dec 2026 | ✅ | ✅ ffmpeg, afinfo: 2.016 s |
| Ogg Vorbis | `vorbis_rs` 0.5.6 → `aotuv_lancer_vorbis_sys` (bundles aoTuV-tuned libvorbis, built with `cc`) | BSD-3-Clause | Jul 2026 | ✅ | ✅ ffmpeg, afinfo: 2.000 s |
| Ogg Opus, 160 kbps | `opus` 0.4.0 → `opusic-sys` 0.7.9 (bundles libopus, built with CMake), plus `ogg` 0.9.2 for the container | MIT/Apache-2.0, BSD-3-Clause, BSD-3-Clause | Aug 2026 / Nov 2026 | ✅ | ✅ ffmpeg (see note 4) |

Resampling (`rubato` 5.1.1, MIT OR Apache-2.0, Dec 2026) exists and is maintained, but this spike didn't exercise it.

Each CI job took 58–87 s including building the C libraries, so they add little to build times.

## Licences

Run against our `deny.toml`, every dependency of the spike passes **except the two MP3 crates**, which declare `LGPL-3.0`.

- **The LGPL is compatible with our GPL-3.0-or-later,** so LAME can be linked statically into Hexx. When the MP3 crates join the workspace in Phase 5, the LGPL id must be added to `deny.toml` and `about.toml`.
- **The declared licence doesn't match the code.** The crates say `LGPL-3.0`, but the bundled LAME's own `COPYING` is the GNU *Library* GPL version 2, which LAME has always used ("version 2 or later"). Either way it's compatible with GPL-3.0. The notices file must carry LAME's real licence text, so Phase 5 should check what `cargo-about` picks up.
- **LAME 4.1:** `mp3lame-sys` bundles LAME 4.1. That's a new release, after nine years at 3.100. Wikipedia dates it 9 December 2026, but the LAME site still listed 4.0 when I checked. It's worth confirming on [lame.sourceforge.io](https://lame.sourceforge.io/) before shipping.

## Issues to handle in Phase 5

1. **FLAC output isn't byte-identical across OSes.** The same input gave 272,267 bytes on macOS, 268,877 on Windows and 267,180 on Linux. FLAC is lossless, so the decoded audio is the same, but the encoder makes different choices on each platform. **Tests must compare decoded samples, not file bytes.** Every other format produced files of the same size on all three OSes.
2. **MP3 runs 16 ms long** (2.016 s instead of 2.000 s), from encoder delay and padding. Writing the LAME/Xing tag (`with_to_write_vbr_tag(true)`) stores the delay and padding, so players that support gapless playback trim it. Stems should be gapless.
3. **Vorbis needs an explicit quality setting.** The crate's default gave about 48 kbps. Set a quality level, such as q6 (about 192 kbps), to match the bounce dialog.
4. **Opus:**
   - **Ogg container:** the `opus` crate only produces raw packets, so the Ogg wrapping (OpusHead and OpusTags headers, granule positions with pre-skip) is our own code, about 40 lines. It needs a unit test.
   - **Duration:** ffprobe reports 2.0065 s. The extra 6.5 ms is exactly the encoder's 312-sample pre-skip, which ffprobe counts in duration but players skip when decoding. I didn't verify this sample-exactly.
   - **CMake:** building libopus needs CMake on the build machine. GitHub's runners have it. This Mac didn't, so Opus was only built in CI. Phase 5 must add CMake to the build prerequisites in CONTRIBUTING.md.

## Changes for ARCHITECTURE §3a (at Phase 0 close-out, #10)

- Name the Opus crate stack: `opus` + `opusic-sys` (bundled libopus) + `ogg`.
- Name the MP3 crates' declared licence as LGPL-3.0 (LAME itself: LGPL-2.0-or-later).
- Add "tests compare decoded audio, not encoded bytes" to the bounce section.
