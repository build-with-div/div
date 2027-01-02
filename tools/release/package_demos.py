#!/usr/bin/env python3
"""Pack the built demo programs into one archive for people to try.

    python tools/release/package_demos.py texts --system windows
    python tools/release/package_demos.py pack --system windows \\
        --programs target/release --output dist
    python tools/release/package_demos.py pack --system macos \\
        --programs target/release --apps FOLDER --output dist
    python tools/release/package_demos.py check dist/ARCHIVE --unpack NEW_FOLDER --render

`texts` needs no build: it says which licence texts are missing and which
licence decisions are open (`licensing/package-texts.toml` and
`licensing/dependencies.toml`), also for the libraries that Skia's build can
have included. `pack` writes `div-demos-VERSION-SYSTEM-ARCH.zip` (Windows) or
`.tar.gz` (Linux and macOS) and its SHA-256 sum. Linux packing uses `strip` from
binutils on copies of the programs. For macOS, `--apps` names the folder with the
apps that `div build --folder DEMO` made, `DEMO/TITLE.app`; they are packed as they
are, because a change would break their signatures. Both texts and pack default to the native target.
Use --arch aarch64 for an ARM64 build. `check` unpacks an archive into a new
folder, compares what is in it with what must be, and with `--render` lets each
program draw its first frame into a picture, without a window.

Anything incomplete stops `pack`, and so does an open decision about something
inside the programs. An open decision about anything else is only listed.
`--test-package` packs all the same, for trying out the packing: the archive's
name and its README then say that it is not for sharing, and the README lists
what is wrong.
"""

from __future__ import annotations

import argparse
import datetime
import gzip
import hashlib
import io
import os
import re
import struct
import subprocess
import sys
import tarfile
import textwrap
import tomllib
import zipfile
from dataclasses import dataclass
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import native_target  # noqa: E402
from tools.release import demo_arch, demo_notices  # noqa: E402
from tools.release.demo_notices import ROOT, NoticeError  # noqa: E402
from tools.release.demo_programs import PackageError, strip_linux  # noqa: E402

NOTICES = "THIRD-PARTY-NOTICES.txt"
TEXTS = ("LICENSE", "NOTICE", "README.txt", NOTICES)


SYSTEM_NAMES = {"windows": "Windows", "linux": "Linux", "macos": "macOS"}


@dataclass(frozen=True)
class Demo:
    """A program in the package; docs/demos.md says more about each."""

    name: str
    title: str
    about: str
    # What it keeps in the user's own folders, as its argument would name it.
    keeps: str = ""

    @property
    def folder(self) -> str:
        """The folder that it makes there."""
        return f"dev.example.{self.name}"


DEMOS = (
    Demo("components-gallery", "Components gallery",
         "Buttons, forms, menus, dialogs, tables and more, light and dark. Choose one on the left."),
    Demo("chart-dashboard", "Chart dashboard",
         "A page of made-up figures. Point at a chart to read it; switch the year and the theme."),
    Demo("markdown", "Markdown editor",
         "Text on one side, the finished page on the other. Start it with a file's path to open that file."),
    Demo("canvas-board", "Canvas board",
         "A drawing board with shapes, a pen, text, undo and zoom (the wheel)."),
    Demo("signup", "Sign-up form",
         "A form that checks what you type. Nothing is sent anywhere."),
    Demo("motion", "Motion",
         "Small animations that you can interrupt at any time; one is a spring that you can drag."),
    Demo("notes", "Notes",
         "Text notes that save themselves and are there again the next time.", keeps="notes"),
    Demo("settings", "Settings",
         "A form that checks what you type, themes and an accent color. It remembers what you save.",
         keeps="settings.txt"),
    Demo("log-viewer", "Log viewer",
         "100,000 made-up lines with a filter. Start it with a file's path to read that file."),
    Demo("canvas-game", "Canvas game",
         "Catch the embers, dodge the cinders: arrow keys or A and D, Space starts."),
    Demo("todo", "Todo list",
         "The usual list, with three entries to start. Your changes are gone when you close the window."),
)

