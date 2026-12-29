//! The overview has its own sidebar button, outside the alphabetical list.

use super::*;
mod meeting;
use div_components::primitives::{SliderOptions, SliderState};
use div_components::{
    current_theme, Avatar, AvatarFallback, AvatarFallbackProps, AvatarGroup, AvatarGroupProps,
    AvatarProps, AvatarSize, Progress, ProgressProps, Slider, SliderProps, Textarea, TextareaProps,
};
use meeting::{Layout, Meeting};

pub(super) const INDEX: usize = COMPONENTS.len();
pub(super) const PAGE: Entry = Entry {
    name: "Overview",
    build: section,
    slots: &[
        "card",
        "avatar",
        "badge",
        "checkbox",
        "progress",
        "button",
        "switch",
        "slider",
        "textarea",
        "table",
        "dropdown-menu-trigger",
        "tabs-trigger",
    ],
};

pub(super) fn pages() -> impl Iterator<Item = &'static Entry> {
    COMPONENTS.iter().chain([&PAGE])
}

pub(super) fn title(index: usize) -> &'static str {
    if index == INDEX {
        PAGE.name
    } else {
        COMPONENTS[index].name
    }
}

pub(super) fn navigation(chosen: Signal<usize>, shown: Signal<Themes>) -> ViewNode {
    let button = nav_button(
        PAGE.name,
        "gallery-overview",
        shown,
        move || chosen.get() == INDEX,
        move || chosen.set(INDEX),
    );
    view! { <div style:display="flex" style:flex-direction="column" style:padding-bottom="10px">{button}</div> }
}

const BOX: &[(&str, &str)] = &[("padding", "0"), ("min-width", "0px")];

fn section() -> ViewNode {
    let layout = Layout::new();
    let meeting = Meeting::new();
    view! {
        <div style:display="flex" style:flex-direction="column" style:gap={layout.gutter()}>
            <div style:display="flex" style:flex-wrap="wrap" style:gap={layout.gutter()}>
                <div style:flex-grow="1" style:flex-basis="270px" style:min-width="0px">
                    {checklist(layout, meeting)}
                </div>
                <div style:display="flex" style:flex-direction="column" style:gap={layout.gutter()}
                    style:flex-grow="1" style:flex-basis="270px" style:min-width="0px">
                    {reminder(layout)}
                    {notes(layout)}
                </div>
            </div>
            {meeting.panels(layout)}
        </div>
    }
}

fn notes(layout: Layout) -> ViewNode {
    // In a single theme the notes fill the space beside the checklist.
    const NOTES: &[(&str, &str)] = &[("padding", "0"), ("flex-grow", "1")];
    let theme = current_theme();
    let id = if theme.dark {
        "note-dark"
    } else {
        "note-light"
    };
    let words = create_signal(0);
    let count = move |event: &Event| {
        let field = event.target().expect("the notes field");
        let text = field.control_value().unwrap().unwrap_or_default();
        words.set(text.split_whitespace().count());
    };
    view! {
        <Card css={NOTES}>
          <div style:display="flex" style:flex-direction="column" style:flex-grow="1"
              style:padding={layout.padding()} style:gap={layout.gap()}>
            <div style:display="flex" style:justify-content="space-between" style:align-items="center">
                <Label html_for={id}>"Meeting notes"</Label>
                <span style:color={theme.muted_foreground.color()} style:font-size="12px">
                    {if words.get() == 1 { "1 word".to_owned() } else { format!("{} words", words.get()) }}
                </span>
            </div>
            <div style:display="flex" style:flex-grow="1">
                <Textarea id={id} rows={2} placeholder={"Add a note…"} on:input={count} />
            </div>
          </div>
        </Card>
    }
}

fn person(initials: &'static str, color: &'static str, size: AvatarSize) -> ViewNode {
    view! {
        <Avatar size={size}>
            <AvatarFallback>
                <span style:display="flex" style:align-items="center" style:justify-content="center"
                    style:width="100%" style:height="100%" style:border-radius="50%"
                    style:font-weight="600" style:font-size="12px" style:color="#18181b"
                    style:background-color={color}>{initials}</span>
            </AvatarFallback>
        </Avatar>
    }
}

