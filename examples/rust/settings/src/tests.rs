//! The window through its own controls, with the settings in a file of each
//! test's own.

use std::sync::atomic::{AtomicU32, Ordering};

use div::testing::TestApp;
use div::ColorScheme;

use super::*;
include!("panel_test.rs");

/// A folder for one test's file, deleted when it ends.
struct Folder(PathBuf);

impl Folder {
    /// With `settings` in the file, unless they are empty.
    fn new(settings: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("div-example-settings-{}-{number}", std::process::id());
        let folder = Self(std::env::temp_dir().join(name));
        if !settings.is_empty() {
            std::fs::create_dir(&folder.0).unwrap();
            std::fs::write(folder.file(), settings).unwrap();
        }
        folder
    }

    fn file(&self) -> PathBuf {
        self.0.join("settings.txt")
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap_or_default()
    }

    fn open(&self) -> TestApp {
        let settings = Settings::load(self.file()).unwrap();
        TestApp::new(LogicalSize::new(520.0, 520.0))
            .style_preset(PRESET)
            .mount(move || app(settings))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Click, and let the colors come to their end.
fn click(app: &mut TestApp, role: &str, name: &str) {
    app.click(&app.by_role(role, name));
    app.advance_frames(20, 16.0);
}

/// Put `text` in the place of what the field has.
fn fill(app: &mut TestApp, label: &str, text: &str) {
    let field = app.by_role("textbox", label);
    app.click(&field);
    field.edit_text(EditCommand::SelectAll).unwrap();
    app.type_text(text);
    assert_eq!(value(app, label), text);
}

fn value(app: &TestApp, label: &str) -> String {
    let field = app.by_role("textbox", label);
    field.control_value().unwrap().unwrap()
}

fn status(app: &TestApp) -> String {
    let status = app.document().elements_with_class("status").unwrap();
    status[0].text_content().unwrap()
}

/// The background of the page and of the button `Save`.
fn colors(app: &TestApp) -> [Color; 2] {
    [app.document().body(), app.by_role("button", "Save")]
        .map(|element| element.computed_style().unwrap().background_color)
}

fn color(css: &'static str) -> Color {
    Token(css).color()
}

#[test]
fn the_profile_is_checked_saved_and_undone() {
    let folder = Folder::new("");
    let mut app = folder.open();
    click(&mut app, "button", "Save");
    assert_eq!(app.all_by_role("alert").len(), 2, "both fields are needed");
    assert!(app.by_role("textbox", "Name").has_focus().unwrap());
    assert_eq!(folder.text(), "");

    fill(&mut app, "Name", &"a".repeat(41));
    assert!(app.find_text("Use at most 40 characters.").is_some());
    // Spaces are not a name, though `required` takes them.
    fill(&mut app, "Name", "   ");
    assert!(app.find_text("Write a name.").is_some());
    fill(&mut app, "Name", "Ada Lovelace");
    fill(&mut app, "Email", "ada");
    click(&mut app, "button", "Save");
    assert_eq!(app.all_by_role("alert").len(), 1);
    assert!(app.by_role("textbox", "Email").has_focus().unwrap());
    fill(&mut app, "Email", "ada@example.com");
    assert!(app.all_by_role("alert").is_empty());
    assert_eq!(status(&app), "");
    app.press(Key::Enter);
    assert_eq!(status(&app), "Saved");
    let saved = "email = ada@example.com\nname = Ada Lovelace\n";
    assert_eq!(folder.text(), saved);

    // A change survives a look at another tab, and undoing it goes back to
    // what was saved, not to the empty form of the start.
    fill(&mut app, "Name", "Nobody");
    click(&mut app, "tab", "Network");
    assert_eq!(status(&app), "");
    assert!(app.find_role("textbox", "Name").is_none());
    click(&mut app, "tab", "Profile");
    assert_eq!(value(&app, "Name"), "Nobody");
    click(&mut app, "button", "Undo changes");
    assert_eq!(value(&app, "Name"), "Ada Lovelace");
    assert_eq!(folder.text(), saved);

    drop(app);
    let app = folder.open();
    assert_eq!(value(&app, "Name"), "Ada Lovelace");
    assert_eq!(value(&app, "Email"), "ada@example.com");
}

#[test]
fn undoing_changes_takes_the_messages_away() {
    let folder = Folder::new("name = Ada\nemail = ada@example.com\n");
    let mut app = folder.open();
    fill(&mut app, "Email", "nobody");
    click(&mut app, "button", "Save");
    assert_eq!(app.all_by_role("alert").len(), 1);
    click(&mut app, "button", "Undo changes");
    assert_eq!(value(&app, "Email"), "ada@example.com");
    assert!(app.all_by_role("alert").is_empty());
    let email = app.by_role("textbox", "Email");
    assert_ne!(
        email.get_attribute("aria-invalid").unwrap().as_deref(),
        Some("true")
    );
}

#[test]
fn the_theme_and_the_accent_change_at_once_and_stay() {
    let folder = Folder::new("");
    let mut app = folder.open();
    let (light, dark) = (Theme::LIGHT, Theme::DARK);
    assert_eq!(
        colors(&app),
        [light.background.color(), light.primary.color()]
    );
    // "System" follows the system.
    app.document().set_color_scheme(ColorScheme::Dark).unwrap();
    app.advance_frames(20, 16.0);
    assert_eq!(
        colors(&app),
        [dark.background.color(), dark.primary.color()]
    );

    click(&mut app, "tab", "Appearance");
    click(&mut app, "radio", "Light");
    assert_eq!(folder.text(), "theme = light\n");
    app.click(&app.by_role("combobox", "Accent color"));
    app.advance_frames(20, 16.0);
    click(&mut app, "option", "Green");
    assert_eq!(folder.text(), "accent = green\ntheme = light\n");
    click(&mut app, "tab", "Profile");
    let green = [light.background.color(), color("#1b7f4b")];
    assert_eq!(colors(&app), green);

    drop(app);
    let mut app = folder.open();
    app.advance_frames(20, 16.0);
    assert_eq!(colors(&app), green);
    click(&mut app, "tab", "Appearance");
    let checked = app.by_role("radio", "Light").get_attribute("aria-checked");
    assert_eq!(checked.unwrap().as_deref(), Some("true"));
    click(&mut app, "radio", "Dark");
    app.click(&app.by_role("combobox", "Accent color"));
    app.advance_frames(20, 16.0);
    click(&mut app, "option", "Neutral");
    click(&mut app, "tab", "Profile");
    assert_eq!(
        colors(&app),
        [dark.background.color(), dark.primary.color()]
    );
}

#[test]
fn the_proxy_is_checked_only_while_it_is_on() {
    let folder = Folder::new("from-a-later-version = 1\nproxy=off\n");
    let mut app = folder.open();
    click(&mut app, "tab", "Network");
    let address = app.by_role("textbox", "Address");
    assert!(address.is_effectively_disabled().unwrap());
    assert_eq!(value(&app, "Port"), "8080");
    click(&mut app, "button", "Save");
    assert_eq!(status(&app), "Saved");
    assert_eq!(folder.text(), "from-a-later-version = 1\nproxy = off\n");

    click(&mut app, "switch", "Use a proxy");
    assert!(!address.is_effectively_disabled().unwrap());
    fill(&mut app, "Address", " ");
    click(&mut app, "button", "Save");
    assert!(app.find_text("Write an address.").is_some());
    assert!(!folder.text().contains("host"));
    fill(&mut app, "Address", "proxy.example.org");
    for port in ["70000", "0", "web"] {
        fill(&mut app, "Port", port);
        click(&mut app, "button", "Save");
        let message = app.find_text("Use a number from 1 to 65535.");
        assert!(message.is_some(), "{port}");
        assert!(!folder.text().contains("host"), "{port}");
    }
    fill(&mut app, "Port", "3128");
    click(&mut app, "button", "Save");
    let on = "from-a-later-version = 1\nhost = proxy.example.org\nport = 3128\nproxy = on\n";
    assert_eq!(folder.text(), on);

    // Off again: the address waits for the next time.
    click(&mut app, "switch", "Use a proxy");
    click(&mut app, "button", "Save");
    assert_eq!(folder.text(), on.replace("proxy = on", "proxy = off"));
    assert!(app.take_reported_errors().is_empty());
}

#[test]
fn settings_that_cannot_be_written_are_reported() {
    let folder = Folder::new("theme = light\n");
    let mut app = folder.open();
    // The draft's name is taken by a folder.
    std::fs::create_dir(folder.0.join("settings.tmp")).unwrap();
    click(&mut app, "tab", "Appearance");
    click(&mut app, "radio", "Dark");
    assert!(status(&app).starts_with("Not saved: "), "{}", status(&app));
    assert_eq!(folder.text(), "theme = light\n");
}
