# Div workspace instructions

## Repository

`main` is the source of truth. Div was imported from
[zhuowcui/open-ui](https://github.com/zhuowcui/open-ui) by
`tools/migrate/migrate.py`; that archived repository keeps the earlier
history, the retired C++/Blink backend, the sprint plans, the dated progress
logs and the agent memory. Link to it for history; do not copy it back.

Work is split into tracks (decision D2 in the [alpha plan](docs/alpha/plan.md)).
Each track works in its own git worktree on its own branch, with one focused
PR open at a time. Do not create PR stacks, merge or queue another track's
PR, force-push `main` or leave integration work for the user.

`main` changes only through the GitHub merge queue:

- When a PR's own CI is green, add it to the queue with
  `python tools/enqueue_pr.py <number>`. The queue runs the required checks
  on the PR merged with the latest `main` and the PRs ahead of it, and merges
  it when they pass.
- The script runs the `enqueuePullRequest` GraphQL mutation (the "Add to
  merge queue" button) with the PR's node id and head commit from
  `gh pr view <number> --json id,headRefOid`:
  `gh api graphql -f query='mutation($id:ID!,$sha:GitObjectID){enqueuePullRequest(input:{pullRequestId:$id,expectedHeadOid:$sha}){mergeQueueEntry{state position}}}' -f id=<node id> -f sha=<head sha>`.
  `gh pr merge --merge` fails here: gh asks GitHub for auto-merge, which this
  repository does not allow.
- The PR needs no manual rebase unless GitHub reports a conflict or its queue
  run fails.
- If the queue run fails, the PR leaves the queue. Fix it (rebase when the
  failure comes from `main`), wait for its own CI, and queue it again.
- Never merge with `--admin`, use `--auto`, or otherwise bypass the queue.
- Start the track's next PR from the new `main`.

Keep temporary builds and comparison output under the ignored `out/`
directory, and give each worktree its own `CARGO_TARGET_DIR` there (for
example `out\cargo-<track>`): concurrent builds in one target directory block
and invalidate each other.

## Licensing

Div contains only original code and code from permissively licensed
sources, with their notices. [LICENSING.md](LICENSING.md) is the rule; in
short:

- Write original code, implement from specifications, or port from a source
  under an allowed licence (MIT, MIT-0, BSD-2-Clause, BSD-3-Clause,
  Apache-2.0, ISC, Zlib, BSL-1.0, 0BSD, CC0-1.0, Unicode-3.0,
  Unicode-DFS-2016). Never read, copy, translate or port code under any
  other licence, or code whose licence is unknown.
- Fetch upstream files only with `tools/licensing/fetch_upstream.py`. Do not
  open upstream source any other way.
- Record every port, and every new upstream citation, in
  `licensing/ledger.toml`, then run
  `python tools/licensing/generate_notices.py`. Keep upstream notices.
- New dependencies must be under allowed licences, transitively, and must
  not regress quality.
- Give every PR a *Sources* section: original work, specifications, ported
  ledger ids or new dependencies.
- Do not edit provenance comments in files awaiting reimplementation except
  in a PR that replaces the whole file or changes the ledger.

## Track ownership

| Track | Owns |
| --- | --- |
| setup | `AGENTS.md`, `docs/alpha/plan.md`, `docs/progress/tracks/README.md`, `tools/skia_prebuilt.py`, `tools/qualification/census_lock.py`, `tools/fidelity_data.py`, `tools/enqueue_pr.py`, `tools/migrate/` |
| engine | `crates/div-{style,style-derive,layout,paint,text,engine,geometry,dom,compositor}`, `tests/fidelity/pixel-compare` and the qualification tooling (`tools/qualification`, `tools/coverage`, `tools/wpt`, `tools/accountability`) |
| framework | `crates/divui`, `crates/div-platform`, `crates/div-macros`, `crates/div-cli`, `crates/div-ffi` |
| components | `crates/div-components` and `tests/fidelity/components`, using the public `divui` crate only |
| website | `site/` and `brand/` |
| docs (later) | `docs/guide/` and the API reference |

Paths no track owns (the workspace `Cargo.toml` and `Cargo.lock`,
`.github/workflows`, `examples`, `vendor`) may be changed by any track in a
focused PR; keep such edits minimal.

A change to an API or behavior that another track depends on goes through a
one-page RFC under `docs/alpha/rfcs/` (problem, proposal, affected tracks,
migration). Merge the RFC first, or with the change once the affected tracks
have agreed.

## Shared machine resources

- Only one full census runs at a time on a machine (about 75 minutes, 16
  jobs in WSL). Run it under the lock:
  `python3 tools/qualification/census_lock.py run --wait -- <census command>`.
  Waiters take the lock first come, first served, and `census_lock.py
  status` names the holder and the queue. Use `release --force` only after
  checking that the holder's census has ended, and `release --force --ticket
  <name>` only for a waiter that has exited. Focused tests need no lock.
  The lock, like the Skia archives below, lives in the machine's shared
  `out/`: `DIV_SHARED_OUT` if set, else `out/` of the outermost main
  checkout, so a clone kept under another checkout's `out/` shares it.
- Name each directory a locked run writes to with `--write-dir` (repeatable).
  The lock refuses to start unless each one's drive has 50 GB free and the
  shared `out/` drive has 20 GB, and it stops the run and its processes if a
  write drive falls below 30 GB or the shared `out/` drive below 20 GB (exit
  28). `census_lock.py disk --write-dir <dir>` prints the check. A lock held
  from WSL cannot stop Windows grandchildren: killing its tree ends the
  `.exe` it started through interop (`powershell.exe`), but that process's
  own Windows children (`cargo.exe`, `rustc.exe`) keep running. A run that
  builds on Windows takes the lock from Windows Python instead, whose stop
  (`taskkill /T`) ends the Windows tree and the Linux processes it started
  through `wsl.exe`.
- On Windows, build Skia once per set of build inputs with
  `tools/skia_prebuilt.py` and install it in each worktree, as described in
  [the development guide](docs/DEVELOPMENT.md).
- The census, the frozen-archive audit and several ledger checks read the
  evidence in [div-fidelity-data](https://github.com/build-with-div/div-fidelity-data).
  Run `python3 tools/fidelity_data.py fetch` first (`--profile all` for the
  older evidence). The files it restores are ignored by git and never edited;
  new evidence goes into a new data commit and a new pin in
  `fidelity-data.lock`.

## Read before continuing

- `docs/alpha/plan.md` and your track's file in `docs/progress/tracks/`.
- `docs/status.md`, `docs/renderer/contract.md`, `docs/engineering-principles.md`.
- `CONTRIBUTING.md` and `docs/DEVELOPMENT.md`.

## Progress and review

Each track records its progress in `docs/progress/tracks/<track>.md`.
Detailed records of a single change go in their own dated files under
`docs/progress/`.

Document each accepted behavior change and each remaining failure with its
owning subsystem, exact source, verification command and result. Distinguish
tests of the working branch from historical or private-source measurements.
Do not add selected results to a full census or claim unmeasured
qualification. Keep generated evidence reproducible and never weaken an
exactness gate. Engine changes must show no census or coverage regression
(decision D4).

Keep each PR focused on one repair or coherent feature. Stop feature work at
a requested review checkpoint; do not grow a paused PR with unrelated work.
The native clipping test that failed at the 17 October checkpoint
(`actual_native_scrollbar_frames_are_clipped_independently_of_track_and_thumb_ink`
in `crates/div-engine/tests/native_resize_control_clip.rs`) now passes on
Linux and Windows CI. This experimental integration still does not establish
renderer or release qualification.
