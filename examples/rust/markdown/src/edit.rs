//! What the toolbar and the keys do to the text. Each function takes the
//! text and the selection, in bytes, and returns one replacement.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub range: Range<usize>,
    pub text: String,
    /// The selection afterwards.
    pub select: Range<usize>,
}

/// Puts `mark` around the selection, or takes it away.
pub fn wrap(source: &str, selected: Range<usize>, mark: &str) -> Edit {
    let inside = &source[selected.clone()];
    let length = mark.len();
    if source[..selected.start].ends_with(mark) && source[selected.end..].starts_with(mark) {
        let start = selected.start - length;
        return Edit {
            range: start..selected.end + length,
            text: inside.to_owned(),
            select: start..start + inside.len(),
        };
    }
    if inside.len() >= 2 * length && inside.starts_with(mark) && inside.ends_with(mark) {
        let bare = &inside[length..inside.len() - length];
        return Edit {
            text: bare.to_owned(),
            select: selected.start..selected.start + bare.len(),
            range: selected,
        };
    }
    Edit {
        text: format!("{mark}{inside}{mark}"),
        select: selected.start + length..selected.end + length,
        range: selected,
    }
}

/// Makes the selection a link and selects its address.
pub fn link(source: &str, selected: Range<usize>) -> Edit {
    let inside = &source[selected.clone()];
    let title = if inside.is_empty() { "link" } else { inside };
    let address = selected.start + title.len() + 3;
    Edit {
        text: format!("[{title}](https://)"),
        select: address..address + "https://".len(),
        range: selected,
    }
}

/// The whole lines the selection touches, without the last line ending.
fn lines(source: &str, selected: &Range<usize>) -> Range<usize> {
    let start = source[..selected.start].rfind('\n').map_or(0, |at| at + 1);
    // A selection that ends at the start of a line does not touch it.
    let last = match selected.end > selected.start && source[..selected.end].ends_with('\n') {
        true => selected.end - 1,
        false => selected.end,
    };
    let end = source[last..]
        .find('\n')
        .map_or(source.len(), |at| last + at);
    start..end
}

/// Starts each selected line with `mark`, or takes it away when all have it.
/// `1. ` counts up.
pub fn prefix(source: &str, selected: Range<usize>, mark: &str) -> Edit {
    let range = lines(source, &selected);
    let old = &source[range.clone()];
    let numbered = mark == "1. ";
    let marked = |line: &str| match numbered {
        true => number(line).map(|(_, length)| length),
        false => line.starts_with(mark).then_some(mark.len()),
    };
    let remove = old.split('\n').all(|line| marked(line).is_some());
    let new: Vec<String> = old
        .split('\n')
        .enumerate()
        .map(|(index, line)| match marked(line) {
            Some(length) if remove => line[length..].to_owned(),
            Some(_) if !numbered => line.to_owned(),
            _ if numbered => format!("{}. {line}", index + 1),
            _ => format!("{mark}{line}"),
        })
        .collect();
    replace_lines(range, selected, old, new.join("\n"))
}

/// Selects the new lines, or keeps the caret behind the same text.
fn replace_lines(range: Range<usize>, selected: Range<usize>, old: &str, new: String) -> Edit {
    let select = if selected.is_empty() {
        let behind = old.len() - (selected.start - range.start);
        let caret = range.start + new.len().saturating_sub(behind);
        caret..caret
    } else {
        range.start..range.start + new.len()
    };
    Edit {
        range,
        text: new,
        select,
    }
}

/// Makes the lines a heading one level deeper: none, 1, 2, 3, none.
pub fn heading(source: &str, selected: Range<usize>) -> Edit {
    let range = lines(source, &selected);
    let old = &source[range.clone()];
    let level = old.bytes().take_while(|byte| *byte == b'#').count();
    let bare = match level {
        0 => old,
        level => old[level..].trim_start(),
    };
    let new = match level {
        0..=2 => format!("{} {bare}", "#".repeat(level + 1)),
        _ => bare.to_owned(),
    };
    replace_lines(range, selected, old, new)
}

/// Puts the lines into a fenced code block.
pub fn code_block(source: &str, selected: Range<usize>) -> Edit {
    let range = lines(source, &selected);
    let inside = &source[range.clone()];
    let caret = range.start + 3;
    Edit {
        text: format!("```\n{inside}\n```"),
        select: caret..caret,
        range,
    }
}

/// Moves the selected lines two or four columns to the right or back.
pub fn indent(source: &str, selected: Range<usize>, back: bool) -> Option<Edit> {
    let range = lines(source, &selected);
    let old = &source[range.clone()];
    let item = marker(old.trim_start()).is_some();
    if selected.is_empty() && !back && !item {
        // The caret in ordinary text: up to the next multiple of four.
        let column = source[range.start..selected.start].chars().count();
        let text = " ".repeat(4 - column % 4);
        let caret = selected.start + text.len();
        return Some(Edit {
            range: selected,
            text,
            select: caret..caret,
        });
    }
    // An item goes below the content of the one before it.
    let width = match marker(old.trim_start()) {
        Some(Marker { width, .. }) => width.min(4),
        None => 4,
    };
    let new: Vec<String> = old
        .split('\n')
        .map(|line| {
            if back {
                let spaces = line.bytes().take_while(|byte| *byte == b' ').count();
                line[spaces.min(width)..].to_owned()
            } else if line.is_empty() {
                String::new()
            } else {
                format!("{}{line}", " ".repeat(width))
            }
        })
        .collect();
    let new = new.join("\n");
    (new != old).then(|| replace_lines(range, selected, old, new))
}

