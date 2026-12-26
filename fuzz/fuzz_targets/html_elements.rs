#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| div_fuzz::html_elements(data));
