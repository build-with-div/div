//! Colours for code blocks: comments, strings, numbers, keywords, names of
//! types and of functions. It reads tokens and knows no grammar.

pub type Part<'a> = (Option<&'static str>, &'a str);

struct Language {
    names: &'static str,
    line_comment: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    /// Characters that open and close a string.
    quotes: &'static str,
    /// Between spaces.
    keywords: &'static str,
    ignore_case: bool,
}

const C_BLOCK: Option<(&str, &str)> = Some(("/*", "*/"));

const LANGUAGES: &[Language] = &[
    Language {
        names: " rust rs ",
        line_comment: &["//"],
        block_comment: C_BLOCK,
        quotes: "\"",
        keywords:
            " as async await break const continue crate dyn else enum extern false fn for if \
            impl in let loop match mod move mut pub ref return self Self static struct super trait \
            true type union unsafe use where while ",
        ignore_case: false,
    },
    Language {
        names: " javascript js jsx typescript ts tsx mjs ",
        line_comment: &["//"],
        block_comment: C_BLOCK,
        quotes: "\"'`",
        keywords:
            " abstract as async await break case catch class const continue debugger default \
            delete do else enum export extends false finally for from function get if implements \
            import in instanceof interface let new null of private protected public readonly \
            return set static super switch this throw true try type typeof undefined var void \
            while with yield ",
        ignore_case: false,
    },
    Language {
        names: " python py ",
        line_comment: &["#"],
        block_comment: Some(("\"\"\"", "\"\"\"")),
        quotes: "\"'",
        keywords: " and as assert async await break class continue def del elif else except False \
            finally for from global if import in is lambda None nonlocal not or pass raise return \
            self True try while with yield match case ",
        ignore_case: false,
    },
    Language {
        names: " c h cpp c++ cc hpp java cs csharp c# go golang swift kotlin kt dart php zig ",
        line_comment: &["//"],
        block_comment: C_BLOCK,
        quotes: "\"'`",
        keywords: " abstract auto base bool break byte case catch chan char class const continue \
            default defer delete do double else enum explicit extends extern false final finally \
            float for foreach friend fun func go goto guard if implements import in inline \
            instanceof int interface internal is let long map namespace new nil null nullptr \
            object operator out override package private protected public range readonly ref \
            return select short signed sizeof static string struct super switch template this \
            throw throws true try type typedef typename union unsafe unsigned using val var \
            virtual void volatile when while yield ",
        ignore_case: false,
    },
    Language {
        names: " bash sh shell zsh console ",
        line_comment: &["#"],
        block_comment: None,
        quotes: "\"'",
        keywords: " case do done elif else esac export fi for function if in local return then \
            until while echo cd set source sudo ",
        ignore_case: false,
    },
    Language {
        names: " powershell ps1 pwsh ",
        line_comment: &["#"],
        block_comment: Some(("<#", "#>")),
        quotes: "\"'",
        keywords: " begin break catch continue do else elseif end finally for foreach function if \
            in param process return switch throw try until while ",
        ignore_case: true,
    },
    Language {
        names: " toml yaml yml ini conf dockerfile makefile make ",
        line_comment: &["#", ";"],
        block_comment: None,
        quotes: "\"'",
        keywords: " true false null yes no on off FROM RUN COPY CMD ENTRYPOINT ENV WORKDIR ",
        ignore_case: false,
    },
    Language {
        names: " json json5 jsonc ",
        line_comment: &["//"],
        block_comment: C_BLOCK,
        quotes: "\"",
        keywords: " true false null ",
        ignore_case: false,
    },
    Language {
        names: " css scss less ",
        line_comment: &[],
        block_comment: C_BLOCK,
        quotes: "\"'",
        keywords: " @media @supports @layer @import @container @property @keyframes @font-face \
            !important ",
        ignore_case: true,
    },
    Language {
        names: " html xml svg ",
        line_comment: &[],
        block_comment: Some(("<!--", "-->")),
        quotes: "\"'",
        keywords: " ",
        ignore_case: true,
    },
    Language {
        names: " sql ",
        line_comment: &["--"],
        block_comment: C_BLOCK,
        quotes: "'\"",
        keywords: " add all alter and as asc begin between by case commit constraint count create \
            default delete desc distinct drop else end exists foreign from group having if in \
            index inner insert into is join key left like limit not null on or order outer \
            primary references right rollback select set table then union unique update values \
            view when where with ",
        ignore_case: true,
    },
];

/// Splits `source` into parts with a class or none. An unknown language is
/// one plain part.
pub fn highlight<'a>(language: &str, source: &'a str) -> Vec<Part<'a>> {
    let name = format!(" {} ", language.to_ascii_lowercase());
    if name == " diff " || name == " patch " {
        return diff(source);
    }
    let Some(language) = LANGUAGES
        .iter()
        .find(|known| !name.trim().is_empty() && known.names.contains(&name))
    else {
        return vec![(None, source)];
    };
    let mut parts: Vec<Part> = Vec::new();
    let mut plain = 0;
    let mut at = 0;
    while at < source.len() {
        let (class, length) = token(language, source, at);
        if class.is_some() {
            if plain < at {
                parts.push((None, &source[plain..at]));
            }
            parts.push((class, &source[at..at + length]));
            plain = at + length;
        }
        at += length;
    }
    if plain < source.len() {
        parts.push((None, &source[plain..]));
    }
    parts
}

