#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| div_fuzz::svg_path_data(data));