# What Windows 10 and 11 bring along. A program that asks for another library
# needs an entry here or in VISUAL_CPP, or the library in the package.
WINDOWS_LIBRARIES = frozenset(f"{name}.dll" for name in (
    "advapi32", "bcrypt", "bcryptprimitives", "combase", "comctl32", "comdlg32", "crypt32", "dwmapi", "dwrite",
    "gdi32", "imm32", "kernel32", "ntdll", "ole32", "oleaut32", "opengl32", "shell32", "uiautomationcore", "user32",
    "uxtheme", "ws2_32"))
WINDOWS_SETS = ("api-ms-win-",)
# Microsoft's Visual C++ runtime, which a new Windows does not have.
VISUAL_CPP = frozenset({"msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"})

# The CLI template and shipping guide also use this table of runtime packages.
LINUX_LIBRARIES = {
    "ld-linux-x86-64.so.2": "libc6",
    "ld-linux-aarch64.so.1": "libc6",
    "libEGL.so.1": "libegl1",
    "libGL.so.1": "libgl1",
    "libX11-xcb.so.1": "libx11-xcb1",
    "libX11.so.6": "libx11-6",
    "libXcursor.so.1": "libxcursor1",
    "libXi.so.6": "libxi6",
    "libXrandr.so.2": "libxrandr2",
    "libXrender.so.1": "libxrender1",
    "libc.so.6": "libc6",
    "libdl.so.2": "libc6",
    "libfontconfig.so.1": "libfontconfig1",
    "libfreetype.so.6": "libfreetype6",
    "libgcc_s.so.1": "libgcc-s1",
    "libm.so.6": "libc6",
    "libpthread.so.0": "libc6",
    "libstdc++.so.6": "libstdc++6",
    "libxcb.so.1": "libxcb1",
    "libxkbcommon-x11.so.0": "libxkbcommon-x11-0",
    "libxkbcommon.so.0": "libxkbcommon0",
}

# The desktop binaries also contain these names. All eleven demos can open
# a window without them. Keep them out of the default install command.
LINUX_OPTIONAL = {
    "libXinerama.so.1": "libxinerama1",
    "libXt.so": "libxt-dev",  # The unversioned symlink.
    "libvulkan.so.1": "libvulkan1",
}
LINUX_NAMES = LINUX_LIBRARIES.keys() | LINUX_OPTIONAL.keys()

# Where the libraries are that every Mac has.
MAC_FOLDERS = ("/System/Library/Frameworks/", "/usr/lib/")

# The accounts that GitHub's runners build under.
BUILD_ACCOUNTS = frozenset({"runner", "runneradmin"})


# --------------------------------------------------------------------------
# What a program needs and holds
# --------------------------------------------------------------------------


def windows_imports(program: bytes) -> set[str]:
    """The libraries a 64-bit Windows program loads, late ones included."""
    try:
        header = struct.unpack_from("<I", program, 0x3C)[0]
        if program[:2] != b"MZ" or program[header:header + 4] != b"PE\0\0":
            raise PackageError("not a Windows program")
        count, optional = struct.unpack_from("<H", program, header + 6)[0], struct.unpack_from("<H", program, header + 20)[0]
        start = header + 24
        if struct.unpack_from("<H", program, start)[0] != 0x20B:
            raise PackageError("not a 64-bit Windows program")
        sections = [struct.unpack_from("<IIII", program, start + optional + 40 * index + 8) for index in range(count)]

        def offset(address: int) -> int:
            for size, virtual, raw_size, raw in sections:
                if virtual <= address < virtual + max(size, raw_size):
                    return address - virtual + raw
            raise PackageError("an import outside the program's sections")

        names = set()
        # Directory 1 holds the imports, 13 those loaded on first use.
        for directory, step, name_at in ((1, 20, 12), (13, 32, 4)):
            address = struct.unpack_from("<I", program, start + 112 + 8 * directory)[0]
            if not address:
                continue
            entry = offset(address)
            while name := struct.unpack_from("<I", program, entry + name_at)[0]:
                at = offset(name)
                names.add(program[at:program.index(b"\0", at)].decode("ascii").lower())
                entry += step
        return names
    except (struct.error, ValueError) as error:
        raise PackageError(f"a damaged Windows program: {error}") from None


