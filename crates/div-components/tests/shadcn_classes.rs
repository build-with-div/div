//! Computed styles of the newer components against the class lists of the
//! pinned shadcn sources (`tests/fidelity/components/reference/shadcn/ui`).
//! Each value is the one Tailwind gives the class named beside it, as
//! `reference/pages/reference.css` spells it where that sheet has the class.

use div::prelude::*;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType, Rect};
use div_components::primitives::{
    AccordionOptions, AccordionState, Key, SliderOptions, SliderState, ToggleGroupOptions,
    ToggleGroupState, ToggleOptions, ToggleState,
};
use div_components::*;

fn page(dark: bool, build: impl FnOnce() -> ViewNode) -> Document {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(PRESET).unwrap();
    if dark {
        document.body().add_class("dark").unwrap();
    }
    with_document(&document, || {
        create_scope(|| mount_view(&document.body(), build()));
    });
    settle(&document);
    document
}

fn settle(document: &Document) {
    document.update_all().unwrap();
    let start = document.get_time().unwrap();
    for frame in [16.0, 400.0, 416.0, 432.0] {
        document.begin_frame(start + frame).unwrap();
    }
}

fn all(document: &Document, slot: &str) -> Vec<Element> {
    fn walk(root: &Element, slot: &str, found: &mut Vec<Element>) {
        if root.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
            found.push(root.clone());
        }
        let mut child = root.first_child().unwrap();
        while let Some(node) = child {
            walk(&node, slot, found);
            child = node.next_sibling().unwrap();
        }
    }
    let mut found = Vec::new();
    walk(&document.body(), slot, &mut found);
    assert!(!found.is_empty(), "no {slot}");
    found
}

fn one(document: &Document, slot: &str) -> Element {
    all(document, slot).remove(0)
}

fn icon(root: &Element) -> Element {
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if node.local_name().unwrap().as_deref() == Some("svg") {
            return node;
        }
        child = node.next_sibling().unwrap();
    }
    panic!("no svg");
}

fn rect(element: &Element) -> Rect {
    element.bounding_rect().unwrap().unwrap()
}

fn style(element: &Element) -> ComputedStyle {
    element.computed_style().unwrap()
}

/// `(y, blur, spread)` of each shadow, the first on top.
fn shadows(element: &Element) -> Vec<(f32, f32, f32)> {
    style(element)
        .box_shadow
        .iter()
        .map(|shadow| (shadow.offset_y, shadow.blur_radius, shadow.spread_radius))
        .collect()
}

/// `0 1px 3px 0 …, 0 1px 2px -1px …`: `shadow` and `shadow-sm`.
const SHADOW_SM: [(f32, f32, f32); 2] = [(1.0, 3.0, 0.0), (1.0, 2.0, -1.0)];

/// The background a declaration gives in this page.
fn color(document: &Document, value: &str) -> div::typed_style::Color {
    let probe = Element::create(document, "div").unwrap();
    document.body().append_child(&probe).unwrap();
    probe.set_style("background-color", value).unwrap();
    document.update_all().unwrap();
    let color = style(&probe).background_color;
    probe.detach().unwrap();
    color
}

fn mix(token: &str, percent: u8) -> String {
    format!("color-mix(in oklab, var(--{token}) {percent}%, transparent)")
}

