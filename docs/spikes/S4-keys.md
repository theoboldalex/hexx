# Spike S4 — physical keys (scancodes) in GPUI

**Question:** can Hexx tell which *physical* key was pressed, so that note entry (the bottom two letter rows as a piano) sits in the same place on every keyboard layout? (issue #8)

**Recommendation: go with option (a), a small GPUI patch that exposes the platform's physical key code.** GPUI drops the code today, but every backend has it at hand. The patch adds one field and works on macOS, tested on a real layout switch.

## What GPUI does today

`KeyDownEvent` and `KeyUpEvent` carry a `Keystroke` with `key`, `key_char` and modifiers. All of these come from the character the *current layout* produces. On macOS, `key` comes from `charactersIgnoringModifiers`. There is no physical key code in any public type at the pinned revision (`2dabead`).

Each backend does have the code, at the point where it builds the event, and then discards it:

| Platform | Where | Code available |
|---|---|---|
| macOS | `gpui_platform_macos/src/events.rs`, `platform_input_from_native` | `NSEvent.keyCode` (virtual key code, layout-independent) |
| Windows | `gpui_platform_windows/src/keyboard.rs` (around line 221) | scan code from `lparam`. GPUI masks it with `& 0xFF`, which drops the extended-key bit, so the patch should keep the full value. |
| Linux (X11, Wayland) | `gpui_platform_linux/src/linux/{x11,wayland}/client.rs` | XKB `keycode` |
| Web | `gpui_platform_web/src/events.rs` | `KeyboardEvent.code` (not needed for 1.0) |

## What was tested

`spikes/s4-keys/` is a window that logs every key down and up event and the active layout. It builds against a local GPUI checkout with `gpui-native-code.patch` applied. The patch adds:

```rust
pub struct KeyDownEvent {
    pub keystroke: Keystroke,
    /// The platform's code for the physical key, independent of keyboard layout,
    /// if known: a macOS virtual key code, a Windows scan code or an XKB keycode.
    pub native_code: Option<u32>,
    // ...
}
```

The same field goes on `KeyUpEvent`. macOS fills it from `keyCode`. The three synthetic events (`Window::dispatch_keystroke`, keystroke replay, and the IME `doCommandBySelector:` path) set it to `None`. The patch is 12 lines, plus 75 lines of diff context.

The hands-on test was on macOS: the same five physical keys pressed on British and then on ABC – AZERTY:

| Physical key | British `key` | AZERTY `key` | `native_code` (both layouts) |
|---|---|---|---|
| Q position | `q` | `a` | 12 |
| W position | `w` | `z` | 13 |
| A position | `a` | `q` | 0 |
| Z position | `z` | `w` | 6 |
| 1 position | `1` | `&` | 18 |

`key` follows the layout, as expected. `native_code` stays fixed to the key, which is what note entry needs.

## Options compared

| | (a) GPUI patch: `native_code` | (b) One keymap per layout |
|---|---|---|
| Works on any layout | ✅ including Dvorak, Colemak and national layouts | ❌ only the layouts we ship (QWERTY, QWERTZ, AZERTY). Others fall back to wrong positions. |
| Layout switch while running | ✅ nothing to do | Must detect the switch (`on_keyboard_layout_change`) and pick a keymap by layout id |
| Our code | One table per OS from native code to key position, about 60 entries each, in `hexx-ui` | One table per layout, and new layouts need new tables |
| GPUI | A small upstream change (a fork only as a stopgap) | No change |
| Risk | Rebasing a small patch when we bump GPUI | Users on other layouts get a broken piano and file bugs |

## Recommendation and next steps

**Go with (a).**

1. **Upstream first (decided 18 December 2026).** GPUI asks for a GitHub discussion before any public API change, and its AI policy needs a person to hold that conversation. So the maintainer of Hexx opens the discussion, and once the API is agreed, Claude writes the PR for macOS, Windows (keep the extended bit) and Linux (X11 and Wayland), with a test in `gpui_platform/tests/` that runs on every backend. Maintainers may prefer a cross-platform key enum, like the web's `KeyboardEvent.code`, to raw OS codes; that would suit us too. Related upstream issues: [#40](https://github.com/zed-industries/gpui/issues/40) (numpad keys), [#47](https://github.com/zed-industries/gpui/issues/47) and [#66](https://github.com/zed-industries/gpui/issues/66) (non-QWERTY layouts).
2. **Stopgap:** if it isn't merged by Phase 3, pin to the PR's branch (adding it to `deny.toml`'s `allow-git`), and move back to upstream once it lands.
3. In Phase 3 (app shell and pattern editor), `hexx-ui` maps the physical key to a `KeyPosition` enum. Note entry binds to positions. Shortcuts with letters (Cmd-S and so on) keep using `Keystroke`, so they follow the layout as users expect.
4. Keep (b) as a fallback when `native_code` is `None`, which only happens for synthetic events: treat `key` as a QWERTY position.

**Not tested:** Windows and Linux. Their code is confirmed by reading the source, not by running it. The upstream PR's CI builds all three, and the hands-on check moves to Phase 3. IMEs (Japanese, Chinese) can route keys through `doCommandBySelector:`, where the patch reports `None`. Phase 3 must decide what the pattern editor does while an IME is active, and the upstream PR should mention this case.

## Side finding: the Metal toolchain

On this Mac, Xcode had no Metal shader compiler ("missing Metal Toolchain"). It's a separate download, and GPUI's renderer fails to build without it:

```
xcodebuild -downloadComponent MetalToolchain
```

The spike builds instead with GPUI's `runtime_shaders` feature, which compiles shaders at startup. CONTRIBUTING.md should list the download as a macOS prerequisite once the app opens a window in Phase 3. Spike S1's CI later showed GitHub's macOS runners already have it.

## Reproduce

```bash
cd spikes/s4-keys
git clone https://github.com/zed-industries/gpui gpui
git -C gpui checkout 2dabeada189d7f84981319a474abd9d747b50a07
git -C gpui apply ../gpui-native-code.patch
cargo run
```

Click into the window, press keys, and switch layouts from the input menu. Each event is shown in the window and printed to stdout. The `gpui/` checkout is ignored by git.
