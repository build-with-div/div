# Linux runtime: files, clipboard, drags and frame rate

26 December 2026

**What changed.** Each repair is in `crates/div-platform`.

- **Save dialog, zenity.** Zenity 3 replaced an existing file without a
  question. It is now started with `--confirm-overwrite`; `zenity --version`
  decides, and version 4, which always asks, does not get the option.
- **Save dialog, extension.** A name without a dot gets the first extension of
  the selected file type (the first type where the chooser does not tell which).
  If that names an existing file, the chooser opens again with the full name, so
  its question is about the file that would be replaced.
- **Portal that does not start.** An activation error (`...Error.Spawn.*`,
  `org.freedesktop.systemd1.*`), `NoReply`, `Timeout` or `TimedOut` as the
  answer to the first call now leads to zenity too.
- **Paste.** A clipboard without text is an error, as on Windows, so Ctrl+V
  keeps the selection. A transfer may take 2 seconds instead of 100 ms.
- **File drags.** The X server is asked where the pointer is, so `dragover` and
  `drop` go to the element under it.
- **Software presenter.** Frames start at the display's refresh rate, 60 Hz
  where it is unknown.
- **Clipboard at exit.** If the app still owns the clipboard and a clipboard
  manager runs, it is asked to keep the text, for at most 1 second.

`x11rb` 0.13.2 is now a direct dependency of the Linux runtime. winit and
x11-clipboard already used it; the lockfiles gain an edge and no package.

**Verify.** `cargo test -p div-platform --features "linux dialog" --lib` on
Linux, and `--test dialog_portal` under `dbus-run-session`. The decisions are
plain functions, so their tests (`dialog::save`, `frame_pacing`, `x11`) also run
on Windows.

With each repair switched off, 12 of these tests fail.

**Not run.** Nothing here was built or run on Linux: no X server, portal, zenity
or clipboard manager. The Linux code was type-checked on Windows with a stand-in
for x11-clipboard, and the dialog tests for Linux passed that way. That zenity 3 needs the option and version 4 always asks is
from its documented options.

**Named gaps.**

- A paste that takes longer than 2 seconds in all still inserts nothing. A
  limit for each piece needs a clipboard reader of our own.
- x11-clipboard 0.9.3 does not serve the `MULTIPLE` target. A clipboard manager
  that asks for it cannot take over the text at exit.
- A name that the document portal shares with a sandboxed app keeps its bare
  form, because the app may write that one name only.
- On Windows the software presenter still draws unpaced. There a paced frame
  would stop during a modal resize, when the event loop does not turn.
- Under XWayland the pointer's place during a drag from a Wayland program was
  not checked.

**Sources.** Original work. The protocol names are those of D-Bus, systemd, the
XDG desktop portal and the X11 clipboard manager convention.
