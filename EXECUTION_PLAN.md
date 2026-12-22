# Hexx — execution plan

This plan turns [ARCHITECTURE.md](ARCHITECTURE.md) into phases. Each phase has a goal, its work, and **exit criteria**: checks that must pass before the phase counts as done. Sizes (S, M, L) only compare phases with each other. There are no dates. A phase is finished when its exit criteria pass, however long that takes.

Your answers and the defaults you accepted are in the **Decisions** log at the end. One decision is still conditional: D12, which depends on spike S3 in Phase 6.

## Milestones

| Milestone | Meaning | Reached at end of |
|---|---|---|
| **M0 — De-risked** | The standalone app's risky unknowns are tested, each with a go/no-go result | Phase 0 |
| **M1 — Plays XM** | `hexx render song.xm -o song.wav` matches FT2 on the test suite | Phase 2 |
| **M2 — Edits XM (alpha)** | Standalone app: open, play, edit patterns and save `.xm` on all three OSes | Phase 3 |
| **M3 — MilkyTracker parity (beta)** | Everything in ARCHITECTURE §10 "v1 must match MilkyTracker", plus bounce | Phases 4–5 |
| **M4 — 1.0** | Standalone app with sync, docs and packages; Phase 8's release gates pass | Phases 7–8 |
| **M5 — 1.1, in the DAW** | Plugin works in Live, Logic, Bitwig and Reaper with the out-of-process editor | Phase 6 |

## Order of work

```
Phase 0  Foundations + spikes
   └► Phase 1  XM model + codec
         └► Phase 2  Replayer + render  (M1)
               ├► Phase 3  App shell + pattern editor  (M2 alpha)
               │     ├► Phase 4  Parity editors ─┐
               │     └► Phase 7  Sync + MIDI ────┼► Phase 8  Release  (M4 = 1.0)
               └► Phase 5  Bounce/export ────────┘
                                                      └► Phase 6  Plugin  (M5 = 1.1)
```

With one line of work, phases run in this order:

**0 → 1 → 2 → 3 → 5 → 4 → 7 → 8 (1.0) → 6 (1.1)**

- Bounce (5) comes before the parity editors (4). It is small, only needs the engine, and gives alpha users a reason to use Hexx early.
- The plugin (6) comes after 1.0 (D2). The plugin code waits, but these parts of the design keep it possible from day one:
  - every edit is a serialisable `Command`;
  - the engine never reads the clock;
  - the follow-host timing hook is built in Phase 2.

## How we work

- **Unit of work: one pull request.** Each pull request has one goal, its tests and a short note on how to check it. You review and merge; Claude doesn't merge.
- **Each phase starts with a task list.** Claude splits the phase into PR-sized tasks in a GitHub milestone. You approve or reorder the list before work starts.
- **Gates are hard.** A phase isn't done until its exit criteria pass in CI or are confirmed by hand. ARCHITECTURE.md is then updated with whatever the phase taught us.
- **Spikes report back before we commit.** Each spike ends with a short written result and a recommendation. You make the go/no-go call.
- **What needs you, hands on.** Claude can't do these, so they are your steps:
  - Playing and listening. Does it sound and feel right? Is the keyboard handling right for a tracker musician?
  - Testing on real Windows and Linux machines. CI covers builds and automated tests; real audio devices and GPUs need a person.
  - Recruiting MilkyTracker users for the Phase 4 usability check.
  - The trademark check by a professional or on the official registers (D6), the Apple Developer account if and when we get one (D4), and DAW checks in Live and Logic for the plugin (Phase 6).

---

## Phase 0 — Foundations and spikes (M)

**Goal:** a repo anyone can build, and answers to the risks that could change the standalone app's architecture.

**Work:**

1. **Repo and workspace on GitHub** (D6):
   - A Cargo workspace with the nine crates from ARCHITECTURE §7, each empty but compiling.
   - Pinned Rust toolchain (`rust-toolchain.toml`) and a pinned GPUI git revision.
   - `LICENSE` (GPL-3.0-or-later), `CONTRIBUTING.md` and a code of conduct.
   - DCO sign-off on every commit, checked in CI (D5).
