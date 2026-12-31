"""Fail-closed checks for the alpha registry rehearsal."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools.release import registry_downloads as downloads, registry_mirror as mirror, registry_native as reg


class RegistryTests(unittest.TestCase):
    def test_cargo_index(self):
        self.assertEqual([mirror.index_path(s).as_posix() for s in ("x", "xy", "abc", "divui")],
                         ["1/x", "2/xy", "3/a/abc", "di/vu/divui"])
        line = b'{"vers":"1.2","cksum":"a"}'
        data = b"header\0" + line + b"\0"
        self.assertEqual(mirror.record(data, "1.2", "a"), line + b"\n")
        for version, digest in [("1.3", "a"), ("1.2", "b")]:
            with self.assertRaises(ValueError):
                mirror.record(data, version, digest)

    def test_lock_requires_a_matching_archive_for_every_target(self):
        with tempfile.TemporaryDirectory() as d:
            runs = []
            for host, (system, _) in reg.TARGETS.items():
                runtime = {"windows": "msvc", "linux": "glibc", "macos": "macos"}[system]
                meta = {"target": host, "rust_skia": reg.REVISION, "skia_bindings": reg.crates.SKIA,
                        "crate_sha256": reg.crates.BINDINGS_SHA256, "features": ["pdf"],
                        "gn_args": reg.native.gn_args(host), "key": f"{reg.REVISION[:20]}-{host}-pdf",
                        "compiler": "clang", runtime: "1.0"}
                path = Path(d) / reg.native.archive_name(meta)
                path.write_bytes(b"test")
                runs.append((path, meta))
            base = "https://div.build/downloads"
            targets = set(reg.TARGETS)
            lock = reg.lock_data(runs, base, targets)
            self.assertEqual(len(lock["archives"]), 5)
            self.assertEqual(lock["skia_bindings"], reg.crates.SKIA)
            self.assertNotIn("github.com", json.dumps(lock))
            for invalid in (runs[:-1], runs + [runs[0]]):
                with self.assertRaises(ValueError):
                    reg.lock_data(invalid, base, targets)
            for key in ("rust_skia", "crate_sha256", "gn_args", "skia_bindings"):
                bad = (runs[0][0], {**runs[0][1], key: "wrong"})
                with self.assertRaises(ValueError):
                    reg.lock_data([bad, *runs[1:]], base, targets)

    def test_download_lock_requires_matching_native_runs_and_all_three_templates(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            rows = []
            for host, (system, _) in reg.TARGETS.items():
                runtime = {"windows": "msvc", "linux": "glibc", "macos": "macos"}[system]
                meta = {"target": host, "rust_skia": reg.REVISION, "skia_bindings": reg.crates.SKIA,
                        "crate_sha256": reg.crates.BINDINGS_SHA256, "features": ["pdf"],
                        "gn_args": reg.native.gn_args(host), "key": f"{reg.REVISION[:20]}-{host}-pdf",
                        "compiler": "clang", "div": "a" * 40, runtime: "1.0"}
                path = root / reg.native.archive_name(meta)
                path.write_bytes(host.encode())
                rows.append((path, meta))
                report = dict(target=host, commit=meta["div"], downloads=1, installs=2,
                              sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                              frames={t: {"sha256": "a" * 64} for t in reg.native.TEMPLATES})
                check = root / f"{host}.json"
                check.write_text(json.dumps(report), encoding="utf-8")
            with patch.object(reg.native, "read_run", return_value=rows):
                downloads.assemble(root, root, None, root / "accepted")
                lock = json.loads((root / "accepted/skia-archives.lock").read_bytes())
                self.assertEqual(len(lock["archives"]), 5)
                self.assertTrue(all(a["url"].startswith("https://div.build/downloads/") for a in lock["archives"]))
                for invalid in [dict(frames={}), dict(downloads=0), dict(installs=1),
                                dict(sha256="0" * 64), dict(commit="wrong")]:
                    check.write_text(json.dumps({**report, **invalid}), encoding="utf-8")
                    with self.assertRaises(ValueError):
                        downloads.assemble(root, root, None, root / "invalid")
                    self.assertFalse((root / "invalid").exists())

    def test_registry_path_and_options(self):
        self.assertEqual(reg.native.longest_header("    /cache/skia-bindings-0.97.2/skia/long.h"), "long.h")
        self.assertEqual(reg.native.gn_args("aarch64-apple-darwin"), reg.native.gn_args("aarch64-unknown-linux-gnu"))
        with self.assertRaises(reg.native.ArchiveError):
            reg.native.archive_name({"target": "aarch64-apple-darwin", "rust_skia": reg.REVISION,
                                     "skia_bindings": reg.crates.SKIA, "key": "../wrong"})
