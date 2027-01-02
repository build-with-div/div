"""Tests of the install check: what it reads from the guide, and what it refuses."""

import json
import struct
import tempfile
import tomllib
import unittest
import zlib
from pathlib import Path

from tools.framework import check_cli_template
from tools.framework import check_install_flow as flow
from tools.release.test_demo_arch import arm_program
from tools.release.test_package_demos import linux_program, mac_program, windows_program

COMMIT = "0123456789abcdef0123456789abcdef01234567"


def png(width: int, height: int, raw: bytes, color: int = 6) -> bytes:
    def chunk(kind: bytes, body: bytes) -> bytes:
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", width, height, 8, color, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


class GuideTest(unittest.TestCase):
    def setUp(self) -> None:
        self.guide = flow.GUIDE.read_text(encoding="utf-8")

    def test_an_emulated_or_mislabeled_app_cannot_pass_the_native_install(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for system, x64 in (("linux", linux_program()), ("windows", windows_program())):
                program = Path(temporary) / f"app-0.1-{system}-aarch64" / "app"
                program.parent.mkdir()
                program.write_bytes(arm_program(system))
                flow.check_app(program, system, "aarch64")
                with self.assertRaisesRegex(SystemExit, "unexpected output folder"):
                    flow.check_app(program, system, "x86_64")
                program.write_bytes(x64)
                with self.assertRaisesRegex(SystemExit, "built for x86_64"):
                    flow.check_app(program, system, "aarch64")

    def test_a_mac_app_is_in_a_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            program = Path(temporary) / "app-0.1-macos-aarch64/My App.app/Contents/MacOS/app"
            program.parent.mkdir(parents=True)
            program.write_bytes(mac_program())
            flow.check_app(program, "macos", "aarch64")
            self.assertEqual(flow.app_folder(program, "macos").name, "app-0.1-macos-aarch64")
            program.write_bytes(mac_program(arch=0x01000007))
            with self.assertRaisesRegex(SystemExit, "built for x86_64"):
                flow.check_app(program, "macos", "aarch64")

    def test_the_guide_has_every_command_the_check_runs(self) -> None:
        self.assertEqual(
            flow.install_command(self.guide, COMMIT, Path("there")),
            ["cargo", "install", "--locked", "--git", "https://github.com/build-with-div/div", "--rev", COMMIT, "--root", "there", "div-cli"],
        )
        self.assertEqual(flow.the_command(self.guide, "div", "new"), ["div", "new", "my-app"])
        flow.the_command(self.guide, "div", "doctor")
        flow.the_command(self.guide, "div", "build")

    def test_the_guide_installs_the_release_of_this_version(self) -> None:
        words = flow.the_command(self.guide, "cargo", "install")
        version = tomllib.loads((flow.REPO / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]
        self.assertEqual(words, ["cargo", "install", "--locked", "--version", f"={version}", "div-cli"])
        for name in ("README.md", "site/src/content/docs/docs/services/cli.mdx"):
            self.assertIn(" ".join(words) + "\n", (flow.REPO / name).read_text(encoding="utf-8"), name)
        project = (flow.REPO / "site/src/lib/project.mjs").read_text(encoding="utf-8")
        self.assertIn(f"export const version = '{version}';", project)

    def test_the_packages_of_the_guide(self) -> None:
        packages = flow.linux_packages(self.guide, compiles=False)
        self.assertIn("libxkbcommon-dev", packages)
        self.assertFalse([name for name in packages if name.startswith("-")])
        self.assertFalse({"ninja-build", "clang", "python3"} & set(packages))
        more = flow.linux_packages(self.guide, compiles=True)
        self.assertEqual(more[: len(packages)], packages)
        self.assertEqual(more[len(packages) :], ["clang", "libclang-dev", "ninja-build", "python3"])

    def test_the_lock_file_says_whether_skia_is_compiled(self) -> None:
        def lock(digest) -> str:
            return json.dumps({"archives": [{"target": "x86_64-unknown-linux-gnu", "sha256": digest}]})

        self.assertTrue(flow.finished_skia(lock("0" * 64), "Linux", "x86_64"))
        self.assertFalse(flow.finished_skia(lock(None), "Linux", "x86_64"))
        self.assertFalse(flow.finished_skia(lock("0" * 64), "Windows", "x86_64"))
        self.assertFalse(flow.finished_skia(lock("0" * 64), "Linux", "aarch64"))
        self.assertTrue(flow.finished_skia(lock("0" * 64).replace("x86_64", "aarch64"), "Linux", "aarch64"))
        self.assertTrue(flow.finished_skia(lock("0" * 64).replace("x86_64-unknown-linux-gnu", "aarch64-apple-darwin"), "macos", "aarch64"))
        for system in ("Linux", "macos"):
            flow.finished_skia(flow.LOCK.read_text(encoding="utf-8"), system)
        self.assertTrue(flow.uses_finished_skia("[env]\nFORCE_SKIA_BINARIES_DOWNLOAD = '1'\n"))
        registry = "SKIA_BINARIES_URL = 'file://../../../../div-skia/abc/skia-binaries-{key}.tar.gz'\n"
        self.assertTrue(flow.uses_finished_skia("[env]\n" + registry))
        with self.assertRaises(SystemExit):
            flow.uses_finished_skia("[env]\nFORCE_SKIA_BUILD = '1'\n" + registry)
        self.assertFalse(flow.uses_finished_skia("[env]\nFORCE_SKIA_BUILD = '1'\n"))
        with self.assertRaisesRegex(SystemExit, "no single way"):
            flow.uses_finished_skia("[env]\n")

    def test_a_guide_without_a_command_or_with_two_is_refused(self) -> None:
        with self.assertRaisesRegex(SystemExit, "0 commands `div doctor`"):
            flow.the_command("```sh\ndiv dev\n```\n", "div", "doctor")
        with self.assertRaisesRegex(SystemExit, "2 commands `div new`"):
            flow.the_command("```sh\ndiv new a\ndiv new b\n```\n", "div", "new")
        with self.assertRaisesRegex(SystemExit, "unexpected command"):
            flow.install_command("```sh\ncargo install --git https://example.org/div div-cli\n```\n", COMMIT, Path("there"))
        with self.assertRaisesRegex(SystemExit, "not package names"):
            flow.linux_packages(f"```sh\nsudo apt install clang '$(id)'\n```\n{flow.SOURCE_SECTION}\n", compiles=False)
        with self.assertRaisesRegex(SystemExit, "no section"):
            flow.linux_packages("```sh\nsudo apt install clang\n```\n", compiles=False)


class TemplateTest(unittest.TestCase):
    def test_every_template_can_ask_for_a_skia_from_source(self) -> None:
        templates = sorted((flow.REPO / "crates/div-cli/templates").glob("*/Cargo.toml.tmpl"))
        self.assertEqual(len(templates), 3)
        for template in templates:
            manifest = check_cli_template.from_source(template.read_text(encoding="utf-8"))
            self.assertEqual(manifest.count("[package.metadata.div]\n"), 1, template)
            self.assertIn('\n[package.metadata.div]\nskia = "source"\n', manifest, template)


class PinTest(unittest.TestCase):
    def test_the_commits_of_the_framework(self) -> None:
        line = 'divui = { git = "https://github.com/build-with-div/div", %s, features = ["desktop"] }\nserde = "1"\n'
        self.assertEqual(flow.pinned_commits(line % f'rev = "{COMMIT}"'), {COMMIT})
        self.assertEqual(flow.pinned_commits(line % 'branch = "main"'), {"no commit"})
        with self.assertRaisesRegex(SystemExit, "does not name"):
            flow.pinned_commits('serde = "1"\n')


class PictureTest(unittest.TestCase):
    # Two rows of two pixels: red and green above blue and white.
    ROWS = [bytes([255, 0, 0, 255, 0, 255, 0, 255]), bytes([0, 0, 255, 255, 255, 255, 255, 255])]

    def test_the_program_is_named_after_the_package(self) -> None:
        manifest = '[package]\nname = "my_app"\nversion = "0.1.0"\n\n[package.metadata.div]\nname = "my-app"\n'
        self.assertEqual(flow.program_name(manifest), "my_app")
        with self.assertRaises(SystemExit):
            flow.program_name('[package]\nversion = "0.1.0"\n\n[package.metadata.div]\nname = "my-app"\n')

    def test_every_row_filter_gives_the_same_pixels(self) -> None:
        def filtered(method: int) -> bytes:
            out, above = b"", bytes(8)
            for row in self.ROWS:
                out += bytes([method])
                for index, value in enumerate(row):
                    left, corner = (row[index - 4], above[index - 4]) if index >= 4 else (0, 0)
                    up = above[index]
                    estimate = left + up - corner
                    nearest = sorted([left, up, corner], key=lambda sample: abs(estimate - sample))[0]
                    guess = [0, left, up, (left + up) // 2, nearest][method]
                    out += bytes([(value - guess) % 256])
                above = row
            return out

        for method in range(5):
            with self.subTest(method):
                self.assertEqual(flow.png_pixels(png(2, 2, filtered(method))), (2, 2, 4, b"".join(self.ROWS)))
        self.assertEqual(flow.check_picture(png(2, 2, filtered(4))), {"width": 2, "height": 2, "colors": 4})

    def test_a_blank_or_damaged_picture_is_an_error(self) -> None:
        with self.assertRaisesRegex(ValueError, "blank"):
            flow.check_picture(png(2, 2, (b"\0" + b"\xff" * 8) * 2))
        good = png(2, 2, b"\0" + self.ROWS[0] + b"\0" + self.ROWS[1])
        for data, message in ((good[:-12], "cut off"), (good[:50] + b"\x01" + good[51:], "damaged"), (b"GIF89a", "not a PNG"),
                              (png(2, 3, b"\0" + self.ROWS[0] + b"\0" + self.ROWS[1]), "cut off")):
            with self.subTest(message), self.assertRaisesRegex(ValueError, message):
                flow.check_picture(data)


if __name__ == "__main__":
    unittest.main()