2. **CI** on macOS (arm64 and x64), Windows x64 and Linux x64. Build targets follow the minimum OS versions in D3. Each pull request must pass:
   - `cargo fmt`, `clippy -D warnings` and `cargo test`;
   - `cargo-deny` for licences and security advisories;
   - `cargo-about` to generate the notices file.
3. **Test corpus** (D7):
   - Commit only XM and MOD files with clear licences, plus OpenMPT's XM test modules, recording where each came from.
   - A larger private corpus stays outside the repo and is used only for local runs.
4. **Spikes** (throwaway code, each with a written go/no-go note):

   | # | Question | Go if | If no-go |
   |---|---|---|---|
   | S1 | Can GPUI draw a 32-channel × 64-row grid as a custom element smoothly, on the minimum OS versions? | Scrolls at 120 fps on an M1 Mac, a Windows integrated GPU, and Linux on Intel integrated graphics under both Wayland and X11 | Profile it, then fall back to drawing each pattern as one cached texture |
   | S4 | Does GPUI report physical keys (scancodes)? | Physical key codes are available on all three OSes | Ship one keymap per keyboard layout (QWERTY, QWERTZ, AZERTY) |
   | S5 | Do the encoder crates exist, stay maintained, and carry the licences we listed? | Every crate in ARCHITECTURE §3a checks out, and vendored LAME, libvorbis and libopus build on all three OSes | Swap the crate, or drop that format from v1 |

   S2 and S3 are plugin spikes and now open Phase 6.

   **Results** (write-ups in `docs/spikes/`):
   - **S1, go:** a GPUI custom element. The runs on the target hardware are deferred to Phase 3 (D18).
   - **S4, go:** a small GPUI change exposing physical key codes, proposed upstream (D17).
   - **S5, go:** all six formats build and encode on all three OSes (D19).

**Exit criteria:**

- CI is green on all platforms.
- S1, S4 and S5 each have a written go/no-go.
- Any no-go has been written into ARCHITECTURE.md before Phase 3 starts.

**Status: done (18 December 2026).** CI is green on `main`, all three spikes are go, and there were no no-gos. The S1 hardware runs and the S4 checks on Windows and Linux carry over to Phase 3's exit criteria.

## Phase 1 — XM model and codec (M)

**Goal:** load any XM or MOD file and save it back without losing anything.

**Work:**

- **`hexx-model`:**
  - `Song`, `Pattern`, `Instrument` and `Sample` mirror the XM limits in ARCHITECTURE §2.
  - Every edit is a `Command` with `apply` and `invert`, so undo works from day one.
- **`hexx-formats`:**
  - XM read and write, MOD read and write, `.xi` read and write.
  - Sample import: WAV, AIFF, IFF and raw.
  - Malformed files give errors, never panics.
- **`hexx-cli info song.xm`:** prints the song's header, patterns and instruments.
- **Fuzzing:** the XM and MOD parsers run under `cargo-fuzz` every night.

**Exit criteria:**

- Load → save → load gives an identical model for 100% of the corpus.
- libopenmpt loads every saved file, and the metadata matches.
- 24 hours of fuzzing finds no crashes.

## Phase 2 — Replayer and headless render (L)

**Goal:** M1. Hexx plays XM the way FT2 does.

**Work:**

- **`hexx-engine`:**
  - Port ft2-clone's replayer: every effect and volume-column command, linear and Amiga frequency tables, envelopes, fadeout and auto-vibrato.
  - A mixer with none, linear, cubic and 8-point sinc interpolation, and volume ramping. Sinc is the default, with an "FT2 sound" preset (D8).
  - No allocation in `render()`, enforced by `assert_no_alloc` in debug builds.
- **Per-tick trace harness:**
  - An instrumented ft2-clone dumps each channel's note, period, volume and panning on every tick.
  - Hexx dumps the same state, and CI compares the two.
- **`hexx render song.xm -o song.wav`** using `hound`.
- **Follow-host timing hook:** song position computed from the host's beat position. It is tested now but stays off until the plugin (Phase 6).

