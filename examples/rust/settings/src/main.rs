//! Settings: a window with tabs, forms that check what is typed, and a theme
//! that changes at once. The settings are lines such as `theme = dark` in a
//! text file, in the app's config folder or where the argument says.

// A release build with a window opens no console on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::io::{Error as IoError, ErrorKind};
use std::path::PathBuf;
use std::rc::Rc;

use div::prelude::*;
use div_components::primitives::{
    RadioGroupOptions, RadioGroupState, SelectOptions, SelectState, SwitchOptions, SwitchState,
    TabsOptions, TabsState,
};
use div_components::*;

const APP_ID: &str = "dev.example.settings";

/// For what the file does not have. The names are those of the forms' fields.
const DEFAULTS: [(&str, &str); 4] = [
    ("theme", "system"),
    ("accent", "neutral"),
    ("proxy", "off"),
    ("port", "8080"),
];
const THEMES: [(&str, &str); 3] = [("system", "System"), ("light", "Light"), ("dark", "Dark")];
/// Each accent's name and label, and the color of what is switched on.
const ACCENTS: [(&str, &str, Option<&str>); 4] = [
    ("neutral", "Neutral", None),
    ("blue", "Blue", Some("#1d5fd1")),
    ("green", "Green", Some("#1b7f4b")),
    ("orange", "Orange", Some("#b4500f")),
];

stylesheet!(sheet, "src/settings.css");

/// The settings and their file. Views that read one follow it.
#[derive(Clone, Copy)]
struct Settings {
    file: Signal<PathBuf>,
    values: Signal<BTreeMap<String, String>>,
    status: Signal<String>,
}

impl Settings {
    /// Read `file`. It need not exist yet.
    fn load(file: PathBuf) -> Result<Self, IoError> {
        let text = match std::fs::read_to_string(&file) {
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            text => text?,
        };
        let lines = text.lines().filter_map(|line| line.split_once('='));
        let values = lines.map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()));
        Ok(Self {
            values: create_signal(values.collect()),
            file: create_signal(file),
            status: create_signal(String::new()),
        })
    }

    fn get(&self, name: &str) -> String {
        let default = DEFAULTS.iter().find(|(key, _)| *key == name);
        let saved = self.values.with(|values| values.get(name).cloned());
        saved.unwrap_or_else(|| default.map_or("", |(_, value)| *value).to_owned())
    }

    /// Change settings and write the file. Settings this version does not
    /// know stay in it.
    fn set<'a>(&self, changes: impl IntoIterator<Item = (&'a str, &'a str)>) {
        self.values.update(|values| {
            for (name, value) in changes {
                values.insert(name.to_owned(), value.trim().to_owned());
            }
        });
        let lines = |(name, value): (&String, &String)| format!("{name} = {value}\n");
        let text: String = self.values.get().iter().map(lines).collect();
        let written = self.file.with(|file| {
            std::fs::create_dir_all(file.parent().unwrap_or(file))?;
            // A crash in the middle leaves the old file whole.
            let draft = file.with_extension("tmp");
            std::fs::write(&draft, text)?;
            std::fs::rename(draft, file)
        });
        self.status.set(match written {
            Ok(()) => "Saved".to_owned(),
            Err(error) => format!("Not saved: {error}"),
        });
    }
}

/// Keep the page's class and colors at the theme and the accent. The
/// components follow the page, so nothing is built again.
fn follow_look(settings: Settings) {
    let document = current_document();
    let query = document
        .match_media("(prefers-color-scheme: dark)")
        .expect("a valid media query");
    let system = create_signal(query.matches().expect("the document is there"));
    let listening = query.on_change(move |event| system.set(event.matches()));
    listening.expect("the document is there");
    let page = document.document_element();
    create_effect(move || {
        let theme = settings.get("theme");
        let changed = if theme == "dark" || (theme != "light" && system.get()) {
            page.add_class("dark")
        } else {
            page.remove_class("dark")
        };
        changed.expect("the page takes a class");
        let accent = settings.get("accent");
        let color = ACCENTS.iter().find(|(name, ..)| *name == accent);
        let changed = match color.and_then(|(.., color)| *color) {
            Some(color) => page
                .set_custom_properties([("--primary", color), ("--primary-foreground", "white")]),
            None => ["--primary", "--primary-foreground"]
                .iter()
                .try_for_each(|name| page.remove_custom_property(name).map(drop)),
        };
        changed.expect("the page takes a color");
    });
}

/// For `ref=` on a text field: its `value` attribute, which a reset of the
/// form returns to, follows a setting. `default_value` takes a constant.
fn saved(settings: Settings, name: &'static str) -> impl FnOnce(&Element) {
    move |field| {
        let field = field.downgrade();
        create_effect(move || {
            if let Some(field) = field.upgrade() {
                let value = settings.get(name);
                field.set_attribute("value", &value).expect("a text field");
            }
        });
    }
}

fn profile(settings: Settings) -> ViewNode {
    let form = FormState::new(move |data| settings.set(data.iter()));
    // `Input` has no `max_length`, and `required` takes spaces, as in HTML.
    let short = validate(|name, _| match name.trim().chars().count() {
        0 => Some("Write a name.".to_owned()),
        count => (count > 40).then(|| "Use at most 40 characters.".to_owned()),
    });
    view! {
        <Form state={form}>
            <Field name="name" validate={short}>
                <FieldLabel>"Name"</FieldLabel>
                <Input input_type={"text"} required={true} ref={saved(settings, "name")} />
                <FieldError />
            </Field>
            <Field name="email">
                <FieldLabel>"Email"</FieldLabel>
                <Input input_type={"email"} required={true} ref={saved(settings, "email")} />
                <FieldDescription>"For messages about your account."</FieldDescription>
                <FieldError />
            </Field>
            <div class="buttons">
                <Button>"Save"</Button>
                <Button variant={ButtonVariant::Outline} button_type={"reset"}>"Undo changes"</Button>
            </div>
        </Form>
    }
}