def windows_console(program: bytes) -> bool:
    header = struct.unpack_from("<I", program, 0x3C)[0]
    return struct.unpack_from("<H", program, header + 24 + 68)[0] == 3


def library_name(text: str) -> str:
    """The known library that ends `text`, as `libXi.so.6` ends
    `libControlsXkbOpenDisplaylibXi.so.6`. If none does, all of `text`, so that
    a strange library is not missed."""
    def known(name: str) -> bool:
        return any(library == name or library.startswith(f"{name}.") for library in LINUX_NAMES)

    endings = (text[at.start():] for at in re.finditer("lib(?=[A-Za-z])", text))
    return next(filter(known, endings), text)


def linux_libraries(program: bytes) -> set[str]:
    """The libraries a Linux program names: those it is linked to and those it
    opens while it runs."""
    if program[:5] != b"\x7fELF\x02":
        raise PackageError("not a 64-bit Linux program")
    # Rust stores texts end to end, so a name can have anything around it.
    found = re.findall(rb"((?:lib[A-Za-z]|ld-linux)[\w+-]*\.so(?:\.\d+)*)", program)
    names = {library_name(name.decode("ascii")) for name in found}
    # `libX11.so` is the second choice of a program that opens `libX11.so.6`.
    first = {name.split(".so", 1)[0] for name in names if not name.endswith(".so")}
    return {name for name in names if not name.endswith(".so") or name[:-3] not in first}


def glibc_version(program: bytes) -> tuple[int, int]:
    """The newest glibc whose functions a Linux program uses."""
    versions = [(int(major), int(minor)) for major, minor in re.findall(rb"GLIBC_(\d+)\.(\d+)", program)]
    return max(versions, default=(0, 0))


def mac_commands(program: bytes) -> list[tuple[int, bytes]]:
    """The load commands of a 64-bit Mac program: each one's number and its bytes."""
    try:
        if program[:4] != b"\xcf\xfa\xed\xfe":
            raise PackageError("not a 64-bit Mac program")
        count, at, found = struct.unpack_from("<I", program, 16)[0], 32, []
        for _ in range(count):
            command, size = struct.unpack_from("<II", program, at)
            if size < 8 or at + size > len(program):
                raise PackageError("a damaged Mac program: a load command outside it")
            found.append((command, program[at:at + size]))
            at += size
        return found
    except struct.error as error:
        raise PackageError(f"a damaged Mac program: {error}") from None


def mac_libraries(program: bytes) -> set[str]:
    """The libraries a Mac program is linked to, those it can do without included."""
    # LC_LOAD_DYLIB, LC_LOAD_WEAK_DYLIB, LC_REEXPORT_DYLIB, LC_LAZY_LOAD_DYLIB and
    # LC_LOAD_UPWARD_DYLIB. The name's place in the command follows its size.
    linked = {0xC, 0x80000018, 0x8000001F, 0x20, 0x80000023}
    return {data[struct.unpack_from("<I", data, 8)[0]:].split(b"\0")[0].decode("utf-8", "replace")
            for command, data in mac_commands(program) if command in linked}


def mac_version(program: bytes) -> tuple[int, int]:
    """The oldest macOS a program says it runs on."""
    for command, data in mac_commands(program):
        if command == 0x32 and len(data) >= 16:  # LC_BUILD_VERSION
            oldest, = struct.unpack_from("<I", data, 12)
            return oldest >> 16, oldest >> 8 & 0xFF
    raise PackageError("a Mac program that does not say which macOS it needs")


def crates_inside(program: bytes) -> set[tuple[str, str]]:
    """Registry packages whose source paths the program still holds."""
    found = re.findall(rb"index\.crates\.io-[0-9a-f]+[\\/]+([A-Za-z0-9_-]+?)-(\d+\.\d+\.\d+[0-9A-Za-z.+-]*)[\\/]", program)
    return {(name.decode(), version.decode()) for name, version in found}


def private_paths(data: bytes) -> int:
    """How many paths of a person's own folder `data` holds. Runners' accounts
    are nobody's."""
    accounts = re.findall(rb"(?i)(?:[a-z]:[\\/]+Users[\\/]+|/home/|/mnt/[a-z]/Users/|/Users/)([\w.-]+)[\\/]", data)
    return sum(account.decode("ascii", "replace").lower() not in BUILD_ACCOUNTS for account in accounts)


