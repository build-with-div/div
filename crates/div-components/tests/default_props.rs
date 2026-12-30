//! Minimal calls through the same builder that app code uses.

use div::prelude::*;
use div::testing::TestApp;
use div_components::*;

fn app(view: impl FnOnce() -> ViewNode + 'static) -> TestApp {
    TestApp::new(LogicalSize::new(800.0, 600.0))
        .style_preset(PRESET)
        .mount(view)
}

#[test]
fn a_card_and_table_need_only_their_content() {
    let mut app = app(|| {
        view! {
            <Card>
                <Table>
                    <TableHeader><TableRow><TableHead>"Name"</TableHead><TableHead /></TableRow></TableHeader>
                    <TableBody><TableRow><TableCell>"Ada"</TableCell><TableCell /></TableRow></TableBody>
                </Table>
                <Skeleton />
            </Card>
        }
    });
    app.find_by_text("Ada");
    let row = TableRowProps::__builder().children(Vec::new()).__build();
    assert!(row.selected.is_none());
    let selected = create_signal(true);
    let row = TableRowProps::__builder().selected(selected).__build();
    assert!(row.selected.unwrap().get());
    selected.set(false);
    assert!(!row.selected.unwrap().get());
    // Explicit struct literals keep their original field types.
    let card = CardProps {
        css: &[],
        children: vec![],
    };
    assert_eq!(
        card.css,
        CardProps::__builder().children(Vec::new()).__build().css
    );
}

#[test]
fn a_form_without_a_submit_handler_still_checks_fields() {
    let mut app = app(|| {
        view! {
            <Form>
                <Field name="name">
                    <Input required=true />
                    <FieldError />
                </Field>
                <Button>"Check"</Button>
            </Form>
        }
    });
    app.click(&app.by_text("Check"));
    app.find_by_text("Please fill out this field.");
}

#[test]
fn a_missing_label_uses_the_value_and_an_explicit_label_wins() {
    let item = ComboboxItemProps::__builder().value("Blue").__build();
    assert_eq!(item.label, "Blue");
    let item = ComboboxItemProps::__builder()
        .label("Blue")
        .value("b")
        .__build();
    assert_eq!(item.label, "Blue");
    assert_eq!(item.value, "b");
}

#[test]
fn text_horizontal_and_indeterminate_are_the_defaults() {
    let app = app(|| {
        view! {
            <Input id="name" />
            <Separator />
            <Progress />
        }
    });
    assert_eq!(
        app.by_id("name").get_attribute("type").unwrap().as_deref(),
        Some("text")
    );
    let separator = SeparatorProps::__builder().__build();
    assert_eq!(separator.orientation, Orientation::Horizontal);
    let progress = ProgressProps::__builder().__build();
    assert_eq!(progress.value.get(), None);
    assert_eq!(progress.max, 100.0);
    assert!(progress.css.is_empty());
    assert_eq!(ProgressProps::__builder().max(7.0).__build().max, 7.0);
}

#[test]
fn default_state_is_local_to_each_control() {
    let mut app = app(|| {
        view! {
            <Switch id="one" />
            <Switch id="two" />
            <Checkbox />
            <Slider />
            <Toggle>"Bold"</Toggle>
            <ToggleGroup><ToggleGroupItem value="left">"Left"</ToggleGroupItem></ToggleGroup>
            <RadioGroup><RadioGroupItem value={"low"} /></RadioGroup>
        }
    });
    let first = app.by_id("one");
    app.click(&first);
    assert_eq!(
        first.get_attribute("aria-checked").unwrap().as_deref(),
        Some("true")
    );
    assert_eq!(
        app.by_id("two")
            .get_attribute("aria-checked")
            .unwrap()
            .as_deref(),
        Some("false")
    );
}

#[test]
fn parts_can_use_an_implicit_root_state() {
    let mut app = app(|| {
        view! {
            <Accordion><AccordionItem value="a"><AccordionTrigger>"About"</AccordionTrigger></AccordionItem></Accordion>
            <Collapsible><CollapsibleTrigger>"More"</CollapsibleTrigger></Collapsible>
            <Select><SelectTrigger><SelectValue /></SelectTrigger></Select>
            <Combobox>
                <ComboboxTrigger />
                <ComboboxContent><Command><CommandList><ComboboxItem value="Blue" /></CommandList></Command></ComboboxContent>
            </Combobox>
            <Tabs><TabsList><TabsTrigger value={"info"}>"Info"</TabsTrigger></TabsList></Tabs>
            <ResizablePanelGroup>
                <ResizablePanel>"First"</ResizablePanel>
                <ResizableHandle label="First" />
                <ResizablePanel>"Second"</ResizablePanel>
            </ResizablePanelGroup>
            <SidebarProvider><Sidebar label="Main"><SidebarContent>"Home"</SidebarContent></Sidebar></SidebarProvider>
        }
    });
    app.find_by_text("About");
}