**Exit criteria:**

- Every OpenMPT XM test case passes.
- Per-tick traces match ft2-clone across the corpus. Any known difference is listed in a quirks file with its reason.
- The CLI renders a 4-minute song in under 2 s on an M1 Mac.

## Phase 3 — App shell and pattern editor (L)

**Goal:** M2, the public alpha. A MilkyTracker user can open, play, edit and save a song.

**Work:**

- **`hexx-link` in-process transport:**
  - Commands go to the engine over `rtrb`.
  - A return queue frees memory off the audio thread.
  - A ring buffer carries meters and play position back to the UI.
- **`hexx-app` audio and MIDI:**
  - Audio through `cpal` (CoreAudio, WASAPI, ALSA/JACK), with a picker for device and buffer size.
  - MIDI input through `midir`.
- **Physical keys in GPUI (D17):** move the GPUI pin to a revision with the upstream change, then delete `spikes/s4-keys/`. Only if it isn't merged by then: pin to the open PR's branch, add that source to `deny.toml`'s `allow-git`, and move back once it lands.
- **Prerequisites:** CONTRIBUTING.md lists the Metal toolchain for macOS builds.
- **`hexx-ui`:**
  - The window layout from the mockups.
  - The custom pattern-grid element.
  - Transport controls, the header fields (BPM, speed, rows/beat, octave, step), and the order list as a read-only view.
- **Editing:**
  - Note entry from the computer keyboard by physical key position (S4): the physical key from GPUI's API maps to a key position. Decide what the pattern editor does while an IME is active.
  - FT2-style keymap as the default and the Hexx keymap as an option (D9), both as JSON.
  - Edit step and octave.
  - Block select, copy, paste, transpose and interpolate.
  - Undo and redo.
  - The whole app works from the keyboard (D15).
- **Themes:** the five themes load from TOML. A CI test checks every pair of colour tokens for 4.5:1 contrast.
- **Files:** open, save and save-as for `.xm`; recent files; autosave to a recovery file.

**Exit criteria:**

- On all three OSes, someone can load a corpus song, edit a pattern and save it, and the file reloads identically in MilkyTracker and OpenMPT.
- In a 10-minute playback test at a 128-sample buffer, the audio thread never misses a deadline.
- CI publishes alpha builds as unsigned packages. See D4 for opening an unsigned build on macOS.
- The S1 hardware runs pass (D18): the pattern grid keeps up with the display at 120 Hz on an M1, a Windows integrated GPU, and Intel Linux under Wayland and X11, Linux starts on OpenGL with Vulkan hidden, and the app runs on macOS 13. The commands are in `docs/spikes/S1-grid.md`. Then delete `spikes/s1-grid/` and its workflow.
- Physical-key note entry is checked by hand on Windows and Linux with a non-QWERTY layout.

## Phase 5 — Bounce and export (M)

**Goal:** everything in ARCHITECTURE §3a.

**Work:**

- **`hexx-export`:**
  - The `Encoder` trait.
  - Encoders for WAV, AIFF, FLAC, MP3 (vendored LAME), Ogg Vorbis and Opus, using the crates S5 checked.
  - From S5: write the LAME tag for gapless MP3s, set an explicit Vorbis quality, and unit-test our Ogg Opus muxer.
  - Add LGPL to `deny.toml` and `about.toml` for the MP3 crates, check the notices carry LAME's real licence text, and list CMake as a build prerequisite for libopus.
  - Delete `spikes/s5-encoders/` and its workflow.
  - `rubato` resampling, TPDF dither, peak normalise, and file names built from a template.
- **Rendering:**
  - Stems by channel or by instrument, plus the master mix.
  - Every stem has the same start and length. Muted channels are skipped and solo is ignored.
  - Range: the whole song, a range of orders, or the current pattern; loop count; tail length.
- **CLI:** `hexx render --stems --format --range`.
- **Bounce dialog** as in the mockup: runs on a worker thread, with progress and cancel.

**Exit criteria:**

