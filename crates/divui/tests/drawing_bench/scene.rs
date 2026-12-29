//! List and board inputs from the Div benchmark.
const HEIGHT: f32 = 800.;
/// Grounds of the avatars and the board's cells, all dark enough for white.
pub const PALETTE: [u32; 8] = [
    0x2563eb, 0x7c3aed, 0xdb2777, 0xdc2626, 0xb45309, 0x15803d, 0x0f766e, 0x475569,
];

/// Height of a row of the list and the page, with the line below it.
pub const ROW: f32 = 56.0;
pub const LIST_ROWS: usize = 10_000;
/// Pixels scrolled for each frame.
pub const STEP: f32 = 12.0;

#[derive(Clone)]
pub struct Row {
    pub initials: String,
    pub name: String,
    pub detail: String,
    pub amount: String,
    pub color: u32,
}

const FIRST: [&str; 16] = [
    "Ada", "Boris", "Clara", "David", "Elena", "Felix", "Greta", "Hugo", "Ines", "Jonas", "Klara",
    "Lukas", "Maria", "Nils", "Olga", "Pavel",
];
const LAST: [&str; 13] = [
    "Adler", "Brandt", "Costa", "Dahl", "Ekman", "Fischer", "Garcia", "Hansen", "Ivanov", "Jansen",
    "Keller", "Lopez", "Moreau",
];
const DETAIL: [&str; 7] = [
    "Invoice sent, waiting for an answer",
    "Meeting moved to Thursday afternoon",
    "Order packed and ready to ship",
    "New comment on the design draft",
    "Payment received, thank you",
    "Contract signed by both sides",
    "Report updated a moment ago",
];

pub fn rows(count: usize) -> Vec<Row> {
    (0..count)
        .map(|i| {
            let (first, last) = (FIRST[i % FIRST.len()], LAST[i % LAST.len()]);
            Row {
                initials: format!("{}{}", &first[..1], &last[..1]),
                name: format!("{first} {last} {}", i + 1),
                detail: DETAIL[i % DETAIL.len()].to_owned(),
                amount: format!("{}.{:02}", (i * 7919) % 9000 + 100, (i * 37) % 100),
                color: PALETTE[i % PALETTE.len()],
            }
        })
        .collect()
}

/// How far a page of `rows` rows is scrolled in frame `frame`. It starts again
/// at the top after the end.
pub fn scroll_top(frame: u64, rows: usize) -> f32 {
    let range = (rows as f32 * ROW - HEIGHT) as u64;
    ((frame * STEP as u64) % range) as f32
}

pub const COLUMNS: usize = 40;
pub const LINES: usize = 25;
pub const CELLS: usize = COLUMNS * LINES;
/// Cells that change in each frame.
pub const CHANGES: usize = 50;

#[derive(Clone, Copy, PartialEq)]
pub struct Cell {
    pub number: u32,
    pub color: u32,
}

/// The board's numbers: a small generator with a fixed seed, so both programs
/// change the same cells to the same values.
pub struct Board(u64);

impl Board {
    pub fn new() -> (Self, Vec<Cell>) {
        let mut board = Self(0x9e37_79b9_7f4a_7c15);
        let cells = (0..CELLS).map(|_| board.cell()).collect();
        (board, cells)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn cell(&mut self) -> Cell {
        let value = self.next();
        Cell {
            number: 100 + (value % 900) as u32,
            color: PALETTE[(value >> 32) as usize % PALETTE.len()],
        }
    }

    /// The `CHANGES` cells of the next frame: one in each run of
    /// `CELLS / CHANGES`, so no cell is named twice.
    pub fn changes(&mut self) -> [(usize, Cell); CHANGES] {
        const RUN: usize = CELLS / CHANGES;
        std::array::from_fn(|i| (i * RUN + self.next() as usize % RUN, self.cell()))
    }
}
