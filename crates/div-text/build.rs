//! A full checkout must have the pinned comparison face. Cargo leaves it
//! out of the smaller distribution archive.
use std::path::Path;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(div_emoji_fixture)");
    println!("cargo:rerun-if-changed=fonts");
    if Path::new("fonts/NotoColorEmoji.ttf").is_file() {
        println!("cargo:rustc-cfg=div_emoji_fixture");
    } else if Path::new("../div-style/Cargo.toml").is_file() {
        panic!("Div's comparison suite requires fonts/NotoColorEmoji.ttf");
    }
}
