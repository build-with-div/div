# 25 December 2026: Windows lock-file removal

A waiting reader can deny deletion briefly while it reads a lock or ticket. All six removal sites now retry Windows errors 5 and 32 for up to 250 ms. Missing files, ownership checks, stale-record handling and queue ordering are unchanged.

Two tests exercise forced release with a real open reader: one releases the handle after the first failed deletion, and the other leaves it open until the original error is raised. The local execution guard blocked running the unittest module; the new tests have not been verified locally.

## Sources

Original work.
