"""Failure cases for the Rust distribution audit."""
from __future__ import annotations

from io import BytesIO
from pathlib import Path
import tarfile
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from tools.release import verify_crates as crates


VERSION = "0.1.0-alpha.1"


class CrateTests(unittest.TestCase):
    def manifest(self, **more):
        return {"package": {"name": "divui", "version": VERSION, "license": "Apache-2.0"},
                "lib": {"name": "div"}, **more}

    def test_release_keeps_shared_settings_and_drops_all_overrides(self):
        text = (crates.ROOT / "Cargo.toml").read_text(encoding="utf-8")
        original = tomllib.loads(text)
        staged = tomllib.loads(crates.registry_manifest(text))
        self.assertEqual(set(staged), set(original) - {"patch"})
        self.assertEqual(staged.get("profile"), original.get("profile"))
        workspace = staged["workspace"]
        self.assertEqual(workspace["package"], original["workspace"]["package"])
        self.assertEqual(workspace["dependencies"]["skia-safe"], "=" + crates.SKIA)
        self.assertEqual(workspace["members"], ["crates/" + name for name in crates.ORDER])
        self.assertIn("tests/fidelity/pixel-compare", crates.registry_manifest(text, comparison=True))
        with self.assertRaises(ValueError):
            crates.registry_manifest(text + "\n[profile.release]\nlto = true\n")

    def test_profiles_survive_both_exports_but_unknown_tables_do_not(self):
        text = (crates.ROOT / "Cargo.toml").read_text(encoding="utf-8")
        marker = "[patch.crates-io]"
        extra = '[profile.release.package.divui]\nopt-level = 2\n'
        for comparison in (False, True):
            source = text.replace(marker, extra + marker)
            result = crates.registry_manifest(source, comparison=comparison)
            self.assertEqual(tomllib.loads(result)["profile"], tomllib.loads(source)["profile"])
            with self.assertRaisesRegex(ValueError, "unexpected changes"):
                crates.registry_manifest(text.replace(marker, "[unknown]\n" + marker), comparison=comparison)

    def test_unqualified_native_dependency_is_rejected(self):
        m = self.manifest(dependencies={"skia-safe": {"version": "0.94"}})
        self.assertTrue(crates.manifest_problems("divui", VERSION, m))
        dep = {"name": "skia-bindings", "version": crates.SKIA, "source": crates.INDEX,
               "checksum": "a" * 64}
        lock = {"package": [{"name": "divui", "version": VERSION}, dep]}
        self.assertTrue(crates.lock_problems("divui", VERSION, lock))
        dep["checksum"] = crates.BINDINGS_SHA256
        self.assertEqual(crates.lock_problems("divui", VERSION, lock), [])

    def test_name_and_publication(self):
        m = self.manifest()
        self.assertEqual(crates.manifest_problems("divui", VERSION, m), [])
        m["package"]["publish"] = []
        m["lib"]["name"] = "divui"
        self.assertEqual(len(crates.manifest_problems("divui", VERSION, m)), 2)

    def test_every_kind_of_internal_edge_must_be_pinned_and_in_order(self):
        for section in ("dependencies", "build-dependencies", "dev-dependencies"):
            with self.subTest(section=section):
                spec = {"package": "div-engine", "version": "=" + VERSION, "optional": True}
                m = self.manifest(target={"cfg(windows)": {section: {"engine": spec}}})
                self.assertEqual(crates.manifest_problems("divui", VERSION, m), [])
                spec.update(package="div-components", version=VERSION, git="file:///unused")
                self.assertEqual(len(crates.manifest_problems("divui", VERSION, m)), 3)

    def test_the_lock_has_no_git_or_unpublished_dependencies(self):
        root = {"name": "divui", "version": VERSION}
        dep = {"name": "div-engine", "version": VERSION, "source": crates.INDEX, "checksum": "c" * 64}
        lock = {"package": [root, dep]}
        self.assertEqual(crates.lock_problems("divui", VERSION, lock), [])
        dep["source"] = "git+file:///unused"
        self.assertTrue(crates.lock_problems("divui", VERSION, lock))
        del dep["source"]
        self.assertTrue(crates.lock_problems("divui", VERSION, lock))

    def test_checks_the_compressed_file_and_embedded_notices(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / "divui.crate"
            (root / "LICENSE").write_bytes(b"license")
            (root / "NOTICE").write_bytes(b"current")
            files = {
                "Cargo.toml": f'[package]\nname = "divui"\nlicense = "Apache-2.0"\nversion = "{VERSION}"\n[lib]\nname="div"\n',
                "Cargo.lock": f'[[package]]\nname="divui"\nversion="{VERSION}"\n',
                "LICENSE": "license", "NOTICE": "old",
            }
            with tarfile.open(archive, "w:gz") as packed:
                for name, body in files.items():
                    info = tarfile.TarInfo(f"divui-{VERSION}/{name}")
                    info.size = len(body.encode())
                    packed.addfile(info, BytesIO(body.encode()))
            with patch.object(crates, "LIMIT", archive.stat().st_size - 1):
                errors = crates.inspect(archive, "divui", VERSION, root)
                self.assertEqual(len(errors), 2)
                self.assertIn("NOTICE", errors[1])
            (root / "NOTICE").write_bytes(b"old")
            self.assertEqual(crates.inspect(archive, "divui", VERSION, root), [])
