# Spike S1 — pattern grid performance in GPUI

**Question:** can GPUI draw a 32-channel × 64-row pattern grid as a custom element smoothly enough? The bar is 120 fps on an M1 Mac, a Windows integrated GPU, and Linux on Intel graphics under Wayland and X11. Can the Linux renderer fall back to OpenGL? (issue #9, ARCHITECTURE §4, D3)

**Recommendation: go with a GPUI custom element.** On this Mac it builds every frame, even with all 2,080 cells on screen, in a little over half the 120 fps budget. It holds the display's 60 fps with no dropped frames. Extrapolating to an M1 lands right at the 120 fps limit in the worst case. No M1, Windows or Linux hardware is available yet, so **the 120 fps check on those machines moves to Phase 3**, which builds the pattern editor (below). The cached-texture fallback isn't needed yet.

**Decision (18 December 2026): go, with the hardware runs deferred to Phase 3.**

## What was tested

`spikes/s1-grid/` draws the pattern with GPUI's `canvas` element. That's a custom element with a paint callback, using the same primitives a hand-written `Element` would.
- **Rows:** each row has a row number and a band every 4 and 16 rows. The playing row stays centred while the pattern scrolls underneath it a quarter of a row per frame, so every frame is a full redraw.
- **Cells:** each cell is one tracker cell (`C-4 01 40 A0F`) in four colours, about 40% filled. Shaped text is cached per cell string.

It reports two timings:
- **Build time:** from the start of `render` to the end of painting, which is the main thread's CPU work per frame.
- **Frame interval:** the time between consecutive frames.

**Hardware:** MacBook Air, Apple M4, 24 GB, macOS 26.6, on battery. Its built-in display runs at 60 Hz, so it **can't show 120 fps**. The 120 fps question becomes: does a frame build in under 8.3 ms?

Each run is 10 s, and the first second is dropped as warm-up. The window is 1600 × 969 points.

| Run | Cells on screen | fps | Build avg | Build p99 | Build max | Interval p99 |
|---|---|---|---|---|---|---|
| Empty window (baseline) | 0 | 60 | 0.13 ms | 0.43 ms | 2.72 ms | 16.98 ms |
| 12 px font (normal size, 16 channels fit) | 992 | 60 | 3.81 ms | 5.09 ms | 5.16 ms | 18.44 ms |
| 6 px font (**all 32 × 64 on screen**) | 2,080 | 60 | 4.50 ms | 5.11 ms | 5.33 ms | 17.38 ms |
| 6 px, no shaped-text cache | 2,080 | 60 | 4.71 ms | 5.33 ms | 5.54 ms | 17.20 ms |
| 6 px, scrolling a whole row per frame | 2,080 | 60 | 4.53 ms | 5.16 ms | 5.84 ms | 17.34 ms |
| 6 px, empty cells not drawn | about 830 | 60 | 3.81 ms | 4.87 ms | 6.13 ms | 18.56 ms |

## What the numbers say

- **The 60 Hz display never drops a frame:** the 99th-percentile interval stays within about 2 ms of 16.7 ms in every run.
- **The worst case fits the 120 fps budget on the M4 with room to spare:** p99 5.3 ms against 8.3 ms.
- **An M1 is the open question.** The work is single-threaded. The M4 scores about 63–67% higher than the M1 on Geekbench 6 single-core (M4 about 3,770–3,810, M1 about 2,280–2,390). Scaling the worst-case p99 by 1.65 gives about 8.7 ms, just over the limit. The average, about 7.4 ms, fits. So expect an occasional dropped frame on an M1 at 120 Hz with every cell on screen, and none at normal sizes. This is an estimate that leaves out GPU and compositor time.
- **The cost is GPUI's per-glyph scene building.** A profile puts 98% of paint time in `ShapedLine::paint`: adding glyphs to the scene, inserting into its bounds tree and looking up the glyph cache.
- **Shaping is already cached by GPUI.** Turning our own cache off costs only 0.2 ms.
- **Off-screen glyphs are cheap:** GPUI discards them early.
- **Skipping empty cells' dots saves only 0.6 ms**, so it isn't the lever it looks like.
- **Most M1 Macs have 60 Hz displays.** The MacBook Air and the 13-inch MacBook Pro do. 120 Hz needs an M1 Pro/Max MacBook Pro or an external 120 Hz monitor, so the hardware run should use one of those.

## Linux renderer and the OpenGL fallback

GPUI's Linux renderer creates its wgpu instance with **Vulkan or OpenGL** (`gpui_renderer_wgpu/src/wgpu_context.rs`). When an adapter needs it, it falls back to WebGL2-level limits. So an OpenGL fallback is designed in, and **requiring Vulkan 1.2 (D3) may be stricter than necessary.** This isn't confirmed: nothing has been run on Linux hardware. GPUI has no setting to force GL, but hiding the Vulkan drivers does the same: `VK_ICD_FILENAMES=/dev/null`.

## Builds on all three OSes

The **Spike S1 grid** workflow builds the spike on `macos-15`, `windows-2022` and `ubuntu-22.04`, and uploads the binaries as artifacts. CI has no GPU, so nothing is measured there. The macOS job also shows CI's runners have the Metal toolchain: the shaders compile at build time, which was S4's open question.

## Deferred to Phase 3: the hardware runs

The issue's bar needs machines we don't have yet. Run these when the hardware is available, and at the latest before Phase 3 (app shell and pattern editor) is done. Keep `spikes/s1-grid/` and its workflow until then. On each one, run for 10 s and record the `SUMMARY` line. Use the binary from the workflow's artifacts, or build it with `cargo build --release` in `spikes/s1-grid`.

| Machine | Commands |
|---|---|
| M1 Mac on a 120 Hz display | `s1-grid --on-top` and `s1-grid --on-top --font 6` |
| Windows, integrated GPU, 120 Hz or higher if possible | `s1-grid.exe --on-top` and `--font 6` |
| Linux, Intel graphics, Wayland | `s1-grid` and `--font 6` |
| Linux, Intel graphics, X11 | the same |
| Linux, OpenGL fallback | `VK_ICD_FILENAMES=/dev/null s1-grid`. It should start and draw. With no Vulkan driver visible, GL is the only backend left. |

**Pass on each machine:** the fps matches the display's refresh rate, and the build p99 is under the frame budget (8.3 ms at 120 Hz). On a 60 Hz display, use the build time alone.

`--on-top` matters: GPUI stops drawing a window that's covered, so a window opened behind another app never finishes. The spike gives up with a message after the run time plus 10 s.

## If a hardware run misses 120 fps

In order of effort:
1. **Draw fewer glyphs.** Draw the empty-cell dots as quads, or one shaped line per row instead of one per cell, then measure again.
2. **Profile GPUI's glyph path.** The bounds-tree insert and glyph-cache lookup are the hot spots, so this could become a fix to offer upstream.
3. **Cache each pattern as a texture** (the plan's fallback): redraw only when the pattern changes, and scroll by moving the texture.

## Changes for ARCHITECTURE and the plan (at Phase 0 close-out, #10)

- Add the hardware runs above to Phase 3's exit criteria, since S1's 120 fps bar wasn't measured on the target machines in Phase 0.

- §4 / D3: record the GL fallback, and decide whether to relax "Vulkan 1.2" once the Linux GL run passes.
- Note that a covered window gets no frames on macOS, which matters for anything that animates in step with playback.
