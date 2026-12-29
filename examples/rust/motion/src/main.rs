//! A native motion playground. Without a desktop feature, render it headlessly.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

#[cfg(all(test, feature = "drawing-bench"))]
mod drawing_bench;
mod entrance;
mod gesture;
mod layout;
mod sequence;
mod spring;
#[cfg(test)]
mod tests;

use div::prelude::*;
use div_components::register_fonts;

const SIZE: (f64, f64) = (640.0, 680.0);
stylesheet!(sheet, "src/motion.css");

fn view() -> ViewNode {
    register_fonts(&current_document()).expect("the bundled fonts are valid");
    view! {
        <main>
            <h1 id="motion-title">"Motion playground"</h1>
            <p>"Interrupt any animation and try it again."</p>
            {sequence::panel()}
            {gesture::panel()}
            {layout::panel()}
            {entrance::panel()}
        </main>
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    div::run_main(start)
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn start() -> Result<(), Error> {
    let app = App::builder()
        .title("Motion playground")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?;
    app.document().adopt_stylesheet(&sheet::SHEET)?;
    app.run(view)
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.document().adopt_stylesheet(&sheet::SHEET)?;
    app.mount(view)?;
    app.advance_frame(16.0)?;
    let output = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "motion.png".into());
    let path = std::path::Path::new(&output);
    app.render_png_to(32.0, path)?;
    println!("Rendered {}", path.display());
    Ok(())
}

fn reduced(document: &Document) -> bool {
    document
        .prefers_reduced_motion()
        .expect("match reduced motion preference")
}