fn checklist(layout: Layout, meeting: Meeting) -> ViewNode {
    let tasks = [
        ("Collect feedback", true),
        ("Update mockups", true),
        ("Share prototype", false),
    ];
    let checked = tasks.map(|(_, initial)| create_signal(CheckedState::from(initial)));
    let rows: Vec<_> = tasks
        .into_iter()
        .zip(checked)
        .map(|((name, _), value)| {
            let state = CheckboxState::new(CheckboxOptions {
                checked: Some(value),
                on_checked_change: Some(std::rc::Rc::new(move |next| value.set(next))),
                ..Default::default()
            });
            labelled(
                name,
                |id| view! { <Checkbox state={state} invalid={false} id={id} /> },
            )
        })
        .collect();
    let done = create_memo(move || {
        checked
            .iter()
            .filter(|item| item.get() == CheckedState::Checked)
            .count()
    });
    let progress = create_signal(None);
    create_effect(move || progress.set(Some(done.get() as f64 * 100.0 / tasks.len() as f64)));
    let reset = move |_: &Event| {
        for ((_, initial), value) in tasks.into_iter().zip(checked) {
            value.set(CheckedState::from(initial));
        }
    };
    let finish = move |_: &Event| {
        for value in checked {
            value.set(CheckedState::Checked);
        }
    };
    view! {
        <Card css={BOX}>
          <div style:display="flex" style:flex-direction="column"
              style:padding={layout.padding()} style:gap={layout.gap()}>
            <div style:display="flex" style:align-items="center" style:justify-content="space-between">
                <div style:display="flex" style:flex-direction="column" style:gap="6px" style:min-width="0px">
                    <CardTitle line_clamp={Some(1)}>{meeting.title()}</CardTitle>
                    <CardDescription>{meeting.when()}</CardDescription>
                </div>
                <AvatarGroup>
                    {meeting.avatars()}
                </AvatarGroup>
            </div>
            <Separator orientation={Orientation::Horizontal} />
            <div style:display="flex" style:align-items="center" style:justify-content="space-between">
                <span style:font-size="14px" style:font-weight="500">"Checklist"</span>
                <Badge variant={BadgeVariant::Secondary}>{format!("{} of {}", done.get(), tasks.len())}</Badge>
            </div>
            <Progress value={progress} max={100.0} css={&[]} />
            {rows}
            <div style:display="flex" style:justify-content="flex-end" style:gap="8px" style:padding-top="4px">
                <Button variant={ButtonVariant::Outline} size={ButtonSize::Sm} on:click={reset}>"Reset"</Button>
                <Button size={ButtonSize::Sm} disabled={move || done.get() == tasks.len()} on:click={finish}>
                    <LucideIcon icon={Icon::Check} />"Finish all"
                </Button>
            </div>
          </div>
        </Card>
    }
}

fn reminder(layout: Layout) -> ViewNode {
    let enabled = SwitchState::new(SwitchOptions {
        default_checked: true,
        ..Default::default()
    });
    let minutes = SliderState::new(SliderOptions {
        default_value: vec![20.0],
        min: 5.0,
        max: 60.0,
        step: 5.0,
        ..Default::default()
    });
    let toggle = enabled.clone();
    let status = enabled.clone();
    let slider = minutes.clone();
    view! {
        <Card css={BOX}>
          <div style:display="flex" style:flex-direction="column"
              style:padding={layout.padding()} style:gap={layout.gap()}>
            <div style:display="flex" style:align-items="center" style:justify-content="space-between">
                {labelled("Reminder", |id| view! { <Switch state={toggle} size={SwitchSize::Default} id={id} /> })}
                <Badge variant={BadgeVariant::Outline}>
                    {if status.is_checked() { format!("{} min before", minutes.value()[0]) } else { "Off".to_owned() }}
                </Badge>
            </div>
            <Slider state={slider} labels={vec!["Minutes before meeting".into()]}
                disabled={move || !enabled.is_checked()} />
          </div>
        </Card>
    }
}
