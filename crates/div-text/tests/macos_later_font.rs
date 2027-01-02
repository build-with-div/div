//! On macOS all documents of a process share one font manager. A font that is
//! installed while the app runs is found all the same.
#![cfg(target_os = "macos")]

use div_style::{FontFamily, FontFamilyList};
use div_text::{Font, FontCollection, FontDescription};
use std::ffi::{c_void, CString};
use std::ptr::null;
use std::time::Instant;

#[link(name = "CoreText", kind = "framework")]
extern "C" {
    fn CTFontManagerRegisterFontsForURL(url: *const c_void, scope: u32, error: *mut c_void)
        -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(
        allocator: *const c_void,
        path: *const u8,
        length: isize,
        folder: u8,
    ) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

/// The width of two letters in Ahem, where each is as wide as the font's size.
fn width() -> f32 {
    let mut description = FontDescription::default();
    description.family = FontFamilyList {
        families: vec![FontFamily::Named("Ahem".into())],
    };
    description.size = 20.0;
    Font::new_in_collection(description, FontCollection::system()).width("XX")
}

#[test]
fn a_font_installed_later_is_found() {
    assert_ne!(width(), 40.0, "this Mac has Ahem installed");
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fonts/Ahem.ttf");
    let bytes = CString::new(path).unwrap();
    // SAFETY: the functions have the signatures of Apple's headers. The font
    // is for this process alone (`kCTFontManagerScopeProcess`).
    unsafe {
        let length = bytes.as_bytes().len() as isize;
        let url = CFURLCreateFromFileSystemRepresentation(null(), bytes.as_ptr().cast(), length, 0);
        assert!(!url.is_null());
        let registered = CTFontManagerRegisterFontsForURL(url, 1, std::ptr::null_mut());
        CFRelease(url);
        assert!(registered);
    }
    assert_eq!(width(), 40.0);
}

/// Each document has a collection. Two hundred of them are no reason to ask
/// the system two hundred times what is installed.
#[test]
fn another_collection_costs_little() {
    let first = FontCollection::system();
    let start = Instant::now();
    for _ in 0..200 {
        FontCollection::system();
    }
    let took = start.elapsed();
    drop(first);
    println!("200 collections: {took:?}");
    assert!(took.as_millis() < 200, "{took:?}");
}