fn appearance(settings: Settings) -> ViewNode {
    let theme = RadioGroupState::new(RadioGroupOptions {
        default_value: Some(settings.get("theme")),
        on_value_change: Some(Rc::new(move |theme: String| {
            settings.set([("theme", theme.as_str())]);
        })),
        ..Default::default()
    });
    let accent = SelectState::new(SelectOptions {
        default_value: Some(settings.get("accent")),
        on_value_change: Some(Rc::new(move |accent: Option<String>| {
            settings.set([("accent", accent.as_deref().unwrap_or("neutral"))]);
        })),
        ..Default::default()
    });
    view! {
        <div class="fields">
            <Field>
                <FieldLabel>"Theme"</FieldLabel>
                <RadioGroup state={theme}>
                    {THEMES.iter().map(|(name, label)| view! {
                        <div class="choice">
                            <RadioGroupItem value={*name} id={*name} />
                            <Label html_for={*name}>{*label}</Label>
                        </div>
                    }).collect::<Vec<_>>()}
                </RadioGroup>
            </Field>
            <Field>
                <FieldLabel>"Accent color"</FieldLabel>
                <Select state={accent}>
                    <SelectTrigger width={"200px"}><SelectValue placeholder={"Choose"} /></SelectTrigger>
                    <SelectContent>
                        {ACCENTS.iter().map(|(name, label, _)| view! {
                            <SelectItem value={*name}>{*label}</SelectItem>
                        }).collect::<Vec<_>>()}
                    </SelectContent>
                </Select>
                <FieldDescription>"For buttons and switches."</FieldDescription>
            </Field>
        </div>
    }
}

fn network(settings: Settings) -> ViewNode {
    let form = FormState::new(move |data| {
        // A form has nothing about a switch that is off, nor about the fields
        // that are disabled with it: they keep their last values.
        let proxy = data.get("proxy").unwrap_or("off");
        settings.set(data.iter().chain([("proxy", proxy)]));
    });
    let on = create_signal(settings.get("proxy") == "on");
    let proxy = SwitchState::new(SwitchOptions {
        checked: Some(on),
        on_checked_change: Some(Rc::new(move |checked| on.set(checked))),
        ..Default::default()
    });
    // A disabled field is checked too, so these look at the switch itself.
    let host = validate(|host, data| {
        let wrong = data.get("proxy").is_some() && host.trim().is_empty();
        wrong.then(|| "Write an address.".to_owned())
    });
    let port = validate(|port, data| {
        let valid = port.trim().parse::<u16>().is_ok_and(|port| port > 0);
        (data.get("proxy").is_some() && !valid).then(|| "Use a number from 1 to 65535.".to_owned())
    });
    view! {
        <Form state={form}>
            <Field name="proxy" orientation={FieldOrientation::Horizontal}>
                <Switch state={proxy} />
                <FieldLabel>"Use a proxy"</FieldLabel>
            </Field>
            <Field name="host" disabled={move || !on.get()} validate={host}>
                <FieldLabel>"Address"</FieldLabel>
                <Input input_type={"text"} required={true} ref={saved(settings, "host")} />
                <FieldError />
            </Field>
            <Field name="port" disabled={move || !on.get()} validate={port}>
                <FieldLabel>"Port"</FieldLabel>
                <Input input_type={"text"} ref={saved(settings, "port")} />
                <FieldError />
            </Field>
            <div class="buttons"><Button>"Save"</Button></div>
        </Form>
    }
}

fn app(settings: Settings) -> ViewNode {
    let document = current_document();
    register_fonts(&document).expect("the bundled fonts are valid");
    document.adopt_stylesheet(&sheet::SHEET).expect("valid CSS");
    follow_look(settings);
    let tabs = TabsState::new(TabsOptions {
        default_value: Some("profile".to_owned()),
        // What the last tab said is not about the next one.
        on_value_change: Some(Rc::new(move |_| settings.status.set(String::new()))),
        ..Default::default()
    });
    view! {
        <main class="app">
            <h1>"Settings"</h1>
            <Tabs state={tabs}>
                <TabsList>
                    <TabsTrigger value={"profile"}>"Profile"</TabsTrigger>
                    <TabsTrigger value={"appearance"}>"Appearance"</TabsTrigger>
                    <TabsTrigger value={"network"}>"Network"</TabsTrigger>
                </TabsList>
                <TabsContent value={"profile"}><div class="panel">{profile(settings)}</div></TabsContent>
                <TabsContent value={"appearance"}><div class="panel">{appearance(settings)}</div></TabsContent>
                <TabsContent value={"network"}><div class="panel">{network(settings)}</div></TabsContent>
            </Tabs>
            <p class="status" role="status">{settings.status.get()}</p>
        </main>
    }
}

fn main() -> Result<(), Error> {
    div::run_main(start)
}

fn start() -> Result<(), Error> {
    let file = match std::env::args_os().nth(1) {
        Some(file) => PathBuf::from(file),
        None => div::paths::of(APP_ID)?.config.join("settings.txt"),
    };
    let settings = Settings::load(file)?;
    let window = WindowSpec::new("main").size(520.0, 520.0);
    App::new(APP_ID)
        .name("Settings")
        .style_preset(PRESET)
        .window(window, move || app(settings))
        .run()
}
