//! Build script shared by the examples: reserve an 8 MiB main-thread stack
//! on Windows, as Linux and macOS give by default. Windows reserves 1 MiB,
//! and a debug build lays out a real screen with more than that.

pub(crate) fn main() {
    println!("cargo:rerun-if-changed=../stack_reserve.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:8388608"),
            _ => println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"),
        }
    }
}
