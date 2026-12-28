//! The one-call services: images, links, folders and the time zone.

use div::prelude::*;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows"),
    all(
        any(feature = "linux", feature = "macos", feature = "windows"),
        target_os = "macos"
    )
))]
use div::{paths, shell, shell::Opened};
use div::{Error, Image};

const ICON: &[u8] = include_bytes!("../../../brand/icon/favicon-32.png");

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap()
}

fn element(app: &HeadlessApp, id: &str) -> Element {
    app.document().element_by_id(id).unwrap().unwrap()
}

fn size(app: &HeadlessApp, id: &str) -> (f32, f32) {
    let rect = element(app, id).bounding_rect().unwrap().unwrap();
    (rect.width as f32, rect.height as f32)
}

/// Whether anything is painted, on a white page.
fn paints(app: &mut HeadlessApp) -> bool {
    let frame = app.render(RenderOptions::default()).unwrap();
    frame.pixels().chunks(4).any(|pixel| pixel[..3] != [255; 3])
}

#[test]
fn an_image_shows_at_its_natural_size_from_bytes_a_file_or_a_data_url() {
    let logo = Image::from_bytes(ICON).unwrap();
    assert_eq!(
        (logo.size(), logo.mime_type()),
        (Some((32.0, 32.0)), "image/png")
    );
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../brand/icon/favicon-32.png"
    );
    assert_eq!(Image::from_file(path).unwrap(), logo);
    // A 1 by 1 GIF.
    let dot = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
    let mut app = app();
    app.mount(|| {
        view! {
            <div>
                <img id="bytes" src={logo} alt="Logo" />
                <img id="data" src={dot} alt="" />
                <img id="wide" src={Image::from_file(path).unwrap()} width="64" alt="" />
            </div>
        }
    })
    .unwrap();
    assert_eq!(size(&app, "bytes"), (32.0, 32.0));
    assert_eq!(size(&app, "data"), (1.0, 1.0));
    assert_eq!(size(&app, "wide"), (64.0, 64.0));
    assert!(paints(&mut app));
}

#[test]
fn an_image_follows_a_signal_and_goes_away() {
    let mut app = app();
    let picture = std::rc::Rc::new(std::cell::Cell::new(None));
    let kept = picture.clone();
    app.mount(move || {
        let shown = create_signal(None::<Image>);
        kept.set(Some(shown));
        view! { <img id="it" src={shown} /> }
    })
    .unwrap();
    let shown = picture.get().unwrap();
    assert!(!paints(&mut app));
    shown.set(Some(Image::from_bytes(ICON).unwrap()));
    assert_eq!(size(&app, "it"), (32.0, 32.0));
    assert!(paints(&mut app));
    shown.set(None);
    assert_eq!(element(&app, "it").get_attribute("src").unwrap(), None);
    let fresh = Element::create(app.document(), "img").unwrap();
    fresh.set_id("fresh").unwrap();
    app.document().body().append_child(&fresh).unwrap();
    assert_eq!(size(&app, "it"), size(&app, "fresh"));
    assert!(!paints(&mut app));
}

#[test]
fn src_names_what_the_resource_provider_has() {
    let app = app();
    app.document()
        .set_resource_provider(|name| (name == "logo.png").then(|| ICON.to_vec()))
        .unwrap();
    let image = Element::create(app.document(), "img").unwrap();
    image.set_id("it").unwrap();
    app.document().body().append_child(&image).unwrap();
    // A page loads images once the code that names them is done.
    image.set_attribute("src", "logo.png").unwrap();
    app.document().update_all().unwrap();
    assert_eq!(size(&app, "it"), (32.0, 32.0));
    image.set_attribute("src", "other.png").unwrap();
    app.document().update_all().unwrap();
    assert_ne!(size(&app, "it"), (32.0, 32.0));
    let block = Element::create(app.document(), "div").unwrap();
    let logo = Image::from_bytes(ICON).unwrap();
    assert!(matches!(
        block.set_image(&logo),
        Err(Error::InvalidArgument(_))
    ));
}

#[test]
fn what_is_not_an_image_says_so() {
    let message = Image::from_bytes(&b"hello"[..]).unwrap_err().to_string();
    assert_eq!(message, "image: the bytes are not an image");
    let here = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let message = Image::from_file(here).unwrap_err().to_string();
    assert!(
        message.contains("Cargo.toml: the bytes are not"),
        "{message}"
    );
    let message = Image::from_file("no/such.png").unwrap_err().to_string();
    assert!(message.contains("such.png"), "{message}");
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows"),
    all(
        any(feature = "linux", feature = "macos", feature = "windows"),
        target_os = "macos"
    )
))]
#[test]
fn a_headless_app_keeps_the_links_it_would_open() {
    let mut app = app();
    app.mount(|| {
        let help = |_: &Event| shell::open_url("HTTPS://div.build/a b").unwrap();
        view! { <button id="help" on:click={help}>"Help"</button> }
    })
    .unwrap();
    element(&app, "help").click().unwrap();
    shell::reveal(env!("CARGO_MANIFEST_DIR")).unwrap();
    assert_eq!(
        app.take_opened(),
        [
            Opened::Url("https://div.build/a%20b".into()),
            Opened::File(env!("CARGO_MANIFEST_DIR").into())
        ]
    );
    for refused in ["file:///etc/passwd", "calc.exe", "javascript:alert(1)"] {
        assert!(shell::open_url(refused).is_err(), "{refused}");
    }
    assert!(shell::reveal("no/such/file").is_err());
    assert!(app.take_opened().is_empty());
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows"),
    all(
        any(feature = "linux", feature = "macos", feature = "windows"),
        target_os = "macos"
    )
))]
#[test]
fn an_app_id_names_folders_of_its_own() {
    let folders = paths::of("dev.example.notes-test").unwrap();
    for folder in [&folders.data, &folders.config, &folders.cache] {
        assert!(folder.is_absolute());
        assert!(folder.iter().any(|part| part == "dev.example.notes-test"));
        assert!(!folder.exists(), "asking creates nothing");
    }
    for refused in ["", "..", "a/b", "a\\b", "C:", "nul", "a..b", "a."] {
        assert!(paths::of(refused).is_err(), "{refused:?}");
    }
    assert!(matches!(paths::current(), Err(Error::InvalidArgument(_))));
}
