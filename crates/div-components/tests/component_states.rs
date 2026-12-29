//! Every control in every state against pinned Chromium 147 with shadcn/ui's
//! own classes (`tools/qualification/capture_component_states_oracle.py`).

use std::collections::{BTreeMap, BTreeSet};

use div::prelude::*;
use div::typed_style::{
    parse_literal, BoxShadow, Color, LineHeight, StyleColor, StyleProperty, StyleValue,
    TextDecorationLine,
};
use div::{Modifiers, MouseButton, MouseEventType, SelectionDirection};
use div_components::primitives::{
    CheckboxOptions, CheckboxState, CheckedState, RadioGroupOptions, RadioGroupState,
    SelectOptions, SelectState, SwitchOptions, SwitchState,
};
use div_components::*;
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/component-states-v1/chromium-linux.json");

const STATES: [&[&str]; 6] = [
    &[],
    &["disabled"],
    &["invalid"],
    &["hover"],
    &["focus"],
    &["focus", "invalid"],
];

const BUTTONS: [(&str, ButtonVariant); 6] = [
    ("default", ButtonVariant::Default),
    ("destructive", ButtonVariant::Destructive),
    ("outline", ButtonVariant::Outline),
    ("secondary", ButtonVariant::Secondary),
    ("ghost", ButtonVariant::Ghost),
    ("link", ButtonVariant::Link),
];

const SIZES: [(&str, ButtonSize); 8] = [
    ("default", ButtonSize::Default),
    ("xs", ButtonSize::Xs),
    ("sm", ButtonSize::Sm),
    ("lg", ButtonSize::Lg),
    ("icon", ButtonSize::Icon),
    ("icon-xs", ButtonSize::IconXs),
    ("icon-sm", ButtonSize::IconSm),
    ("icon-lg", ButtonSize::IconLg),
];

const BADGES: [(&str, BadgeVariant); 6] = [
    ("default", BadgeVariant::Default),
    ("secondary", BadgeVariant::Secondary),
    ("destructive", BadgeVariant::Destructive),
    ("outline", BadgeVariant::Outline),
    ("ghost", BadgeVariant::Ghost),
    ("link", BadgeVariant::Link),
];

/// One page: how to build it, and what to do to its target.
struct Case {
    build: Box<dyn Fn() -> ViewNode>,
    /// The target's `data-slot`.
    slot: &'static str,
    input: Option<&'static str>,
    narrow: bool,
    /// Its width doesn't depend on a font.
    fixed_width: bool,
}

fn state_name(states: &[&str]) -> String {
    if states.is_empty() {
        "plain".to_owned()
    } else {
        states.join("-")
    }
}