def local_folders() -> list[str]:
    folders = [ROOT, Path.home(), Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo"))]
    return sorted({str(folder).replace("\\", "/").lower() for folder in folders})


def local_paths(text: str) -> list[str]:
    """The folders of this machine that `text` names."""
    text = re.sub(r"[\\/]+", "/", text).lower()
    return [folder for folder in local_folders() if folder in text]


# --------------------------------------------------------------------------
# Packing
# --------------------------------------------------------------------------


def version(root: Path) -> str:
    return tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]


def program_name(demo: str, system: str) -> str:
    return f"{demo}.exe" if system == "windows" else demo


def item_name(demo: Demo, system: str) -> str:
    """What the archive's folder shows for a demo: its program, or its app on macOS."""
    return f"{demo.title}.app" if system == "macos" else program_name(demo.name, system)


def program_path(demo: Demo, system: str) -> str:
    """Where its program is in that folder."""
    return f"{item_name(demo, system)}/Contents/MacOS/{demo.name}" if system == "macos" else item_name(demo, system)


def app_files(app: Path) -> dict[str, bytes]:
    """The files of an app, by their paths in the archive."""
    files = {}
    for path in sorted(app.rglob("*")):
        if path.is_symlink():
            raise PackageError(f"{app.name}: holds a link, which the archive cannot: {path.relative_to(app)}")
        if path.is_file():
            files[f"{app.name}/{path.relative_to(app).as_posix()}"] = path.read_bytes()
    return files


def signature_problem(app: Path) -> str | None:
    """Whether macOS would refuse an app as damaged. Only a Mac can tell."""
    done = subprocess.run(["codesign", "--verify", "--deep", "--strict", str(app)], capture_output=True, text=True)
    return f"{app.name}: its signature does not hold" if done.returncode else None


def program_problems(programs: dict[str, bytes], system: str, notices: demo_notices.Notices) -> list[str]:
    problems = []
    for name, data in programs.items():
        if system == "windows":
            unknown = {library for library in windows_imports(data) - WINDOWS_LIBRARIES - VISUAL_CPP
                       if not library.startswith(WINDOWS_SETS)}
            if windows_console(data):
                problems.append(f"{name}: opens a console window beside its own")
        elif system == "macos":
            unknown = {library for library in mac_libraries(data) if not library.startswith(MAC_FOLDERS)}
        else:
            unknown = linux_libraries(data) - LINUX_NAMES
        if unknown:
            problems.append(f"{name}: needs libraries nobody has looked at: {', '.join(sorted(unknown))}")
        if count := private_paths(data):
            problems.append(f"{name}: holds {count} paths of the account it was built under; build it on a runner")
        if extra := sorted(crates_inside(data) - notices.packages):
            listing = ", ".join(" ".join(package) for package in extra)
            problems.append(f"{name}: holds code of packages that the notices do not list: {listing}")
        toolchains = {commit.decode() for commit in re.findall(rb"/rustc[\\/]([0-9a-f]{40})[\\/]", data)}
        if toolchains - {notices.rust_commit}:
            problems.append(f"{name}: was built with another Rust toolchain than the one whose notices are used")
    return problems


def kept(system: str, demos: list[Demo]) -> str:
    """Where programs keep files outside their own folder; empty if none does."""
    homes = {"windows": {"notes": "%APPDATA%\\", "settings.txt": "%APPDATA%\\"},
             "linux": {"notes": "~/.local/share/", "settings.txt": "~/.config/"},
             "macos": dict.fromkeys(("notes", "settings.txt"), "~/Library/Application Support/")}[system]
    lines = [f"    {homes[demo.keeps]}{demo.folder}" for demo in demos if demo.keeps]
    return "\nTwo programs keep what you write, in these folders:\n\n" + "\n".join(lines) if lines else ""


