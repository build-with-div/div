# Linux builds without wayland-protocols-plasma

26 December 2026

**What changed.** Div's Linux windows are X11 windows only; a Wayland desktop
runs them through XWayland. winit 0.30.13's `wayland` feature always brings in
wayland-protocols-plasma 0.3.12. That package declares MIT and holds files
named COPYING.LIB and LGPL-2.1-or-later.txt. Because of these names it was
taken out.

**Why not native Wayland.** Every winit from 0.30.9 to 0.30.13 names the package
in its `wayland` feature, and winit's own code uses it, so no choice of
features leaves it out. accesskit_winit 0.34 and glutin-winit 0.5 need winit
0.30, so the 0.31 betas are no way out and were not looked at. A patched winit
would not reach apps that depend on Div by git: Cargo applies `[patch]` only
from the app's own workspace.

**What an app notices.**

- Without an X11 display, or without libxkbcommon-x11, it stops with an error
  that names what is missing. winit alone panics without that library.
  `div doctor` and the getting-started page now ask for it.
- Popups can reach past the window on Wayland desktops too, as on X11.

**The check.** `tools/licensing/check_dependency_licences.py` now also lists the
files of each locked package that is on the disk, by name only, and fails for
names of the GPL family without a `[[licence_file]]` row. Run on the branch
before this change it reported the two files above.

**Decisions still open.** This change settles one package only. The check
passes, but it holds these rows without accepting them, and prints them on
every run:

- FreeType's GPLv2.TXT, which is among the sources that Skia's build fetches,
  and FreeType's other licence, FTL, which Div's record names. Div's own builds
  do not compile FreeType: on Linux the programs load the system's
  libfreetype.so.6, and neither the Linux nor the Windows build of Skia has a
  FreeType library.
- libjpeg-turbo (IJG) and libpng (libpng-2.0), which the Linux and the Windows
  build of Skia contain. Until now only a note in `licensing/dependencies.toml`
  said that their decision is open. A `[[bundled]]` record whose licence is not
  on the allowlist now needs a status, and the check prints it.
- 26 npm packages that build the site and the reference app: 14 of sharp, which
  declare LGPL-3.0-or-later, four of them next to other licences, and 12 of
  lightningcss, which declare MPL-2.0.

**Verified.**

- `cargo tree -p divui --features desktop,dialog,menu,http`: Linux 231 to 203
  packages, none of them for Wayland; Windows 161, unchanged. The lockfiles
  only lost packages, and `cargo metadata --locked` accepts all four manifests.
- On Linux: `cargo test -p div-platform --features linux,dialog --lib --test
  no_display`; on Windows `cargo check` of div-platform and divui.

- `python -m unittest tools.licensing.test_licensing.DependencyLicenceTests`:
  a bundled licence off the allowlist fails without a status.
- FreeType: the static libraries in both builds of Skia, listed by name, and
  `readelf -d` on a Linux test program, which names libfreetype.so.6.

**Not run:** a window on X11 or XWayland, because the Linux test system has neither Xvfb
nor libxkbcommon-x11; and the changed steps of `hardening.yml` and
`release.yml`, which now start Weston with XWayland instead of using Wayland.

**Named gaps** (div-platform)

- No Wayland windows. They can come back with a winit whose `wayland` feature
  leaves the package out.
- At fractional display scales a Wayland desktop may scale X11 windows itself,
  so they can look less sharp. Not measured.
- A file with a neutral name, such as COPYING, passes the check unread.

Original work.
