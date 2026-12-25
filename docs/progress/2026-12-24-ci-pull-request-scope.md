# A pull request's own run leaves the Windows and template jobs to the queue

24 December 2026. Tool: `tools/ci/pr_scope.py`. Rules:
[What a pull request runs](../CI.md#what-a-pull-request-runs).

## Why

Each change needs one full CI run on its pull request and another in the merge
queue. The queue's run is the one that decides what reaches `main`. In five runs
of 24 December, `windows-msvc` took 44 to 81 minutes, `cli-template` 20 to 78 on
either system, and `rust-parity` 31 to 54.

## What changed

- On a pull request, `windows-msvc` and `cli-template` run in full only if the
  change touches platform code, CI, the CLI or its templates, dependencies or
  build scripts, or if the pull request has the label `full-ci`.
- If it changes documentation only, `rust-parity` stops early too, and the
  hardening workflow does not start.
- The merge queue, `main` and the weekly run are as before: every job in full.
- A run on `main` is no longer cancelled by the next merge.

**This changes when a check runs, not what it verifies.** A pull request's green
`windows-msvc` can now mean "left to the queue", so a failure on Windows can show
in the queue first.

## How it fails

Towards the full job. No job is conditional, because GitHub counts a skipped
required check as passed. Each heavy job runs, takes its decision after the
checkout, and every later step runs unless the answer is exactly `skip`. A failed
decision, a missing answer, or an event other than `pull_request` means the full
job.

## Evidence

- `python -m unittest tools.ci.test_pr_scope`, 12 tests:
  - a table of 27 cases of changed paths, with the expected result for each job;
  - the tool in a checkout of depth 1 of a merge commit, where `main` has moved on
    since the pull request's base, with and without the label, and with a failure;
  - every step after the decision carries the condition, and five edits that break
    this are found;
  - no Rust source names a file that counts as documentation.
- Replayed over the last 90 merges into `main`: `windows-msvc` and `cli-template`
  would have been left to the queue for 39 and `rust-parity` for 5. Of the 51 that
  would run in full, 13 touched only CI files besides shared code.
- **Skia archives on `main`:** the save step did run in both cancelled runs of
  24 December (51692228230 and 51693016043), in all three jobs that keep archives.
  It reported "0 Skia builds" each time: the runs were cancelled 5 to 8 minutes in,
  during the compile, so there was nothing to save.

## Named gaps

- No CI run of this change yet. This pull request touches CI files, so its own run
  is a full one; the first pull request with only shared code shows a short one.
- A change can break Windows without touching any file that the rule names.
