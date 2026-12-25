//! The figures the charts show: a made-up shop's three years.

use crate::chart::Table;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAYS: [usize; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

pub struct Year {
    pub name: &'static str,
    /// Thousands of dollars a month, in the shop and online.
    pub sales: [[f64; 12]; 2],
    /// Milliseconds until a page is there, and the goal.
    pub speed: [[f64; 12]; 2],
    /// Orders by channel.
    pub orders: [f64; 4],
    /// Visitors a day at the start of the year, on a computer and a phone.
    visitors: [f64; 2],
}

pub const YEARS: [Year; 3] = [
    Year {
        name: "2024",
        sales: [
            [18., 22., 21., 27., 31., 29., 35., 38., 34., 41., 46., 52.],
            [6., 8., 9., 9., 12., 14., 13., 17., 18., 20., 24., 31.],
        ],
        speed: [
            [
                412., 405., 431., 398., 377., 380., 352., 361., 340., 322., 335., 318.,
            ],
            [
                400., 400., 400., 380., 380., 380., 360., 360., 360., 340., 340., 340.,
            ],
        ],
        orders: [420., 260., 180., 90.],
        visitors: [220., 140.],
    },
    Year {
        name: "2025",
        sales: [
            [44., 40., 47., 51., 49., 58., 62., 57., 66., 70., 68., 79.],
            [28., 30., 33., 31., 37., 41., 40., 46., 45., 52., 58., 66.],
        ],
        speed: [
            [
                310., 296., 301., 288., 279., 295., 270., 262., 266., 251., 244., 249.,
            ],
            [
                320., 320., 320., 300., 300., 300., 280., 280., 280., 260., 260., 260.,
            ],
        ],
        orders: [510., 330., 310., 240.],
        visitors: [310., 260.],
    },
    Year {
        name: "2026",
        sales: [
            [72., 75., 69., 80., 84., 78., 73., 81., 88., 92., 86., 95.],
            [61., 64., 70., 68., 77., 82., 85., 83., 94., 99., 108., 121.],
        ],
        speed: [
            [
                240., 236., 221., 229., 214., 208., 211., 197., 203., 190., 186., 181.,
            ],
            [
                240., 240., 240., 220., 220., 220., 200., 200., 200., 190., 190., 190.,
            ],
        ],
        orders: [470., 450., 390., 520.],
        visitors: [380., 470.],
    },
];

/// A chart's figures for each month.
pub fn monthly(rows: &[[f64; 12]; 2]) -> Table {
    Table {
        labels: MONTHS.map(str::to_owned).to_vec(),
        values: rows.iter().map(|row| row.to_vec()).collect(),
    }
}

/// The visitors on the last `days` days of a year. They grow slowly, are
/// fewer at the weekend and differ a little from day to day.
pub fn visitors(year: &Year, days: usize) -> Table {
    let first = 365 - days.min(365);
    let labels = MONTHS
        .iter()
        .zip(DAYS)
        .flat_map(|(month, days)| (1..=days).map(move |day| format!("{day} {month}")));
    let row = |device: usize| {
        (first..365)
            .map(|day| {
                let week = if day % 7 < 2 { 0.72 } else { 1.0 };
                let growth = 1.0 + day as f64 / 500.0;
                // Numbers that look random and are the same in every run.
                let noise = ((day * 7919 + device * 104_729) % 101) as f64 / 101.0;
                (year.visitors[device] * growth * week * (0.85 + 0.3 * noise)).round()
            })
            .collect()
    };
    Table {
        labels: labels.skip(first).collect(),
        values: vec![row(0), row(1)],
    }
}
