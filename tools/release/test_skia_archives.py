"""Tests of the finished Skia archives: what is packed, and which lock comes of it."""

import contextlib
import io
import json
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.release import skia_archives as archives

LINUX = "x86_64-unknown-linux-gnu"
WINDOWS = "x86_64-pc-windows-msvc"
LINUX_ARM = "aarch64-unknown-linux-gnu"
WINDOWS_ARM = "aarch64-pc-windows-msvc"
MACOS = "aarch64-apple-darwin"
LIBRARIES = {LINUX: "lib{}.a", WINDOWS: "{}.lib", LINUX_ARM: "lib{}.a", WINDOWS_ARM: "{}.lib", MACOS: "lib{}.a"}
NEEDS = {LINUX: {"glibc": "2.39"}, LINUX_ARM: {"glibc": "2.39"}, WINDOWS: {"msvc": "14.44"}, WINDOWS_ARM: {"msvc": "14.44"},
         MACOS: {"macos": "11.0"}}
OPTIONS = 'extra_cflags += [ "-USK_ENABLE_AVX512_OPTS", "-msse3", "-O2" ]'


class ArchiveTest(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def about(self, target: str, **more: str) -> dict:
        return {"target": target, "rust_skia": archives.rust_skia(), "features": ["pdf"],
                "gn_args": archives.gn_args(target), "compiler": "clang version 18",
                **NEEDS[target], **more}

    def compiled(self, target: str, *more: str) -> Path:
        skia = self.folder / f"skia-{target}-{len(more)}"
        skia.mkdir(exist_ok=True)
        for name in ("skia", "skia-bindings", "zlib", *more):
            (skia / LIBRARIES[target].format(name)).write_text(name, encoding="utf-8")
        for name in ("bindings.rs", "build.ninja"):
            (skia / name).write_text(name, encoding="utf-8")
        return skia

    def run_of_all(self) -> Path:
        out = self.folder / "artifacts"
        for target in LIBRARIES:
            archives.pack(self.compiled(target), "MIT License", self.about(target), out / target)
        return out

    def test_an_archive_has_the_libraries_and_their_licences(self) -> None:
        skia = self.compiled(LINUX)
        first = archives.pack(skia, "The licence of rust-skia", self.about(LINUX), self.folder / "a")
        with tarfile.open(first) as tar:
            names = [member.name for member in tar]
            notices = tar.extractfile(f"skia-binaries/{archives.NOTICES}").read().decode()
        self.assertEqual(names, [f"skia-binaries/{name}" for name in
                                 ("THIRD-PARTY-NOTICES.txt", "bindings.rs", "libskia-bindings.a", "libskia.a", "libzlib.a")])
        for text in ("The licence of rust-skia", "zlib", "Skia", "Copyright"):
            self.assertIn(text, notices)
        self.assertNotIn("These programs contain", notices)
        self.assertNotIn("LICENCE TEXT IS MISSING", notices)
        again = archives.pack(skia, "The licence of rust-skia", self.about(LINUX), self.folder / "b")
        self.assertEqual(first.read_bytes(), again.read_bytes())

    def test_what_has_no_licence_text_or_is_not_divs_skia_is_not_packed(self) -> None:
        about = self.about(LINUX)
        with self.assertRaisesRegex(archives.demo_notices.NoticeError, "libother.a"):
            archives.pack(self.compiled(LINUX, "other"), "", about, self.folder)
        with self.assertRaisesRegex(archives.ArchiveError, "ICU"):
            archives.pack(self.compiled(LINUX, "skparagraph", "icu"), "", about, self.folder)
        skia = self.compiled(LINUX)
        (skia / "bindings.rs").unlink()
        with self.assertRaisesRegex(archives.ArchiveError, "not the output"):
            archives.pack(skia, "", about, self.folder)

    def test_the_options_that_reached_the_compiler(self) -> None:
        command = "clang++ -DSKIA_IMPLEMENTATION=1 -O{0} -I../x -O{0} -USK_ENABLE_AVX512_OPTS -msse3 -O2 -c a.cpp\n"
        others = "clang -O0 -c zlib.c\nar rcs libskia.a a.o\n"
        self.assertEqual(archives.check_options(command.format(3) * 2 + others, OPTIONS, LINUX), 2)
        for wrong, why in (
            (command.format(3) + command.format(0), "-O0"),
            (command.format(3) + command.format(3).replace("-msse3 ", ""), "-msse3"),
            (command.format(3).replace("-O2 ", "") + " -O2 -O3", "-O3"),
            (others, "no compiler command"),
        ):
            with self.assertRaisesRegex(archives.ArchiveError, why):
                archives.check_options(wrong, OPTIONS, LINUX)

    def test_arm_skia_uses_the_platform_flags_without_sse3(self) -> None:
        for arm, x64 in ((LINUX_ARM, LINUX), (WINDOWS_ARM, WINDOWS)):
            expected = archives.gn_args(x64).replace('"-msse3", ', "")
            self.assertEqual(archives.gn_args(arm), expected)
            self.assertNotIn("-msse3", expected)
            key = archives.key_of(x64, archives.rust_skia())
            self.assertEqual(archives.key_of(arm, archives.rust_skia()), key.replace(x64, arm))
        command = "clang++ -DSKIA_IMPLEMENTATION=1 -O3 -USK_ENABLE_AVX512_OPTS -O2 -c a.cpp"
        options = OPTIONS.replace('"-msse3", ', "")
        self.assertEqual(archives.check_options(command, options, LINUX_ARM), 1)
        for bad in (command.replace("-O3", "-O0"), command + " -msse3"):
            with self.assertRaises(archives.ArchiveError):
                archives.check_options(bad, options, LINUX_ARM)

    def test_flags_follow_the_rust_host(self) -> None:
        for target in LIBRARIES:
            with mock.patch("subprocess.run") as rustc, contextlib.redirect_stdout(io.StringIO()) as result:
                rustc.return_value.stdout = f"rustc 1.94.1\r\nhost: {target}\r\n"
                self.assertEqual(archives.main(["flags"]), 0)
                self.assertEqual(result.getvalue().strip(), archives.gn_args(target))
        with mock.patch("subprocess.run") as rustc:
            rustc.return_value.stdout = "host: x86_64-apple-darwin\n"
            with self.assertRaises(archives.ArchiveError):
                archives.flags(None)

    def test_examples_use_the_desktop_features_that_templates_already_select(self) -> None:
        metadata = json.dumps({"packages": [{"id": "skia", "name": "skia-bindings", "manifest_path": "Cargo.toml"}],
                               "resolve": {"nodes": [{"id": "skia", "features": ["vulkan", "metal"]}]}})
        for target in LIBRARIES:
            with mock.patch.object(archives, "host", return_value=target), mock.patch("subprocess.run") as run:
                run.return_value.stdout = metadata
                features, _ = archives.skia_package(archives.ROOT, {})
                # The metadata name Metal on every system, and only a Mac has it.
                self.assertEqual(features, ["metal", "vulkan"] if target == archives.MACOS else ["vulkan"])
                command = run.call_args.args[0]
                self.assertEqual(command[command.index("--filter-platform") + 1], target)
                self.assertEqual(command[command.index("--features") + 1], archives.TARGETS[target])
                archives.skia_package(self.folder, {})
                self.assertNotIn("--features", run.call_args.args[0])

    def test_the_lock_has_what_the_files_are(self) -> None:
        run = self.run_of_all()
        lock = json.loads(archives.locked_run(run, "https://example.org/r"))
        self.assertEqual(lock["rust_skia"], archives.rust_skia())
        self.assertEqual([entry["target"] for entry in lock["archives"]], sorted(LIBRARIES))
        for entry in lock["archives"]:
            target = entry["target"]
            self.assertEqual({name: entry[name] for name in ("glibc", "msvc", "macos") if name in entry}, NEEDS[target])
            file = next((run / target).glob("*.gz"))
            self.assertEqual(entry["url"], f"https://example.org/r/{file.name}")
            self.assertEqual(entry["bytes"], file.stat().st_size)
            self.assertEqual(entry["sha256"], archives.skia_prebuilt.sha256_file(file))

    def test_an_arm_archive_cannot_use_x64_options_or_be_left_out(self) -> None:
        run = self.run_of_all()
        manifest = next((run / WINDOWS_ARM).glob("*.json"))
        changed = json.loads(manifest.read_text(encoding="utf-8"))
        changed["gn_args"] = archives.gn_args(WINDOWS)
        manifest.write_text(json.dumps(changed), encoding="utf-8")
        with self.assertRaisesRegex(archives.ArchiveError, "options"):
            archives.locked_run(run, "https://example.org")
        manifest.unlink()
        with self.assertRaisesRegex(archives.ArchiveError, "needed are"):
            archives.locked_run(run, "https://example.org")

    def test_a_run_that_is_not_whole_gives_no_lock(self) -> None:
        run = self.run_of_all()
        linux = next((run / LINUX).glob("*.gz"))
        whole = linux.read_bytes()
        # Another file under the same name.
        about = self.about(LINUX)
        other = archives.pack(self.compiled(LINUX, "png"), "MIT License", about, self.folder / "other")
        linux.write_bytes(other.read_bytes())
        with self.assertRaisesRegex(archives.ArchiveError, "does not hold the files"):
            archives.locked_run(run, "https://example.org")
        linux.write_bytes(whole)
        archives.locked_run(run, "https://example.org")
        # The archive for one system is missing.
        manifest = linux.with_name(linux.name + ".json")
        text = manifest.read_text(encoding="utf-8")
        manifest.unlink()
        with self.assertRaisesRegex(archives.ArchiveError, "needed are"):
            archives.locked_run(run, "https://example.org")
        # It is of another Skia.
        changed = json.loads(text)
        changed["rust_skia"] = "b" * 40
        manifest.write_text(json.dumps(changed), encoding="utf-8")
        with self.assertRaisesRegex(archives.ArchiveError, "not the name of the archive"):
            archives.locked_run(run, "https://example.org")

    def test_a_file_outside_the_folder_is_refused(self) -> None:
        run = self.run_of_all()
        linux = next((run / LINUX).glob("*.gz"))
        with tarfile.open(linux, "w:gz") as tar:
            info = tarfile.TarInfo("skia-binaries/../../elsewhere")
            tar.addfile(info)
        with self.assertRaisesRegex(archives.ArchiveError, "something else"):
            archives.read_run(run)

    def test_a_lock_without_hashes_asks_for_the_same_skia(self) -> None:
        path = self.folder / "lock"
        path.write_text(archives.LOCK.read_text(encoding="utf-8"), encoding="utf-8")
        self.assertEqual(archives.main(["unlock", "--number", "7", "--lock", str(path)]), 0)
        lock, committed = json.loads(path.read_text(encoding="utf-8")), json.loads(archives.LOCK.read_text(encoding="utf-8"))
        self.assertEqual(lock["rust_skia"], committed["rust_skia"])
        self.assertEqual([row["target"] for row in lock["archives"]], sorted(LIBRARIES))
        for entry, now in zip(lock["archives"], committed["archives"], strict=True):
            self.assertIsNone(entry["sha256"])
            self.assertIn(f"/{archives.release_tag(lock['rust_skia'], 7)}/", entry["url"])
            for name in ("target", "features", "gn_args_sha256"):
                self.assertEqual(entry[name], now[name])
            self.assertEqual(entry["url"].rsplit("/", 1)[1], now["url"].rsplit("/", 1)[1])

    def test_the_longest_header_is_found_in_ninjas_words(self) -> None:
        deps = ("obj/a.obj: #deps 3, deps mtime 1 (VALID)\n"
                "    ../../../.cargo/git/checkouts/r/a31b86b/skia-bindings/skia/src/a.h\n"
                "    C:\\c\\r\\a31b86b\\skia-bindings\\skia\\one\\two\\b.h\n"
                "    /usr/include/a-long-name-that-does-not-count/and/more/of/it.h\n\n")
        self.assertEqual(archives.longest_header(deps), "one/two/b.h")


if __name__ == "__main__":
    unittest.main()