- The stems summed together match the full mix to within −90 dBFS.
- Every format opens in Logic, Live, Audacity and ffprobe.
- MP3 files carry ID3 title and artist tags.
- Format tests compare decoded audio, not file bytes.

## Phase 4 — MilkyTracker parity (L)

**Goal:** the rest of the v1 scope in ARCHITECTURE §10.

**Work:**

- **Order list editor:** insert, delete, clone and set the restart position.
- **Instrument editor:**
  - Volume and panning envelopes, with points, sustain and loop.
  - Keymap, auto-vibrato and fadeout.
  - Load and save `.xi`.
- **Sample editor:**
  - Waveform view, selection, draw, cut, copy and paste.
  - Forward and ping-pong loop points, normalise, fade, resample, and 8/16-bit conversion.
- **Live playing:**
  - Jam on the keyboard or MIDI and record into the pattern.
  - Scopes, mute and solo, channel meters.
- **Song tools:**
  - Remove unused patterns and instruments.
  - Song properties: title, linear or Amiga frequencies, channel count.
- **Preferences:** audio, MIDI, keymap, theme, interpolation and autosave.
- **Not in v1:** Hexx-only features and the `.hexx` format (D11), and importing MilkyTracker settings (D16). The manual gets a "coming from MilkyTracker" page instead.

**Exit criteria:**

- Every item on the MilkyTracker parity checklist is ticked off. The checklist will be written from MilkyTracker's manual at the start of this phase.
- At least 5 MilkyTracker users from the community finish a scripted task list without help.

## Phase 7 — Sync and MIDI extras (M)

**Work:**

- Ableton Link through `rusty_link`: the status pill from the mockup, plus starting and stopping in sync with peers.
- MIDI clock in and out.
- Polish for follow-song and the position display.

**Exit criteria:**

- Hexx stays in phase with Live over Link for 30 minutes.
- When Hexx follows Live's MIDI clock, drift stays under 1 ms.

## Phase 8 — Release engineering for 1.0 (M)

**Work:**

- **Packaging:**
  - **macOS:** a universal `.dmg`, ad-hoc signed but not notarised (D4). The download page explains how to open it: System Settings → Privacy & Security → Open Anyway.
  - **Windows:** an installer and a zip for x64 and arm64, unsigned. SmartScreen will warn on first launch, and the download page explains this.
  - **Linux:** an AppImage for x64 and arm64 (D13).
- **Update check:** the app compares its version with the latest GitHub release and shows a notice. It can be turned off, and nothing else is sent (D14).
- **Documentation:**
  - A user manual, with a "coming from MilkyTracker" page and the keymap reference.
  - Contributor docs for themes and keymaps.
- **Release tooling:** versioning, a changelog, crash-recovery checks, and a CI job that builds release candidates.

**Release gates for 1.0:**

- Every earlier exit criterion still passes on the release candidate.
- No open crash or data-loss bugs.
- A clean install works on each minimum OS version in D3.

## Phase 6 — Plugin and out-of-process editor (L; this is 1.1)

**Goal:** M5.

**Work:**

1. **Plugin spikes first.** Each has a written go/no-go:

   | # | Question | Go if | If no-go |
   |---|---|---|---|
   | S2 | Does an `nih-plug` "hello instrument" load everywhere? | VST3 loads in Live on macOS and Windows; AUv2 through `clap-wrapper` passes `auval` and loads in Logic; CLAP loads in Bitwig and Reaper | Use a different AU route, such as a hand-written AU shim |
   | S3 | Can the plugin launch the Hexx app and talk to it? | Works from Logic's out-of-process AU hosting on Apple silicon, which runs plugins in a sandbox, and from Live on Windows; a command round trip takes under 5 ms | See D12 |

2. **`hexx-plugin`:**
   - Instrument plugin with a main stereo out and up to 16 auxiliary stereo outs.
   - MIDI input that plays and records, plus Trigger mode.
   - `Macro 1–16` automation parameters.
   - The song is saved in the DAW project as `.xm` bytes.
   - Follow-host timing by default, with effects that would break it greyed out (ARCHITECTURE §9).
