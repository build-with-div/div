# 25 December 2026: Windows lock-file removal

A waiting reader can deny deletion briefly while it reads a lock or ticket. All six removal sites now retry Windows errors 5 and 32 for up to 250 ms. Missing files, ownership checks, stale-record handling and queue ordering are unchanged.

Two tests exercise forced release with a real open reader: one releases the handle after the first failed deletion, and the other leaves it open until the original error is raised.

The race showed in the merge queue on 26 December: `test_waiters_take_the_lock_in_the_order_they_queued` failed once with WinError 32 on a change that doesn't touch this tool.

`python -m unittest tools.qualification.test_census_lock`: on Windows all 29 tests passed in ten runs, five at a time; on Linux 27 passed and the two Windows-only tests were skipped.

## Sources

Original work.