struct Marker {
    /// What the next item starts with.
    next: String,
    /// The marker's columns, without a task's box.
    width: usize,
    /// Its bytes, with the box.
    length: usize,
}

/// The number at the start of a line and the length of `12. `.
fn number(line: &str) -> Option<(u64, usize)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=9).contains(&digits) || !line[digits..].starts_with(". ") {
        return None;
    }
    Some((line[..digits].parse().ok()?, digits + 2))
}

fn marker(line: &str) -> Option<Marker> {
    if line.starts_with("> ") {
        return Some(Marker {
            next: "> ".to_owned(),
            width: 2,
            length: 2,
        });
    }
    let (mut next, width) = match number(line) {
        Some((value, length)) => (format!("{}. ", value + 1), length),
        None if line.starts_with(['-', '*', '+']) && line[1..].starts_with(' ') => {
            (line[..2].to_owned(), 2)
        }
        None => return None,
    };
    let mut length = width;
    if ["[ ] ", "[x] ", "[X] "]
        .iter()
        .any(|task| line[width..].starts_with(task))
    {
        next.push_str("[ ] ");
        length += 4;
    }
    Some(Marker {
        next,
        width,
        length,
    })
}

/// Enter in a list or quote: the next item, or out of the list when the item
/// is empty. `None` where Enter is only a line ending.
pub fn enter(source: &str, selected: Range<usize>) -> Option<Edit> {
    if !selected.is_empty() {
        return None;
    }
    let caret = selected.start;
    let start = source[..caret].rfind('\n').map_or(0, |at| at + 1);
    let before = &source[start..caret];
    let spaces = before.len() - before.trim_start_matches(' ').len();
    let marker = marker(&before[spaces..])?;
    if before[spaces + marker.length..].trim().is_empty() {
        let rest_is_empty = source[caret..].is_empty() || source[caret..].starts_with('\n');
        return rest_is_empty.then(|| Edit {
            range: start..caret,
            text: String::new(),
            select: start..start,
        });
    }
    let text = format!("\n{}{}", &before[..spaces], marker.next);
    let caret = caret + text.len();
    Some(Edit {
        range: selected,
        text,
        select: caret..caret,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Applies `edit` to a text whose selection is written `<...>`.
    fn apply(marked: &str, edit: impl Fn(&str, Range<usize>) -> Option<Edit>) -> String {
        let start = marked.find('<').unwrap();
        let end = marked.find('>').unwrap() - 1;
        let source = marked.replace(['<', '>'], "");
        let Some(edit) = edit(&source, start..end) else {
            return marked.to_owned();
        };
        let mut text = source;
        text.replace_range(edit.range, &edit.text);
        text.insert(edit.select.end, '>');
        text.insert(edit.select.start, '<');
        text
    }

    #[test]
    fn the_toolbar_sets_and_removes_marks() {
        let bold = |text: &str| apply(text, |source, at| Some(wrap(source, at, "**")));
        assert_eq!(bold("a <é> c"), "a **<é>** c");
        assert_eq!(bold("a **<é>** c"), "a <é> c");
        assert_eq!(bold("a <**b**> c"), "a <b> c");
        let list = |text: &str| apply(text, |source, at| Some(prefix(source, at, "- ")));
        assert_eq!(list("x\n<a\nb>\ny"), "x\n<- a\n- b>\ny");
        assert_eq!(list("<- a\n- b>"), "<a\nb>");
        assert_eq!(list("one<>"), "- one<>");
        let numbers = |text: &str| apply(text, |source, at| Some(prefix(source, at, "1. ")));
        assert_eq!(numbers("<a\nb>"), "<1. a\n2. b>");
        assert_eq!(numbers("<1. a\n2. b>"), "<a\nb>");
        let title = |text: &str| apply(text, |source, at| Some(heading(source, at)));
        assert_eq!(title("ab<>"), "# ab<>");
        assert_eq!(title("### ab<>"), "ab<>");
        assert_eq!(
            apply("a <b>", |source, at| Some(link(source, at))),
            "a [b](<https://>)"
        );
    }

    #[test]
    fn enter_and_tab_know_lists() {
        assert_eq!(apply("- a<>", enter), "- a\n- <>");
        assert_eq!(apply("  9. a<>b", enter), "  9. a\n  10. <>b");
        assert_eq!(apply("- [x] a<>", enter), "- [x] a\n- [ ] <>");
        assert_eq!(apply("- a\n- <>", enter), "- a\n<>");
        assert_eq!(apply("text<>", enter), "text<>");
        let tab = |text: &str| apply(text, |source, at| indent(source, at, false));
        let back = |text: &str| apply(text, |source, at| indent(source, at, true));
        assert_eq!(tab("- a<>"), "  - a<>");
        assert_eq!(tab("1. a<>"), "   1. a<>");
        assert_eq!(tab("ab<>"), "ab  <>");
        assert_eq!(back("  - a<>"), "- a<>");
        assert_eq!(back("a<>"), "a<>");
    }
}
