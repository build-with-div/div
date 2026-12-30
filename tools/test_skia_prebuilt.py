"""Tests for the archive handling of tools/skia_prebuilt.py's `cargo` command."""

from __future__ import annotations

import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from tools import skia_prebuilt

KEY = "a31b86ba3b767344d39a-x86_64-pc-windows-msvc-jpegd-jpege-pdf-textlayout"


def write_skia(skia_dir: Path, seed: bytes) -> None:
    skia_dir.mkdir(parents=True)
    for name in ("skia.lib", "skparagraph.lib", "icudtl.dat", "bindings.rs"):
        (skia_dir / name).write_bytes(seed + name.encode())


def write_run(target: Path, unit: str, log: str, seed: bytes) -> Path:
    build = target / "debug" / "build" / f"skia-bindings-{unit}"
    write_skia(build / "out" / "skia", seed)
    (build / "output").write_text(log, encoding="utf-8")
    return build / "out" / "skia"


class SkiaPrebuiltTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_archives_live_in_the_census_locks_shared_out(self) -> None:
        # The same rule as the census lock, so every clone finds one store.
        with mock.patch.dict(os.environ, {"DIV_SHARED_OUT": str(self.root / "shared")}):
            self.assertEqual(skia_prebuilt.main_checkout_out(), self.root / "shared")
        with mock.patch.dict(os.environ):
            os.environ.pop("DIV_SHARED_OUT", None)
            self.assertEqual(
                skia_prebuilt.main_checkout_out(),
                skia_prebuilt.shared_out(skia_prebuilt.REPO),
            )

    def test_target_dir_follows_cargo(self) -> None:
        env = {"CARGO_TARGET_DIR": "from-env"}
        self.assertEqual(skia_prebuilt.target_dir(["build", "--target-dir", "t"], env), Path("t"))
        self.assertEqual(skia_prebuilt.target_dir(["build", "--target-dir=u"], env), Path("u"))
        self.assertEqual(skia_prebuilt.target_dir(["build"], env), Path("from-env"))
        self.assertEqual(
            skia_prebuilt.target_dir(["build"], {}), skia_prebuilt.WORKSPACE / "target"
        )

    def test_runs_since_finds_profile_and_triple_layouts(self) -> None:
        target = self.root / "target"
        write_run(target, "old", "built", b"a")
        old = target / "debug" / "build" / "skia-bindings-old" / "output"
        os.utime(old, (time.time() - 60, time.time() - 60))
        since = time.time() - 1
        write_run(target, "new", "built", b"b")
        triple = target / "x86_64-pc-windows-msvc" / "release" / "build" / "skia-bindings-t"
        write_skia(triple / "out" / "skia", b"c")
        (triple / "output").write_text("built", encoding="utf-8")
        found = sorted(path.parent.parent.name for path, _ in skia_prebuilt.skia_runs_since(target, since))
        self.assertEqual(found, ["skia-bindings-new", "skia-bindings-t"])

    def test_runs_since_pairs_new_cargo_logs_with_their_own_outputs(self) -> None:
        target = self.root / "target"
        runs = []
        for prefix in ("debug", "aarch64-pc-windows-msvc/release"):
            unit = target / prefix / "build/skia-bindings/hash"
            write_skia(unit / "out/skia", b"built")
            (unit / "run").mkdir()
            (unit / "run/stdout").write_text(prefix, encoding="utf-8")
            (unit.parent / "no-log/out/skia").mkdir(parents=True)
            runs.append((unit / "out/skia", prefix))
        self.assertCountEqual(skia_prebuilt.skia_runs_since(target, 0), runs)
        self.assertEqual(skia_prebuilt.skia_runs_since(target, time.time() + 60), [])

    def test_only_a_build_with_icu_needs_icu_data(self) -> None:
        names = lambda skia_dir: sorted(path.name for path in skia_prebuilt.packed_files(skia_dir))
        source = self.root / "source" / "skia"
        write_skia(source, b"built")
        self.assertEqual(names(source), ["bindings.rs", "icudtl.dat", "skia.lib", "skparagraph.lib"])
        (source / "icudtl.dat").unlink()
        with self.assertRaises(SystemExit):
            names(source)
        (source / "skparagraph.lib").unlink()
        self.assertEqual(names(source), ["bindings.rs", "skia.lib"])

    def test_installed_archive_must_equal_its_source_build(self) -> None:
        source = self.root / "source" / "skia"
        write_skia(source, b"built")
        cache = self.root / "cache"
        archive = skia_prebuilt.write_archive(cache, "0.94.0", KEY, {}, ["build"], source)
        log = (
            f"TRYING TO DOWNLOAD AND INSTALL SKIA BINARIES: 0.94.0/{KEY}\n"
            f"  FROM: file://{archive.as_posix()}\n{skia_prebuilt.INSTALLED}\n"
        )
        same = write_run(self.root / "target", "same", log, b"built")
        skia_prebuilt.verify_installed(same, log)

        changed = write_run(self.root / "target", "changed", log, b"built")
        (changed / "skia.lib").write_bytes(b"other bytes")
        with self.assertRaises(SystemExit):
            skia_prebuilt.verify_installed(changed, log)



