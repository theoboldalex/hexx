# Hexx — architecture decisions

Hexx is an open-source, cross-platform tracker in the FastTracker II / XM tradition, pitched as a modern replacement for MilkyTracker. It is written in Rust with GPUI. Hexx opens, plays, edits and saves `.xm` files that FT2, MilkyTracker and OpenMPT can load. It also runs as a plugin inside DAWs such as Ableton Live and Logic Pro.

Design mockups (3 dark and 2 light themes): https://claude.ai/artifact/8NG4QmTEEE6pVMfTHemwQ4

## Decisions at a glance

| # | Area | Decision |
|---|------|----------|
| 1 | Licence | **GPL-3.0-or-later.** |
| 2 | File format | **XM is the native format.** The song model *is* the XM data model, so saving to `.xm` loses nothing. A `.hexx` file is used only for songs that need features XM can't store. |
| 3 | Replay | Port ft2-clone's FT2 replayer (BSD-3-Clause) to Rust. Prove it against OpenMPT's XM test cases. A headless `hexx render` command plays songs without the UI. |
| 4 | Platforms | macOS, Windows and Linux (X11 and Wayland), for both the app and the plugin, from one codebase. |
| 5 | DAW integration | Ship a plugin in 1.1, after the standalone 1.0: CLAP and VST3 on every platform, plus AUv2 on macOS. No ReWire. |
| 6 | Plugin GUI | The GPUI editor runs **in its own process** (the Hexx app). The plugin holds the engine and a small native panel. |
| 7 | Crate layout | The engine has no GUI or I/O. Formats, engine, link, UI, app, CLI and plugin are separate crates. |
| 8 | Real-time | The audio thread owns its copy of the song. Edits arrive as commands over lock-free queues. `process()` never allocates or locks. |
| 9 | UI | Custom GPUI elements draw the grid, waveforms, envelopes and scopes. Key bindings are GPUI actions and keymaps. Themes are data files. |
| 10 | Bounce | Offline render of the full mix or stems to WAV, AIFF, FLAC, MP3, Ogg Vorbis and Opus, in the app and the CLI (§3a). |

## 1. Licence: GPL-3.0-or-later

GPL rather than MIT/Apache, for four reasons:

- **Ableton Link** is GPLv2+, so the standalone app can include it with no separate agreement.
- **MilkyTracker's** editor code is GPL-3.0-or-later, so we can study it and port pieces where useful. Its playback library (MilkyPlay) and ft2-clone are BSD-3-Clause, and a GPL project can include BSD code.
- **Steinberg's ASIO SDK** is GPLv3, so the Windows build can include ASIO low-latency audio.
- **Community fit:** MilkyTracker users already expect a GPL tool.

Every other planned dependency is GPL-compatible: GPUI (Apache-2.0), nih-plug (ISC), clap-wrapper (MIT/Apache-2.0), rtrb (MIT/Apache-2.0), the VST3 SDK (MIT) and CLAP (MIT). Apache-2.0 is compatible with GPLv3 but not with GPLv2, which is why the licence is "3.0-or-later". `cargo-deny` checks dependency licences in CI, and `cargo-about` generates the third-party notices file shipped with every build.

## 2. XM is the native format

The pitch is "a MilkyTracker replacement that runs and creates `.xm` files", so XM is the core of the product, not an import/export option.

