# Welcome to Markdown ![Div](div.png)

Write on the left, and read the page on the right. It is a **real app**
made with *Div*: no web view and no JavaScript.

## What it shows

- **Bold**, *italic*, ~~struck out~~ and `inline code`
- Lists, also inside lists
  - with their own marks
    - at every level
- [Links](https://github.com/build-with-div/div) and <https://commonmark.org/>

1. Numbered lists
2. count by themselves
   1. also inside
   2. one another

### Tasks

- [x] Write a parser
- [x] Show the page
- [ ] Click this box and look at the text

### A table

| Feature       | Where        | Speed |
| :------------ | :----------: | ----: |
| Headings      | `#`          |  fast |
| Tables        | pipes        |  fast |
| Code          | three ticks  |  fast |

### Code

```rust
/// Counts the words of a text.
fn words(text: &str) -> usize {
    let count = text.split_whitespace().count(); // 42
    println!("{count} words");
    count
}
```

> Quotes stand apart from the text around them,
> and can hold *anything*.

> [!TIP]
> Ctrl+B makes the selection bold, and Ctrl+K a link.

---

Notes go to the end of the page.[^1] See [the top](#what-it-shows) again.

[^1]: Like this one.
