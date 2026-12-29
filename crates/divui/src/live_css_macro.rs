//! What `stylesheet!(name, "file.css")` says about its file. Only an app that
//! `div dev` builds keeps it: elsewhere the call is empty, so no path and no
//! code of [`crate::__live_css`] gets into the program.

/// Nothing: this is not a build of `div dev`.
#[cfg(not(feature = "live-css"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __stylesheet_file {
    ($($about:tt)*) => {};
}

/// Note the file a sheet comes from.
#[cfg(feature = "live-css")]
#[doc(hidden)]
#[macro_export]
macro_rules! __stylesheet_file {
    ($sheet:expr, $path:literal, $written:literal, $browser:literal) => {
        $crate::__live_css::register(&$sheet, $path, $written, $browser)
    };
}
