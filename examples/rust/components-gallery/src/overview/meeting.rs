//! The review, team and form share state within one theme.

use super::*;
use div_components::primitives::{
    Align, SelectOptions, SelectState, ToggleGroupOptions, ToggleGroupState,
};
use div_components::*;
use std::rc::Rc;

const TEAM: [(&str, &str, &str); 3] = [
    ("AL", "Design", "#c4b5fd"),
    ("MK", "Research", "#99f6e4"),
    ("JS", "Content", "#fed7aa"),
];

#[derive(Clone, Copy)]
pub(super) struct Layout {
    both: div::Memo<bool>,
    short: Signal<bool>,
    small: Signal<bool>,
}

fn watches(query: &str) -> Signal<bool> {
    let query = current_document().match_media(query).unwrap();
    let matches = create_signal(query.matches().unwrap());
    let listener = query
        .on_change(move |event| matches.set(event.matches()))
        .unwrap();
    div::on_cleanup(move || listener.remove().unwrap());
    matches
}

impl Layout {
    pub(super) fn new() -> Self {
        Self {
            both: create_memo(both_themes()),
            short: watches("(max-height: 740px)"),
            small: watches("(max-height: 660px)"),
        }
    }

    // A split view stacks both rows. Keep more space between fields
    // when the two columns fit side by side.
    fn spacing(self) -> (&'static str, &'static str, &'static str) {
        match (self.both.get(), self.small.get(), self.short.get()) {
            (true, true, _) => ("8px 12px", "5px", "8px"),
            (true, _, true) => ("11px 14px", "7px", "8px"),
            (true, _, _) | (false, true, _) => ("14px 16px", "10px", "12px"),
            (false, _, true) => ("18px", "13px", "12px"),
            (false, _, _) => ("22px", "16px", "18px"),
        }
    }

