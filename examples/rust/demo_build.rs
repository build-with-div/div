// Shared by the packaged demos. Keep the example stack reservation on every
// build, including those that don't have Windows resources.
mod stack_reserve;

#[cfg(windows)]
type Result<T> = std::result::Result<T, String>;
#[cfg(windows)]
#[path = "../../crates/div-cli/src/icon_images.rs"]
mod icon_images;
#[cfg(windows)]
mod windows_resources;

fn main() {
    stack_reserve::main();
    println!("cargo:rerun-if-changed=../demo_build.rs");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
    {
        windows_resources::link().expect("could not build the demo's Windows resources");
    }
}