fn point(document: &Document, element: &Element) {
    let rect = rect(element);
    document
        .dispatch_mouse_event(
            MouseEventType::Move,
            rect.x + rect.width / 2.0,
            rect.y + rect.height / 2.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    settle(document);
}

fn has_outline(element: &Element) -> bool {
    *style(element).outline_style() != BorderStyle::None
}

#[test]
fn accordion() {
    let document = page(false, || {
        view! {
            <Accordion state={AccordionState::new(AccordionOptions::default())}>
                <AccordionItem value={"a"}>
                    <AccordionTrigger>"A"</AccordionTrigger>
                    <AccordionContent>"First"</AccordionContent>
                </AccordionItem>
            </Accordion>
        }
    });
    let trigger = one(&document, "accordion-trigger");
    // `flex-1` in the header, `rounded-md py-4 text-sm`.
    assert_eq!(
        rect(&trigger).width,
        rect(&one(&document, "accordion")).width
    );
    assert_eq!(rect(&trigger).height, 52.0);
    assert_eq!(style(&trigger).border_top_left_radius, (8.0, 8.0));
    // `[&[data-state=open]>svg]:rotate-180` over `duration-200`.
    let chevron = icon(&trigger);
    trigger.click().unwrap();
    document.update_all().unwrap();
    let start = document.get_time().unwrap();
    for frame in [16.0, 116.0] {
        document.begin_frame(start + frame).unwrap();
    }
    let half = style(&chevron).transform;
    settle(&document);
    let open = style(&chevron).transform;
    assert!((open.a + 1.0).abs() < 1e-3, "{open:?}");
    assert!(half.a > -1.0 && half.a < 1.0, "{half:?} on the way");
}

#[test]
fn breadcrumb_separator_sizes_any_icon() {
    let document = page(false, || {
        view! {
            <Breadcrumb>
                <BreadcrumbList>
                    <BreadcrumbItem><BreadcrumbLink href="#">"Home"</BreadcrumbLink></BreadcrumbItem>
                    <BreadcrumbSeparator><LucideIcon icon={Icon::Search} /></BreadcrumbSeparator>
                </BreadcrumbList>
            </Breadcrumb>
        }
    });
    // `[&>svg]:size-3.5`.
    let size = rect(&icon(&one(&document, "breadcrumb-separator")));
    assert_eq!((size.width, size.height), (14.0, 14.0));
}

#[test]
fn pagination() {
    for dark in [false, true] {
        let document = page(dark, || {
            view! {
                <Pagination>
                    <PaginationContent>
                        <PaginationItem><PaginationPrevious href="#1" /></PaginationItem>
                        <PaginationItem><PaginationLink href="#1">"1"</PaginationLink></PaginationItem>
                        <PaginationItem><PaginationLink href="#2" active={true}>"2"</PaginationLink></PaginationItem>
                        <PaginationItem><PaginationNext href="#3" /></PaginationItem>
                    </PaginationContent>
                </Pagination>
            }
        });
        // Every link is a `PaginationLink`.
        let links = all(&document, "pagination-link");
        assert_eq!(links.len(), 4);
        for link in &links {
            assert_eq!(rect(link).height, 36.0, "h-9");
            assert_eq!(style(link).flex_shrink, 0.0, "shrink-0");
        }
        // `has-[>svg]:px-3` outranks `px-2.5`, and `gap-1`.
        let previous = style(&links[0]);
        assert_eq!(
            (
                previous.padding_left.value(),
                previous.padding_right.value()
            ),
            (12.0, 12.0)
        );
        let arrow = rect(&icon(&links[0]));
        assert_eq!((arrow.width, arrow.x), (16.0, rect(&links[0]).x + 12.0));
        assert_eq!(rect(&links[1]).width, 36.0, "size-9");
        let active = |link: &Element| link.get_attribute("data-active").unwrap();
        assert_eq!(active(&links[1]), None);
        assert_eq!(active(&links[2]).as_deref(), Some("true"));
        // `bg-background dark:bg-input/30 border-border dark:border-input`.
        let (background, border) = if dark {
            (mix("input", 30), "var(--input)")
        } else {
            ("var(--background)".to_owned(), "var(--border)")
        };
        let current = style(&links[2]);
        assert_eq!(current.background_color, color(&document, &background));
        assert_eq!(
            current.border_top_color.resolve(&current.color),
            color(&document, border)
        );
        // `hover:bg-accent dark:hover:bg-accent/50`.
        point(&document, &links[1]);
        let hovered = if dark {
            mix("accent", 50)
        } else {
            "var(--accent)".to_owned()
        };
        assert_eq!(
            style(&links[1]).background_color,
            color(&document, &hovered)
        );
        // `outline-none focus-visible:ring-[3px]`.
        links[1].focus().unwrap();
        settle(&document);
        assert!(!has_outline(&links[1]));
        assert_eq!(shadows(&links[1]), [(0.0, 0.0, 3.0)]);
    }
}

#[test]
fn toggles() {
    let document = page(false, || {
        view! {
            <div>
                <Toggle state={ToggleState::new(ToggleOptions::default())}><LucideIcon icon={Icon::Check} /></Toggle>
                <ToggleGroup state={ToggleGroupState::new(ToggleGroupOptions::default())} variant={ToggleVariant::Outline}>
                    <ToggleGroupItem value={"a"}>"i"</ToggleGroupItem>
                    <ToggleGroupItem value={"b"}>"i"</ToggleGroupItem>
                    <ToggleGroupItem value={"c"}>"i"</ToggleGroupItem>
                </ToggleGroup>
                <ToggleGroup state={ToggleGroupState::new(ToggleGroupOptions::default())} spacing={2}>
                    <ToggleGroupItem value={"a"}>"i"</ToggleGroupItem>
                </ToggleGroup>
            </div>
        }
    });
    let toggle = one(&document, "toggle");
    assert_eq!(style(&toggle).border_top_left_radius, (8.0, 8.0));
    assert_eq!(rect(&toggle).width, 36.0, "min-w-9");
    assert_eq!(rect(&icon(&toggle)).width, 16.0, "size-4");
    assert_eq!(style(&toggle).color, color(&document, "var(--foreground)"));

    let groups = all(&document, "toggle-group");
    // `flex w-fit`: the groups are blocks, one under the other.
    assert!(rect(&groups[1]).y >= rect(&groups[0]).y + 36.0);
    assert!(rect(&groups[0]).width < 200.0);
    let attribute = |name: &str| groups[0].get_attribute(name).unwrap();
    assert_eq!(attribute("data-variant").as_deref(), Some("outline"));
    assert_eq!(attribute("data-size").as_deref(), Some("default"));

    let items = all(&document, "toggle-group-item");
    for item in &items {
        // `min-w-0 shrink-0 px-3`: a letter and 24px, not 36px.
        let style = style(item);
        assert_eq!(style.padding_left.value(), 12.0);
        assert_eq!(style.flex_shrink, 0.0);
        assert!(rect(item).width < 36.0, "{:?}", rect(item));
    }
    // `first:rounded-l-md last:rounded-r-md` of the joined items.
    let corners = |item: &Element| {
        let style = style(item);
        (
            style.border_top_left_radius.0,
            style.border_top_right_radius.0,
        )
    };
    assert_eq!(
        [0, 1, 2, 3].map(|n: usize| corners(&items[n])),
        [(8.0, 0.0), (0.0, 0.0), (0.0, 8.0), (8.0, 8.0)]
    );
    // `focus:z-10`, over its neighbours' borders.
    items[1].focus().unwrap();
    settle(&document);
    assert_eq!(style(&items[1]).z_index, Some(10));
}

#[test]
fn slider() {
    let document = page(false, || {
        let across = SliderState::new(SliderOptions {
            default_value: vec![50.0],
            ..SliderOptions::default()
        });
        let up = SliderState::new(SliderOptions {
            default_value: vec![50.0],
            orientation: Orientation::Vertical,
            ..SliderOptions::default()
        });
        view! {
            <div>
                <Slider state={across} labels={vec!["Across".to_owned()]} />
                <div style="width: 100px; height: 200px; margin-top: 40px">
                    <Slider state={up} labels={vec!["Up".to_owned()]} />
                </div>
            </div>
        }
    });
    let sliders = all(&document, "slider");
    let tracks = all(&document, "slider-track");
    let thumbs = all(&document, "slider-thumb");
    // The thumb is out of the flow: the slider is its `h-1.5` track.
    assert_eq!(rect(&sliders[0]).height, 6.0);
    // `data-[orientation=vertical]:w-auto`, the parts in its middle.
    assert_eq!(rect(&sliders[1]).width, 100.0);
    let middle = |element: &Element| {
        let rect = rect(element);
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    };
    assert_eq!(middle(&tracks[1]).0, 50.0);
    assert_eq!(middle(&thumbs[1]), middle(&tracks[1]));
    assert_eq!(middle(&thumbs[0]), middle(&tracks[0]));
    assert_eq!(shadows(&thumbs[0]), SHADOW_SM, "shadow-sm");
    point(&document, &thumbs[0]);
    assert_eq!(shadows(&thumbs[0])[0], (0.0, 0.0, 4.0), "hover:ring-4");
}

#[test]
fn scroll_area() {
    let document = page(false, || {
        view! {
            <ScrollArea label="Tags" css={&[("width", "200px"), ("height", "100px"), ("border-radius", "10px")]}>
                <div style="height: 300px">"Tags"</div>
            </ScrollArea>
        }
    });
    let bar = rect(&one(&document, "scroll-area-scrollbar"));
    let thumb = rect(&one(&document, "scroll-area-thumb"));
    // `w-2.5 border-l p-px`: 10 less 1 and twice 1.
    assert_eq!((bar.width, thumb.width), (10.0, 7.0));
    assert_eq!(thumb.x - bar.x, 2.0);
    assert_eq!(thumb.y - bar.y, 1.0);
    assert!((thumb.height - 98.0 / 3.0).abs() < 0.02, "{thumb:?}");
    let viewport = one(&document, "scroll-area-viewport");
    viewport.scroll_to(0.0, 200.0).unwrap();
    settle(&document);
    let end = rect(&one(&document, "scroll-area-thumb"));
    assert!(
        (bar.y + bar.height - 1.0 - end.y - end.height).abs() < 0.02,
        "{end:?} at the end of {bar:?}"
    );
    // `rounded-[inherit]`, `focus-visible:ring-[3px] focus-visible:outline-1`.
    assert_eq!(style(&viewport).border_top_left_radius, (10.0, 10.0));
    assert!(!has_outline(&viewport));
    viewport.focus().unwrap();
    settle(&document);
    assert!(has_outline(&viewport));
    assert_eq!(shadows(&viewport), [(0.0, 0.0, 3.0)]);
}

#[test]
fn resizable_handle() {
    let document = page(false, || {
        view! {
            <div style="width: 401px; height: 100px">
                <ResizablePanelGroup state={ResizableState::new(ResizableOptions::default())}>
                    <ResizablePanel primary={true}>"One"</ResizablePanel>
                    <ResizableHandle label="Size" with_handle={true} />
                    <ResizablePanel>"Two"</ResizablePanel>
                </ResizablePanelGroup>
            </div>
        }
    });
    let handle = one(&document, "resizable-handle");
    let panels: Vec<Rect> = all(&document, "resizable-panel").iter().map(rect).collect();
    // `w-px bg-border`.
    assert_eq!(rect(&handle).width, 1.0);
    assert_eq!((panels[0].width, panels[1].width), (200.0, 200.0));
    assert_eq!(
        style(&handle).background_color,
        color(&document, "var(--border)")
    );
    // `h-4 w-3 rounded-xs border`, holding a `size-2.5` grip, in the middle.
    let grip = one(&document, "resizable-grip");
    let place = rect(&grip);
    assert_eq!((place.width, place.height), (12.0, 16.0));
    assert_eq!(
        (place.x + 6.0, place.y + 8.0),
        (rect(&handle).x + 0.5, 50.0)
    );
    assert_eq!(style(&grip).border_top_left_radius, (2.0, 2.0));
    assert_eq!(rect(&icon(&grip)).width, 10.0);
    // `ring-1 ring-offset-1`.
    handle.focus().unwrap();
    settle(&document);
    assert_eq!(shadows(&handle), [(0.0, 0.0, 1.0), (0.0, 0.0, 2.0)]);
    // A press beside the line takes hold of it, without a ring
    // (`click-focus-v1`: a pressed `tabindex` element).
    handle.blur().unwrap();
    for (kind, x) in [
        (MouseEventType::Move, 204.0),
        (MouseEventType::Down, 204.0),
        (MouseEventType::Move, 224.0),
        (MouseEventType::Up, 224.0),
    ] {
        document
            .dispatch_mouse_event(kind, x, 20.0, MouseButton::Main, Modifiers::NONE)
            .unwrap();
        document.update_all().unwrap();
    }
    settle(&document);
    assert_eq!(rect(&handle).x, 220.0);
    assert!(handle.has_focus().unwrap());
    assert!(shadows(&handle).is_empty());
}

#[test]
fn navigation_menu() {
    let document = page(false, || {
        view! {
            <NavigationMenu>
                <NavigationMenuList>
                    <NavigationMenuItem>
                        <NavigationMenuTrigger>"Docs"</NavigationMenuTrigger>
                        <NavigationMenuContent>
                            <NavigationMenuLink href="#a" active={true}>"Start"</NavigationMenuLink>
                            <NavigationMenuLink href="#b"><LucideIcon icon={Icon::Info} /></NavigationMenuLink>
                        </NavigationMenuContent>
                    </NavigationMenuItem>
                    <NavigationMenuItem><NavigationMenuLink href="#c">"Blog"</NavigationMenuLink></NavigationMenuItem>
                </NavigationMenuList>
            </NavigationMenu>
        }
    });
    let root = rect(&one(&document, "navigation-menu"));
    let trigger = one(&document, "navigation-menu-trigger");
    assert!(root.width < 300.0, "max-w-max: {root:?}");
    assert_eq!(rect(&trigger).height, 36.0);
    trigger.focus().unwrap();
    settle(&document);
    // `focus:bg-accent focus-visible:ring-[3px] focus-visible:outline-1`.
    let accent = color(&document, "var(--accent)");
    let half = color(&document, &mix("accent", 50));
    assert_eq!(style(&trigger).background_color, accent);
    assert!(has_outline(&trigger));
    assert_eq!(shadows(&trigger), [(0.0, 0.0, 3.0)]);

    trigger.click().unwrap();
    trigger.blur().unwrap();
    settle(&document);
    // `data-[state=open]:bg-accent/50`.
    assert_eq!(style(&trigger).background_color, half);
    // `top-full mt-1.5 shadow`.
    let panel = one(&document, "navigation-menu-content");
    assert_eq!(rect(&panel).y, root.y + root.height + 6.0);
    assert_eq!(shadows(&panel), SHADOW_SM);
    let links = all(&document, "navigation-menu-link");
    // `data-[active=true]:bg-accent/50`.
    assert_eq!(style(&links[0]).background_color, half);
    let info = icon(&links[1]);
    assert_eq!(rect(&info).width, 16.0);
    assert_eq!(
        style(&info).color,
        color(&document, "var(--muted-foreground)")
    );
    // A link in the panel shows no ring, one in the list does.
    links[1].focus().unwrap();
    settle(&document);
    assert_eq!(style(&links[1]).background_color, accent);
    assert!(!has_outline(&links[1]) && shadows(&links[1]).is_empty());
    links[2].focus().unwrap();
    settle(&document);
    assert!(has_outline(&links[2]));
    assert_eq!(shadows(&links[2]), [(0.0, 0.0, 3.0)]);
}

#[test]
fn sidebar() {
    let document = page(false, || {
        let state = SidebarState::new(SidebarOptions {
            collapse: SidebarCollapse::Icon,
            ..SidebarOptions::default()
        });
        view! {
            <SidebarProvider state={state}>
                <Sidebar label="Main">
                    <SidebarContent>
                        <SidebarGroup>
                            <SidebarMenu>
                                <SidebarMenuItem><SidebarMenuButton label="Home" /></SidebarMenuItem>
                            </SidebarMenu>
                        </SidebarGroup>
                    </SidebarContent>
                </Sidebar>
                <SidebarInset><SidebarTrigger /></SidebarInset>
            </SidebarProvider>
        }
    });
    let button = one(&document, "sidebar-menu-button");
    // `ring-sidebar-ring focus-visible:ring-2`.
    button.focus().unwrap();
    settle(&document);
    assert_eq!(shadows(&button), [(0.0, 0.0, 2.0)]);
    assert_eq!(
        style(&button).box_shadow[0].color,
        color(&document, "var(--sidebar-ring)")
    );
    // `size-7`, of the icon size.
    let trigger = one(&document, "sidebar-trigger");
    assert_eq!((rect(&trigger).width, rect(&trigger).height), (28.0, 28.0));
    // `group-data-[collapsible=icon]:overflow-hidden`.
    let overflow = || {
        let style = style(&one(&document, "sidebar-content"));
        (style.overflow_x, style.overflow_y)
    };
    let open = overflow();
    trigger.click().unwrap();
    settle(&document);
    assert_ne!(overflow(), open);
    assert_eq!(rect(&one(&document, "sidebar")).width, 48.0);
}

/// A key moves the ring back; `Key` is what the components read.
#[test]
fn a_scrollbar_press_leaves_the_focus_where_it_is() {
    let document = page(false, || {
        view! {
            <div>
                <Button id="button">"Before"</Button>
                <ScrollArea label="Tags" css={&[("width", "200px"), ("height", "100px")]}>
                    <div style="height: 300px">"Tags"</div>
                </ScrollArea>
            </div>
        }
    });
    let button = one(&document, "button");
    let (code, text) = (Key::Tab.code(), Key::Tab.text());
    for kind in [KeyEventType::Down, KeyEventType::Up] {
        document
            .dispatch_key_input(kind, code, text, None, Modifiers::NONE)
            .unwrap();
    }
    assert!(button.has_focus().unwrap());
    let bar = rect(&one(&document, "scroll-area-scrollbar"));
    for kind in [
        MouseEventType::Move,
        MouseEventType::Down,
        MouseEventType::Up,
    ] {
        document
            .dispatch_mouse_event(
                kind,
                bar.x + 5.0,
                bar.y + 90.0,
                MouseButton::Main,
                Modifiers::NONE,
            )
            .unwrap();
        document.update_all().unwrap();
    }
    let viewport = one(&document, "scroll-area-viewport");
    assert!(viewport.scroll_top().unwrap() > 0.0, "the press scrolls");
    assert!(button.has_focus().unwrap());
}
