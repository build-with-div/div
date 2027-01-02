"""ARM64 demo archives and the dependency graph that supplies their notices."""

import contextlib
import io
import struct
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.release import demo_arch, demo_notices, package_demos
from tools.release.demo_programs import PackageError
from tools.release.test_package_demos import COMMIT, linux_program, mac_program, windows_program


def arm_program(system: str) -> bytes:
    if system == "windows":
        data = bytearray(windows_program("kernel32.dll", "vcruntime140.dll"))
        struct.pack_into("<H", data, 0x44, 0xAA64)
    else:
        data = bytearray(linux_program("libc.so.6", "ld-linux-aarch64.so.1", "libfontconfig.so.1",
                                       "libXinerama.so.1", "libXt.so", "libvulkan.so.1"))
        struct.pack_into("<H", data, 18, 183)
    return bytes(data)


class DemoArchitecture(unittest.TestCase):
    def test_pack_and_check_native_archives(self) -> None:
        for system, needed in (("windows", "vc_redist.arm64.exe"), ("linux", "libfontconfig1")):
            with self.subTest(system=system), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                programs = root / "built"
                programs.mkdir()
                for demo in package_demos.DEMOS:
                    (programs / package_demos.program_name(demo.name, system)).write_bytes(arm_program(system))
                notices = demo_notices.Notices([], [], COMMIT)
                with mock.patch("platform.machine", return_value="ARM64"), \
                        mock.patch.object(demo_notices, "collect", return_value=notices) as collect, \
                        mock.patch("subprocess.run", return_value=mock.Mock(returncode=0)) as strip, \
                        contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(package_demos.main([
                        "pack", "--system", system, "--programs", str(programs), "--output", str(root),
                        "--skia-libraries", str(root), "--epoch", "1700000000", "--offline"]), 0)
                    self.assertEqual(collect.call_args.args[-1], "aarch64")
                    if system == "linux":
                        self.assertEqual(strip.call_args.args[0][:2], ["strip", "--strip-all"])
                    archive, = [p for p in root.glob(f"*-{system}-aarch64.*") if p.suffix != ".sha256"]
                    self.assertEqual(package_demos.main(["check", str(archive), "--unpack", str(root / "read")]), 0)
                    readme, = (root / "read").glob("*/README.txt")
                    text = readme.read_text(encoding="utf-8")
                    self.assertIn(needed, text)
                    if system == "linux":
                        required, optional = text.split("OPTIONAL LIBRARIES")
                        self.assertIn(needed, required.split())
                        for package in ("libxinerama1", "libxt-dev", "libvulkan1"):
                            self.assertNotIn(package, required.split())
                            self.assertIn(package, optional.split())

    def test_target_for_notices(self) -> None:
        for system, triple in (("windows", "aarch64-pc-windows-msvc"), ("linux", "aarch64-unknown-linux-gnu"),
                               ("macos", "aarch64-apple-darwin")):
            with mock.patch.object(demo_notices, "cargo", return_value="") as cargo:
                demo_notices.linked_packages(Path("."), ["notes"], system, True, "aarch64")
                for call in cargo.call_args_list:
                    self.assertEqual(call.args[call.args.index("--target") + 1], triple)
                    self.assertEqual(call.args[call.args.index("--features") + 1], system)

    def test_wrong_architecture_stops_packing(self) -> None:
        for system, x64 in (("windows", windows_program()), ("linux", linux_program())):
            with self.assertRaisesRegex(PackageError, "wrong: built for x86_64"):
                demo_arch.verify({"ok": arm_program(system), "wrong": x64}, system, "aarch64")
            with self.assertRaises(PackageError):
                demo_arch.verify({"short": x64[:8]}, system, "aarch64")
        demo_arch.verify({"ok": mac_program()}, "macos", "aarch64")
        with self.assertRaisesRegex(PackageError, "intel: built for x86_64"):
            demo_arch.verify({"intel": mac_program(arch=0x01000007)}, "macos", "aarch64")
        with self.assertRaises(PackageError):
            demo_arch.verify({"short": mac_program()[:6]}, "macos", "aarch64")
