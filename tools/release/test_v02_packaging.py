from __future__ import annotations

import hashlib
import importlib.util
import json
import shutil
import tarfile
import tempfile
import tomllib
import unittest
from pathlib import Path

from tools.release import generate_v02_contract


MODULE_PATH = Path(__file__).with_name("build_v02_linux.py")
SPEC = importlib.util.spec_from_file_location("build_v02_linux", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
release = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(release)


# The required backports: name, version and directory under vendor/.
BACKPORTS = (("zbus_xml", "5.1.0", "zbus_xml-v5_1"), ("zbus", "5.13.0", "zbus-v5"))


class V02PackagingTests(unittest.TestCase):
    def backport_metadata(self, source: Path) -> dict:
        """The metadata of the backports beside `source`, that of zbus_xml first."""
        return {"packages": [{
            "name": name, "version": version, "source": None,
            "license": "MIT", "manifest_path": str(source.parent / directory / "Cargo.toml"),
        } for name, version, directory in BACKPORTS]}

    def test_backport_sdk_source_license_identity_and_example_root_patch(self) -> None:
        metadata = self.backport_metadata(release.RUST / "vendor/zbus_xml-v5_1")
        backports = release.dependency_backports(metadata)
        self.assertEqual({(item["name"], item["version"]) for item in backports},
                         {(name, version) for name, version, _ in BACKPORTS})
        sbom = release.make_sbom(metadata, "x86_64-unknown-linux-gnu", "abc", 1_700_000_000)
        records = {record["name"]: record for record in sbom["packages"]}
        provenances = {}
        for name, _, directory in BACKPORTS:
            source = release.RUST / "vendor" / directory
            provenance = json.loads((source / "OPENUI-BACKPORT.json").read_bytes())
            provenances[name] = provenance
            self.assertEqual(provenance["package"]["rust_version"], "1.85")
            record = records[name]
            self.assertEqual(record["downloadLocation"], "NOASSERTION")
            self.assertEqual(record["licenseDeclared"], "MIT")
            self.assertEqual(record["checksums"][0]["checksumValue"],
                             provenance["source_inventory_sha256"])
            self.assertNotEqual(record["checksums"][0]["checksumValue"],
                                provenance["upstream"]["archive_sha256"])
            self.assertIn(provenance["upstream"]["archive_sha256"], record["sourceInfo"])
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            hashes = []
            for repetition in range(2):
                share = root / str(repetition) / "share/divui"
                release.stage_dependency_backports(share, backports)
                example = share / "examples/rust/hello"
                example.mkdir(parents=True)
                manifest = "[package]\nname=\"example\"\nversion=\"0.1.0\"\n" + \
                    release.rust_example_backport_patches(backports)
                patches = tomllib.loads(manifest)["patch"]["crates-io"]
                for name, version, directory in BACKPORTS:
                    source = release.RUST / "vendor" / directory
                    staged = share / f"sources/backports/{name}-{version}"
                    for entry in provenances[name]["files"]:
                        self.assertEqual((staged / entry["path"]).read_bytes(),
                                         (source / entry["path"]).read_bytes())
                    self.assertEqual((share / f"licenses/{name}-{version}-LICENSE.txt").read_bytes(),
                                     (source / "LICENSE").read_bytes())
                    self.assertEqual((example / patches[name]["path"]).resolve(), staged.resolve())
                archive = root / f"{repetition}.tar.gz"
                release.normalize_tree(share, 1_700_000_000)
                release.deterministic_tar(share, archive, "sources", 1_700_000_000)
                hashes.append(hashlib.sha256(archive.read_bytes()).digest())
            self.assertEqual(*hashes)

    def test_zbus_backport_names_the_advisory_that_it_corrects(self) -> None:
        source = release.RUST / "vendor/zbus-v5"
        provenance = json.loads((source / "OPENUI-BACKPORT.json").read_bytes())
        self.assertEqual(provenance["advisories"], ["RUSTSEC-2026-0724"])
        modified = {entry["path"] for entry in provenance["files"] if entry["modified"]}
        self.assertEqual({change["file"] for change in provenance["changes"]}, modified)
        self.assertTrue(all("RUSTSEC-2026-0724" in change["reason"]
                            for change in provenance["changes"]))

    def backport_test_root(self, root: Path) -> tuple[Path, Path]:
        rust = root / "rust"
        source = rust / "vendor/zbus_xml-v5_1"
        for _, _, directory in BACKPORTS:
            shutil.copytree(release.RUST / "vendor" / directory, rust / "vendor" / directory)
        shutil.copyfile(release.RUST / "Cargo.toml", rust / "Cargo.toml")
        return rust, source

    def test_backport_rejects_changed_missing_added_and_symlinked_source(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for corruption in ("changed", "missing", "added", "symlink", "provenance"):
                rust, source = self.backport_test_root(Path(temporary) / corruption)
                if corruption == "changed":
                    (source / "src/lib.rs").write_text("modified source\n")
                elif corruption == "missing":
                    (source / "LICENSE").unlink()
                elif corruption == "added":
                    (source / "src/extra.rs").write_text("extra source\n")
                elif corruption == "symlink":
                    (source / "unlisted-link").symlink_to(source / "src", target_is_directory=True)
                else:
                    (source / "OPENUI-BACKPORT.json").unlink()
                with self.assertRaises(SystemExit):
                    release.dependency_backports(self.backport_metadata(source), rust_root=rust)

    def test_required_backport_rejects_manifest_and_directory_symlinks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for corruption in ("manifest", "directory", "parent"):
                rust, source = self.backport_test_root(Path(temporary) / corruption)
                if corruption == "manifest":
                    manifest = source / "Cargo.toml"
                    original = source.parent / "original-manifest.toml"
                    manifest.rename(original)
                    manifest.symlink_to(original)
                elif corruption == "directory":
                    original = source.parent / "original-source"
                    source.rename(original)
                    source.symlink_to(original, target_is_directory=True)
                else:
                    original = rust / "original-vendor"
                    (rust / "vendor").rename(original)
                    (rust / "vendor").symlink_to(original, target_is_directory=True)
                with self.assertRaisesRegex(SystemExit, "symlink"):
                    release.dependency_backports(self.backport_metadata(source), rust_root=rust)

    def test_required_backport_rejects_missing_wrong_and_registry_selection(self) -> None:
        source = release.RUST / "vendor/zbus_xml-v5_1"
        for corruption in ("absent", "version", "license", "registry", "manifest"):
            metadata = self.backport_metadata(source)
            if corruption == "absent":
                metadata["packages"] = []
            elif corruption == "version":
                metadata["packages"][0]["version"] = "5.1.1"
            elif corruption == "license":
                metadata["packages"][0]["license"] = "Apache-2.0"
            elif corruption == "registry":
                metadata["packages"][0]["source"] = "registry+https://github.com/rust-lang/crates.io-index"
            else:
                metadata["packages"][0]["manifest_path"] = str(source / "other.toml")
            with self.subTest(corruption=corruption), self.assertRaisesRegex(SystemExit, "not selected"):
                release.dependency_backports(metadata)

    def test_backport_rejects_parent_traversal_before_path_normalization(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            rust, source = self.backport_test_root(Path(temporary))
            outside = Path(temporary) / "outside/nested"
            outside.mkdir(parents=True)
            (rust / "vendor/alias").symlink_to(outside, target_is_directory=True)
            metadata = self.backport_metadata(source)
            # Lexical abspath would erase alias/.. and name the declared source;
            # the OS follows alias first, so the original path has another owner.
            metadata["packages"][0]["manifest_path"] = str(
                rust / "vendor/alias/../zbus_xml-v5_1/Cargo.toml"
            )
            with self.assertRaisesRegex(SystemExit, "noncanonical"):
                release.dependency_backports(metadata, rust_root=rust)
            with self.assertRaisesRegex(SystemExit, "noncanonical"):
                release.dependency_backports(self.backport_metadata(source),
                                            rust_root=rust / "vendor/alias/../..")
            metadata["packages"][0]["manifest_path"] = "vendor/zbus_xml-v5_1/Cargo.toml"
            with self.assertRaisesRegex(SystemExit, "noncanonical"):
                release.dependency_backports(metadata, rust_root=rust)

    def test_preexisting_vendor_without_backport_record_remains_supported(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            rust, source = self.backport_test_root(Path(temporary))
            legacy = rust / "vendor/ordinary"
            legacy.mkdir()
            (legacy / "Cargo.toml").write_text('[package]\nname="ordinary"\nversion="1.0.0"\n')
            metadata = self.backport_metadata(source)
            metadata["packages"].append({
                "name": "ordinary", "version": "1.0.0", "source": None,
                "license": "MIT", "manifest_path": str(legacy / "Cargo.toml"),
            })
            backports = release.dependency_backports(metadata, rust_root=rust)
            self.assertEqual([(item["name"], item["version"]) for item in backports],
                             [("zbus", "5.13.0"), ("zbus_xml", "5.1.0")])

    def test_deterministic_archive_normalizes_metadata_and_symlinks(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            stage = root / "stage"
            (stage / "lib").mkdir(parents=True)
            (stage / "lib/libdivui.so.0.2.0").write_bytes(b"library")
            (stage / "include.h").write_text("header\n", encoding="utf-8")
            (stage / "lib/libdivui.so").symlink_to("libdivui.so.0.2.0")
            release.normalize_tree(stage, 1_700_000_000)
            first = root / "first.tar.gz"
            second = root / "second.tar.gz"
            release.deterministic_tar(stage, first, "sdk", 1_700_000_000)
            release.deterministic_tar(stage, second, "sdk", 1_700_000_000)
            self.assertEqual(hashlib.sha256(first.read_bytes()).digest(), hashlib.sha256(second.read_bytes()).digest())
            with tarfile.open(first, "r:gz") as archive:
                for member in archive.getmembers():
                    self.assertEqual((member.uid, member.gid), (0, 0))
                    self.assertEqual((member.uname, member.gname), ("root", "root"))
                    self.assertEqual(member.mtime, 1_700_000_000)
                self.assertEqual(
                    archive.getmember("sdk/lib/libdivui.so").linkname,
                    "libdivui.so.0.2.0",
                )

    def test_sbom_is_deterministic_and_populated(self) -> None:
        metadata = {
            "packages": [
                {
                    "name": "divui",
                    "version": "0.2.0",
                    "source": None,
                    "license": "Apache-2.0",
                    "checksum": None,
                }
            ]
        }
        metadata["packages"].extend(self.backport_metadata(
            release.RUST / "vendor/zbus_xml-v5_1"
        )["packages"])
        first = release.make_sbom(metadata, "x86_64-unknown-linux-gnu", "abc", 1_700_000_000)
        second = release.make_sbom(metadata, "x86_64-unknown-linux-gnu", "abc", 1_700_000_000)
        self.assertEqual(first, second)
        self.assertEqual(first["spdxVersion"], "SPDX-2.3")
        self.assertEqual(first["packages"][0]["licenseDeclared"], "Apache-2.0")
        self.assertEqual(first["creationInfo"]["created"], "2023-11-14T22:13:20Z")

    def test_public_release_graph_and_targets_are_frozen(self) -> None:
        self.assertEqual(release.VERSION, "0.2.0")
        manifest = tomllib.loads((release.ROOT / "Cargo.toml").read_text(encoding="utf-8"))
        self.assertEqual(release.CRATE_VERSION, manifest["workspace"]["package"]["version"])
        self.assertEqual(len(release.PUBLIC_CRATES), 13)
        self.assertEqual(
            set(release.SUPPORTED_TARGETS),
            {"x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"},
        )

    def test_only_divs_own_packages_may_be_a_prerelease(self) -> None:
        own = '[[package]]\nname = "divui"\nversion = "0.1.0-alpha.1"\n'
        registry = 'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
        for lock, found in (
            (own, []),
            (own + registry, ["0.1.0-alpha.1"]),
            (own + '[[package]]\nname = "vendored"\nversion = "2.0.0-rc.1"\n', ["2.0.0-rc.1"]),
            (own + '[[package]]\nname = "other"\nversion = "1.0.0+build-7"\n' + registry, []),
        ):
            self.assertEqual(generate_v02_contract.prerelease_dependencies(lock, "0.1.0-alpha.1"), found, lock)


if __name__ == "__main__":
    unittest.main()