def readme(system: str, version: str, demos: list[Demo], programs: dict[str, bytes], commit: str | None,
           test_problems: list[str] | None, arch: str = "x86_64") -> str:
    width = max(len(item_name(demo, system)) for demo in demos)
    runtime = "arm64" if arch == "aarch64" else "x64"
    parts = [f"Div demos {version} for {SYSTEM_NAMES[system]} ({arch})"]
    if test_problems is not None:
        parts.append("TEST PACKAGE, NOT FOR SHARING. It was made to try out the packing. What is wrong with it:\n"
                     + "\n".join(f"- {problem}" for problem in test_problems or ["nothing was found"]))
    parts += [
        "These programs show what an app made with Div looks like and does. Div is a user\n"
        "interface framework for Rust. It draws everything itself: there is no web view\n"
        "and no JavaScript.",
        "This is an alpha. Things are missing, and some will break. docs/demos.md in the\n"
        "repository names the known limits of each demo. Please report what goes wrong:\n"
        "https://github.com/build-with-div/div/issues",
        "THE DEMOS\n\n" + "\n\n".join(
            textwrap.fill(f"{demo.title}. {demo.about}", 80,
                          initial_indent=f"{item_name(demo, system):<{width}}  ",
                          subsequent_indent=" " * (width + 2)) for demo in demos)]
    if system == "windows":
        parts.append(
            "HOW TO START ONE\n\nUnpack the whole archive first, then double-click a program. Nothing is installed.\n"
            f"To remove the demos, delete the folder.{kept(system, demos)}")
        parts.append(
            "THE WARNING WINDOWS SHOWS\n\nThe programs are not signed, so Windows may show \"Windows protected your PC\". If\n"
            "you got the archive from the project's own page and its SHA-256 sum matches,\n"
            "choose \"More info\", then \"Run anyway\". To check the sum, in PowerShell:\n\n"
            "    Get-FileHash <the archive>")
        needed = sorted(set().union(*map(windows_imports, programs.values())) & VISUAL_CPP)
        if needed:
            parts.append(
                "WHAT ELSE IT NEEDS\n\n64-bit Windows 10 or 11, and Microsoft's Visual C++ runtime.\n"
                f"Many PCs have that already. If Windows says that {' or '.join(needed)}\n"
                f"is missing, install the {runtime} \"Visual C++ Redistributable\" from Microsoft:\n\n"
                f"    https://aka.ms/vs/17/release/vc_redist.{runtime}.exe")
    elif system == "macos":
        major, minor = max(map(mac_version, programs.values()))
        parts.append(
            "HOW TO START ONE\n\nDouble-click the archive to unpack it, then double-click an app. Nothing is\n"
            f"installed. To remove the demos, delete the folder.{kept(system, demos)}")
        parts.append(
            "THE WARNING macOS SHOWS\n\nApple has not checked these apps, so macOS refuses to open one at first. If you got\n"
            "the archive from the project's own page and its SHA-256 sum matches, try to open the\n"
            "app once, then go to System Settings, Privacy & Security, and choose \"Open Anyway\".\n"
            "Each app needs this once. Apple describes it here:\n\n"
            "    https://support.apple.com/guide/mac-help/mh40616/mac\n\n"
            "To check the sum, in Terminal:\n\n"
            "    shasum -a 256 <the archive>")
        parts.append(
            "WHAT ELSE IT NEEDS\n\n"
            f"A Mac with Apple silicon and macOS {major}{f'.{minor}' if minor else ''} or later. Nothing has to be installed.")
    else:
        libraries = set().union(*map(linux_libraries, programs.values()))
        packages = sorted({LINUX_LIBRARIES[name] for name in libraries & LINUX_LIBRARIES.keys()} - {"libc6"})
        optional = sorted({LINUX_OPTIONAL[name] for name in libraries & LINUX_OPTIONAL.keys()})
        major, minor = max(map(glibc_version, programs.values()))
        parts.append(
            "HOW TO START ONE\n\nUnpack the archive and start a program from its folder, for example:\n\n"
            f"    ./{demos[0].name}\n\nNothing is installed. To remove the demos, delete the folder.{kept(system, demos)}\n\n"
            "The programs are not signed; compare the archive's SHA-256 sum (sha256sum) with\n"
            "the one on the page you got it from.")
        lines, line = [], "    sudo apt install"
        for package in packages:
            if len(line) + len(package) > 76:
                lines.append(line + " \\")
                line = "       "
            line += f" {package}"
        parts.append(
            f"WHAT ELSE IT NEEDS\n\nglibc {major}.{minor} or newer. The programs were built on Ubuntu 24.04; Ubuntu 22.04 and\n"
            "Debian 12 are too old. They need a desktop with X11 (on Wayland, with XWayland) and\n"
            "these packages, by their names on Debian and Ubuntu. Most desktops have most of them;\n"
            "this installs what is missing:\n\n" + "\n".join([*lines, line]))
        if optional:
            parts.append("OPTIONAL LIBRARIES\n\nThe demos can start without these packages.\n\n    " + " ".join(optional))
    built = f"\n\nBuilt from commit {commit}." if commit else ""
    parts.append(
        "LICENCES\n\nDiv is licensed under the Apache License 2.0 (LICENSE). NOTICE lists the code in\n"
        f"Div that comes from others, and {NOTICES} the libraries in the\n"
        f"programs, with their licence texts. Keep these files with the programs.{built}")
    return "\n\n\n".join(parts) + "\n"