3. **Formats:** VST3 and AUv2 first, since Live and Logic are the named targets. CLAP follows, and comes almost free with `nih-plug` (D10).
4. **`hexx-link` IPC:**
   - Commands over a socket or named pipe, serialised with postcard; shared memory for meters and scopes.
   - A version handshake, and reconnecting after the app crashes.
5. **Plugin panel:** instance name, connection status and an **Open in Hexx** button. The app opens one window per plugin instance.
6. **Packaging:**
   - The plugin installs alongside the app.
   - On Linux it ships as a tarball for the user's plugin folder.
   - On macOS, Logic may refuse an unsigned AU, so this phase may need the Apple account from D4.
7. **Host test matrix:** Live 12 on macOS and Windows; Logic on Apple silicon; Bitwig and Reaper on all three OSes.
   - Each host tests save and reload, an offline bounce, and 8 instances at once.

**Exit criteria:**

- The whole host matrix passes.
- In free mode, a DAW offline bounce matches `hexx render` sample for sample.
- Killing the Hexx app never crashes the host.

---

## Testing strategy (across all phases)

| Layer | How it is tested |
|---|---|
| Formats | Round trip over the corpus, cross-check with libopenmpt, fuzzing |
| Playback | OpenMPT test cases, per-tick traces against ft2-clone, golden WAV hashes for each interpolation mode |
| Real-time | `assert_no_alloc`, an audio-deadline soak test, a check that the engine never reads the clock |
| UI | GPUI's test harness for actions and keymaps, screenshot tests for each theme, contrast check of theme tokens |
| Export | Stems sum back to the mix; decode-back checks with ffprobe |
| Plugin (1.1) | `auval`, `clap-validator`, Steinberg's `validator`, and the host matrix tested by hand for each release |

## Backlog after 1.0 (not planned in detail)

- The plugin (Phase 6, aiming for 1.1).
- S3M and IT import through `xmrs`.
- MIDI output, including the AU MIDI-FX build for Logic.
- A plugin editor docked in the DAW window, once upstream GPUI supports host windows.
- Hexx-only features and the `.hexx` format (D11).
- Flatpak on Flathub (D13).
- Screen-reader support and translations (D15).
- Importing MilkyTracker settings (D16).
- AAC through the OS encoders.
- Hosting third-party plugins, effect racks and scripting.

---

## Decisions

