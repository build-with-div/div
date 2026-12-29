// Darwin ps reports RSS in KiB. Match the decimal MB in the other reports.
fn resident_mb(stdout: &[u8]) -> f64 {
    let kib = std::str::from_utf8(stdout)
        .expect("ps output")
        .trim()
        .parse::<u64>()
        .expect("one resident size");
    kib as f64 * 1024.0 / 1e6
}

#[cfg(target_os = "macos")]
pub(super) fn memory() -> f64 {
    let result = std::process::Command::new("/bin/ps")
        .args(["-p", &std::process::id().to_string(), "-o", "rss="])
        .output()
        .expect("run ps for the current process");
    assert!(result.status.success(), "ps failed: {result:?}");
    resident_mb(&result.stdout)
}

#[test]
fn reads_a_single_headerless_rss_in_kib() {
    assert_eq!(resident_mb(b"   15625\n"), 16.0);
}

#[cfg(target_os = "macos")]
#[test]
fn the_running_program_has_resident_pages() {
    assert!(memory() > 0.0);
}