fn input_of(states: &[&'static str]) -> Option<&'static str> {
    states
        .iter()
        .find(|state| matches!(**state, "hover" | "focus"))
        .copied()
}

fn check() -> ViewNode {
    view! { <LucideIcon icon={Icon::Check} /> }
}

fn cases() -> BTreeMap<String, Case> {
    let mut cases = BTreeMap::new();
    let mut add = |name: String,
                   slot: &'static str,
                   states: &[&'static str],
                   build: Box<dyn Fn() -> ViewNode>| {
        let fixed_width = !name.starts_with("button")
            && !name.starts_with("badge")
            && !name.starts_with("label")
            && !name.starts_with("field")
            && !name.starts_with("select")
            || name.starts_with("button-size-") && !name.ends_with("text");
        let narrow = name.ends_with("narrow");
        let previous = cases.insert(
            name.clone(),
            Case {
                build,
                slot,
                input: input_of(states),
                narrow,
                fixed_width,
            },
        );
        assert!(previous.is_none(), "{name} twice");
    };
    for states in STATES {
        let state = state_name(states);
        let disabled = states.contains(&"disabled");
        let invalid = states.contains(&"invalid");
        for (name, variant) in BUTTONS {
            add(
                format!("button-{name}-{state}"),
                "button",
                states,
                Box::new(move || {
                    view! { <Button variant={variant} disabled={disabled} invalid={invalid}>"Save"</Button> }
                }),
            );
        }
        for (name, variant) in BADGES {
            if !disabled {
                add(
                    format!("badge-{name}-a-{state}"),
                    "badge",
                    states,
                    Box::new(
                        move || view! { <Badge variant={variant} href="#x" invalid={invalid}>"New"</Badge> },
                    ),
                );
            }
        }
        for checked in [false, true] {
            let name = if checked { "checked" } else { "unchecked" };
            add(
                format!("checkbox-{name}-{state}"),
                "checkbox",
                states,
                Box::new(move || {
                    let checkbox = CheckboxState::new(CheckboxOptions {
                        default_checked: CheckedState::from(checked),
                        ..CheckboxOptions::default()
                    });
                    view! { <Checkbox state={checkbox} disabled={disabled} invalid={invalid} /> }
                }),
            );
            add(
                format!("switch-{name}-{state}"),
                "switch",
                states,
                Box::new(move || {
                    let switch = SwitchState::new(SwitchOptions {
                        default_checked: checked,
                        ..SwitchOptions::default()
                    });
                    view! { <Switch state={switch} disabled={disabled} invalid={invalid} /> }
                }),
            );
            add(
                format!("radio-group-{name}-{state}"),
                "radio-group-item",
                states,
                Box::new(move || {
                    let group = RadioGroupState::new(RadioGroupOptions {
                        default_value: checked.then(|| "a".to_owned()),
                        ..RadioGroupOptions::default()
                    });
                    view! {
                        <RadioGroup state={group}>
                            <RadioGroupItem value={"a"} disabled={disabled} invalid={invalid} />
                        </RadioGroup>
                    }
                }),
            );
        }
        add(
            format!("select-{state}"),
            "select-trigger",
            states,
            Box::new(move || {
                let select = SelectState::new(SelectOptions::default());
                select.set_value(Some("pick".to_owned()));
                view! {
                    <Select state={select} disabled={disabled}>
                        <SelectTrigger invalid={invalid}><span>"Pick"</span></SelectTrigger>
                    </Select>
                }
            }),
        );
        if states.is_empty() {
            add(
                "input-placeholder".to_owned(),
                "input",
                states,
                Box::new(|| view! { <Input input_type={"text"} placeholder={"MMMM"} /> }),
            );
            add(
                "textarea-placeholder".to_owned(),
                "textarea",
                states,
                Box::new(|| view! { <Textarea placeholder={"MMMM"} /> }),
            );
        }
        for narrow in [false, true] {
            if narrow && !states.is_empty() {
                continue;
            }
            let state = if narrow {
                "narrow".to_owned()
            } else {
                state.clone()
            };
            add(
                format!("input-{state}"),
                "input",
                states,
                Box::new(move || {
                    view! { <Input input_type={"text"} default_value={"Text"} disabled={disabled} invalid={invalid} /> }
                }),
            );
            add(
                format!("textarea-{state}"),
                "textarea",
                states,
                Box::new(
                    move || view! { <Textarea default_value={"Text"} disabled={disabled} invalid={invalid} /> },
                ),
            );
        }
    }
    for (name, size) in SIZES {
        let outline = ButtonVariant::Outline;
        let mut size_case = |content: &str, build: Box<dyn Fn() -> ViewNode>| {
            add(
                format!("button-size-{name}-{content}"),
                "button",
                &[],
                build,
            );
        };
        size_case(
            "text",
            Box::new(move || view! { <Button variant={outline} size={size}>"Save"</Button> }),
        );
        size_case(
            "icon",
            Box::new(
                move || view! { <Button variant={outline} size={size} label="Save">{check()}</Button> },
            ),
        );
        size_case(
            "icon-text",
            Box::new(
                move || view! { <Button variant={outline} size={size}>{check()}"Save"</Button> },
            ),
        );
        size_case(
            "nested",
            Box::new(
                move || view! { <Button variant={outline} size={size}><span>{check()}</span></Button> },
            ),
        );
        size_case(
            "sized",
            Box::new(move || {
                view! {
                    <Button variant={outline} size={size}>
                        <LucideIcon icon={Icon::Check} size={20.0} />
                    </Button>
                }
            }),
        );
    }
    for (name, variant) in BADGES {
        for states in [&[][..], &["hover"]] {
            let hover = if states.is_empty() { "" } else { "-hover" };
            add(
                format!("badge-{name}-span{hover}"),
                "badge",
                states,
                Box::new(move || view! { <Badge variant={variant}>"New"</Badge> }),
            );
        }
    }
    add(
        "badge-default-icon".to_owned(),
        "badge",
        &[],
        Box::new(|| view! { <Badge>{check()}"New"</Badge> }),
    );
    let label = || view! { <Label>"Name"</Label> };
    let checkbox = |disabled: bool| {
        let state = CheckboxState::new(CheckboxOptions::default());
        view! { <Checkbox state={state} disabled={disabled} /> }
    };
    let mut label_case = |name: &str, slot, build: Box<dyn Fn() -> ViewNode>| {
        add(name.to_owned(), slot, &[], build);
    };
    label_case("label-plain", "label", Box::new(label));
    label_case(
        "label-after-checkbox",
        "label",
        Box::new(move || view! { <div>{checkbox(false)}{label()}</div> }),
    );
    label_case(
        "label-after-disabled-checkbox",
        "label",
        Box::new(move || view! { <div>{checkbox(true)}{label()}</div> }),
    );
    label_case(
        "label-before-disabled-checkbox",
        "label",
        Box::new(move || view! { <div>{label()}{checkbox(true)}</div> }),
    );
    label_case(
        "label-after-disabled-input",
        "label",
        Box::new(move || view! { <div><Input input_type={"text"} disabled=true />{label()}</div> }),
    );
    label_case(
        "label-in-disabled-group",
        "label",
        Box::new(move || view! { <div class="group" data-disabled="true">{label()}</div> }),
    );
    for disabled in [true, false] {
        label_case(
            &format!("field-label-disabled-{disabled}"),
            "field-label",
            Box::new(move || {
                view! { <Field name="name" disabled={disabled}><FieldLabel>"Name"</FieldLabel></Field> }
            }),
        );
    }
    label_case(
        "button-in-disabled-fieldset",
        "button",
        Box::new(|| view! { <fieldset disabled="">{view! { <Button>"Save"</Button> }}</fieldset> }),
    );
    cases
}

/// The first element in `root` that `matches`.
fn find(root: &Element, matches: &dyn Fn(&Element) -> bool) -> Option<Element> {
    if matches(root) {
        return Some(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = find(&node, matches) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}

fn color(color: Color) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round() as u8);
    if color.a == 0.0 {
        return "none".to_owned();
    }
    format!("rgb({r} {g} {b} / {})", (color.a * 100.0).round() / 100.0)
}

fn style_color(style: &ComputedStyle, value: StyleColor) -> String {
    match value {
        StyleColor::Resolved(value) => color(value),
        StyleColor::CurrentColor => color(style.color),
    }
}

/// Chromium's color, in whichever notation it serialized it.
fn oracle_color(text: &str) -> String {
    match parse_literal(StyleProperty::Color, text) {
        Ok(StyleValue::Color(value)) => color(value),
        other => panic!("`{text}`: {other:?}"),
    }
}

/// The layers of a `box-shadow` that draw something.
fn oracle_shadow(text: &str) -> Vec<String> {
    if text == "none" {
        return Vec::new();
    }
    let mut depth = 0;
    let layers = text.split(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        c == ',' && depth == 0
    });
    layers
        .map(|layer| {
            let (color, lengths) = layer.trim().rsplit_once(')').expect("a color first");
            format!("{}{}", oracle_color(&format!("{color})")), lengths)
        })
        .filter(|layer| !layer.starts_with("none"))
        .collect()
}

fn shadow(layers: &[BoxShadow]) -> Vec<String> {
    layers
        .iter()
        .map(|layer| {
            assert!(!layer.inset);
            format!(
                "{} {}px {}px {}px {}px",
                color(layer.color),
                layer.offset_x,
                layer.offset_y,
                layer.blur_radius,
                layer.spread_radius
            )
        })
        .filter(|layer| !layer.starts_with("none"))
        .collect()
}

fn kebab(debug: impl std::fmt::Debug) -> String {
    let mut text = String::new();
    for c in format!("{debug:?}").chars() {
        if c.is_ascii_uppercase() && !text.is_empty() {
            text.push('-');
        }
        text.push(c.to_ascii_lowercase());
    }
    text
}

/// Chromium's and Div's value of `name`, in one notation.
fn values(element: &Element, name: &str, chromium: &str) -> Option<(String, String)> {
    let style = &element.computed_style().unwrap();
    let length = |value: div::typed_style::Length| format!("{}px", value.value());
    let div = match name {
        "background-color" => color(style.background_color),
        "border-top-color" => style_color(style, style.border_top_color),
        "outline-color" => style_color(style, style.outline_color),
        "color" => color(style.color),
        "box-shadow" => {
            return Some((
                oracle_shadow(chromium).join(", "),
                shadow(&style.box_shadow).join(", "),
            ))
        }
        "border-top-width" => format!("{}px", style.effective_border_top()),
        "cursor" => kebab(element.computed_cursor().unwrap()),
        "font-size" => format!("{}px", style.font_size),
        "line-height" => match style.line_height {
            LineHeight::Number(value) => {
                format!("{}px", LineHeight::number_to_px(value, style.font_size))
            }
            LineHeight::Length(value) => format!("{value}px"),
            other => format!("{other:?}"),
        },
        "opacity" => format!("{}", style.opacity),
        "padding-left" => length(style.padding_left),
        "padding-right" => length(style.padding_right),
        "padding-top" => length(style.padding_top),
        "pointer-events" => kebab(style.pointer_events),
        "text-decoration-line" => match style.text_decoration_line {
            TextDecorationLine::NONE => "none".to_owned(),
            TextDecorationLine::UNDERLINE => "underline".to_owned(),
            other => format!("{other:?}"),
        },
        "column-gap" => style.column_gap.map_or_else(|| "normal".to_owned(), length),
        "flex-shrink" => format!("{}", style.flex_shrink),
        "outline-style" if style.outline_auto => "auto".to_owned(),
        "outline-style" => kebab(style.outline_style),
        // Used values: the box is compared instead.
        "width" | "height" => return None,
        // Compared where there is an outline.
        "outline-width" if !style.has_outline() => return None,
        "outline-width" => format!("{}px", style.outline_width),
        other => panic!("no comparison for {other}"),
    };
    let chromium = if name.ends_with("color") {
        oracle_color(chromium)
    } else {
        chromium.to_owned()
    };
    Some((chromium, div))
}

fn settle(document: &Document) {
    document.update_all().unwrap();
    // Every transition of shadcn's takes 150 ms.
    document.advance_time_by(150.0).unwrap();
    document.update_all().unwrap();
}

fn page(theme: Theme, width: i32) -> Document {
    let document = Document::new(width, 300).unwrap();
    document.set_style_preset(PRESET).unwrap();
    register_fonts(&document).unwrap();
    if theme.dark {
        document.document_element().add_class("dark").unwrap();
    }
    document
}

fn set_dark(root: &Element, dark: bool) {
    if dark {
        root.add_class("dark").unwrap();
    } else {
        root.remove_class("dark").unwrap();
    }
}

fn move_mouse(document: &Document, x: f32, y: f32) {
    document
        .dispatch_mouse_event(
            MouseEventType::Move,
            x,
            y,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
}

/// What is known to differ: `(case prefix, element, property)`, why.
const GAPS: &[(&str, &str, &str)] = &[
    // `LucideIcon` never shrinks; Lucide's own icon does where a component
    // has no `shrink-0` for it.
    ("badge-default-icon", "icon", "flex-shrink"),
];

/// How a control gets its theme.
#[derive(Clone, Copy, PartialEq)]
enum By {
    /// [`with_theme`] builds it with the theme's values.
    WithTheme,
    /// It is mounted while the page has the other theme, and the class of the
    /// page's root changes then.
    SwitchedClass,
}

#[test]
fn controls_look_as_in_chromium_in_every_state() {
    compare_with_chromium(By::WithTheme);
}

/// Switching the page's class gives a mounted control every value that
/// Chromium computes in the new theme, in every state.
#[test]
fn a_switched_class_gives_mounted_controls_the_look_of_the_other_theme() {
    compare_with_chromium(By::SwitchedClass);
}

fn compare_with_chromium(by: By) {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let recorded = oracle["cases"].as_object().unwrap();
    let mut seen = BTreeSet::new();
    let mut failures = Vec::new();
    let mut compared = 0;
    let cases = cases();
    for (theme, narrow) in [
        (Theme::LIGHT, false),
        (Theme::DARK, false),
        (Theme::LIGHT, true),
        (Theme::DARK, true),
    ] {
        let document = page(theme, if narrow { 600 } else { 800 });
        for (name, case) in cases.iter().filter(|(_, case)| case.narrow == narrow) {
            let theme_name = if theme.dark { "dark" } else { "light" };
            let key = format!(
                "{name}-{theme_name}{}",
                if case.narrow { "-600" } else { "" }
            );
            let expected = recorded
                .get(&key)
                .unwrap_or_else(|| panic!("no recorded case {key}"));
            seen.insert(key.clone());

            document.body().remove_all_children().unwrap();
            // Off the last case's target.
            move_mouse(&document, 799.0, 299.0);
            let build = &case.build;
            let root = document.document_element();
            if by == By::SwitchedClass {
                set_dark(&root, !theme.dark);
            }
            with_document(&document, || {
                let control = match by {
                    By::WithTheme => with_theme(theme, || build()),
                    By::SwitchedClass => build(),
                };
                let main = view! { <main style:padding="16px">{control}</main> };
                mount_view(&document.body(), main);
            });
            settle(&document);
            if by == By::SwitchedClass {
                set_dark(&root, theme.dark);
                settle(&document);
            }
            let target = find(&document.body(), &|element| {
                element.get_attribute("data-slot").unwrap().as_deref() == Some(case.slot)
            })
            .unwrap_or_else(|| panic!("{key}: no {}", case.slot));
            match case.input {
                Some("hover") => {
                    let rect = target.bounding_rect().unwrap().unwrap();
                    move_mouse(
                        &document,
                        rect.x + rect.width / 2.0,
                        rect.y + rect.height / 2.0,
                    );
                }
                Some(_) => target.focus().unwrap(),
                None => {}
            }
            settle(&document);

            for (id, record) in expected.as_object().unwrap() {
                let element = match id.as_str() {
                    "target" => target.clone(),
                    _ => find(&target, &|element| {
                        element.local_name().unwrap().as_deref() == Some("svg")
                    })
                    .unwrap_or_else(|| panic!("{key}: no icon")),
                };
                let mut check = |property: &str, chromium: String, div: String| {
                    compared += 1;
                    let gap = GAPS.iter().any(|(prefix, of, name)| {
                        key.starts_with(prefix) && of == id && *name == property
                    });
                    if gap != (chromium != div) {
                        let kind = if gap { "gap closed, " } else { "" };
                        failures.push(format!(
                            "{kind}{key} {id} {property}: Chromium {chromium}, Div {div}"
                        ));
                    }
                };
                for (property, value) in record.as_object().unwrap() {
                    let Some(value) = value.as_str() else {
                        continue;
                    };
                    if let Some((chromium, div)) = values(&element, property, value) {
                        check(property, chromium, div);
                    }
                }
                let rect = element.bounding_rect().unwrap().unwrap();
                let recorded = |index: usize| record["box"][index].as_f64().unwrap() as f32;
                check(
                    "box height",
                    recorded(1).to_string(),
                    rect.height.to_string(),
                );
                if case.fixed_width || id == "icon" {
                    check("box width", recorded(0).to_string(), rect.width.to_string());
                }
            }
        }
    }
    let missing: Vec<_> = recorded.keys().filter(|key| !seen.contains(*key)).collect();
    assert!(missing.is_empty(), "recorded but not built: {missing:?}");
    assert!(
        failures.is_empty(),
        "{} of {compared} values differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(compared > 6_000, "only {compared} values compared");
}

/// How many pixels of `document` have exactly `color`.
fn pixels_of(document: &Document, color: &str) -> usize {
    let bitmap = document.render_to_bitmap().unwrap();
    let mut count = 0;
    for row in bitmap.pixels().chunks(bitmap.stride()) {
        for pixel in row[..bitmap.width() as usize * 4].chunks(4) {
            // The channels' order doesn't matter: every color here is grey.
            count +=
                usize::from(format!("rgb({} {} {} / 1)", pixel[0], pixel[1], pixel[2]) == color);
        }
    }
    count
}

/// A field draws its placeholder and its selected text in the colors that
/// Chromium computes for `::placeholder` and `::selection`.
#[test]
fn a_field_draws_its_placeholder_and_selection_in_the_themes_colors() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let cases = cases();
    for (theme, name) in [(Theme::LIGHT, "light"), (Theme::DARK, "dark")] {
        for case in ["input-placeholder", "textarea-placeholder", "input-plain"] {
            let recorded = |pseudo: &str| {
                let record = &oracle["cases"][format!("{case}-{name}")]["target"]["pseudo"][pseudo];
                oracle_color(record.as_str().unwrap())
            };
            let document = page(theme, 800);
            let field = with_document(&document, || {
                let ViewNode::Element(field) = with_theme(theme, || (cases[case].build)()) else {
                    panic!("a field is one element")
                };
                document.body().append_child(&field).unwrap();
                field
            });
            // Large enough for strokes that cover whole pixels.
            let size = parse_literal(StyleProperty::FontSize, "32px").unwrap();
            field.set_property(StyleProperty::FontSize, size).unwrap();
            settle(&document);
            if case == "input-plain" {
                let (text, background) = (recorded("selection"), recorded("selectionBackground"));
                let before = pixels_of(&document, &background);
                field.focus().unwrap();
                field
                    .set_selection_range(0, 4, SelectionDirection::Forward)
                    .unwrap();
                settle(&document);
                assert!(pixels_of(&document, &background) > before + 400, "{name}");
                assert!(pixels_of(&document, &text) > 20, "{name}");
            } else {
                let placeholder = recorded("placeholder");
                assert!(pixels_of(&document, &placeholder) > 20, "{case} {name}");
            }
        }
    }
}

/// The comparison notices a control that doesn't take its state.
#[test]
fn a_wrong_value_is_noticed() {
    assert_ne!(
        oracle_color("oklch(0.922 0 0)"),
        oracle_color("oklch(0.708 0 0)")
    );
    assert_eq!(oracle_color("rgba(0, 0, 0, 0)"), "none");
    assert_eq!(
        oracle_shadow("rgba(0, 0, 0, 0) 0px 0px 0px 0px, rgba(0, 0, 0, 0.05) 0px 1px 2px 0px"),
        ["rgb(0 0 0 / 0.05) 0px 1px 2px 0px"]
    );
}
