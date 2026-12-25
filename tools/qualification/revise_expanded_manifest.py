#!/usr/bin/env python3
"""Write the policy-only expanded-v36 manifest over expanded-v35.

A style schema row can make more WPT script mutations lowerable, which
changes the JavaScript mutation audit that expanded-v35 pins by hash. This
tool makes the successor without a pixel run:

- `javascript-mutation-audit-v5.json`: the audit as the renderer contract
  generator computes it now;
- `expanded-v36.json`: v35's fields, the same 201 additions and qualification
  evidence, v35 as its prior manifest, and the new audit with its hash;
- a dated record in docs/progress that lists every pending candidate by name,
  marking those new since audit v4 with the cause given on the command line;
- the references to v35 and audit v4 move to v36 and v5.

Nobody types a hash or a count: they come from the generator and the files.
v35 and audit v4 stay byte for byte. `--dry-run` prints what would change and
writes nothing. Run it with the generator's data (CHROMIUM_ACORN,
CHROMIUM_WPT_CSS and the restored fidelity data), then run
`generate_renderer_contract.py` to rewrite the contract files.

    python tools/qualification/revise_expanded_manifest.py --cause TEXT --record PATH [--dry-run]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))

import generate_renderer_contract as contract  # noqa: E402

MANIFESTS = ROOT / "tools/qualification/manifests"
PRIOR = MANIFESTS / "expanded-v35.json"
MANIFEST = MANIFESTS / "expanded-v36.json"
GENERATED = ROOT / "docs/renderer/generated"
OLD_AUDIT = GENERATED / "javascript-mutation-audit-v4.json"
AUDIT = GENERATED / "javascript-mutation-audit-v5.json"
ADMITTED = 201
POLICY = (
    "Policy-only revision of expanded-v35: the candidate audit is recomputed after a style "
    "schema change and no pixel run was made; all 201 additions and their prior qualification "
    "evidence are kept, and no new pixel or API pass is admitted. Open UI never executes "
    "JavaScript. Every needed application operation requires a fully implemented public Rust "
    "API over the shared engine."
)
PENDING = "ast-lowered-pending-exact"

# (file, old text, new text): each old text must occur exactly once.
REFERENCES = (
    ("tools/qualification/generate_renderer_contract.py",
     '"docs/renderer/generated/javascript-mutation-audit-v4.json"',
     '"docs/renderer/generated/javascript-mutation-audit-v5.json"'),
    ("tools/qualification/generate_renderer_contract.py",
     '"tools/qualification/manifests/expanded-v35.json"',
     '"tools/qualification/manifests/expanded-v36.json"'),
    ("tools/qualification/run_renderer_matrix.py",
     '"tools/qualification/manifests/expanded-v35.json"',
     '"tools/qualification/manifests/expanded-v36.json"'),
    ("tools/qualification/summarize_pending_mutations.py",
     '"docs/renderer/generated/javascript-mutation-audit-v4.json"',
     '"docs/renderer/generated/javascript-mutation-audit-v5.json"'),
    ("tools/qualification/requalify_expanded_manifest.py",
     '"tools/qualification/manifests/expanded-v36.json"',
     '"tools/qualification/manifests/expanded-v37.json"'),
    ("tools/qualification/requalify_expanded_manifest.py",
     '"tools/qualification/manifests/expanded-v35.json"',
     '"tools/qualification/manifests/expanded-v36.json"'),
    ("tools/qualification/requalify_expanded_manifest.py",
     '"docs/renderer/generated/javascript-mutation-audit-v4.json"',
     '"docs/renderer/generated/javascript-mutation-audit-v5.json"'),
    ("tools/qualification/requalify_expanded_manifest.py",
     '"docs/renderer/generated/expanded-requalification-v33.json"',
     '"docs/renderer/generated/expanded-requalification-v34.json"'),
    ("tools/qualification/requalify_expanded_manifest.py",
     '"complete expanded-v35 matrix report required"',
     '"complete expanded-v36 matrix report required"'),
    ("tools/qualification/requalify_expanded_manifest.py",
     '"expanded-v35 manifest identity differs"',
     '"expanded-v36 manifest identity differs"'),
    (".gitignore",
     "!/docs/renderer/generated/javascript-mutation-audit-v4.json\n",
     "!/docs/renderer/generated/javascript-mutation-audit-v4.json\n"
     "!/docs/renderer/generated/javascript-mutation-audit-v5.json\n"),
    ("tools/migrate/rules.py",
     '    "javascript-mutation-audit-v4.json",\n',
     '    "javascript-mutation-audit-v5.json",\n'),
    ("tools/migrate/rules.py",
     "    # expanded-v35 manifest pins (written by generate_renderer_contract.py).",
     "    # expanded-v36 manifest pins (written by generate_renderer_contract.py)."),
    ("docs/alpha/rfcs/0005-wpt-script-translation.md",
     "renderer contract (`javascript-mutation-audit-v4.json`)",
     "renderer contract (`javascript-mutation-audit-v5.json`)"),
)


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def encoded(value: object) -> bytes:
    return (json.dumps(value, indent=2, sort_keys=True) + "\n").encode()


def pending(audit: dict) -> list[str]:
    return sorted(entry["test_id"] for entry in audit["entries"] if entry["disposition"] == PENDING)


def plan(cause: str, record: Path) -> dict[Path, bytes]:
    """Every file to write, with its bytes. Raises when an input is not as expected."""
    if MANIFEST.exists() or AUDIT.exists():
        raise ValueError("expanded-v36 or audit v5 already exists")
    prior_bytes = PRIOR.read_bytes()
    prior = json.loads(prior_bytes)
    old_audit_bytes = OLD_AUDIT.read_bytes()
    if prior["candidate_audit_sha256"] != sha256(old_audit_bytes):
        raise ValueError("expanded-v35 does not pin the committed audit v4")
    audit_bytes = contract.encoded(contract.javascript_disposition())
    if audit_bytes == old_audit_bytes:
        raise ValueError("the audit has not changed: no revision is needed")
    audit = json.loads(audit_bytes)
    additions = prior["additions"]
    if len(additions) != ADMITTED or additions != sorted(set(additions)):
        raise ValueError(f"expanded-v35 does not admit exactly {ADMITTED} sorted, unique additions")
    lowered = sorted(entry["test_id"] for entry in audit["entries"] if entry["disposition"] == "lowered-exact")
    if lowered != additions:
        raise ValueError("the recomputed audit's lowered-exact set is not v35's additions")

    manifest = dict(prior)
    manifest["candidate_audit"] = f"../../../docs/renderer/generated/{AUDIT.name}"
    manifest["candidate_audit_sha256"] = sha256(audit_bytes)
    manifest["policy"] = POLICY
    manifest["prior_manifest"] = PRIOR.name
    manifest["prior_manifest_sha256"] = sha256(prior_bytes)

    files = {AUDIT: audit_bytes, MANIFEST: encoded(manifest)}
    for name, old, new in REFERENCES:
        path = ROOT / name
        text = files.get(path, path.read_bytes()).decode()
        if text.count(old) != 1:
            raise ValueError(f"{name}: expected one occurrence of {old!r}")
        files[path] = text.replace(old, new).encode()

    before = set(pending(json.loads(old_audit_bytes)))
    now = pending(audit)
    gone = sorted(before - set(now))
    counts = json.loads(old_audit_bytes)["counts"]
    lines = [
        "# Expanded manifest v36, a policy-only revision",
        "",
        f"`{MANIFEST.relative_to(ROOT).as_posix()}` succeeds `{PRIOR.name}`. **No pixel run was made.** "
        f"It keeps the same {ADMITTED} additions and the same qualification evidence; only the candidate audit "
        f"changed, to `{AUDIT.name}`, written by `generate_renderer_contract.py` through "
        "`tools/qualification/revise_expanded_manifest.py`, which also wrote this record.",
        "",
        "| Disposition | Audit v4 | Audit v5 |",
        "| --- | ---: | ---: |",
    ]
    lines += [f"| {key} | {counts.get(key, 0)} | {audit['counts'].get(key, 0)} |"
              for key in sorted(set(counts) | set(audit["counts"]))]
    lines += ["", f"Pending candidates ({len(now)}), each to be measured at all four profiles before admission:", ""]
    lines += [f"- `{test_id}`" + (f" (new: {cause})" if test_id not in before else "") for test_id in now]
    if gone:
        lines += ["", "No longer pending:", ""] + [f"- `{test_id}`" for test_id in gone]
    lines += ["", "Follow-up: a complete four-profile matrix run of v36 under the census lock, then "
              "`requalify_expanded_manifest.py` for v37 (the measured route).", ""]
    files[record] = "\n".join(lines).encode()
    return files


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cause", required=True, help="why candidates are new, e.g. a commit and a schema row")
    parser.add_argument("--record", type=Path, required=True, help="the dated record to write in docs/progress")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    record = args.record if args.record.is_absolute() else ROOT / args.record
    files = plan(args.cause, record)
    for path, data in files.items():
        print(("would write " if args.dry_run else "wrote ") + path.relative_to(ROOT).as_posix())
        if not args.dry_run:
            path.write_bytes(data)
    if args.dry_run:
        print(files[record].decode())


if __name__ == "__main__":
    main()
