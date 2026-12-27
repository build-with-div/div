# Style sheets cannot crash or hang an app

26 December 2026. Repairs in `div-style`, and in the matcher and the custom properties of `div-engine`.

- **Errors before a character of several bytes** no longer panic: ranges end after the character, and the quoted text always starts and ends at whole ones.
- **`@supports` with CR LF, CR or FF** in its condition is read as with LF (CSS Syntax 3.3). The tokenizer does it, so its other callers get it too.
- **An integer out of range**, as in `z-index`, `order`, a counter or a grid line, is the nearest `i32` (CSS Values 4, section 5). A calculated number keeps every digit; the largest length of 33,554,428px limits lengths and percentages only.
- **Nesting has limits.** 100 open brackets in a value or a condition, as many as a typed `calc()` had before, 64 `var()` in each other's fallbacks, 32 selector lists in each other (the parents that `&` stands for included), 32 rules in each other, 512 operators in one typed `calc()`. Text past a limit is invalid, and the sheet's report says so.
- **`&` shares the parent's selectors** (`SelectorList`) instead of copying them. The rules of a sheet may stand for 2,097,152 simple selectors more than the sheet has bytes.
- **A combinator goes on after a failure only where that can change the result**, and one match asks only once whether an element matches a list that holds lists. The matcher takes no stack for the length of a selector.
- **`:has()` with a combinator before more than one compound**, such as `:has(> .a .b)` or `:has(+ .a > .b)`, also finds elements below the children and siblings (Selectors 4, section 4.5). It looked only at these themselves. It looks no further than the combinators lead, so a rule for each row of a list does not read every later row.
- **`var()` gives at most 2 MiB for a value** and 16 MiB for an element (CSS Variables 1, section 3.3). A chain of references takes no stack, whatever its length, and a value that is too long is not copied first.
- **`calc()` with 128 or more length factors** keeps its type.
- **`column-count`** keeps its value, but at most 65,536 columns are laid out. `calc(infinity)` asked for 2,147,483,647, each with memory of its own.
- **Line numbers in the report** are counted from one problem to the next, not from the start of the sheet for each.

## Verify

`cargo test -p div-style -p div-engine`; the tests of the limits, each on both sides and on a small stack, are `hostile_css` in both. One of them compares the matcher with a direct reading of Selectors 4 on random trees.

## Left

- Each `url()` text, and the image a document loaded for it, is kept until the process or the document ends. Releasing them needs a count of the styles that use an image, which neither has.
- Tens of thousands of distinct `@layer` names in one sheet are still compared with each other.
- Many elements that each compute large custom properties of their own still add up; the limits are for one element.
- The style sheets inside SVG files have a matcher of their own, which still tries every way to choose the elements.
- `column-count`, `orphans`, `widows`, `tab-size` and `line-clamp` still refuse an integer past 32 bits.
- A `calc()` that is a plain number is read 32 deep, as before; one with a length 100 deep.
- A grid line far out makes a million tracks, as before.
- The limits are this renderer's own numbers. What Chrome 147 does at each has not been recorded.
