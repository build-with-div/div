# macOS: windows, menus and dialogs

26 December 2026

`div-platform` has a runtime for macOS, behind the feature `macos` and
`cfg(target_os = "macos")`. The guide is [Windows on macOS](../macos-windows.md).

## What changed

- The winit runtime (`desktop.rs`) also builds for macOS. OpenGL and softbuffer
  are left out there.
- New, in `crates/div-platform/src/macos/`: `layer.rs` (frames as images in a
  `CALayer`), `clipboard.rs`, `dialog.rs`, `menu.rs` with `menu_keys.rs`,
  `quit.rs` (the Dock's Quit and a logout), `icon.rs` (the Dock's icon),
  `preferences.rs` and `popup_windows.rs` (says that popups stay inside).
- `shell.rs`, `paths.rs`, `time_zone.rs`, `local_clock.rs`, `click.rs` and
  `wheel.rs` have an answer for macOS.
- `divui`, `div-ffi` and the 21 Rust examples have a feature `macos`;
  `divui/desktop` includes it. `Modifiers::PRIMARY` is Command on macOS.
- One new package in the lockfile, block2 0.6.2 (MIT), for macOS only.

- Text has the keys of the Mac in a window on macOS (`divui/src/mac_keys.rs`),
  and `InputType` has `deleteSoftLineBackward` and `deleteSoftLineForward`.
- A left press with Control is one of the right button (`click.rs`). Command
  adds to the choice of a list box instead.
- A drag that leaves the window keeps its button until the release: AppKit sends
  both to the view that got the press (`desktop.rs`, `system_mouse`).
- `multi_window`, `wake` and `clipboard` in `crates/div-platform/tests` also run
  on macOS, and the workflow sets `DIV_REQUIRE_DISPLAY`, so its first run checks
  windows, frames, the wake-up of the loop and the pasteboard.
- Frames are paced to the display's rate, as with the software presenter on
  Linux: showing a layer's contents does not wait for the display.

Frames do not go through softbuffer because its images carry the display's own
color space, not sRGB: a display with a wide gamut would show CSS colors too
saturated. That follows from the color space it names, not from a measurement.

## Verification

No line of the macOS side has run. What was checked, on 28 December 2026:

- **On Windows, tests:** the keys of the Mac (`divui`, `mac_keys`, 11 tests), what
  the menu bar's items are called and which keys they take (`div-platform`,
  `macos/menu_keys.rs`), the press with Control (`click.rs`), the extensions of a
  file dialog, and the unit tests of `divui`, `div-platform`, `div-cli` and
  `div-geometry`. The recordings of Chrome for text fields and editing hosts
  still pass, so the other systems' keys are as before.
- **For `aarch64-apple-darwin`, the type check** that [the
  plan](2026-12-26-macos-plan.md#verify) describes, with the feature `macos` of
  every crate and example. It found four errors after a merge; since
  their repair it passes. The keys for paragraphs came later. They have no code
  of their own for macOS and are compiled and tested on Windows.

```bash
cargo test -p divui --features async,testing --lib mac_keys
cargo test -p div-platform --features windows,dialog,menu --lib      # on Windows
cargo test -p div-engine --lib paragraph_moves
```

## Not checked on a Mac

Each call follows the documentation and the bindings of its crate. Nobody has
seen it run:

| File | Calls |
|---|---|
| `macos.rs` | `NSView.window`, `NSWindow.windowNumber`, `NSApplication.windowWithWindowNumber:`, `NSWindow.mouseLocationOutsideOfEventStream`, `NSView.convertPoint:fromView:`, `NSEvent.doubleClickInterval` |
| `layer.rs` | `NSView.wantsLayer` and `layer`, `CALayer.addSublayer:`, `contentsAreFlipped`, `bounds`, `frame`, `contentsScale`, `contents`, `opaque`, `removeFromSuperlayer`, `CATransaction`, `CGColorSpaceCreateWithName`, `CGDataProviderCreateWithData` and its release callback, `CGImageCreate` |
| `clipboard.rs` | `NSPasteboard.generalPasteboard`, `clearContents`, `setString:forType:`, `stringForType:` |
| `dialog.rs` | `NSOpenPanel`, `NSSavePanel` and their setters, `setAllowedFileTypes:` (deprecated since macOS 12), `beginSheetModalForWindow:completionHandler:`, `beginWithCompletionHandler:`, `runModal`, `URL`, `URLs`, the main dispatch queue |
| `menu.rs` | muda's menus, its predefined items and `init_for_nsapp`, `NSRunningApplication.localizedName` |
| `quit.rs` | `NSAppleEventManager.setEventHandler:andSelector:forEventClass:andEventID:` for the event `aevt`/`quit`, and its removal. AppKit must have installed its own handler before `resumed` |
| `icon.rs` | `NSBundle.mainBundle.bundleIdentifier` without a bundle, `NSImage.initWithCGImage:size:`, `NSApplication.setApplicationIconImage:` |
| `preferences.rs` | `NSUserDefaults` `AppleInterfaceStyle`, `accessibilityDisplayShouldReduceMotion`, the notification of its change |
| `desktop.rs` | winit's loop without its default menu, `ThemeChanged`, input methods, AccessKit's adapter |
| `shell.rs` | `/usr/bin/open` with a link and with `-R` |

To look at first on a Mac: whether a frame is upright, sharp and at the top
left while the window is resized; whether a sheet answers when its window
closes first; whether a check item keeps the state the app gave it; whether
Command with C and V works in the name field of a save panel, as the menu bar
has no menu Edit of its own; whether
`/etc/localtime` is a file of version 2, which `local_clock.rs` needs.

## Named gaps

Those under "What is missing" in the guide. The time box of a double click is
Linux's, 4 by 4 pixels, because macOS names none.
