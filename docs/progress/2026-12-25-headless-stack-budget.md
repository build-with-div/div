# 25 December 2026: Debug stack budget for headless mounting

- On Windows MSVC debug builds, the image, node-ref and panic-policy doc examples each overflowed at a 1,024 KiB thread stack and passed at 1,040 KiB. With this change all three passed at 836 KiB and overflowed at 832 KiB in the same probe.
- Windows x64 unwind records and the overflow traces showed repeated block-flow frames of about 83 KiB, plus about 113 KiB for each pure inline child pass and 101 KiB in inline line breaking.
- Isolate multicolumn layout and interrupted inline reconstruction so ordinary recursive layout does not reserve their working space. No allocations added; the release optimizer can still inline the split paths. Release timings were not measured.
- `headless_stack_budget` mounts all three examples at 896 KiB and asserts that the click reports the listener panic. On Windows, all 42 active `divui` doc tests passed. Both stack budget test targets passed on Windows and Linux.

## Sources

Original work.