- **The song model mirrors XM exactly.** These limits were checked against OpenMPT's XM notes, a third-party XM spec and OpenMPT's 81 XM test files (#23):

  | Element | XM limit / contents |
  |---|---|
  | Channels | 1 to 32. FT2 offers only even counts, but files with odd counts load and save unchanged. |
  | Patterns | up to 256, of 1–256 rows each |
  | Order list | 1 to 256 entries, plus a restart position. An entry may name a pattern the file doesn't contain; it plays as an empty 64-row pattern. |
  | Instruments | 128, each with 16 samples and a 96-note keymap |
  | Envelopes | volume and panning: up to 12 points (values 0–64; ticks 0–255 in FT2, up to 65535 in the file), sustain point, loop; plus fadeout (0–0xFFF in FT2's editor, up to 65535 in the file) and auto-vibrato |
  | Samples | 8- or 16-bit mono; forward or ping-pong loops; volume 0–64, finetune (a signed byte, in 1/128 semitones), relative note (−96 to 95), panning |
  | Song settings | linear or Amiga frequency table; starting BPM (32–255) and speed (1–31). No source states FT2's own BPM maximum; 255 is the most the Fxx effect can set. |
  | Pattern data | FT2 effect-column and volume-column semantics; effects 0–35 (`0`–`9`, `A`–`Z`); the volume-column byte is kept exactly as stored |

  **Model rule:** where the file format is looser than FT2, the model follows the file, so nothing is lost on save (odd channel counts, envelope ticks above 255). A value with no meaning outside FT2's range, such as volume 70, is rejected by `Song::validate`; each reader decides whether to clamp it with a warning or refuse the file. Names keep the file's raw bytes (often code page 437), minus trailing padding.

- **Saving to `.xm` is lossless, and it is the default Save.** Tests check that:
  - load → save → load gives an identical model for every file in the test corpus;
  - every file we save loads in libopenmpt (BSD-3-Clause), an independent reader, in CI.
- **Hexx-only features are off by default.** These are more than 32 channels, stereo samples, macros, multi-out routing, channel names and MIDI-out channels. Turning one on shows a "Not XM-compatible" badge that names the feature, and Save then defaults to `.hexx`. **Export XM** lists exactly what will be dropped. `.xm` files never carry extension chunks, so other trackers never see data they don't understand.
- **Hexx writes its own XM and MOD codecs.** Lossless round-tripping is the core promise, XM is small and well documented, and recent `xmrs` versions no longer document an XM writer. `xmrs` (MIT) is used only to import S3M and IT later.
- **Other files:** `.xi` instruments (load and save); WAV, AIFF, IFF and raw samples (import); audio bounces are covered in §3a.

## 3. Replay accuracy

- **Replayer:** port the XM replayer from **ft2-clone** (BSD-3-Clause). Its author ported it straight from FT2's original source with permission, which makes it the most accurate reference available. MilkyPlay is a second reference.
- **Replayer and mixer are separate.** The replayer is FT2-exact about effects and timing. The mixer offers selectable interpolation (none, linear, cubic, or 8-point sinc as in ft2-clone) and optional volume ramping.
- **Tests:**
  - **OpenMPT's XM test modules.** They target correct playback rather than bit-exact output.
  - **Per-tick state traces.** For each channel, record note, period, volume and panning on every tick, and compare them with ft2-clone's. Comparing state instead of audio means the tests don't depend on which interpolation is selected.
  - **Headless CLI.** `hexx render song.xm -o song.wav` drives these tests in CI. It is also a user feature.

## 3a. Bounce and export

Hexx bounces either the **full mix** or **stems** to common audio formats. Bouncing is offline: the same deterministic engine renders faster than realtime with no audio device, so a bounce matches playback exactly.

- **What to render:** the whole song, a range of order positions, or the current pattern. Options for loop count and release tail (render until silence, capped at a set number of seconds).
- **Stems:** one file per channel, or one per instrument, plus the master mix. Every stem uses the same length and start, so they line up when dropped into a DAW. Muted channels are skipped. Solo state is ignored, so a bounce never depends on what you were auditioning.
- **Output settings:** sample rate 44.1/48/96 kHz, using `rubato` when the device rate differs. Bit depth 16, 24 or 32-bit float for lossless formats, with TPDF dither when reducing to 16-bit. Optional peak normalise. Filenames come from a template such as `{song}_{nn}_{channel}.{ext}`.
- **Formats and encoders** (all GPL-compatible; patents on MP3 expired in 2017):

  | Format | Encoder | Notes |
  |---|---|---|
  | WAV | `hound` (Apache-2.0) | default, 16/24/32f |
  | AIFF | own writer (~100 lines) | 16/24-bit, for Logic users |
  | FLAC | `flacenc` (pure Rust) | lossless, smaller stems |
  | MP3 | LAME (LGPL-2.0-or-later; the crates declare LGPL-3.0) via `mp3lame-encoder` | CBR/VBR, ID3 title and artist from song metadata; write the LAME tag so players trim encoder padding (gapless stems) |
  | Ogg Vorbis | aoTuV-tuned libvorbis (BSD) via `vorbis_rs` | the classic demoscene and game-audio format; set quality explicitly (the default is about 48 kbps) |
  | Opus | libopus (BSD) via `opus` and `opusic-sys`, in an Ogg container we write with `ogg` | small files for sharing |

  AAC/M4A is left out of v1: the good free encoder (fdk-aac) has a GPL-incompatible licence. It could be added later through each OS's own encoder (macOS AudioToolbox, Windows Media Foundation), which would not work on Linux.
- **Where it runs:** a bounce dialog in the app runs on a worker thread with progress and cancel, never on the audio thread. The CLI exposes the same thing: `hexx render song.xm --stems channel --format flac,mp3 -o out/`. In plugin mode the DAW's own bounce is used instead.
- **Encoders are pluggable behind one `Encoder` trait** (write interleaved f32 blocks, then finish), so adding a format means one file. The C libraries are built from vendored source, so all three platforms build without system packages: LAME and libvorbis with the `cc` crate, and libopus with CMake, which is a build prerequisite.
- **Tests compare decoded audio, not encoded bytes:** FLAC output differs byte-for-byte between OSes even though the audio is identical (spike S5).

## 4. Cross-platform

| | macOS | Windows | Linux |
|---|---|---|---|
| UI (GPUI) | Metal | DirectX | Vulkan, X11 and Wayland |
| Audio (`cpal`) | CoreAudio | WASAPI, ASIO | ALSA, JACK (PipeWire via its ALSA/JACK layers) |
| MIDI (`midir`) | CoreMIDI | Windows MIDI | ALSA, JACK |
| Plugin | CLAP, VST3, AUv2 | CLAP, VST3 | CLAP, VST3 |
| Package | `.dmg` (universal) | installer and zip (x64, arm64) | AppImage (x64, arm64); Flatpak after 1.0 |
| Minimum | macOS 13 | Windows 10 22H2 (x64), Windows 11 (arm64) | glibc 2.35, Vulkan 1.2 |

- CI builds and tests all three platforms on every pull request. Settings, themes and keymaps live in each platform's usual config folder.
- **Where Hexx falls short of MilkyTracker:**
  - GPUI needs a GPU. On Linux its renderer asks for Vulkan or OpenGL (spike S1, from GPUI's source), so OpenGL may cover machines without Vulkan, such as some VMs and Linux on Arm Macs. That is unconfirmed until it runs on real hardware, so the minimum stays at Vulkan 1.2 for now.
  - MilkyTracker uses SDL, so it also runs on Haiku, the BSDs, AmigaOS and others that GPUI doesn't target.
  - We accept both gaps. The engine and the `hexx` CLI still build anywhere Rust does.
- **Building on macOS** needs Xcode's separate Metal toolchain (`xcodebuild -downloadComponent MetalToolchain`) for GPUI's shaders. GitHub's macOS runners already have it.
- **GPUI stops drawing a window that is fully covered** (macOS sends it no frames). Anything that must keep running while hidden, such as playback, can't depend on the UI's frames.
- 1.0 ships unsigned: macOS builds are ad-hoc signed but not notarised (no Apple Developer ID yet), and Windows builds are unsigned. Users open them through Gatekeeper's "Open Anyway" or SmartScreen's warning. Revisit for the plugin, since Logic may refuse an unsigned AU.

## 5. DAW integration: a plugin, not ReWire

- **ReWire is gone.** Reason Studios ended it in 2020, and Live 11 dropped it. Logic was only ever a ReWire *host*. The modern replacement is to be a plugin: Reason Rack Plugin and Renoise Redux both took that route.
- **Formats:**
  - Logic loads only AU.
  - Live loads VST3 (plus AU on macOS). I found no sign that Live 12 supports CLAP.
  - Bitwig, Reaper and Linux DAWs load CLAP or VST3.
  - Build: `nih-plug` (the maintained Codeberg fork) exports CLAP and VST3 directly, since its GPLv3 VST3 bindings are fine under our GPL. `clap-wrapper` adds AUv2 for Logic.
- **Plugin shape:** an instrument plugin.
  - **Audio:** a main stereo out plus up to 16 auxiliary stereo outs, so tracker channels can go to separate DAW mixer strips.
  - **MIDI in:** play the current instrument and record into the pattern. In *Trigger* mode, incoming notes launch patterns.
  - **MIDI out** (later): Hexx channels sequence other DAW instruments. Logic would need a separate AU MIDI-FX build for this.
  - **Automation:** 16 fixed `Macro 1–16` parameters that pattern effects can read.
  - **State:** the plugin saves the song inside the DAW project as `.xm` bytes (or `.hexx` when extended), so you can export any DAW instance as a working `.xm` file.
- **Standalone sync:** Ableton Link (`rusty_link`) plus MIDI clock in and out.

## 6. Plugin GUI: GPUI runs out of process

- **Why:**
  - GPUI expects to own the process's application run loop.
  - Upstream GPUI can't open a window inside a host's `NSView`, `HWND` or X11 window. Plugin editors require exactly that. Third-party forks carry patches for it, but we would have to maintain a fork.
  - In-process, every plugin instance would share one GPUI app, and a UI panic would crash the DAW.
- **Decision:**
  - The plugin process holds the authoritative engine. It draws a tiny native panel: instance name, link status and an **Open in Hexx** button.
  - **Open in Hexx** launches or connects to the Hexx app, which shows one window per plugin instance.
  - **Transport (`hexx-link`):** commands go over a Unix socket or named pipe, serialised with serde and postcard. Meters, scopes and play position go through shared memory. The standalone app uses the same messages over an in-process channel.
- **Trade-offs:**
  - Against: the editor isn't docked inside the DAW window.
  - For: Hexx's window gets the keyboard to itself, which a keyboard-first tracker needs.
- **Revisit** once upstream GPUI supports host-parented windows. At that point only the transport changes.

## 7. Crate layout

```
crates/
  hexx-model    XM-shaped Song, Pattern, Instrument, Sample + extension data; Command enum with apply/invert (undo)
  hexx-formats  XM/MOD read+write, .hexx, .xi, sample import; S3M/IT import via xmrs (later)
  hexx-engine   FT2 replayer (ported from ft2-clone), mixer and interpolation; render(&mut self, outs, events, transport)
  hexx-link     UI<->engine protocol + in-proc and IPC transports
  hexx-ui       GPUI views and custom elements
  hexx-app      standalone binary: cpal, midir, Link, MIDI clock; also the remote editor for plugins
  hexx-export   offline bounce: full mix and stems, Encoder trait, WAV/AIFF/FLAC/MP3/Vorbis/Opus
  hexx-cli      `hexx render | convert | info` — headless, used by CI
  hexx-plugin   nih-plug CLAP/VST3, clap-wrapper AUv2
```

## 8. Real-time and data flow

- Every edit is one `Command`. The UI applies it to its own `Song` first, so the screen responds instantly. It then pushes the command to the engine over an `rtrb` queue, and the engine applies it at the start of the next block. That same command stream provides undo/redo and the IPC protocol.
- Large payloads (new samples, resized patterns) are allocated off the audio thread. The data they replace goes back on a return queue to be freed off-thread.
- Once per block, the engine publishes play position, per-channel peaks and scope frames to a lock-free ring. The UI reads it on each animation frame, and only while playing.
- The engine never reads the clock, so DAW bounces and `hexx render` match realtime playback exactly. Debug builds run `assert_no_alloc` around `process()`.

## 9. Timing model

- **XM-native:** BPM (FT2's tick-rate BPM) and speed (ticks per row). *Rows per beat* (default 4) is an editor setting, used for row highlighting and host mapping. Musical tempo = `24 × BPM / (rows_per_beat × speed)`, so FT2's classic speed 6 at 4 rows per beat means musical BPM equals FT2 BPM.
- **Follow-host mode** (the plugin default): the tick rate comes from the host's tempo, and song position is a pure function of the host's beat position. Effects that would break that mapping are greyed out in this mode: position jump (Bxx), pattern break (Dxx), pattern loop (E6x), speed and tempo (Fxx) and pattern delay (EEx).
- **Free mode:** Hexx keeps its own XM timing. This is what the standalone app always uses.

## 10. Feature scope

**v1 must match MilkyTracker:**

- **Pattern editor:** FT2-style and modern editing modes, an FT2-compatible keymap, block transpose, interpolate and masked copy, edit step and octave.
- **Order list editing.**
- **Instrument editor:** envelopes, keymap, vibrato and fadeout; load and save `.xi`.
- **Sample editor:** draw, cut, copy and paste, loops, normalise, fade, resample.
- **Song files:** load MOD and XM; save XM and MOD; bounce the full mix or stems to WAV, AIFF, FLAC, MP3, Ogg Vorbis or Opus; remove unused patterns and instruments.
- **Playing live:** jam on the computer keyboard or MIDI and record into the pattern. Scopes, mute and solo.

**Where Hexx goes further (the pitch):**

- resizable HiDPI interface with themes
- unlimited undo across every edit
- sinc interpolation
- runs as a plugin in DAWs, with multi-out routing (1.1, after the standalone 1.0)
- Ableton Link sync
- headless CLI
- an explicit XM-compatibility indicator

**Out of scope for v1:** hosting third-party plugins, effect racks, scripting.

## 11. UI in GPUI

- **Custom elements:** the pattern grid is a custom `Element` that paints only the visible rows, using shaped lines cached per cell string. A tree of divs would need more than 10,000 nodes. Waveform, envelope, scope and meter views are custom elements too.
- **Physical keys for notes:** note entry binds to key *positions*, from the platform's physical key code (S4), so the piano layout is the same on QWERTY, AZERTY and every other layout. Shortcuts with letters, such as Cmd-S, follow the layout as users expect.
- **Keyboard first:** everything is a GPUI action. Key contexts are `PatternEditor`, `OrderList`, `InstrumentList`, `SampleEditor` and `EnvelopeEditor`. Keymaps are JSON, with two presets: *FT2-style* (the default) and *Hexx*.
- **Themes:** semantic tokens in TOML are loaded into a GPUI `Global`. Every token pair is checked for 4.5:1 contrast. The tokens:
  - surfaces: `bg`, `panel`, `raised`
  - text: `text`, `dim`, `faint`
  - rows: `row-beat`, `row-bar`, `row-cursor`, `selection`
  - pattern fields: `note`, `instrument`, `volume`, `effect`
  - meters: `meter-ok`, `meter-hot`, `meter-clip`
  - `accent`

  The mockups ship Midnight, Phosphor and Ember (dark) and Paper and Frost (light). Community themes and keymaps are plain files that anyone can contribute.

## 12. Risks and build order

**Risks:**

1. **Replay accuracy edge cases:** FT2 has many documented quirks (OpenMPT's XM test suite exists to catch them). Mitigation: port the replayer rather than reimplement it, and gate CI on the test suite.
2. **GPUI performance and Linux:** spike S1 found the grid fits the 120 fps budget on an M4 with room to spare, and is estimated to be borderline on an M1 when all 32 × 64 cells are visible. The runs on an M1 at 120 Hz, a Windows integrated GPU and Intel Linux (Wayland, X11, OpenGL) are a Phase 3 exit criterion.
3. **Physical-key note entry:** GPUI drops the physical key code. Spike S4 showed a small patch exposes it (`native_code` on key events), tested on macOS across British and AZERTY. We're proposing it upstream, starting with a GitHub discussion as GPUI asks for API changes; pinning to the PR's branch is the stopgap if it isn't merged by Phase 3. Windows and Linux are untested.
4. **Out-of-process plugin editor:** test how it feels in Live and Logic, and whether Logic's sandboxed AU hosting on Apple silicon lets the plugin launch and reach the app.
5. **GPUI churn:** it is pre-1.0 and crates.io lags far behind main, so pin a git revision. If we ever have to pin to an unmerged branch, each GPUI update means rebasing it.

**Build order (XM first, because that is the pitch):**

1. `hexx-formats`: XM load and save, with round-trip tests.
2. Replayer port and `hexx render` to WAV, passing the OpenMPT XM tests. Add the other encoders once WAV output is proven.
3. The GPUI pattern editor running standalone on all three operating systems.
4. The plugin with its out-of-process editor, in 1.1 after the standalone 1.0.

The full phased plan, with exit criteria and the decisions log, is in [EXECUTION_PLAN.md](EXECUTION_PLAN.md).

## Sources

- XM replay references:
  - [ft2-clone README (BSD-3, ported from FT2 source)](https://shithub.us/sigrid/ft2-clone/179d80929762ea3e0d287be26274df598f8be7aa/README.md/f.html)
  - [ft2play](https://shithub.us/sigrid/ft2play/7bc888ae5c8b31f7ccf657a7184b7b3957d48fba/README.md/f.html)
  - [OpenMPT XM test cases](https://wiki.openmpt.org/Development:_Test_Cases/XM)
  - [OpenMPT XM format notes](https://wiki.openmpt.org/Development:_Formats/XM)
- MilkyTracker licence and platforms:
  - [Wikipedia](https://en.wikipedia.org/wiki/MilkyTracker)
  - [Debian copyright](https://metadata.ftp-master.debian.org/changelogs/main/m/milkytracker/stable_copyright)
  - [downloads](https://milkytracker.org/downloads/)
  - [manual](https://milkytracker.org/docs/manual/MilkyTracker.html)
- xmrs: [docs](https://docs.rs/xmrs), [0.8 README (XM save)](https://docs.rs/crate/xmrs/0.8.4/source/README.md), [0.10 README](https://docs.rs/crate/xmrs/0.10.2/source/README.md)
- GPUI:
  - [zed-industries/gpui](https://github.com/zed-industries/gpui)
  - [Zed on Linux (Vulkan requirement)](https://zed.dev/docs/linux)
  - [crates.io lag](https://alphasignal.ai/news/zed-breaks-gpui-out-of-its-editor-monorepo-into-a-standalone-rust-package)
  - [embedding exists only as fork patches](https://github.com/MartinPTielemans/ilo/issues/2564)
- ReWire end of life: [Ableton](https://help.ableton.com/hc/en-us/articles/360019095140-ReWire-in-Live), [Apple Community](https://discussions.apple.com/thread/254779220); plugin precedent: [Renoise Redux](https://www.renoise.com/redux)
- Plugin tooling:
  - [VST 3.8 under MIT](https://steinbergmedia.github.io/vst3_dev_portal/pages/Versions/Version+3.8.0.html)
  - [nih-plug](https://github.com/robbert-vdh/nih-plug), [maintained fork](https://codeberg.org/sprucecloud/nih-plug)
  - [clap-wrapper](https://docs.rs/crate/clap-wrapper/latest)
  - [Live and CLAP](https://forum.ableton.com/viewtopic.php?p=1823301)
- Link: [Ableton/link](https://github.com/Ableton/link), [rusty_link](https://docs.rs/crate/rusty_link/latest)
