# Cheaper compile settings for the Rust jobs

24 December 2026. Settings: [Compile settings](../CI.md#compile-settings).

## What dominates `windows-msvc`

Minutes per step in run 51684519278 (a fast runner) and run 51684465357 (a slow
one), both of 24 December:

| Step | Fast | Slow |
| --- | ---: | ---: |
| Run the headless workspace tests | 21.6 | 37.6 |
| Build the headless workspace | 15.4 | 14.8 |
| Build and smoke the Win32 desktop runtime | 8.4 | 13.1 |
| Everything else | 6.1 | 8.5 |
| **Job** | **51.5** | **74.0** |

From the two logs:

- The headless test step compiles for 9.2 minutes on the fast runner and 12.4 on
  the slow one, then runs tests for 12.4 and 25.2.
- The workspace build ends with `pixel_compare` alone, 5.9 and 9.3 minutes: one
  binary from 173 MB of source. The job compiles it once, in this step. On a local
  machine its compiler process had reached 16.3 GB of private memory after 775 s
  of CPU time, unfinished, with the settings CI used. The runner has 16 GB.
- While tests run, 2.8 and 2.2 of the 4 test threads are busy on average, because
  test binaries run one after another. Perfect packing would save at most 4 and 13
  minutes. This is an estimate from the times at which tests finished.

## What changed

Four jobs compile without incremental state and with line tables instead of full
debug info. No step, test, optimisation level or assertion changes.

## Evidence

Compiling all `div-engine` tests on Windows, with their dependencies built before:

| | Before | After |
| --- | ---: | ---: |
| CPU time | 11 min 12 s | 5 min 4 s |
| Time | 2 min 27 s | 1 min 29 s |
| Peak memory | 4.2 GB | 2.2 GB |

## Named gaps

- Not measured in CI yet. This change's own run is a full one and shows it.
- Not measured for `pixel_compare`, because one local build of it takes the memory
  of the whole machine.