| # | Topic | Decision | Source |
|---|---|---|---|
| D1 | Team and timeline | You direct and Claude builds. There is no target date; quality comes first. | Your answer |
| D2 | Plugin in 1.0? | No. 1.0 is the standalone app, and the plugin follows in 1.1. | Your answer |
| D3 | Minimum OS versions | **macOS 13 Ventura or later** (universal build).<br>**Windows 10 22H2 or later** (x64); **Windows 11** (arm64).<br>**Linux with glibc 2.35 or later** (Ubuntu 22.04, Debian 12, Fedora 36 and newer), with a **Vulkan 1.2** driver.<br>S1 found GPUI's Linux renderer also accepts OpenGL; we keep Vulkan 1.2 until the Phase 3 hardware runs confirm it (D18). | You asked me to pick (reasons below) |
| D4 | Code signing | No Apple account for now. macOS builds are ad-hoc signed and not notarised; Windows builds are unsigned. We'll revisit when there's a reason, most likely Logic and the AU in Phase 6. | Your answer |
| D5 | Contributor terms | DCO sign-off, checked in CI. No CLA. | Your answer |
| D6 | Hosting and name | GitHub. A first trademark search found no live "HEXX" registration for software (results below). | Your answer + search |
| D7 | Test corpus | Commit only files with clear licences. A larger private corpus stays local. | Default |
| D8 | Default sound | Sinc interpolation, with an "FT2 sound" preset. | Default |
| D9 | Default keymap | FT2-style. | Default |
| D10 | Plugin format order | VST3 and AU first, then CLAP. | Default |
| D11 | Hexx-only features | After 1.0. v1 is XM and MOD only. | Default |
| D12 | If S3 fails | Decide after S3. The current lean is a GPUI fork pinned to one revision, for an editor inside the plugin. | Default (still conditional) |
| D13 | Linux packaging | AppImage for 1.0. Flatpak after 1.0. | Default |
| D14 | Updates and telemetry | An update check that can be turned off. No telemetry or crash reporting. | Default |
| D15 | Accessibility and localisation | English only. Full keyboard control and contrast-checked themes in v1. Screen-reader support after 1.0. | Default |
| D16 | MilkyTracker settings import | Not in v1. The manual covers switching. | Default |
| D17 | Physical keys (S4) | Go: get physical key codes into GPUI upstream, not a fork. GPUI asks for a discussion before public API changes, and its AI policy needs a person to hold that conversation, so you open the discussion and Claude writes the PR once the API is agreed. Start well before Phase 3. If it isn't merged by Phase 3, pin to the PR's branch as a stopgap. Per-layout keymaps are only the fallback for synthetic events. | Your call on S4 (#19), upstream-first on 18 Dec 2026 |
| D18 | Pattern grid (S1) | Go: a GPUI custom element. The 120 fps runs on M1, Windows and Linux hardware move to Phase 3's exit criteria, since no such hardware is available yet. | Your call on S1 (#20) |
| D19 | Bounce encoders (S5) | Go for all six formats with the crates S5 checked; `opusic-sys` replaces the stale `audiopus_sys`. | Your call on S5 (#18) |
| D20 | OpenMPT-only data in `.xm` files | Not loaded. 11 of OpenMPT's 81 XM tests carry it. The reader reports it, and Hexx warns before a save would drop it. | Your answer when planning Phase 1 |

Decided earlier in ARCHITECTURE.md:

- GPL-3.0-or-later.
- XM as the native format.
- Porting ft2-clone's replayer.
- The three target OSes.
- A plugin instead of ReWire.
- The out-of-process editor, unless S3 says otherwise.
- The crate layout, the real-time rules, the timing model and the bounce formats.

### Why these minimum OS versions (D3)

- **macOS 13:** this is older than the versions Apple still patches, so studio Macs that people stopped updating can still run Hexx. Metal works the same across these versions. We haven't yet run GPUI on macOS 13 itself; that check joins the Phase 3 hardware runs.
- **Windows 10 22H2:** Microsoft ended Windows 10 support in October 2025, but many musicians' studio PCs still run it, and supporting it costs us almost nothing. Windows on Arm is only practical on Windows 11.
- **Linux glibc 2.35:** an AppImage runs only on systems whose glibc is the same as, or newer than, the one it was built against. 2.35 covers current Ubuntu LTS, Debian, Fedora and Arch. It leaves out RHEL 8 and its rebuilds (glibc 2.28); I judged those unlikely desktops for a tracker. Vulkan 1.2 was my assumption for GPUI's Linux renderer. S1 found it also accepts OpenGL, so this minimum may relax after the Phase 3 hardware runs.

### Trademark check (D6)

I searched public trademark aggregators and the web on 17 December 2026. This is a first look, not legal clearance.

- **No live "HEXX" mark for software (class 9) turned up.** One HEXX class 9 application from 2002 (US serial 76428883) is listed as dead.
- **Live "HEXX" marks are in unrelated classes:**
  - HEXX in class 43, food and drink services (US reg. 4875416).
  - HEXX.COM in class 35, employment advertising (US reg. 4972980).
- **Nearby names in software:**
  - HEXXO (mobile geolocation software, US).
  - HEXXA (a pending Indian software application; a US gaming mark that is abandoned).
  - HEXFX (US, music and audio software).
  - Hex Technologies' HEX (data-analysis software).
  - HEXFX is the closest in our market. Our name differs and we are a free, open-source tracker, but it is the one to watch.
- **No existing music app, plugin or tracker named "Hexx"** turned up on GitHub, KVR, the App Store or Steam. Similar names exist: Serato Hex FX, Hex by Mecha Audio, HexoSynth, Hexbeat.
- **Not checked:** I couldn't query the EUIPO and UKIPO registers directly, and found no "HEXX" record in their published journals. Before a public 1.0, search those registers and USPTO's own Trademark Search, classes 9 and 42.
