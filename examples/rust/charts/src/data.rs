//! The figures the charts show: a made-up shop's three years.

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The channels the orders come from, with the color of each.
pub const CHANNELS: [(&str, &str); 4] = [
    ("Search", "#2563eb"),
    ("Direct", "#0ea5e9"),
    ("Referral", "#22c55e"),
    ("Social", "#f59e0b"),
];

#[derive(PartialEq)]
pub struct Year {
    pub name: &'static str,
    /// Thousands of dollars a month.
    pub revenue: [f64; 12],
    pub costs: [f64; 12],
    /// Orders by channel.
    pub orders: [f64; 4],
}

pub const YEARS: [Year; 3] = [
    Year {
        name: "2024",
        revenue: [
            18.0, 22.0, 21.0, 27.0, 31.0, 29.0, 35.0, 38.0, 34.0, 41.0, 46.0, 52.0,
        ],
        costs: [
            15.0, 16.0, 18.0, 19.0, 21.0, 22.0, 24.0, 23.0, 25.0, 27.0, 29.0, 33.0,
        ],
        orders: [420.0, 260.0, 180.0, 90.0],
    },
    Year {
        name: "2025",
        revenue: [
            44.0, 40.0, 47.0, 51.0, 49.0, 58.0, 62.0, 57.0, 66.0, 70.0, 68.0, 79.0,
        ],
        costs: [
            31.0, 30.0, 33.0, 34.0, 37.0, 38.0, 41.0, 42.0, 41.0, 45.0, 47.0, 50.0,
        ],
        orders: [510.0, 330.0, 310.0, 240.0],
    },
    Year {
        name: "2026",
        revenue: [
            72.0, 75.0, 69.0, 80.0, 84.0, 78.0, 73.0, 81.0, 88.0, 92.0, 86.0, 95.0,
        ],
        costs: [
            48.0, 51.0, 55.0, 52.0, 57.0, 60.0, 58.0, 56.0, 61.0, 63.0, 66.0, 64.0,
        ],
        orders: [470.0, 450.0, 390.0, 520.0],
    },
];
