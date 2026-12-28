# Text: one usable family for an installed name on Linux

Owner: fonts (`div-text`).

**Fault.** Fontconfig's rules can make one name stand for several installed families. Skia's font manager lists the faces of all of them in the order of the font files, and Div took the first with the right style. On GitHub's ubuntu-24.04 runner `font-family: monospace` gave a Type 1 font. It has no tables, so text fields got width 0 and two tests of the C interface failed.

**Repair.** A name stands for the family that Fontconfig ranks first among those with a TrueType or CFF face. Faces without tables are left out for text, `local()`, `unicode-range` and the fallback of a character. A name without a usable face counts as not installed. The chosen family is looked up by the name that the rules use for it, so `Arial Narrow` stays narrow where a font has the names `Arial` and `Arial Narrow`. The choice is made once per name and font collection, from Fontconfig's list of fonts and without opening their files. Windows is unchanged.

**Evidence.**
- Runner: `monospace` gives DejaVu Sans Mono, as in Chrome, and both tests of the C interface pass.
- `linux_faces_tests.rs` writes a Type 1 font, renamed copies of the fixture fonts and Fontconfig rules. Its two tests that use them fail with the old choice. Chrome 147 takes the same faces for these names.

**Cost** of `system-ui, sans-serif`, unoptimised build, one collection, rules that name 40 families for `sans-serif`. Two runs, each the median of seven collections:

| Fonts | First, before | First, after | Each new size, before | Each new size, after |
|---|---|---|---|---|
| about 1,000 | 35 to 40 ms | 4 to 5 ms | 35 to 36 ms | 2 to 3 ms |
| about 3,000 | 90 to 98 ms | 6 ms | 88 to 95 ms | 3 to 4 ms |

The first lookup in a process also loads Fontconfig's rules a second time: 10 to 11 ms in all with 1,000 fonts and 11 to 15 ms with 3,000 (before: 40 and 101 to 107 ms). With few installed fonts it is about 2 ms slower than before, and a new size costs the same.

**Gaps.**
- Chrome maps `serif`, `sans-serif`, `cursive`, `fantasy` and the initial font to families of its settings, and tries `Arial` for `Helvetica`. Div asks Fontconfig for these names, so on the runner they still give other faces.
- Where a rule replaces a name by a family that cannot be used and then by another one, Div takes the other one. Chrome does so only for `serif`, `sans` and `monospace` and for a replacement with the same widths, such as Liberation Sans for `Arial`. For the rest it goes on to the next name of `font-family`.
- Fontconfig before 2.13.93 is not safe to use from two threads at a time. Div's calls have a lock and Skia's have another, so calls of both can still meet there.
- A family installed while an app runs can be missing from the ranking until the app starts again. If the files of the chosen family are removed or renamed, for example by a package update, its name has no face until then, although another family could take its place.
