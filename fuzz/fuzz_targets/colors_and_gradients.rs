#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| div_fuzz::colors_and_gradients(data));
