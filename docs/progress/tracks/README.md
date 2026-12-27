# Track progress

Each alpha track (see the [alpha plan](../../alpha/plan.md) and the
[workspace instructions](../../../AGENTS.md)) keeps one progress file here,
`<track>.md`: `setup.md`, `engine.md`, `framework.md`, `components.md` and
`fidelity.md`. A track edits only its own file, so parallel PRs do not
conflict. On 24 and 25 December 2026 many changes were made side by side; each
wrote only its own dated file, and the newest entry of each track links them. The history before the alpha tracks stays in the archived Open UI
repository.

Add the newest entry at the top. Each entry has a dated heading and states:

- what changed, and the PR that merged it;
- the owning subsystem and exact source;
- each verification command, where it ran (Windows, WSL or CI) and its
  result;
- what remains failing or unmeasured.

Put a long record of one change in its own dated file under
`docs/progress/` and link it from the entry.
