//! Table: shadcn/ui `table.tsx`, plain table elements with `data-slot`s.
//!
//! - container `div`: `relative w-full overflow-x-auto`
//! - `table`: `w-full caption-bottom text-sm`, over Tailwind's preflight for
//!   tables (`text-indent: 0; border-color: inherit; border-collapse:
//!   collapse`)
//! - `thead`: `[&_tr]:border-b`; `tbody`: `[&_tr:last-child]:border-0`;
//!   `tfoot`: `border-t bg-muted/50 font-medium [&>tr]:last:border-b-0`
//! - `tr`: `border-b transition-colors hover:bg-muted/50
//!   has-aria-expanded:bg-muted/50 data-[state=selected]:bg-muted`
//! - `th`: `h-10 px-2 text-left align-middle font-medium whitespace-nowrap
//!   text-foreground [&:has([role=checkbox])]:pr-0
//!   [&>[role=checkbox]]:translate-y-[2px]`
//! - `td`: `p-2 align-middle whitespace-nowrap [&:has([role=checkbox])]:pr-0
//!   [&>[role=checkbox]]:translate-y-[2px]`
//! - `caption`: `mt-4 text-sm text-muted-foreground`
//!
//! Every border is `--border` colored (shadcn's base layer gives every
//! element `border-border`). The properties a rule changes (the row's
//! bottom border and background, the cells' padding) are style rules on
//! per-theme classes ([`crate::states`]), with the section rules
//! (`[&_tr]:`, `[&_tr:last-child]:`, `[&>tr]:last:`) as descendant and
//! child selectors, as Tailwind compiles them.
//!
//! Not built: `[&>[role=checkbox]]:translate-y-[2px]`
//! (Div has no `translate` property).

use div::prelude::*;

use div::typed_style::{CaptionSide, RendererStyleValue, StyleProperty};

use crate::css::{
    set, set_border, set_border_color, set_color, set_transition, set_typed, with_opacity, COLORS,
};
use crate::states::{theme_name, StateRules, Target, When};
use crate::theme::look;

fn mount(parent: &Element, children: Vec<ViewNode>) {
    for child in children {
        mount_view(parent, child);
    }
}

/// Create `tag` with shadcn's `data-slot`, the `--border` border color and
/// Tailwind's preflight reset except the properties `ruled` names, which
/// the element's state rules set instead (an inline value would outrank
/// them).
fn part(tag: &str, slot: &str, ruled: &[&str]) -> Element {
    let element = Element::create(&current_document(), tag).expect("create element");
    element
        .set_attribute("data-slot", slot)
        .expect("set data-slot");
    set(&element, &[("box-sizing", "border-box"), ("margin", "0")]);
    if !ruled.contains(&"padding") {
        set(&element, &[("padding", "0")]);
    }
    if !ruled.contains(&"border") {
        set_border(&element, "0");
    }
    set_border_color(&element, look().border);
    element
}

/// `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
const TEXT_SM: [(&str, &str); 2] = [("font-size", "14px"), ("line-height", "calc(1.25 / 0.875)")];

/// The table and its scrolling container. Children are the sections
/// ([`TableHeader`], [`TableBody`], [`TableFooter`]) and a
/// [`TableCaption`].
#[allow(non_snake_case)]
#[component]
pub fn Table(#[prop(builder_default = Vec::new())] children: Vec<ViewNode>) -> ViewNode {
    let container = part("div", "table-container", &[]);
    set(
        &container,
        &[
            ("position", "relative"),
            ("width", "100%"),
            ("overflow-x", "auto"),
        ],
    );
    let table = part("table", "table", &[]);
    set(
        &table,
        &[
            ("width", "100%"),
            ("text-indent", "0px"),
            ("border-collapse", "collapse"),
        ],
    );
    set(&table, &TEXT_SM);
    // `caption-bottom`; Div has no `caption-side` literal.
    set_typed(
        &table,
        StyleProperty::CaptionSide,
        RendererStyleValue::CaptionSide(CaptionSide::Bottom),
    );
    mount(&table, children);
    container.append_child(&table).expect("append the table");
    ViewNode::Element(container)
}

