"""Checks for native CLI candidates."""
import struct
import unittest

from tools.release import package_cli as cli
from tools.release.demo_programs import PackageError


class CliTests(unittest.TestCase):
    def test_the_workflow_builds_each_host_once(self):
        workflow = (cli.ROOT / ".github/workflows/cli-candidates.yml").read_text(encoding="utf-8")
        hosts = [line.strip().removeprefix("host: ") for line in workflow.splitlines()
                 if line.strip().startswith("host: ")]
        self.assertCountEqual(hosts, cli.TARGETS)
        self.assertEqual(len(hosts), 5)

    def test_rejects_x64_executables_in_arm_downloads(self):
        elf = bytearray(64)
        elf[:6] = b"\x7fELF\x02\x01"
        struct.pack_into("<H", elf, 18, 62)
        cli.verify_binary(elf, "x86_64-unknown-linux-gnu")
        with self.assertRaises(PackageError):
            cli.verify_binary(elf, "aarch64-unknown-linux-gnu")
        pe = bytearray(256)
        pe[:2] = b"MZ"
        struct.pack_into("<I", pe, 0x3C, 128)
        struct.pack_into("<4sH", pe, 128, b"PE\0\0", 0x8664)
        cli.verify_binary(pe, "x86_64-pc-windows-msvc")
        with self.assertRaises(PackageError):
            cli.verify_binary(pe, "aarch64-pc-windows-msvc")

    def test_macos_requires_an_arm64_executable(self):
        target = "aarch64-apple-darwin"
        header = struct.pack("<II4xI16x", 0xFEEDFACF, 0x0100000C, 2)
        cli.verify_binary(header, target)
        for invalid in (header[:16], struct.pack("<II4xI16x", 0xFEEDFACF, 0x01000007, 2),
                        struct.pack("<II4xI16x", 0xFEEDFACF, 0x0100000C, 6)):
            with self.assertRaises(ValueError):
                cli.verify_binary(invalid, target)
