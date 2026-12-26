# Linux builds without wayland-protocols-plasma

26 December 2026

**What changed.** Div's Linux windows are X11 windows only; a Wayland desktop
runs them through XWayland. winit 0.30.13's `wayland` feature always brings in
wayland-protocols-plasma 0.3.12. That package declares MIT and holds files
named COPYING.LIB and LGPL-2.1-or-later.txt, and Div takes no dependency with
copyleft material. The files were not opened.

**Why not native Wayland.** Every winit from 0.30.9 to 0.30.13 names the package
in its `wayland` feature, and winit's own code uses it, so no choice of
features leaves it out. accesskit_winit 0.34 and glutin-winit 0.5 need winit
0.30, so the 0.31 betas are no way out and were not looked at. A patched winit would not reach apps that depend on Div by git: Cargo
applies `[patch]` only from the app's own workspace.

**What an app notices.**

- Without an X11 display, or without libxkbcommon-x11, it stops with an error
  that names what is missing. winit alone panics without that library.
  `div doctor` and the getting-started page now ask for it.
- Popups can reach past the window on Wayland desktops too, as on X11.

**The check.** `tools/licensing/check_dependency_licences.py` now also lists the
files of each locked package that is on the disk, by name only, and fails for
names of the GPL family without a `[[licence_file]]` row. Run on the branch
before this change it reported the two files above. It has one row, still
pending a decision: FreeType's GPLv2.TXT, which Skia's build fetches.

**Verified.**

- `cargo tree -p divui --features desktop,dialog,menu,http`: Linux 231 to 203
  packages, none of them for Wayland; Windows 161, unchanged. The lockfiles
  only lost packages, and `cargo metadata --locked` accepts all four manifests.
- On Linux: `cargo test -p div-platform --features linux,dialog --lib --test
  no_display`; on Windows `cargo check` of div-platform and divui.

**Not run:** a window on X11 or XWayland, because this machine has neither Xvfb
nor libxkbcommon-x11; and the changed steps of `hardening.yml` and
`release.yml`, which now start Weston with XWayland instead of using Wayland.

**Named gaps** (div-platform)

- No Wayland windows. They can come back with a winit whose `wayland` feature
  leaves the package out.
- At fractional display scales a Wayland desktop may scale X11 windows itself,
  so they can look less sharp. Not measured.
- A file with a neutral name, such as COPYING, passes the check unread.

Original work.
