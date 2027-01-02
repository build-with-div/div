from __future__ import annotations

import hashlib
import importlib.util
import json
import tarfile
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

from tools.release import generate_v02_contract
from tools.release.test_demo_arch import arm_program
from tools.release.test_package_demos import linux_program


MODULE_PATH = Path(__file__).with_name("build_v02_linux.py")
SPEC = importlib.util.spec_from_file_location("build_v02_linux", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
release = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(release)


# The backports of the test workspaces: name, version and directory under
# vendor/. Div itself has none at present.
BACKPORTS = (("zeta_part", "5.1.0", "zeta_part-v5_1"), ("epsilon-part", "2.0.3", "epsilon-part-v2"))


def write_backport(rust: Path, name: str, version: str, directory: str) -> str:
    """Write a vendored crate with its provenance, and return its declaration."""
    source = rust / "vendor" / directory
    (source / "src").mkdir(parents=True)
    (source / "LICENSE").write_text(f"The licence of {name}\n")
    (source / "src/lib.rs").write_text(f"//! {name}\n")
    (source / "Cargo.toml").write_text(
        f'[package]\nname = "{name}"\nversion = "{version}"\nlicense = "MIT"\n')
    inventory = [{"path": path, "sha256": release.sha256(source / path)}
                 for path in ("Cargo.toml", "LICENSE", "src/lib.rs")]
    digest = hashlib.sha256(
        json.dumps(inventory, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
    archive = hashlib.sha256(name.encode()).hexdigest()
    provenance = {
        "schema_version": 1, "changes": [], "files": inventory, "license_file": "LICENSE",
        "package": {"name": name, "version": version, "license": "MIT"},
        "source_inventory_sha256": digest,
        "upstream": {"archive_sha256": archive, "archive_url": f"https://example.com/{name}.crate"},
    }
    record = source / "OPENUI-BACKPORT.json"
    record.write_text(json.dumps(provenance))
    return (f"\n[workspace.metadata.div.dependency-backports.{name}]\n"
            f'version = "{version}"\npath = "vendor/{directory}"\nlicense = "MIT"\n'
            f'provenance-sha256 = "{release.sha256(record)}"\n'
            f'source-inventory-sha256 = "{digest}"\nupstream-archive-sha256 = "{archive}"\n')


class V02PackagingTests(unittest.TestCase):
    def test_native_sdk_follows_cargo_even_under_emulation(self) -> None:
        for system, suffix in (("windows", "pc-windows-msvc"), ("linux", "unknown-linux-gnu")):
            for arch in ("aarch64", "x86_64"):
                target = f"{arch}-{suffix}"
                other_cpu = "AMD64" if arch == "aarch64" else "arm64"
                with self.subTest(target=target), mock.patch("platform.machine", return_value=other_cpu), \
                        mock.patch.object(release, "run", return_value=f"cargo 1.94.1\r\nhost: {target}\r\n") as run:
                    self.assertEqual(release.sdk_target(system, None), target)
                    self.assertEqual(run.call_args.args[0], ["cargo", "-vV"])

    def test_explicit_sdk_target_and_unsupported_host(self) -> None:
        target = "aarch64-pc-windows-msvc"
        with mock.patch.object(release, "run", return_value="cargo 1.94.1"):
            self.assertEqual(release.sdk_target("windows", target), target)
            with self.assertRaisesRegex(SystemExit, "unsupported"):
                release.sdk_target("linux", target)
            with self.assertRaisesRegex(SystemExit, "did not report a host"):
                release.sdk_target("linux", None)
        with mock.patch.object(release, "run", return_value="host: armv7-unknown-linux-gnueabihf"):
            with self.assertRaisesRegex(SystemExit, "unsupported"):
                release.sdk_target("linux", None)

    def test_linux_sdk_remaps_generated_bindings_in_separate_target_folders(self) -> None:
        for target in release.SUPPORTED_TARGETS:
            for folder in (Path("out/cargo a"), release.ROOT / "out/cargo-b"):
                root = release.ROOT / folder
                with self.subTest(target=target, folder=folder), \
                        mock.patch.dict(release.os.environ, CARGO_TARGET_DIR=str(folder)), \
                        mock.patch.object(release, "run") as run:
                    self.assertEqual(release.build_libraries(target, 1700000000), root / target / "release")
                    command = run.call_args.args[0]
                    config = tomllib.loads(command[command.index("--config") + 1])
                    self.assertEqual(config["target"][target]["rustflags"], [f"--remap-path-prefix={root}=/div/target"])

    def test_prebuilt_linux_sdk_checks_the_elf_machine_before_staging(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            shared = root / "libdiv_ffi.so"
            (root / "libdiv_ffi.a").write_bytes(b"static")
            target = "aarch64-unknown-linux-gnu"
            shared.write_bytes(arm_program("linux"))
            release.check_library_target(shared, "linux", target)
            shared.write_bytes(linux_program())
            with self.assertRaisesRegex(SystemExit, "built for x86_64, expected aarch64"):
                release.stage_sdk(root / "wrong", target, root, {}, 1700000000, "a" * 40)
            self.assertFalse((root / "wrong").exists())

    def test_rpm_must_keep_the_elf_debug_link_target_and_static_archive_intact(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sdk = root / "sdk"
            entries = {}
            for name in ("debug/libdivui.so.debug", "lib/libopenui.a", "lib/libdivui.so.0.2.0"):
                path = sdk / name
                path.parent.mkdir(exist_ok=True, parents=True)
                path.write_bytes(name.encode())
                entries[name] = f"/usr/{name}\t{release.sha256(path)}\t\n"
            (sdk / "lib/libdivui.so").symlink_to("libdivui.so.0.2.0")
            entries["lib/libdivui.so"] = "/usr/lib/libdivui.so\t\tlibdivui.so.0.2.0\n"
            listing = "".join(entries.values())
            with mock.patch.object(release, "run", return_value=listing) as query:
                release.verify_rpm_files(sdk, root / "sdk.rpm")
                for name, row in entries.items():
                    different = (f"/usr/{name}\t\tlibdivui.so.1\n" if name == "lib/libdivui.so"
                                 else f"/usr/{name}\t{'0' * 64}\t\n")
                    for changed in ("", different):
                        query.return_value = listing.replace(row, changed)
                        with self.subTest(name=name, changed=bool(changed)), \
                                self.assertRaisesRegex(SystemExit, name):
                            release.verify_rpm_files(sdk, root / "sdk.rpm")

    def test_linux_pkg_config_links_the_same_runtime_as_cmake(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "libdiv_ffi.a").write_bytes(b"static")
            (root / "libdiv_ffi.so").write_bytes(arm_program("linux"))
            stage = root / "sdk"
            target = "aarch64-unknown-linux-gnu"
            with mock.patch.object(release, "split_debug_symbols"), mock.patch.object(release, "assert_native_dependencies"):
                release.stage_sdk(stage, target, root, {"packages": []}, 1700000000, "a" * 40)
            lib = stage / "lib"
            pc = (lib / "pkgconfig/divui.pc").read_text(encoding="utf-8")
            cmake = (lib / "cmake/DivUi/DivUiConfig.cmake").read_text(encoding="utf-8")
            self.assertIn("Libs: -L${libdir} -ldivui", pc.splitlines())
            self.assertIn(f"/lib/{(lib / 'libdivui.so').resolve(strict=True).name}", cmake)

    def backport_metadata(self, source: Path) -> dict:
        """The metadata of the backports beside `source`, the first of BACKPORTS first."""
        return {"packages": [{
            "name": name, "version": version, "source": None,
            "license": "MIT", "manifest_path": str(source.parent / directory / "Cargo.toml"),
        } for name, version, directory in BACKPORTS]}

    def test_backport_sdk_source_license_identity_and_example_root_patch(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            rust, first = self.backport_test_root(root / "workspace")
            metadata = self.backport_metadata(first)
            with mock.patch.object(release, "RUST", rust):
                backports = release.dependency_backports(metadata)
                sbom = release.make_sbom(metadata, "x86_64-unknown-linux-gnu", "abc", 1_700_000_000)
            self.assertEqual({(item["name"], item["version"]) for item in backports},
                             {(name, version) for name, version, _ in BACKPORTS})
            records = {record["name"]: record for record in sbom["packages"]}
            provenances = {}
            for name, _, directory in BACKPORTS:
                source = rust / "vendor" / directory
                provenance = json.loads((source / "OPENUI-BACKPORT.json").read_bytes())
                provenances[name] = provenance
                record = records[name]
                self.assertEqual(record["downloadLocation"], "NOASSERTION")
                self.assertEqual(record["licenseDeclared"], "MIT")
                self.assertEqual(record["checksums"][0]["checksumValue"],
                                 provenance["source_inventory_sha256"])
                self.assertNotEqual(record["checksums"][0]["checksumValue"],
                                    provenance["upstream"]["archive_sha256"])
                self.assertIn(provenance["upstream"]["archive_sha256"], record["sourceInfo"])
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
                    source = rust / "vendor" / directory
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

    def test_the_workspace_declares_the_backports_that_it_has(self) -> None:
        manifest = tomllib.loads((release.RUST / "Cargo.toml").read_text(encoding="utf-8"))
        declared = manifest["workspace"].get("metadata", {}).get("div", {}).get("dependency-backports", {})
        found = {path.parent for path in (release.RUST / "vendor").glob("*/OPENUI-BACKPORT.json")
                 if json.loads(path.read_bytes()).get("schema_version") == 1}
        self.assertEqual({release.RUST / entry["path"] for entry in declared.values()}, found)

    def backport_test_root(self, root: Path) -> tuple[Path, Path]:
        rust = root / "rust"
        tables = [write_backport(rust, *backport) for backport in BACKPORTS]
        (rust / "Cargo.toml").write_text("[workspace]\n" + "".join(tables))
        return rust, rust / "vendor" / BACKPORTS[0][2]

    def test_backport_rejects_changed_missing_added_and_symlinked_source(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            for corruption in ("changed", "missing", "added", "symlink", "provenance"):
                rust, source = self.backport_test_root(Path(temporary).resolve() / corruption)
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
                rust, source = self.backport_test_root(Path(temporary).resolve() / corruption)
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
        with tempfile.TemporaryDirectory() as temporary:
            rust, source = self.backport_test_root(Path(temporary).resolve())
            for corruption in ("absent", "version", "license", "registry", "manifest"):
                metadata = self.backport_metadata(source)
                if corruption == "absent":
                    metadata["packages"] = []
                elif corruption == "version":
                    metadata["packages"][0]["version"] = "5.1.1"
                elif corruption == "license":
                    metadata["packages"][0]["license"] = "Apache-2.0"
                elif corruption == "registry":
                    metadata["packages"][0]["source"] = \
                        "registry+https://github.com/rust-lang/crates.io-index"
                else:
                    metadata["packages"][0]["manifest_path"] = str(source / "other.toml")
                with self.subTest(corruption=corruption), \
                        self.assertRaisesRegex(SystemExit, "not selected"):
                    release.dependency_backports(metadata, rust_root=rust)

    def test_backport_rejects_parent_traversal_before_path_normalization(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            rust, source = self.backport_test_root(Path(temporary).resolve())
            outside = Path(temporary).resolve() / "outside/nested"
            outside.mkdir(parents=True)
            (rust / "vendor/alias").symlink_to(outside, target_is_directory=True)
            metadata = self.backport_metadata(source)
            # Lexical abspath would erase alias/.. and name the declared source;
            # the OS follows alias first, so the original path has another owner.
            metadata["packages"][0]["manifest_path"] = str(
                rust / f"vendor/alias/../{BACKPORTS[0][2]}/Cargo.toml"
            )
            with self.assertRaisesRegex(SystemExit, "noncanonical"):
                release.dependency_backports(metadata, rust_root=rust)
            with self.assertRaisesRegex(SystemExit, "noncanonical"):
                release.dependency_backports(self.backport_metadata(source),
                                            rust_root=rust / "vendor/alias/../..")
            metadata["packages"][0]["manifest_path"] = f"vendor/{BACKPORTS[0][2]}/Cargo.toml"
            with self.assertRaisesRegex(SystemExit, "noncanonical"):
                release.dependency_backports(metadata, rust_root=rust)

    def test_preexisting_vendor_without_backport_record_remains_supported(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            rust, source = self.backport_test_root(Path(temporary).resolve())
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
                             sorted((name, version) for name, version, _ in BACKPORTS))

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
        with tempfile.TemporaryDirectory() as temporary:
            rust, source = self.backport_test_root(Path(temporary).resolve())
            metadata["packages"].extend(self.backport_metadata(source)["packages"])
            with mock.patch.object(release, "RUST", rust):
                first, second = (
                    release.make_sbom(metadata, "x86_64-unknown-linux-gnu", "abc", 1_700_000_000)
                    for _ in range(2))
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