GN_ARGS = 'extra_cflags += [ "-msse3" ]'
# vcvars writes VCToolsInstallDir with a trailing backslash.
TOOLSET = r"C:\Program Files\Microsoft Visual Studio\18\Enterprise\VC\Tools\MSVC\14.44.35207" + "\\"


class PinMsvcToolsetTest(unittest.TestCase):
    def test_no_pin_leaves_the_environment(self) -> None:
        env = {"SKIA_GN_ARGS": GN_ARGS}
        self.assertEqual(skia_prebuilt.pin_msvc_toolset(env), env)

    def test_pinned_toolset_reaches_skia_and_the_inputs(self) -> None:
        env = {"SKIA_GN_ARGS": GN_ARGS, "VCToolsInstallDir": TOOLSET, "VCToolsVersion": "14.44.35207"}
        pinned = skia_prebuilt.pin_msvc_toolset(env)
        self.assertEqual(pinned["SKIA_GN_ARGS"], GN_ARGS + ' win_toolchain_version="14.44.35207"')
        self.assertNotEqual(
            skia_prebuilt.inputs_id(dict(pinned, rust_skia_rev="0" * 40)),
            skia_prebuilt.inputs_id(dict(env, rust_skia_rev="0" * 40)),
        )

    def test_windows_upper_case_names_pin_too(self) -> None:
        env = {"SKIA_GN_ARGS": GN_ARGS, "VCTOOLSINSTALLDIR": TOOLSET, "VCTOOLSVERSION": "14.44.35207"}
        self.assertTrue(
            skia_prebuilt.pin_msvc_toolset(env)["SKIA_GN_ARGS"].endswith('win_toolchain_version="14.44.35207"')
        )

    def test_matching_gn_pin_is_kept(self) -> None:
        gn_args = GN_ARGS + ' win_toolchain_version = "14.44.35207"'
        env = {"SKIA_GN_ARGS": gn_args, "VCToolsInstallDir": TOOLSET}
        self.assertEqual(skia_prebuilt.pin_msvc_toolset(env)["SKIA_GN_ARGS"], gn_args)

    def test_disagreeing_pins_fail(self) -> None:
        for env in (
            {"SKIA_GN_ARGS": GN_ARGS, "VCToolsInstallDir": TOOLSET, "VCToolsVersion": "14.52.37025"},
            {"SKIA_GN_ARGS": GN_ARGS + ' win_toolchain_version="14.52.37025"', "VCToolsInstallDir": TOOLSET},
        ):
            with self.subTest(env=env), self.assertRaises(SystemExit):
                skia_prebuilt.pin_msvc_toolset(env)


if __name__ == "__main__":
    unittest.main()
