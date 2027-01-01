"""Exercise first-publication guards without sending any registry writes."""
from contextlib import contextmanager
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from urllib.error import HTTPError

from tools.release import crates_io as release

VERSION = "0.1.0-alpha.1"


class PublicationTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.review = Path(folder.name)
        self.head = "a" * 40
        (self.review / "Cargo.lock").write_bytes(b"test")
        self.receipt = dict(commit=self.head, version=VERSION, lock=release.sha(self.review / "Cargo.lock"),
                            packages={name: "b" * 64 for name in release.crates.ORDER})
        self.file = self.review / "receipt.json"
        self.file.write_text(json.dumps(self.receipt), encoding="utf-8")
        self.env = {"GITHUB_ACTIONS": "true", "GITHUB_REPOSITORY": release.REPO,
                    "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_REF": "refs/heads/main",
                    "GITHUB_SHA": self.head, "APPROVED_RECEIPT": release.sha(self.file)}

    def test_requires_exact_receipt_main_commit_and_manual_dispatch(self):
        with patch.object(release.subprocess, "check_output", return_value=self.head):
            with patch.dict(os.environ, self.env, clear=True):
                self.assertEqual(release.approved(self.review), self.receipt)
                for key in self.env:
                    with patch.dict(os.environ, {key: "different"}), self.assertRaises(ValueError):
                        release.approved(self.review)
                (self.review / "Cargo.lock").write_bytes(b"other lock")
                with self.assertRaises(ValueError):
                    release.approved(self.review)

    def test_github_downloads_require_matching_host_tag_name_and_public_bytes(self):
        cli, site = self.review / "crates/div-cli", self.review / "site/src/data"
        for directory in (site, cli):
            directory.mkdir(parents=True)
        native = release.registry_native
        rows, items = [], []
        for target in native.TARGETS:
            name = f"skia-binaries-{native.REVISION[:20]}-{target}-pdf.tar.gz"
            url = release.registry_downloads.address(name, target)
            item = dict(url=url, bytes=2, sha256=hashlib.sha256(b"ok").hexdigest())
            rows.append(dict(target=target, skia=dict(item, name=name)))
            items.append(dict(item, target=target))
        lock = dict(rust_skia=native.REVISION, skia_bindings=release.crates.SKIA, archives=items)
        def save():
            (cli / "skia-archives.lock").write_text(json.dumps(lock))
            (site / "downloads.json").write_text(json.dumps(rows))
        save()
        with patch.object(release.crates, "ROOT", self.review), patch.object(release, "urlopen") as fetch:
            fetch.side_effect = lambda *a, **k: io.BytesIO(b"ok")
            release.check_downloads()
            self.assertEqual([c.args[0].full_url for c in fetch.call_args_list],
                             [item["url"] for item in items])
            for payload in (b"", b"no", b"ok!"):
                fetch.side_effect = lambda *a, **k: io.BytesIO(payload)
                with self.assertRaisesRegex(ValueError, "public Skia archive"):
                    release.check_downloads()
            fetch.reset_mock()
            for url in ("https://example.com/other", items[1]["url"], items[0]["url"] + "?other"):
                rows[0]["skia"]["url"] = items[0]["url"] = url
                save()
                with self.assertRaisesRegex(ValueError, "records differ"):
                    release.check_downloads()
            fetch.assert_not_called()

    def test_unavailable_index_is_not_an_available_name(self):
        with patch.object(release, "urlopen") as request:
            request.side_effect = HTTPError("index", 404, "", {}, None)
            self.assertEqual(release.index_state("divui", VERSION, "b"), "new")
            request.side_effect = HTTPError("index", 429, "", {}, None)
            with self.assertRaises(HTTPError):
                release.index_state("divui", VERSION, "b")

    def test_resume_only_with_identical_public_bytes(self):
        record = dict(name="divui", vers=VERSION, cksum="b", yanked=False)
        for changes in [{}, {"vers": "0.0.1"}, {"cksum": "other"}, {"yanked": True}, {"name": "other"}]:
            response = io.BytesIO(json.dumps({**record, **changes}).encode())
            with patch.object(release, "urlopen", return_value=response):
                if changes:
                    with self.assertRaises(ValueError):
                        release.index_state("divui", VERSION, "b")
                else:
                    self.assertEqual(release.index_state("divui", VERSION, "b"), "identical")

    def test_dry_run_and_secret_are_separate(self):
        with patch.dict(os.environ, {release.TOKEN: "test-only"}):
            with self.assertRaisesRegex(ValueError, "without the upload token"):
                release.prepare(self.review, self.review)
        with patch.dict(os.environ, {}, clear=True), self.assertRaisesRegex(ValueError, "credential"):
            release.publish(self.review, self.review)
        workflow = (release.crates.ROOT / ".github/workflows/crates-io.yml").read_text(encoding="utf-8")
        dry, live = workflow.split("\n  publish:\n")
        self.assertNotIn("secrets.", dry)
        self.assertIn("default: dry-run", dry)
        for guard in ("environment: crates-io", "github.event_name == 'workflow_dispatch'",
                      "inputs.operation == 'publish'", "inputs.receipt == needs.prepare.outputs.receipt",
                      "github.ref == 'refs/heads/main'"):
            self.assertIn(guard, live)

    def test_changed_solo_archive_prevents_upload(self):
        with self.simulation() as (commands, _):
            self.receipt["packages"][release.crates.ORDER[0]] = "other"
            with self.assertRaisesRegex(ValueError, "changed the approved bytes"):
                release.publish(self.review / "work", self.review)
            self.assertNotIn(True, commands)

    def test_mock_upload_checks_each_crate_and_paces_new_names(self):
        with self.simulation() as (commands, sleep):
            release.publish(self.review / "work", self.review)
            self.assertEqual(commands, [False, True] * 16)
            self.assertEqual([c.args[0] for c in sleep.call_args_list].count(610), 11)

    @contextmanager
    def simulation(self):
        commands, published = [], []
        order = release.crates.ORDER
        self.receipt["packages"] = {name: hashlib.sha256(name.encode()).hexdigest() for name in order}

        def pretend_cargo(source, target, *args, token=None):
            name = args[args.index("--package") + 1]
            self.assertEqual(name, order[len(published)])
            commands.append(bool(token))
            self.assertEqual("--dry-run" in args, not token)
            if token:
                published.append(name)
            else:
                folder = target / "package/tmp-crate"
                folder.mkdir(parents=True)
                (folder / f"{name}-{VERSION}.crate").write_bytes(name.encode())

        def index(name, *_):
            return "identical" if name in published else "new"

        with (patch.dict(os.environ, {release.TOKEN: "test-only"}),
              patch.object(release, "approved", return_value=self.receipt),
              patch.object(release, "check_downloads"),
              patch.object(release.crates, "stage", side_effect=lambda p: p.mkdir(parents=True)),
              patch.object(release, "index_state", side_effect=index),
              patch.object(release.time, "sleep") as sleep,
              patch.object(release, "cargo", side_effect=pretend_cargo)):
            yield commands, sleep