/// `thead`: every row in it has a bottom border.
#[allow(non_snake_case)]
#[component]
pub fn TableHeader(#[prop(builder_default = Vec::new())] children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let header = part("thead", "table-header", &[]);
    // `[&_tr]:border-b`
    StateRules::default()
        .rule_on(Target::Descendant("tr"), &[], |rule| {
            rule.set("border-bottom-style", "solid")
                .set("border-bottom-width", "1")
        })
        .apply(&header, &format!("div-table-header-{}", theme_name(theme)));
    mount(&header, children);
    ViewNode::Element(header)
}

/// `tbody`: its last row has no border.
#[allow(non_snake_case)]
#[component]
pub fn TableBody(#[prop(builder_default = Vec::new())] children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let body = part("tbody", "table-body", &[]);
    // `[&_tr:last-child]:border-0`
    StateRules::default()
        .rule_on(Target::Descendant("tr"), &[When::LastChild], |rule| {
            ["top", "right", "bottom", "left"]
                .iter()
                .fold(rule, |rule, side| {
                    rule.set(&format!("border-{side}-style"), "solid")
                        .set(&format!("border-{side}-width"), "0")
                })
        })
        .apply(&body, &format!("div-table-body-{}", theme_name(theme)));
    mount(&body, children);
    ViewNode::Element(body)
}

/// `tfoot`: a top border and a muted background; its last row has no
/// bottom border.
#[allow(non_snake_case)]
#[component]
pub fn TableFooter(#[prop(builder_default = Vec::new())] children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let footer = part("tfoot", "table-footer", &["border"]);
    set(
        &footer,
        &[
            ("border-top-style", "solid"),
            ("border-top-width", "1"),
            ("border-right-style", "solid"),
            ("border-right-width", "0"),
            ("border-bottom-style", "solid"),
            ("border-bottom-width", "0"),
            ("border-left-style", "solid"),
            ("border-left-width", "0"),
            ("font-weight", "500"),
        ],
    );
    set_color(&footer, "background-color", with_opacity(theme.muted, 50));
    // `[&>tr]:last:border-b-0`
    StateRules::default()
        .rule_on(Target::Child("tr"), &[When::LastChild], |rule| {
            rule.set("border-bottom-style", "solid")
                .set("border-bottom-width", "0")
        })
        .apply(&footer, &format!("div-table-footer-{}", theme_name(theme)));
    mount(&footer, children);
    ViewNode::Element(footer)
}

/// `tr`. While `selected` holds true the row has `data-state="selected"`
/// and the muted background; `None` never selects it.
#[allow(non_snake_case)]
#[component]
pub fn TableRow(
    #[prop(builder_default = None, into)] selected: Option<Signal<bool>>,
    #[prop(builder_default = Vec::new())] children: Vec<ViewNode>,
) -> ViewNode {
    let theme = look();
    let row = part("tr", "table-row", &["border"]);
    if let Some(selected) = selected {
        let weak = row.downgrade();
        create_effect(move || {
            let selected = selected.get();
            if let Some(row) = weak.upgrade() {
                if selected {
                    row.set_attribute("data-state", "selected")
                        .expect("set data-state");
                } else {
                    row.remove_attribute("data-state")
                        .expect("remove data-state");
                }
            }
        });
    }
    let half_muted = with_opacity(theme.muted, 50);
    StateRules::default()
        // Preflight's `border: 0 solid`, then `border-b`.
        .rule(&[], |rule| {
            ["top", "right", "bottom", "left"]
                .iter()
                .fold(rule, |rule, side| {
                    let width = if *side == "bottom" { "1" } else { "0" };
                    rule.set(&format!("border-{side}-style"), "solid")
                        .set(&format!("border-{side}-width"), width)
                })
        })
        .rule(&[When::Hover], |rule| {
            rule.set("background-color", &half_muted)
        })
        .rule(&[When::HasAttribute("aria-expanded", "true")], |rule| {
            rule.set("background-color", &half_muted)
        })
        .rule(&[When::Attribute("data-state", "selected")], |rule| {
            rule.set("background-color", theme.muted)
        })
        .apply(&row, &format!("div-table-row-{}", theme_name(theme)));
    set_transition(&row, COLORS);
    mount(&row, children);
    ViewNode::Element(row)
}