fn diff(source: &str) -> Vec<Part<'_>> {
    source
        .split_inclusive('\n')
        .map(|line| {
            let class = match line.as_bytes().first() {
                Some(b'+') => Some("tok-added"),
                Some(b'-') => Some("tok-removed"),
                Some(b'@') => Some("tok-comment"),
                _ => None,
            };
            (class, line)
        })
        .collect()
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// The class and the length of what starts at `at`.
fn token(language: &Language, source: &str, at: usize) -> (Option<&'static str>, usize) {
    let rest = &source[at..];
    let before = source[..at].chars().next_back();
    if let Some((open, close)) = language.block_comment {
        if let Some(inside) = rest.strip_prefix(open) {
            let length = inside
                .find(close)
                .map_or(rest.len(), |end| open.len() + end + close.len());
            return (Some("tok-comment"), length);
        }
    }
    // `#` and `;` start a comment only after a space, as in `a#b`.
    let apart = before.is_none_or(char::is_whitespace);
    if language
        .line_comment
        .iter()
        .any(|mark| rest.starts_with(mark) && (apart || mark.len() > 1))
    {
        return (Some("tok-comment"), rest.find('\n').unwrap_or(rest.len()));
    }
    let Some(first) = rest.chars().next() else {
        return (None, 0);
    };
    if language.quotes.contains(first) {
        return (Some("tok-string"), string(rest, first));
    }
    if first == '\'' && language.names.contains(" rust ") {
        // A character, and not a lifetime.
        let mut characters = rest.char_indices().skip(1);
        let end = match characters.next() {
            Some((_, '\\')) => rest[2..]
                .char_indices()
                .skip(1)
                .find(|(_, c)| *c == '\'')
                .map(|(end, _)| end + 3)
                .filter(|end| *end < 12),
            Some(_) => characters
                .next()
                .filter(|(_, c)| *c == '\'')
                .map(|(end, _)| end + 1),
            None => None,
        };
        return end.map_or((None, 1), |end| (Some("tok-string"), end));
    }
    if first.is_ascii_digit() {
        let end = rest
            .find(|c: char| !is_word(c) && c != '.')
            .unwrap_or(rest.len());
        let number = rest[..end].trim_end_matches('.');
        // `0..5` is two numbers.
        let length = number.find("..").unwrap_or(number.len());
        return (Some("tok-number"), length);
    }
    if !is_word(first) && !matches!(first, '@' | '!') {
        return (None, first.len_utf8());
    }
    let end = rest[first.len_utf8()..]
        .find(|c: char| !is_word(c) && !(c == '-' && first == '@'))
        .map_or(rest.len(), |end| end + first.len_utf8());
    let word = &rest[..end];
    let known = match language.ignore_case {
        true => word.to_ascii_lowercase(),
        false => word.to_owned(),
    };
    let class = if language.keywords.contains(&format!(" {known} ")) {
        Some("tok-keyword")
    } else if !is_word(first) {
        None
    } else if language.names.contains(" html ") {
        matches!(before, Some('<' | '/')).then_some("tok-keyword")
    } else if matches!(rest[end..].chars().next(), Some('(' | '!')) {
        Some("tok-function")
    } else if first.is_uppercase() && language.names.contains(" rust ") {
        Some("tok-type")
    } else {
        None
    };
    (class, end)
}

/// The length of a string with its quotes. One that is not closed ends with
/// its line; a template goes on.
fn string(rest: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, character) in rest.char_indices().skip(1) {
        match character {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' if quote != '`' => return at,
            c if c == quote => return at + c.len_utf8(),
            _ => {}
        }
    }
    rest.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_keeps_its_text_and_gets_classes() {
        let source = "// é\nlet a: Vec<'a> = f(\"x\\\"\", 'c', 1..2);\n";
        let parts = highlight("rust", source);
        assert_eq!(parts.iter().map(|part| part.1).collect::<String>(), source);
        for part in [
            (Some("tok-comment"), "// é"),
            (Some("tok-keyword"), "let"),
            (Some("tok-type"), "Vec"),
            (Some("tok-function"), "f"),
            (Some("tok-string"), "\"x\\\"\""),
            (Some("tok-string"), "'c'"),
            (Some("tok-number"), "1"),
            (Some("tok-number"), "2"),
        ] {
            assert!(parts.contains(&part), "{part:?} in {parts:?}");
        }
        assert_eq!(highlight("none-such", "a \"b\""), [(None, "a \"b\"")]);
    }
}
