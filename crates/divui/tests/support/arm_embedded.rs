//! Embedded images and HTML against x64 Chrome, 29 December 2026.
//! Only the rotated image and pattern counts changed. Both runners
//! agree for every case they share.

pub const SAMPLES: &[(&str, &str, usize, u8)] = &[
    ("image-broken", "1", 1382, 213),
    ("image-turned", "1", 520, 15),
    ("html-buttons", "1.25", 148, 255),
    ("html-img", "1.25", 75, 16),
    #[cfg(not(target_os = "macos"))]
    ("html-in-view-box", "1.25", 104, 255),
    ("image-broken", "1.25", 2152, 213),
    #[cfg(target_os = "macos")]
    ("image-pattern", "1.25", 1747, 21),
    #[cfg(not(target_os = "macos"))]
    ("image-pattern", "1.25", 851, 8),
    ("image-turned", "1.25", 733, 16),
    ("html-img", "2", 60, 14),
    ("image-broken", "2", 5320, 213),
    ("image-turned", "2", 1520, 16),
];