/// The padding rules of a cell, `px-2` (`th`) or `p-2` (`td`), with
/// `[&:has([role=checkbox])]:pr-0`.
fn cell_rules(cell: &Element, class: &str, padding: &str) {
    StateRules::default()
        .rule(&[], |rule| rule.set("padding", padding))
        .rule(&[When::HasAttribute("role", "checkbox")], |rule| {
            rule.set("padding-right", "0px")
        })
        .apply(cell, class);
}

/// `th`, a column heading. `css` adds declarations, as shadcn's
/// `className` adds classes (`w-[100px]` is `&[("width", "100px")]`).
#[allow(non_snake_case)]
#[component]
pub fn TableHead(
    #[prop(builder_default = &[])] css: &'static [(&'static str, &'static str)],
    #[prop(builder_default = Vec::new())] children: Vec<ViewNode>,
) -> ViewNode {
    let theme = look();
    let head = part("th", "table-head", &["padding"]);
    set(
        &head,
        &[
            ("height", "40px"),
            ("text-align", "left"),
            ("vertical-align", "middle"),
            ("font-weight", "500"),
            ("white-space", "nowrap"),
        ],
    );
    set_color(&head, "color", theme.foreground);
    cell_rules(&head, "div-table-head", "0px 8px");
    set(&head, css);
    mount(&head, children);
    ViewNode::Element(head)
}

/// `td`, a data cell. `css` adds declarations, as shadcn's `className`
/// adds classes (`text-right` is `&[("text-align", "right")]`).
#[allow(non_snake_case)]
#[component]
pub fn TableCell(
    #[prop(builder_default = &[])] css: &'static [(&'static str, &'static str)],
    #[prop(builder_default = Vec::new())] children: Vec<ViewNode>,
) -> ViewNode {
    let cell = part("td", "table-cell", &["padding"]);
    set(
        &cell,
        &[("vertical-align", "middle"), ("white-space", "nowrap")],
    );
    cell_rules(&cell, "div-table-cell", "8px");
    set(&cell, css);
    mount(&cell, children);
    ViewNode::Element(cell)
}

/// `caption`, shown below the table.
#[allow(non_snake_case)]
#[component]
pub fn TableCaption(children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let caption = part("caption", "table-caption", &[]);
    set(&caption, &[("margin-top", "16px")]);
    set(&caption, &TEXT_SM);
    set_color(&caption, "color", theme.muted_foreground);
    mount(&caption, children);
    ViewNode::Element(caption)
}

#[cfg(test)]
mod tests {
    use div::typed_style::{Length, StyleColor};
    use div::{Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::states::settle;
    use crate::{with_theme, Theme};

    fn cells(texts: &'static [&'static str]) -> Vec<ViewNode> {
        texts
            .iter()
            .map(|text| view! { <TableCell css={&[]}>{*text}</TableCell> })
            .collect()
    }

