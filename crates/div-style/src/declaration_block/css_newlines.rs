//! Newlines in CSS strings and escapes (CSS Syntax 3, sections 3.3 and
//! 4.3.5): a string breaks off at the end of its line, unless a `\` stands
//! before it.

/// Whether a string that has no closing quote yet breaks off at `byte`.
pub(crate) fn ends_string(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r' | b'\x0c')
}

/// The last byte that the `\` at `index` escapes. A carriage return and the
/// line feed after it are one newline.
pub(crate) fn escape_end(bytes: &[u8], index: usize) -> usize {
    if bytes.get(index + 1..index + 3) == Some(b"\r\n") {
        index + 2
    } else {
        index + 1
    }
}
