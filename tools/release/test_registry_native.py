"""Fail-closed checks for the alpha registry rehearsal."""
import hashlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

from tools.release import registry_downloads as downloads, registry_mirror as mirror, registry_native as reg


class RegistryTests(unittest.TestCase):
    def test_install_builds_the_matching_cli_from_the_isolated_registry(self):
        with tempfile.TemporaryDirectory() as d:
            work = Path(d)
            home = work / "home"
            env = {"CARGO_HOME": str(home)}
            with patch.object(reg.subprocess, "run") as run, patch.object(
                    reg.subprocess, "check_output", return_value="div " + reg.version() + "\n") as output:
                cli = reg.install_cli(work, env)
                self.assertEqual(cli, home / "bin" / ("div" + reg.native.EXE))
                self.assertEqual(run.call_args.args[0], ["cargo", "install", "--locked", "--version",
                                                         "=" + reg.version(), "div-cli"])
                self.assertEqual(run.call_args.kwargs["env"]["CARGO_INSTALL_ROOT"], str(home))
                output.return_value = "div 0.0.1\n"
                with self.assertRaisesRegex(ValueError, "unexpected installed CLI"):
                    reg.install_cli(work, env)

    def test_cargo_index(self):
        self.assertEqual([mirror.index_path(s).as_posix() for s in ("x", "xy", "abc", "divui")],
                         ["1/x", "2/xy", "3/a/abc", "di/vu/divui"])
        line = b'{"vers":"1.2","cksum":"a"}'
        data = b"header\0" + line + b"\0"
        self.assertEqual(mirror.record(data, "1.2", "a"), line + b"\n")
        for version, digest in [("1.3", "a"), ("1.2", "b")]:
            with self.assertRaises(ValueError):
                mirror.record(data, version, digest)

    @staticmethod
    def archive(root, host):
        system, _ = reg.TARGETS[host]
        runtime = {"windows": "msvc", "linux": "glibc", "macos": "macos"}[system]
        suffix = "jpegd-jpege-pdf" if system == "macos" else reg.native.SUFFIXES[system]
        meta = {"target": host, "rust_skia": reg.REVISION, "skia_bindings": reg.crates.SKIA,
                "crate_sha256": reg.crates.BINDINGS_SHA256, "features": ["pdf", "vulkan"],
                "gn_args": reg.native.gn_args(host), "key": f"{reg.REVISION[:20]}-{host}-{suffix}",
                "compiler": "clang", "div": "a" * 40, runtime: "1.0"}
        path = root / reg.native.archive_name(meta)
        body = b"Skia" if system == "macos" else reg.vulkan_notice().encode()
        with tarfile.open(path, "w:gz") as tar:
            entry = tarfile.TarInfo(f"{reg.native.FOLDER}/{reg.native.NOTICES}")
            entry.size = len(body)
            tar.addfile(entry, io.BytesIO(body))
        return path, meta

    def test_compiled_features_and_notices_must_agree_with_native_key(self):
        def message(name, features):
            return json.dumps({"reason": "compiler-artifact", "target": {"name": name},
                               "features": features, "fresh": True}).encode() + b"\n"

        mac = message("skia_bindings", ["pdf"])
        other = message("skia_bindings", ["pdf", "vulkan"]) + message("ash", [])
        with tempfile.TemporaryDirectory() as d:
            for host, (system, _) in reg.TARGETS.items():
                _, meta = self.archive(Path(d), host)
                apple = system == "macos"
                self.assertEqual("vulkan" in reg.compiled_features(mac if apple else other, meta), not apple)
                for bad in [b"", other if apple else mac, mac + message("ash", []),
                            message("skia_bindings", ["vulkan"])]:
                    with self.assertRaisesRegex(ValueError, "compiled app"):
                        reg.compiled_features(bad, meta)
                with self.assertRaisesRegex(ValueError, "Vulkan"):
                    reg.check_backend_notice(reg.vulkan_notice() if apple else "Skia", meta)
                with self.assertRaisesRegex(ValueError, "native key"):
                    reg.archive_vulkan(dict(meta, key=meta["key"] + "-other"))

    def test_lock_requires_a_matching_archive_for_every_target(self):
        with tempfile.TemporaryDirectory() as d:
            runs = []
            for host in reg.TARGETS:
                path, meta = self.archive(Path(d), host)
                runs.append((path, meta))
            base = downloads.BASE
            targets = set(reg.TARGETS)
            lock = reg.lock_data(runs, base, targets)
            self.assertEqual(len(lock["archives"]), 5)
            self.assertEqual(lock["skia_bindings"], reg.crates.SKIA)
            self.assertEqual({a["url"] for a in lock["archives"]},
                             {downloads.BASE + "/" + path.name for path, _ in runs})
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
            for host in reg.TARGETS:
                path, meta = self.archive(root, host)
                rows.append((path, meta))
                report = dict(target=host, cli=reg.version(), commit=meta["div"], downloads=1, installs=2,
                              sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                              frames={t: {"sha256": "a" * 64, "compiled_features":
                                          ["vulkan"] if reg.archive_vulkan(meta) else []}
                                      for t in reg.native.TEMPLATES})
                check = root / f"{host}.json"
                check.write_text(json.dumps(report), encoding="utf-8")
            with patch.object(reg.native, "read_run", return_value=rows):
                downloads.assemble(root, root, root / "accepted")
                manifest = json.loads((root / "accepted/downloads.json").read_bytes())
                self.assertEqual(len(manifest), 5)
                self.assertTrue(all(set(row) == {"target", "skia"} for row in manifest))
                lock = json.loads((root / "accepted/skia-archives.lock").read_bytes())
                self.assertEqual(len(lock["archives"]), 5)
                files = root / "accepted/assets"
                self.assertEqual(len(list(files.iterdir())), 11)
                self.assertEqual(json.loads((root / "accepted/source.json").read_bytes()),
                                 {"commit": "a" * 40, "tag": downloads.TAG})
                lines = []
                for entry, record in zip(lock["archives"], manifest, strict=True):
                    asset = record["skia"]
                    self.assertEqual(entry["url"], downloads.BASE + "/" + asset["name"])
                    self.assertEqual(entry["url"], asset["url"])
                    self.assertEqual(entry["target"], record["target"])
                    self.assertEqual(hashlib.sha256((files / asset["name"]).read_bytes()).hexdigest(),
                                     entry["sha256"])
                    lines.append(f'{entry["sha256"]}  {asset["name"]}\n')
                    self.assertEqual((files / (asset["name"] + ".sha256")).read_bytes(), lines[-1].encode())
                self.assertEqual((files / "SHA256SUMS").read_bytes(), "".join(lines).encode())
                receipt = (root / "accepted/receipt.sha256").read_text().splitlines()
                self.assertEqual(len(receipt), 14)
                for line in receipt:
                    digest, name = line.split("  ")
                    self.assertEqual(digest, hashlib.sha256((root / "accepted" / name).read_bytes()).hexdigest())
                with self.assertRaisesRegex(ValueError, "producer commit"):
                    downloads.assemble(root, root, root / "wrong", commit="b" * 40)
                for invalid in [dict(frames={}), dict(downloads=0), dict(installs=1), dict(cli="wrong"),
                                dict(frames={t: {"sha256": "a" * 64} for t in reg.native.TEMPLATES}),
                                dict(sha256="0" * 64), dict(commit="wrong")]:
                    check.write_text(json.dumps({**report, **invalid}), encoding="utf-8")
                    with self.assertRaises(ValueError):
                        downloads.assemble(root, root, root / "invalid")
                    self.assertFalse((root / "invalid").exists())

    def test_registry_rejects_checkout_vulkan_notices(self):
        checkout = (reg.LICENSES / "LICENSE-vulkan").read_text(encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "registry Vulkan"):
            reg.check_vulkan(checkout)
        ledger = (reg.ROOT / "NOTICE").read_text(encoding="utf-8")
        compositor = (reg.ROOT / "crates/div-compositor/THIRD_PARTY.md").read_text(encoding="utf-8")
        self.assertIn("VK_HEADER_VERSION 313", ledger)
        self.assertIn("VK_HEADER_VERSION 313", compositor)
        with self.assertRaisesRegex(ValueError, "registry Vulkan"):
            reg.check_vulkan(ledger + compositor)
        reg.check_vulkan(ledger + compositor + reg.vulkan_notice() + "\n")
        with self.assertRaisesRegex(ValueError, "registry Vulkan"):
            reg.check_vulkan(checkout + reg.vulkan_notice())

    def test_only_windows_arm64_networking_apps_get_clang(self):
        with tempfile.TemporaryDirectory() as d, patch.dict(reg.os.environ, {"ProgramFiles": d}):
            clean = {"PATH": "clean", "SKIA_NINJA_COMMAND": "no-ninja"}
            arm = "aarch64-pc-windows-msvc"
            self.assertEqual(reg.template_env(clean, arm, "minimal"), clean)
            self.assertEqual(reg.template_env(clean, "x86_64-pc-windows-msvc", "default"), clean)
            with self.assertRaisesRegex(ValueError, "clang.exe"):
                reg.template_env(clean, arm, "default")
            folder = Path(d) / "LLVM/bin"
            folder.mkdir(parents=True)
            (folder / "clang.exe").touch()
            for template in ("default", "shadcn"):
                app = reg.template_env(clean, arm, template)
                self.assertEqual(app["PATH"].split(reg.os.pathsep), [str(folder), "clean"])
                self.assertEqual(app["SKIA_NINJA_COMMAND"], "no-ninja")
            self.assertEqual(clean["PATH"], "clean")

    def test_registry_path_and_options(self):
        deps = "    /cache/skia-bindings-0.97.2/skia/one/two/b.h"
        self.assertEqual(reg.native.longest_header(deps), "one/two/b.h")
        self.assertEqual(reg.native.gn_args("aarch64-apple-darwin"), reg.native.gn_args("aarch64-unknown-linux-gnu"))
        with self.assertRaises(reg.native.ArchiveError):
            reg.native.archive_name({"target": "aarch64-apple-darwin", "rust_skia": reg.REVISION,
                                     "skia_bindings": reg.crates.SKIA, "key": "../wrong"})