    /// A header row, three body rows (the second selected, the third with
    /// a checkbox-role cell and an expanded control) and two footer rows.
    fn invoices(theme: Theme, selected: Signal<bool>) -> Document {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(theme, || {
                view! {
                    <Table>
                        <TableCaption>"Invoices"</TableCaption>
                        <TableHeader>
                            <TableRow selected={None}>
                                <TableHead css={&[("width", "100px")]}>"Invoice"</TableHead>
                                <TableHead css={&[("text-align", "right")]}>"Amount"</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            <TableRow selected={None}>{cells(&["INV001", "$250.00"])}</TableRow>
                            <TableRow selected={Some(selected)}>
                                {cells(&["INV002", "$150.00"])}
                            </TableRow>
                            <TableRow selected={None}>
                                <TableCell css={&[]}>
                                    <span role="checkbox" aria-expanded="true">"x"</span>
                                </TableCell>
                                <TableCell css={&[]}>"$350.00"</TableCell>
                            </TableRow>
                        </TableBody>
                        <TableFooter>
                            <TableRow selected={None}>{cells(&["Subtotal", "$750.00"])}</TableRow>
                            <TableRow selected={None}>{cells(&["Total", "$750.00"])}</TableRow>
                        </TableFooter>
                    </Table>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        document
    }

    fn all(document: &Document, slot: &str) -> Vec<Element> {
        fn walk(element: &Element, slot: &str, found: &mut Vec<Element>) {
            if element.get_attribute("data-slot").unwrap().as_deref() == Some(slot) {
                found.push(element.clone());
            }
            let mut child = element.first_child().unwrap();
            while let Some(current) = child {
                walk(&current, slot, found);
                child = current.next_sibling().unwrap();
            }
        }
        let mut found = Vec::new();
        walk(&document.body(), slot, &mut found);
        found
    }

    fn background(element: &Element) -> Color {
        element.computed_style().unwrap().background_color
    }

    fn move_to(document: &Document, x: f32, y: f32) {
        document
            .dispatch_mouse_event(
                MouseEventType::Move,
                x,
                y,
                MouseButton::Main,
                Modifiers::NONE,
            )
            .unwrap();
        settle(document);
    }

    fn center(element: &Element) -> (f32, f32) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    fn half(token: crate::Token) -> Color {
        crate::states::translucent(token, 0.5)
    }

    #[test]
    fn hovering_a_row_gives_it_the_half_muted_background() {
        for theme in [Theme::LIGHT, Theme::DARK] {
            let document = invoices(theme, create_signal(false));
            let rows = all(&document, "table-row");
            let row = &rows[1];
            assert_eq!(background(row).a, 0.0);
            let cell = row.first_child().unwrap().unwrap();
            let (x, y) = center(&cell);
            move_to(&document, x, y);
            let hovered = background(row);
            assert_eq!(hovered, half(theme.muted));
            assert_eq!(background(&rows[2]).a, 0.0, "only the hovered row");
            move_to(&document, 790.0, 590.0);
            assert_eq!(background(row).a, 0.0);
        }
    }

    #[test]
    fn a_selected_row_is_muted_and_stays_muted_on_hover() {
        let selected = create_signal(true);
        let document = invoices(Theme::LIGHT, selected);
        let row = all(&document, "table-row")[2].clone();
        assert_eq!(
            row.get_attribute("data-state").unwrap().as_deref(),
            Some("selected")
        );
        let muted = Theme::LIGHT.muted.color();
        assert_eq!(background(&row), muted);
        let (x, y) = center(&row);
        move_to(&document, x, y);
        assert_eq!(background(&row), muted, "data-[state] follows hover");

        move_to(&document, 790.0, 590.0);
        selected.set(false);
        settle(&document);
        assert_eq!(row.get_attribute("data-state").unwrap(), None);
        assert_eq!(background(&row).a, 0.0);
    }

    #[test]
    fn a_row_holding_an_expanded_control_is_half_muted() {
        let document = invoices(Theme::LIGHT, create_signal(false));
        let row = all(&document, "table-row")[3].clone();
        assert_eq!(background(&row), half(Theme::LIGHT.muted));
    }

    #[test]
    fn rows_have_bottom_borders_except_the_last_of_the_body_and_footer() {
        let document = invoices(Theme::LIGHT, create_signal(false));
        let rows = all(&document, "table-row");
        let bottom = |row: &Element| row.computed_style().unwrap().border_bottom_width;
        // Header row, two body rows with borders, the body's last row
        // without, the footer's first row with and its last without.
        let widths: Vec<i32> = rows.iter().map(bottom).collect();
        assert_eq!(widths, [1, 1, 1, 0, 1, 0]);
        let border = StyleColor::Resolved(Theme::LIGHT.border.color());
        assert_eq!(
            rows[0].computed_style().unwrap().border_bottom_color,
            border
        );

        let footer = &all(&document, "table-footer")[0];
        let style = footer.computed_style().unwrap();
        assert_eq!(
            (style.border_top_width, style.border_top_color),
            (1, border)
        );
        assert_eq!(style.background_color, half(Theme::LIGHT.muted));
    }

    #[test]
    fn a_cell_holding_a_checkbox_loses_its_right_padding() {
        let document = invoices(Theme::LIGHT, create_signal(false));
        let cells = all(&document, "table-cell");
        let padding = |cell: &Element| {
            let style = cell.computed_style().unwrap();
            (style.padding_left, style.padding_right)
        };
        assert_eq!(padding(&cells[0]), (Length::px(8.0), Length::px(8.0)));
        assert_eq!(padding(&cells[4]), (Length::px(8.0), Length::px(0.0)));
        let heads = all(&document, "table-head");
        assert_eq!(padding(&heads[0]), (Length::px(8.0), Length::px(8.0)));
        assert_eq!(
            heads[0].computed_style().unwrap().padding_top,
            Length::px(0.0)
        );
    }
}