def write_archive(path: Path, folder: str, files: dict[str, bytes], programs: set[str], epoch: int) -> None:
    """The same files and `epoch` give the same archive."""
    if path.suffix == ".zip":
        moment = datetime.datetime.fromtimestamp(max(epoch, 315532800), datetime.timezone.utc).timetuple()[:6]
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
            for name in sorted(files):
                info = zipfile.ZipInfo(f"{folder}/{name}", moment)
                info.compress_type = zipfile.ZIP_DEFLATED
                info.create_system = 3
                info.external_attr = (0o100755 if name in programs else 0o100644) << 16
                archive.writestr(info, files[name])
        return
    with path.open("wb") as raw, gzip.GzipFile("", "wb", 9, raw, epoch) as packed, \
            tarfile.open(fileobj=packed, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name in sorted(files):
            info = tarfile.TarInfo(f"{folder}/{name}")
            info.size, info.mtime = len(files[name]), epoch
            info.mode = 0o755 if name in programs else 0o644
            archive.addfile(info, io.BytesIO(files[name]))


def built_skia(programs: Path) -> Path:
    """The folder with the Skia libraries of the build in a target folder.
    Several do when they hold the same libraries: only the names are used."""
    found = {}
    for unit in ("skia-bindings-*", "skia-bindings/*"):
        for folder in sorted(programs.glob(f"build/{unit}/out/skia")):
            found.setdefault(frozenset(path.name for path in folder.iterdir() if path.suffix in (".a", ".lib")), folder)
    if len(found) != 1:
        raise PackageError(f"the build has {len(found)} different Skias; name the right one with --skia-libraries")
    return next(iter(found.values()))


def collect(options: argparse.Namespace, libraries: Path | None, root: Path = ROOT) -> demo_notices.Notices:
    return demo_notices.collect(root, [demo.name for demo in DEMOS] + options.built_with, options.system, libraries,
                                options.offline, options.arch)


def list_open_elsewhere(notices: demo_notices.Notices) -> None:
    for line in notices.open_elsewhere:
        print(f"package_demos: does not stop the packing: {line}")


def pack(options: argparse.Namespace, root: Path = ROOT) -> Path:
    notices = collect(options, options.skia_libraries or built_skia(options.programs), root)
    list_open_elsewhere(notices)
    problems = list(notices.problems)
    demos, programs, others = [], {}, {}
    mac = options.system == "macos"
    if mac and not options.apps:
        raise PackageError("macOS needs --apps, the folder with the apps that `div build` made")
    for demo in DEMOS:
        name, item = program_path(demo, options.system), item_name(demo, options.system)
        path = options.apps / demo.name / name if mac else options.programs / name
        if not path.is_file():
            problems.append(f"{item}: is not among the built programs")
            continue
        demos.append(demo)
        programs[name] = path.read_bytes()
        if mac:
            app = options.apps / demo.name / item
            others |= {inside: data for inside, data in app_files(app).items() if inside != name}
            if problem := signature_problem(app):
                problems.append(problem)
    if not programs:
        raise PackageError(f"there are no built demo programs in the folder given with {'--apps' if mac else '--programs'}")
    demo_arch.verify(programs, options.system, options.arch)
    problems += program_problems(programs, options.system, notices)
    if options.system == "linux":
        strip_linux(programs, options.arch)
        demo_arch.verify(programs, options.system, options.arch)
        # Check what ships as well as what the build produced.
        for problem in program_problems(programs, options.system, notices):
            if problem not in problems:
                problems.append(problem)

    release = version(root)
    folder = f"div-demos-{release}-{options.system}-{options.arch}" + ("-TEST" if options.test_package else "")
    texts = {
        "LICENSE": demo_notices.read_text(root / "LICENSE"),
        "NOTICE": demo_notices.read_text(root / "NOTICE"),
        NOTICES: demo_notices.render(f"the Div demos {release}", notices.components),
    }
    texts["README.txt"] = readme(options.system, release, demos, programs, options.commit,
                                 problems if options.test_package else None, options.arch)
    inside = {name: data.decode("utf-8") for name, data in others.items() if name.endswith((".plist", ".txt"))}
    for name, text in (texts | inside).items():
        if local_paths(text):
            problems.append(f"{name}: names a folder of this machine")
            if name == "README.txt" or not options.test_package:
                raise PackageError(problems[-1])
    if problems and not options.test_package:
        raise PackageError("the package is not complete:\n" + "\n".join(f"- {problem}" for problem in problems))
    for problem in problems:
        print(f"test package: {problem}", file=sys.stderr)

    options.output.mkdir(parents=True, exist_ok=True)
    path = options.output / (folder + (".zip" if options.system == "windows" else ".tar.gz"))
    if path.exists():
        raise PackageError(f"{path.name} is already in the output folder")
    files = programs | others | {name: "\n".join(text.splitlines()).encode() + b"\n" for name, text in texts.items()}
    write_archive(path, folder, files, set(programs), options.epoch)
    total = hashlib.sha256(path.read_bytes()).hexdigest()
    path.with_name(path.name + ".sha256").write_text(f"{total}  {path.name}\n", encoding="utf-8", newline="\n")
    print(f"{path.name}: {path.stat().st_size:,} bytes, {len(programs)} programs, "
          f"{len(notices.components)} entries in the notices\nsha256 {total}")
    return path


# --------------------------------------------------------------------------
# Checking an archive
# --------------------------------------------------------------------------


def unpack(archive: Path, folder: Path) -> Path:
    """Unpack `archive` into the new folder `folder`; returns the one folder in it."""
    folder.mkdir(parents=True)
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as packed:
            packed.extractall(folder)
    else:
        with tarfile.open(archive) as packed:
            packed.extractall(folder, filter="data")
    inside = list(folder.iterdir())
    if len(inside) != 1 or not inside[0].is_dir():
        raise PackageError(f"{archive.name} does not hold one folder")
    return inside[0]


def check(options: argparse.Namespace) -> list[str]:
    """What is wrong with an archive."""
    archive, problems = options.archive, []
    line = archive.with_name(archive.name + ".sha256").read_text(encoding="utf-8")
    if line != f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n":
        problems.append("the SHA-256 sum is wrong")
    # `render` starts the programs in another folder.
    folder = unpack(archive, options.unpack.absolute())
    system, arch = (["", ""] + folder.name.removesuffix("-TEST").split("-"))[-2:]
    if (system, arch) not in native_target.HOSTS or (system == "windows") != (archive.suffix == ".zip"):
        raise PackageError("the archive folder lacks its system and architecture")
    test = folder.name.endswith("-TEST")
    names = {path.name for path in folder.iterdir()}
    programs = {item_name(demo, system): program_path(demo, system) for demo in DEMOS}
    if missing := sorted((set(TEXTS) if test else set(TEXTS) | programs.keys()) - names):
        problems.append(f"missing: {', '.join(missing)}")
    if strange := sorted(names - programs.keys() - set(TEXTS)):
        problems.append(f"not expected: {', '.join(strange)}")
    for path in sorted(folder.iterdir()):
        size = sum(file.stat().st_size for file in path.rglob("*") if file.is_file()) if path.is_dir() else path.stat().st_size
        print(f"{size:>12,}  {path.name}")
        if path.name in TEXTS:
            text = path.read_text(encoding="utf-8")
            if local_paths(text):
                problems.append(f"{path.name}: names a folder of this machine")
            if path.name == NOTICES and "MISSING HERE" in text and not test:
                problems.append(f"{path.name}: lacks a licence text")
        elif path.name in programs and system != "windows" and os.name == "posix" \
                and not os.access(folder / programs[path.name], os.X_OK):
            problems.append(f"{path.name}: cannot be started")
        elif path.name in programs and system == "macos" and sys.platform == "darwin" \
                and (problem := signature_problem(path)):
            problems.append(problem)
    demo_arch.verify({name: (folder / programs[name]).read_bytes() for name in programs.keys() & names}, system, arch)
    if options.render:
        problems += [problem for demo in DEMOS if item_name(demo, system) in names
                     and (problem := render(folder / program_path(demo, system), folder.parent, demo.keeps))]
        if new := sorted({path.name for path in folder.iterdir()} - names):
            problems.append(f"a program wrote into its own folder: {', '.join(new)}")
    return problems


def render(program: Path, outside: Path, keeps: str = "") -> str | None:
    """Let `program` draw its first frame into a picture `outside` the unpacked
    folder; no window opens. What it `keeps` goes beside the picture, not into the
    user's folders."""
    picture = outside / f"{program.stem}.png"
    environment = os.environ | {"DIV_RENDER_PNG": str(picture)}
    command = [str(program), *([str(outside / "kept" / keeps)] if keeps else [])]
    try:
        done = subprocess.run(command, cwd=outside, env=environment, capture_output=True,
                              timeout=120)
    except subprocess.TimeoutExpired:
        return f"{program.name}: did not end after its first frame"
    if done.returncode or not picture.is_file() or picture.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
        return f"{program.name}: drew no first frame (exit code {done.returncode})"
    print(f"{program.name}: drew its first frame, {picture.stat().st_size:,} bytes")
    return None


def commit_time(root: Path) -> int:
    done = subprocess.run(["git", "show", "-s", "--format=%ct", "HEAD"], cwd=root, capture_output=True, text=True,
                          check=True)
    return int(done.stdout)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    texts = commands.add_parser("texts", help="say which licence texts are missing; needs no build")
    make = commands.add_parser("pack", help="make the archive")
    for command in (texts, make):
        command.add_argument("--system", choices=sorted(native_target.SYSTEMS), required=True)
        command.add_argument("--arch", choices=native_target.ARCHES, default=native_target.native(),
                             help="architecture of the programs (default: this machine)")
        command.add_argument("--offline", action="store_true", help="let Cargo use no network")
        command.add_argument("--built-with", nargs="*", default=[], metavar="PACKAGE",
                             help="other packages that the same cargo command built: their features are joined")
    make.add_argument("--programs", type=Path, required=True,
                      help="the folder with the built programs, for example target/release")
    make.add_argument("--apps", type=Path,
                      help="macOS: the folder with the apps that `div build --folder DEMO` made there")
    make.add_argument("--skia-libraries", type=Path,
                      help="the folder with Skia's static libraries (default: found in the build that made the programs)")
    make.add_argument("--output", type=Path, required=True)
    make.add_argument("--commit", help="the commit the programs were built from")
    make.add_argument("--epoch", type=int, default=None, help="the files' time (default: the last commit's)")
    make.add_argument("--test-package", action="store_true", help="pack despite problems; not for sharing")
    look = commands.add_parser("check", help="unpack an archive and check it")
    look.add_argument("archive", type=Path)
    look.add_argument("--unpack", type=Path, required=True, help="a new folder")
    look.add_argument("--render", action="store_true", help="let each program draw its first frame")
    options = parser.parse_args(argv)
    try:
        if options.command == "texts":
            notices = collect(options, None)
            problems = notices.problems
            list_open_elsewhere(notices)
        elif options.command == "pack":
            options.epoch = commit_time(ROOT) if options.epoch is None else options.epoch
            pack(options)
            problems = []
        else:
            problems = check(options)
    except (NoticeError, PackageError) as error:
        print(f"package_demos: {error}", file=sys.stderr)
        return 1
    for problem in problems:
        print(f"package_demos: {problem}", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
