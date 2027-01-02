"""Native demo targets, checked against the PE, ELF or Mach-O file before packaging."""

import struct

from tools.release.demo_programs import PackageError


def architecture(program: bytes, system: str) -> str:
    """Read the PE Machine, ELF e_machine or Mach-O cputype field of a little-endian 64-bit program."""
    try:
        if system == "windows" and program[:2] == b"MZ":
            header, = struct.unpack_from("<I", program, 0x3C)
            if program[header:header + 4] == b"PE\0\0":
                machine, = struct.unpack_from("<H", program, header + 4)
                return {0x8664: "x86_64", 0xAA64: "aarch64"}[machine]
        if system == "linux" and program[:6] == b"\x7fELF\x02\x01":
            machine, = struct.unpack_from("<H", program, 18)
            return {62: "x86_64", 183: "aarch64"}[machine]
        if system == "macos" and program[:4] == b"\xcf\xfa\xed\xfe":
            machine, = struct.unpack_from("<I", program, 4)
            return {0x01000007: "x86_64", 0x0100000C: "aarch64"}[machine]
    except (struct.error, KeyError):
        pass
    raise PackageError(f"unrecognized {system} program architecture")


def verify(programs: dict[str, bytes], system: str, arch: str) -> None:
    """Reject mixed archives even when making a test package."""
    for name, data in programs.items():
        actual = architecture(data, system)
        if actual != arch:
            raise PackageError(f"{name}: built for {actual}, expected {arch}")