    pub(super) fn padding(self) -> &'static str {
        self.spacing().0
    }

    pub(super) fn gap(self) -> &'static str {
        self.spacing().1
    }

    pub(super) fn gutter(self) -> &'static str {
        self.spacing().2
    }

    fn row_height(self) -> &'static str {
        match (self.both.get(), self.small.get(), self.short.get()) {
            (true, true, _) => "30px",
            (true, _, true) => "36px",
            (true, _, _) => "41px",
            (false, _, true) => "44px",
            (false, _, _) => "58px",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Meeting {
    title: Signal<String>,
    day: Signal<Option<String>>,
    date: Signal<String>,
    time: Signal<Vec<String>>,
    location: Signal<Option<String>>,
    weekly: Signal<bool>,
    replies: [Signal<&'static str>; 3],
}

impl Meeting {
    pub(super) fn new() -> Self {
        Self {
            title: create_signal("Design review".into()),
            day: create_signal(Some("Today".into())),
            date: create_signal(String::new()),
            time: create_signal(vec!["2:30 PM".into()]),
            location: create_signal(Some("Video call".into())),
            weekly: create_signal(false),
            replies: ["Going", "Going", "Maybe"].map(create_signal),
        }
    }

    pub(super) fn title(self) -> String {
        let title = self.title.get();
        if title.trim().is_empty() {
            "Untitled meeting".into()
        } else {
            title
        }
    }

    pub(super) fn when(self) -> String {
        let day = self.day.get().unwrap_or_else(|| self.date.get());
        format!("{day} at {}", self.time.get()[0])
    }

    pub(super) fn avatars(self) -> Vec<ViewNode> {
        TEAM.into_iter()
            .map(|(initials, _, color)| person(initials, color, AvatarSize::Default))
            .collect()
    }

    pub(super) fn panels(self, layout: Layout) -> ViewNode {
        // In a split window the team gets the first tab. In a single
        // theme the two cards can sit beside each other.
        Show(
            move || layout.both.get(),
            move || {
                view! {
                    <div style:display="flex" style:flex-wrap="wrap" style:gap={layout.gutter()}>
                        <div style:flex-grow="1" style:flex-basis="270px" style:min-width="0px" style:display="flex" style:flex-direction="column">
                            {self.team(layout)}
                        </div>
                        <div style:flex-grow="1" style:flex-basis="270px" style:min-width="0px" style:display="flex" style:flex-direction="column">
                            {self.editor(layout, false)}
                        </div>
                    </div>
                }
            },
            move || self.editor(layout, true),
        )
    }

    fn team(self, layout: Layout) -> ViewNode {
        view! {
            <Card css={STRETCH}>
                <div style:display="flex" style:flex-direction="column" style:padding={layout.padding()} style:gap={layout.gap()}>
                    <div style:display="flex" style:justify-content="space-between" style:align-items="center">
                        <CardTitle>"Review team"</CardTitle>
                        <Badge variant={BadgeVariant::Secondary}>
                            {format!("{} going", self.replies.iter().filter(|reply| reply.get() == "Going").count())}
                        </Badge>
                    </div>
                    <CardDescription>{self.summary()}</CardDescription>
                    {self.table(layout, false)}
                </div>
            </Card>
        }
    }

    fn summary(self) -> String {
        let frequency = if self.weekly.get() {
            "Weekly"
        } else {
            "One-time meeting"
        };
        format!("{} · {frequency}", self.location.get().unwrap())
    }

    fn table(self, layout: Layout, compact: bool) -> ViewNode {
        let rows = TEAM.into_iter().zip(self.replies).map(|((initials, role, color), reply)| {
            let size = if compact { AvatarSize::Sm } else { AvatarSize::Default };
            let badge = DynChild(move || {
                let variant = match reply.get() {
                    "Going" => BadgeVariant::Secondary,
                    _ => BadgeVariant::Outline,
                };
                view! { <Badge variant={variant}>{reply.get()}</Badge> }
            });
            view! {
                <TableRow selected={None}>
                    <TableCell css={CELL}>
                        <div style:display="flex" style:gap="10px" style:align-items="center"
                             style:min-height={layout.row_height()}>
                            {person(initials, color, size)}
                            {role}
                        </div>
                    </TableCell>
                    <TableCell css={CELL}>{badge}</TableCell>
                    <TableCell css={&[("text-align", "right"), ("padding", "0")]}>
                        <DropdownMenu>
                            <DropdownMenuTrigger>
                                <Button variant={ButtonVariant::Ghost} size={ButtonSize::IconXs}
                                    label={format!("Change reply for {role}")}>
                                    <LucideIcon icon={Icon::MoreHorizontal} />
                                </Button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align={Align::End}>
                                <DropdownMenuItem on_select={move || reply.set("Going")}>"Going"</DropdownMenuItem>
                                <DropdownMenuItem on_select={move || reply.set("Maybe")}>"Maybe"</DropdownMenuItem>
                                <DropdownMenuItem on_select={move || reply.set("Declined")}>"Declined"</DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </TableCell>
                </TableRow>
            }
        }).collect::<Vec<_>>();
        let heading = if compact {
            ViewNode::Empty
        } else {
            view! {
                <TableHeader>
                    <TableRow selected={None}>
                        <TableHead css={HEAD}>"Role"</TableHead>
                        <TableHead css={HEAD}>"Reply"</TableHead>
                        <TableHead css={HEAD}>""</TableHead>
                    </TableRow>
                </TableHeader>
            }
        };
        view! { <Table>{heading}<TableBody>{rows}</TableBody></Table> }
    }

    fn editor(self, layout: Layout, compact: bool) -> ViewNode {
        let state = TabsState::new(TabsOptions {
            default_value: Some(if compact { "team" } else { "details" }.into()),
            ..Default::default()
        });
        view! {
            <Card css={STRETCH}>
                <div style:padding={layout.padding()} style:box-sizing="border-box"
                     style:min-height={if !compact || layout.small.get() { "0px" }
                         else if layout.short.get() { "177px" } else { "198px" }}>
                    <Tabs state={state}>
                        <TabsList>
                            {if compact { view! { <TabsTrigger value={"team"} disabled={false}>"Team"</TabsTrigger> } }
                                else { ViewNode::Empty }}
                            <TabsTrigger value={"details"} disabled={false}>"Details"</TabsTrigger>
                            <TabsTrigger value={"schedule"} disabled={false}>"Schedule"</TabsTrigger>
                        </TabsList>
                        {if compact { view! { <TabsContent value={"team"}>{self.table(layout, true)}</TabsContent> } }
                            else { ViewNode::Empty }}
                        <TabsContent value={"details"}>{self.details(layout)}</TabsContent>
                        <TabsContent value={"schedule"}>{self.schedule(layout)}</TabsContent>
                    </Tabs>
                </div>
            </Card>
        }
    }

    fn details(self, layout: Layout) -> ViewNode {
        let id = if current_theme().dark {
            "title-dark"
        } else {
            "title-light"
        };
        let location = if current_theme().dark {
            "location-dark"
        } else {
            "location-light"
        };
        let title = view! {
            <Input id={id} input_type={"text"} placeholder={"Meeting name"}
                on:input={move |event: &Event| self.title.set(event.target().unwrap().control_value().unwrap().unwrap_or_default())} />
        };
        if let ViewNode::Element(field) = &title {
            field
                .set_control_value(&self.title.get_untracked())
                .unwrap();
        }
        let weekly = SwitchState::new(SwitchOptions {
            checked: Some(self.weekly),
            on_checked_change: Some(Rc::new(move |next| self.weekly.set(next))),
            ..Default::default()
        });
        view! {
            <div style:display="flex" style:flex-direction="column" style:gap={layout.gap()} style:padding-top={layout.gap()}>
                {field(layout, "Meeting name", id, title)}
                {field(layout, "Location", location, choice(location, "Location", "Location", self.location, ["Video call", "Meeting room", "Phone call"]))}
                {labelled("Repeat weekly", |id| view! { <Switch state={weekly} size={SwitchSize::Default} id={id} /> })}
            </div>
        }
    }

    fn schedule(self, layout: Layout) -> ViewNode {
        let day = if current_theme().dark {
            "day-dark"
        } else {
            "day-light"
        };
        let time = ToggleGroupState::new(ToggleGroupOptions {
            value: Some(self.time),
            on_value_change: Some(Rc::new(move |times| {
                if !times.is_empty() {
                    self.time.set(times);
                }
            })),
            ..Default::default()
        });
        let day_choice = choice(
            day,
            "Day",
            "Custom date",
            self.day,
            ["Today", "Tomorrow", "In two days"],
        );
        let days = view! {
            <div style:display="flex" style:gap="8px">
                <div style:flex-grow="1" style:min-width="0px">{day_choice}</div>
                {self.calendar()}
            </div>
        };
        let days = if layout.both.get_untracked() {
            days
        } else {
            field(layout, "Day", day, days)
        };
        view! {
            <div style:display="flex" style:flex-direction="column" style:gap={layout.gap()} style:padding-top={layout.gap()}>
                {days}
                {if layout.both.get_untracked() { ViewNode::Empty } else { view! { <Label>"Start time"</Label> } }}
                <ToggleGroup state={time} variant={ToggleVariant::Outline} label={"Start time"} size={ToggleSize::Sm}>
                    <ToggleGroupItem value="9:00 AM">"9:00 AM"</ToggleGroupItem>
                    <ToggleGroupItem value="2:30 PM">"2:30 PM"</ToggleGroupItem>
                    <ToggleGroupItem value="4:00 PM">"4:00 PM"</ToggleGroupItem>
                </ToggleGroup>
                <CardDescription>{self.summary()}</CardDescription>
            </div>
        }
    }

    fn calendar(self) -> ViewNode {
        // The button is the visible and keyboard-accessible trigger. The
        // date input anchors the library's calendar at the same position.
        let input = view! {
            <Input input_type={"date"} on:change={move |event: &Event| {
                let date = event.target().unwrap().control_value().unwrap().unwrap_or_default();
                self.day.set(date.is_empty().then(|| "Today".to_owned()));
                self.date.set(date);
            }} />
        };
        let ViewNode::Element(field) = &input else {
            unreachable!()
        };
        field.set_attribute("tabindex", "-1").unwrap();
        let anchor = field.downgrade();
        let open = move |_: &Event| {
            if let Some(field) = anchor.upgrade() {
                let original = if self.day.get().is_some() {
                    String::new()
                } else {
                    self.date.get()
                };
                field.set_control_value(&original).unwrap();
                field.show_picker().expect("open the calendar from a press");
            }
        };
        view! {
            <div style:position="relative">
                <div aria-hidden="true" style:position="absolute" style:opacity="0"
                    style:pointer-events="none" style:width="100%">{input}</div>
                <Button variant={ButtonVariant::Outline} on:click={open}>
                    {if self.day.get().is_some() { "Pick date".to_owned() } else { self.date.get() }}
                </Button>
            </div>
        }
    }
}

const STRETCH: &[(&str, &str)] = &[("padding", "0"), ("flex-grow", "1")];
const CELL: &[(&str, &str)] = &[("padding", "0")];
const HEAD: &[(&str, &str)] = &[("padding", "0"), ("height", "30px")];

fn field(layout: Layout, label: &'static str, id: &'static str, control: ViewNode) -> ViewNode {
    view! {
        <div style:display="flex" style:flex-direction={if layout.both.get() { "row" } else { "column" }}
             style:gap="8px">
            <div style:display="flex" style:min-width="100px">
                <Label html_for={id}>{label}</Label>
            </div>
            <div style:min-width="0" style:flex-grow="1">{control}</div>
        </div>
    }
}

fn choice(
    id: &'static str,
    label: &'static str,
    placeholder: &'static str,
    value: Signal<Option<String>>,
    items: [&'static str; 3],
) -> ViewNode {
    let state = SelectState::new(SelectOptions {
        value: Some(value),
        on_value_change: Some(Rc::new(move |next| value.set(next))),
        ..Default::default()
    });
    view! {
        <Select state={state}>
            <SelectTrigger id={id} aria_label={label} width={"100%"}>
                <SelectValue placeholder={placeholder} />
            </SelectTrigger>
            <SelectContent>
                {items.into_iter().map(|item| view! { <SelectItem value={item}>{item}</SelectItem> }).collect::<Vec<_>>()}
            </SelectContent>
        </Select>
    }
}
