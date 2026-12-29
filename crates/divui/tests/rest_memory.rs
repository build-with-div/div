//! Fresh-process Windows startup and idle measurement. Run in release
//! with --measure for headless, or --window on a private desktop.
//! Use --hidden-window with startup-timing for a hardware test without
//! showing the window. The single-window event loop needs the main thread.

#[cfg(target_os = "windows")]
#[path = "rest_memory/counters.rs"]
mod counters;
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[path = "rest_memory/pages.rs"]
mod pages;
#[cfg(target_os = "windows")]
#[path = "rest_memory/window.rs"]
mod window;

#[cfg(not(target_os = "windows"))]
fn main() {}

#[cfg(target_os = "windows")]
fn main() {
    use counters::mark;
    use div::prelude::*;
    use div::{EngineOptions, FontCollection, StylePreset, WindowOptions};
    use div_platform::{PlatformApplication, PlatformEvent};

    let flag = |name: &str| std::env::args().any(|s| s == name);
    let native = flag("--window") || flag("--hidden-window");
    if flag("--hidden-window") {
        assert!(!flag("--window"));
        #[cfg(feature = "startup-timing")]
        div_platform::startup::keep_window_hidden();
        #[cfg(not(feature = "startup-timing"))]
        panic!("--hidden-window requires startup-timing");
    }
    if !native && !flag("--measure") {
        return;
    }
    if flag("--seven") {
        for _ in 0..7 {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(std::env::args().skip(1).filter(|arg| arg != "--seven"))
                .status()
                .unwrap();
            assert!(status.success());
        }
        return;
    }
    let prompt = if flag("--mixed") {
        "Choose a document · 选择文档 · اختر ملفًا · 📄"
    } else {
        "Choose a document to open."
    };
    mark("entry");
    let (width, height) = (1000.0, 800.0);
    let scale = if native {
        div_platform::initial_scale_factor()
    } else {
        1.0
    };
    let viewport = ViewportMetrics::from_logical_size(width, height, scale).unwrap();
    let options = EngineOptions {
        raster_configuration: div_platform::system_raster_configuration().unwrap_or_default(),
    };
    mark("settings");
    div_text::initialize_skia();
    mark("skia");
    let fonts = FontCollection::system();
    mark("fonts");
    let doc = Document::with_font_collection_and_options(viewport, fonts.clone(), options).unwrap();
    mark("document");
    if flag("--browser") {
        doc.set_style_preset(StylePreset::BROWSER).unwrap();
    }
    mark("sheets");
    let mut app = App::from_document(
        doc.clone(),
        WindowOptions {
            size: LogicalSize::new(width, height),
            ..Default::default()
        },
    )
    .unwrap();
    doc.set_phase_timing(true).unwrap();
    mark("app");
    app.mount(|| {
        mark("scope");
        let page = view! {
            <div style:font-family="sans-serif">
                <h1 style:font-size="32px">"My documents"</h1>
                <p>{prompt}</p>
                <button>"Open"</button>
            </div>
        };
        mark("view");
        page
    })
    .unwrap();
    mark("mounted");
    if native {
        window::run(app, width, height, flag("--software"));
    } else {
        app.event(PlatformEvent::Resized(viewport)).unwrap();
        let frame = app.render(0.0).unwrap();
        mark("picture");
        assert_eq!((frame.width, frame.height), (1000, 800));
        let pending = app.dispatch_pending_events().unwrap();
        assert!(!pending && !app.needs_redraw() && !app.is_animating());
        assert!(app.next_wakeup().is_none());
        mark("rest");
        if flag("--idle") {
            std::thread::sleep(std::time::Duration::from_secs(2));
            mark("idle");
        }
        #[cfg(target_arch = "x86_64")]
        if flag("--pages") {
            pages::report();
        }
        if let Some(path) = std::env::var_os("DIV_REST_RGBA") {
            std::fs::write(path, &frame.pixels[..]).unwrap();
        }
        drop(frame);
        drop(app);
        mark("no_app");
    }
    println!(
        "phases {:?} fonts {:?} shapes {:?}",
        doc.take_phase_times().unwrap(),
        fonts.stats(),
        fonts.shape_cache_stats()
    );
    #[cfg(feature = "startup-timing")]
    div_text::startup::report();
    drop(doc);
    mark("no_document");
    drop(fonts);
    mark("no_fonts");
    #[cfg(feature = "startup-timing")]
    div_text::startup::report();
}
