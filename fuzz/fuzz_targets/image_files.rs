#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| div_fuzz::image_files(data));
