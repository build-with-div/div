//! One source line and how far it has been read, in bytes and in columns.
//!
//! Tabs are not replaced, but where white space gives the structure they
//! reach to the next multiple of four columns (CommonMark 2.2). A container's
//! marker can take a part of a tab; what is left of it stays.

#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub text: &'a str,
    /// The next byte to read.
    pub at: usize,
    column: usize,
    /// Columns of the tab at `at` that are already used.
    used: usize,
}

impl<'a> Line<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            at: 0,
            column: 0,
            used: 0,
        }
    }

    pub fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    /// The rest without its indentation.
    pub fn trimmed(&self) -> &'a str {
        self.rest().trim_start_matches([' ', '\t'])
    }

    pub fn is_blank(&self) -> bool {
        self.trimmed().is_empty()
    }

    /// Columns of white space before the next character.
    pub fn indent(&self) -> usize {
        let mut column = self.column;
        for byte in self.rest().bytes() {
            match byte {
                b' ' => column += 1,
                b'\t' => column += 4 - column % 4,
                _ => break,
            }
        }
        column - self.column
    }

    /// Reads up to `columns` columns of white space.
    pub fn skip_columns(&mut self, columns: usize) {
        let mut left = columns;
        while left > 0 {
            match self.rest().as_bytes().first() {
                Some(b' ') => {
                    self.at += 1;
                    self.column += 1;
                    left -= 1;
                }
                Some(b'\t') => {
                    let width = 4 - self.column % 4;
                    let take = width.min(left);
                    self.column += take;
                    left -= take;
                    if take == width {
                        self.at += 1;
                        self.used = 0;
                    } else {
                        self.used += take;
                    }
                }
                _ => return,
            }
        }
    }

    pub fn skip_indent(&mut self) {
        self.skip_columns(self.indent());
    }

    /// Reads `bytes` bytes that are not tabs.
    pub fn skip_bytes(&mut self, bytes: usize) {
        self.column += self.text[self.at..self.at + bytes].chars().count();
        self.at += bytes;
        self.used = 0;
    }

    /// What is left, with the unread part of a tab as spaces.
    pub fn content(&self) -> String {
        if self.used == 0 {
            return self.rest().to_owned();
        }
        let mut content = " ".repeat(4 - self.column % 4);
        content.push_str(&self.rest()[1..]);
        content
    }
}
