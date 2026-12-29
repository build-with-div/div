//! CoreText edges in the two Linux print captures, measured on M1.
//! Rows hold the case, page, count, inclusive bounds and first pixel pair.
//! This is independent of the checks for page size, text and links.
pub fn pixels(state: bool, name: &str, page: usize) -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    sample(state, name, page)
}

fn sample(state: bool, name: &str, page: usize) -> Option<String> {
    let rows = if state {
        include_str!("macos-print-state.txt")
    } else {
        include_str!("macos-print.txt")
    };
    for row in rows.lines() {
        let (case, values) = row.split_once('\t').unwrap();
        if name != case {
            continue;
        }
        let [index, count, first, last, found, expected]: [&str; 6] = values
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        if index.parse::<usize>().unwrap() == page {
            let found = found.replace(',', ", ");
            let expected = expected.replace(',', ", ");
            return Some(format!(
                "{count} pixels in {first} to {last}, the first {found}, Chrome {expected}"
            ));
        }
    }
    None
}

#[test]
fn print_samples_are_unique_pages_in_their_own_capture() {
    for (state, rows, record, expected) in [
        (false, include_str!("macos-print.txt"), super::ORACLE, 552),
        (
            true,
            include_str!("macos-print-state.txt"),
            super::STATE_ORACLE,
            81,
        ),
    ] {
        let chrome: serde_json::Value = serde_json::from_str(record).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for row in rows.lines() {
            let (name, values) = row.split_once('\t').unwrap();
            let index: usize = values.split_once(' ').unwrap().0.parse().unwrap();
            assert!(seen.insert((name, index)));
            assert!(
                !chrome["cases"][name]["pages"][index - 1].is_null(),
                "{name}/{index}"
            );
            assert!(sample(state, name, index).unwrap().contains(" pixels in "));
        }
        assert_eq!(seen.len(), expected);
    }
}
