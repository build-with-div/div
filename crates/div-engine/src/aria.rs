//! What an element is to a screen reader: the `role` attribute, the role HTML
//! gives the element itself, and the rules that choose between them.
//!
//! WAI-ARIA 1.2 and HTML-AAM 1.0 define the rules. The `accessibility-tree-v1`
//! captures record what Chromium 147 does with them.

use crate::accessibility::{inferred_role, named_role};
use crate::{Engine, NodeHandle};
use accesskit::Role;
use div_dom::{Document, ElementTag, FormControlRole, Namespace, NodeId as DomNodeId};
use div_style::{Display, Visibility};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// What one word of a `role` attribute asks for.
enum Token {
    Role(Role),
    /// `none` and `presentation`: the element is only a box.
    Presentation,
}

fn token(word: &str) -> Option<Token> {
    Some(Token::Role(match word {
        "none" | "presentation" => return Some(Token::Presentation),
        "alert" => Role::Alert,
        "alertdialog" => Role::AlertDialog,
        "application" => Role::Application,
        "article" => Role::Article,
        "banner" => Role::Banner,
        "blockquote" => Role::Blockquote,
        "button" => Role::Button,
        "caption" => Role::Caption,
        "cell" => Role::Cell,
        "checkbox" => Role::CheckBox,
        "code" => Role::Code,
        "columnheader" => Role::ColumnHeader,
        "combobox" => Role::ComboBox,
        "comment" => Role::Comment,
        "complementary" => Role::Complementary,
        "contentinfo" => Role::ContentInfo,
        "definition" => Role::Definition,
        "deletion" => Role::ContentDeletion,
        "dialog" => Role::Dialog,
        "directory" | "list" => Role::List,
        "document" => Role::Document,
        "emphasis" => Role::Emphasis,
        "feed" => Role::Feed,
        "figure" => Role::Figure,
        "form" => Role::Form,
        // AccessKit has no subscript or superscript.
        "generic" | "subscript" | "superscript" => Role::GenericContainer,
        "grid" => Role::Grid,
        "gridcell" => Role::GridCell,
        "group" => Role::Group,
        "heading" => Role::Heading,
        "img" | "image" => Role::Image,
        "insertion" => Role::ContentInsertion,
        "link" => Role::Link,
        "listbox" => Role::ListBox,
        "listitem" => Role::ListItem,
        "log" => Role::Log,
        "main" => Role::Main,
        "mark" => Role::Mark,
        "marquee" => Role::Marquee,
        "math" => Role::Math,
        "menu" => Role::Menu,
        "menubar" => Role::MenuBar,
        "menuitem" => Role::MenuItem,
        "menuitemcheckbox" => Role::MenuItemCheckBox,
        "menuitemradio" => Role::MenuItemRadio,
        "meter" => Role::Meter,
        "navigation" => Role::Navigation,
        "note" => Role::Note,
        "option" => Role::ListBoxOption,
        "paragraph" => Role::Paragraph,
        "progressbar" => Role::ProgressIndicator,
        "radio" => Role::RadioButton,
        "radiogroup" => Role::RadioGroup,
        "region" => Role::Region,
        "row" => Role::Row,
        "rowgroup" => Role::RowGroup,
        "rowheader" => Role::RowHeader,
        "scrollbar" => Role::ScrollBar,
        "search" => Role::Search,
        "searchbox" => Role::SearchInput,
        "sectionfooter" => Role::SectionFooter,
        "sectionheader" => Role::SectionHeader,
        "separator" => Role::Splitter,
        "slider" => Role::Slider,
        "spinbutton" => Role::SpinButton,
        "status" => Role::Status,
        "strong" => Role::Strong,
        "suggestion" => Role::Suggestion,
        "switch" => Role::Switch,
        "tab" => Role::Tab,
        "table" => Role::Table,
        "tablist" => Role::TabList,
        "tabpanel" => Role::TabPanel,
        "term" => Role::Term,
        "textbox" => Role::TextInput,
        "time" => Role::Time,
        "timer" => Role::Timer,
        "toolbar" => Role::Toolbar,
        "tooltip" => Role::Tooltip,
        "tree" => Role::Tree,
        "treegrid" => Role::TreeGrid,
        "treeitem" => Role::TreeItem,
        _ => return None,
    }))
}

/// The attributes whose presence keeps an element with `role="none"` in the
/// tree: ARIA's global states and properties, without `aria-hidden`.
const GLOBAL_ATTRIBUTES: [&str; 18] = [
    "aria-atomic",
    "aria-braillelabel",
    "aria-brailleroledescription",
    "aria-busy",
    "aria-controls",
    "aria-current",
    "aria-describedby",
    "aria-description",
    "aria-details",
    "aria-dropeffect",
    "aria-flowto",
    "aria-keyshortcuts",
    "aria-label",
    "aria-labelledby",
    "aria-live",
    "aria-owns",
    "aria-relevant",
    "aria-roledescription",
];

/// What one build of the accessibility tree knows about the document.
pub(crate) struct Semantics<'a> {
    pub engine: &'a Engine,
    pub document: &'a Document,
    /// Every connected node, parents before children.
    pub order: Vec<DomNodeId>,
    ids: HashMap<&'a str, DomNodeId>,
    /// The `<label>` elements of each control.
    pub labels: HashMap<DomNodeId, Vec<DomNodeId>>,
    /// The text of each rendered text node, as the page shows it.
    pub texts: HashMap<DomNodeId, String>,
    /// Boxes with `visibility: hidden` that contain something visible.
    shows_content: HashSet<DomNodeId>,
    /// The focused element and those around it.
    focus_path: HashSet<DomNodeId>,
    pub focused: Option<DomNodeId>,
    roles: RefCell<HashMap<DomNodeId, Role>>,
    /// The elements with a box that scrolls.
    scrollers: HashSet<DomNodeId>,
    /// Whether each `table` holds data; every cell asks.
    data_tables: RefCell<HashMap<DomNodeId, bool>>,
    /// The number of each table row and cell counted so far, from zero.
    pub places: RefCell<HashMap<DomNodeId, usize>>,
    /// Whether an item of a list box, tab list or tree says if it is selected.
    pub explicit_selection: RefCell<HashMap<DomNodeId, bool>>,
}

/// One walk through the boxes, where asking for each element would take one
/// walk each.
fn scrollers(engine: &Engine) -> HashSet<DomNodeId> {
    let mut found = HashSet::new();
    let mut stack: Vec<&div_layout::Fragment> =
        engine.latest_fragment.as_deref().into_iter().collect();
    while let Some(fragment) = stack.pop() {
        if fragment
            .scroll_area
            .is_some_and(|area| area.is_scroll_container())
        {
            found.insert(fragment.node_id);
        }
        for child in &fragment.children {
            stack.push(child);
        }
    }
    found
}

impl<'a> Semantics<'a> {
    pub fn new(engine: &'a Engine) -> Self {
        let document = &engine.document;
        let mut order = Vec::new();
        let mut stack = vec![document.root()];
        while let Some(node) = stack.pop() {
            order.push(node);
            let start = stack.len();
            stack.extend(document.children(node));
            stack[start..].reverse();
        }
        let mut ids = HashMap::new();
        for node in &order {
            if let Some(id) = document.attribute(*node, "id") {
                if !id.is_empty() {
                    ids.entry(id).or_insert(*node);
                }
            }
        }
        let mut shows_content = HashSet::new();
        for node in order.iter().rev() {
            let data = document.node(*node);
            let shown =
                data.style.visibility == Visibility::Visible && data.style.display != Display::None;
            if (shown || shows_content.contains(node)) && !data.parent.is_none() {
                shows_content.insert(data.parent);
            }
        }
        let focused = engine
            .focused
            .and_then(|focused| engine.resolve(focused).ok());
        let mut focus_path = HashSet::new();
        let mut current = focused;
        while let Some(node) = current {
            focus_path.insert(node);
            let parent = document.node(node).parent;
            current = (!parent.is_none()).then_some(parent);
        }
        let mut result = Self {
            engine,
            document,
            texts: crate::rendered_text::rendered_texts(document, &order),
            order,
            ids,
            labels: HashMap::new(),
            shows_content,
            focus_path,
            focused,
            roles: RefCell::new(HashMap::new()),
            scrollers: scrollers(engine),
            data_tables: RefCell::new(HashMap::new()),
            places: RefCell::new(HashMap::new()),
            explicit_selection: RefCell::new(HashMap::new()),
        };
        for node in &result.order {
            if result.tag_name(*node) != Some("label") {
                continue;
            }
            let control = match document.attribute(*node, "for") {
                Some(id) => result.element(id).filter(|node| result.is_labelable(*node)),
                None => result
                    .descendants(*node)
                    .into_iter()
                    .find(|node| result.is_labelable(*node)),
            };
            if let Some(control) = control {
                result.labels.entry(control).or_default().push(*node);
            }
        }
        result
    }

    pub fn handle(&self, node: DomNodeId) -> Option<NodeHandle> {
        self.engine
            .node_slots
            .get(&node)
            .map(|index| self.engine.handle_for_slot(*index))
    }

    /// The first element with this `id`.
    pub fn element(&self, id: &str) -> Option<DomNodeId> {
        self.ids.get(id).copied()
    }

    /// The nodes below `node` in document order.
    pub fn descendants(&self, node: DomNodeId) -> Vec<DomNodeId> {
        let mut found = Vec::new();
        let mut stack: Vec<_> = self.document.children(node).collect();
        stack.reverse();
        while let Some(node) = stack.pop() {
            found.push(node);
            let start = stack.len();
            stack.extend(self.document.children(node));
            stack[start..].reverse();
        }
        found
    }

    pub fn parent(&self, node: DomNodeId) -> Option<DomNodeId> {
        let parent = self.document.node(node).parent;
        (!parent.is_none()).then_some(parent)
    }

    pub fn ancestors(&self, node: DomNodeId) -> impl Iterator<Item = DomNodeId> + '_ {
        std::iter::successors(self.parent(node), |node| self.parent(*node))
    }

    /// The local name of an HTML element.
    pub fn tag_name(&self, node: DomNodeId) -> Option<&'a str> {
        let data = self.document.node(node);
        (data.namespace == Namespace::Html && data.pseudo_kind.is_none())
            .then(|| data.local_name())
            .flatten()
    }

    pub fn attribute(&self, node: DomNodeId, name: &str) -> Option<&'a str> {
        self.document.attribute(node, name)
    }

    /// The value of an `aria-*` attribute; an empty one and the word
    /// `undefined` count as none.
    pub fn aria(&self, node: DomNodeId, name: &str) -> Option<&'a str> {
        self.attribute(node, name)
            .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("undefined"))
    }

    /// A true-or-false `aria-*` attribute: any word but `false` is true.
    pub fn aria_flag(&self, node: DomNodeId, name: &str) -> Option<bool> {
        self.aria(node, name)
            .map(|value| !value.eq_ignore_ascii_case("false"))
    }

    /// The elements an attribute with a list of IDs names.
    pub fn references(&self, node: DomNodeId, name: &str) -> Vec<DomNodeId> {
        self.attribute(node, name)
            .unwrap_or("")
            .split_ascii_whitespace()
            .filter_map(|id| self.element(id))
            .collect()
    }

    pub fn input_type(&self, node: DomNodeId) -> Option<String> {
        (self.tag_name(node) == Some("input")).then(|| {
            self.attribute(node, "type")
                .unwrap_or("text")
                .to_ascii_lowercase()
        })
    }

    fn is_labelable(&self, node: DomNodeId) -> bool {
        match self.tag_name(node) {
            Some("button" | "meter" | "output" | "progress" | "select" | "textarea") => true,
            Some("input") => self.input_type(node).as_deref() != Some("hidden"),
            _ => false,
        }
    }

    pub fn control(&self, node: DomNodeId) -> Option<&'a crate::ControlState> {
        let handle = self.handle(node)?;
        self.engine.controls.get(&handle.index)
    }

    /// Whether the element says it takes focus. A scroll container takes it
    /// from the keyboard too, but Chromium does not tell a screen reader.
    /// An option is told as one, though its `select` keeps the focus.
    pub fn is_focusable(&self, node: DomNodeId) -> bool {
        if self.native_control(node) == Some(FormControlRole::Option) {
            return !self.document.effective_form_control_disabled(node);
        }
        self.handle(node).is_some_and(|handle| {
            self.document.node(node).style.display != Display::Contents
                && self.engine.has_focus_semantics(handle)
                && self.engine.is_focusable(handle)
        })
    }

    /// Whether the element may have a scroll position to tell.
    pub fn may_scroll(&self, node: DomNodeId) -> bool {
        self.scrollers.contains(&node)
    }

    /// Whether a modal dialog or an `inert` attribute shuts the node off.
    pub fn is_inert(&self, node: DomNodeId) -> bool {
        self.handle(node)
            .is_some_and(|handle| self.engine.is_inert(handle))
            || std::iter::once(node)
                .chain(self.ancestors(node))
                .any(|node| self.attribute(node, "inert").is_some())
    }

    /// Whether the node itself is taken out of the tree with all that is in
    /// it. Focus is never hidden: `aria-hidden` around it has no effect.
    pub fn hides_subtree(&self, node: DomNodeId) -> bool {
        let data = self.document.node(node);
        if data.style.display == Display::None {
            return true;
        }
        if self.aria(node, "aria-hidden") == Some("true") && !self.focus_path.contains(&node) {
            return true;
        }
        data.style.visibility != Visibility::Visible && !self.shows_content.contains(&node)
    }

    /// Whether the node is hidden while something in it may not be.
    pub fn is_invisible(&self, node: DomNodeId) -> bool {
        self.document.node(node).style.visibility != Visibility::Visible
    }

    /// Whether the node or something around it is hidden.
    pub fn is_hidden(&self, node: DomNodeId) -> bool {
        self.is_invisible(node)
            || self.hides_subtree(node)
            || self.ancestors(node).any(|node| self.hides_subtree(node))
    }

    /// Whether the author gave the element a name of its own.
    pub fn is_named_by_author(&self, node: DomNodeId) -> bool {
        let filled = |name| {
            self.attribute(node, name)
                .is_some_and(|value| !value.trim().is_empty())
        };
        filled("aria-label")
            || filled("title")
            || !self.references(node, "aria-labelledby").is_empty()
            || self
                .engine_semantics(node)
                .is_some_and(|semantics| semantics.label.is_some())
    }

    pub fn engine_semantics(
        &self,
        node: DomNodeId,
    ) -> Option<&'a crate::accessibility::SemanticProperties> {
        self.engine.semantics.get(&self.handle(node)?.index)
    }

    /// The first word of the `role` attribute that applies here.
    fn authored_role(&self, node: DomNodeId) -> Option<Token> {
        let value = self.attribute(node, "role")?;
        value
            .split_ascii_whitespace()
            .filter_map(|word| token(&word.to_ascii_lowercase()))
            .find(|found| {
                !matches!(found, Token::Role(Role::Form | Role::Region))
                    || self.is_named_by_author(node)
            })
    }

    /// Whether `role="none"` holds: ARIA ignores it on an element that takes
    /// focus or has a global `aria-*` attribute.
    fn keeps_native_role(&self, node: DomNodeId) -> bool {
        self.is_focusable(node)
            || GLOBAL_ATTRIBUTES
                .iter()
                .any(|name| self.aria(node, name).is_some())
    }

    pub fn is_presentational(&self, node: DomNodeId) -> bool {
        matches!(self.authored_role(node), Some(Token::Presentation))
            && !self.keeps_native_role(node)
    }

    /// The node's role; `GenericContainer` for one that says nothing.
    pub fn role(&self, node: DomNodeId) -> Role {
        if let Some(role) = self.roles.borrow().get(&node) {
            return *role;
        }
        let role = self.compute_role(node);
        self.roles.borrow_mut().insert(node, role);
        role
    }

    fn compute_role(&self, node: DomNodeId) -> Role {
        if self.document.node(node).tag == ElementTag::Text {
            return Role::Label;
        }
        if let Some(role) = self
            .engine_semantics(node)
            .and_then(|semantics| semantics.role)
        {
            return role;
        }
        match self.authored_role(node) {
            Some(Token::Presentation) if !self.keeps_native_role(node) => Role::GenericContainer,
            Some(Token::Role(role)) => self.with_element(node, role),
            _ => self.native_role(node),
        }
    }

    /// An authored role, made more precise by the element and its states.
    fn with_element(&self, node: DomNodeId, role: Role) -> Role {
        match role {
            Role::TextInput if self.aria_flag(node, "aria-multiline") == Some(true) => {
                Role::MultilineTextInput
            }
            Role::TextInput if self.tag_name(node) == Some("textarea") => Role::MultilineTextInput,
            Role::ComboBox if matches!(self.tag_name(node), Some("input" | "textarea")) => {
                Role::EditableComboBox
            }
            _ => role,
        }
    }

    fn native_role(&self, node: DomNodeId) -> Role {
        let data = self.document.node(node);
        match data.namespace {
            Namespace::Html => {}
            // An `svg` is one picture, unless something in it is an element
            // of its own to a screen reader.
            Namespace::Svg if data.local_name() == Some("svg") => {
                let has_parts = self.descendants(node).into_iter().any(|part| {
                    self.document.node(part).tag != ElementTag::Text
                        && self.role(part) != Role::GenericContainer
                });
                return if has_parts {
                    Role::SvgRoot
                } else {
                    Role::Image
                };
            }
            Namespace::Svg | Namespace::MathMl => return Role::GenericContainer,
        }
        let Some(name) = self.tag_name(node) else {
            return inferred_role(data.tag, data.form_control, self.parent(node).is_none());
        };
        let named = || self.is_named_by_author(node);
        match name {
            "a" | "area" if self.attribute(node, "href").is_none() => Role::GenericContainer,
            "header" if self.is_sectioned(node) => Role::SectionHeader,
            "footer" if self.is_sectioned(node) => Role::SectionFooter,
            "aside" if self.is_sectioned_by(node, false) && !named() => Role::GenericContainer,
            "section" | "form" if !named() => Role::GenericContainer,
            "li" if self
                .parent(node)
                .is_some_and(|parent| self.is_presentational(parent)) =>
            {
                Role::GenericContainer
            }
            "img" if self.attribute(node, "alt") == Some("") && !named() => Role::GenericContainer,
            "table" | "tr" | "td" | "th" | "thead" | "tbody" | "tfoot" => {
                self.table_role(node, name)
            }
            "input" => match self.input_type(node).as_deref() {
                Some("search") => Role::SearchInput,
                Some("email") => Role::EmailInput,
                Some("tel") => Role::PhoneNumberInput,
                Some("url") => Role::UrlInput,
                Some("password") => Role::PasswordInput,
                Some("number") => Role::SpinButton,
                Some("time") => Role::TimeInput,
                Some("month") => Role::MonthInput,
                Some("week") => Role::WeekInput,
                Some("datetime-local") => Role::DateTimeInput,
                _ => inferred_role(data.tag, data.form_control, false),
            },
            "select" if self.is_list_select(node) => Role::ListBox,
            "caption"
                if self
                    .descendants(node)
                    .iter()
                    .all(|node| self.is_empty_text(*node)) =>
            {
                Role::GenericContainer
            }
            "summary" if self.details_of(node).is_none() => Role::GenericContainer,
            _ => named_role(name)
                .unwrap_or_else(|| inferred_role(data.tag, data.form_control, false)),
        }
    }

    fn is_empty_text(&self, node: DomNodeId) -> bool {
        self.document.node(node).tag == ElementTag::Text && !self.texts.contains_key(&node)
    }

    /// A `select` that shows its options as a list, not in a popup.
    pub fn is_list_select(&self, node: DomNodeId) -> bool {
        self.attribute(node, "multiple").is_some()
            || self
                .attribute(node, "size")
                .and_then(|size| size.trim().parse::<u32>().ok())
                .is_some_and(|size| size > 1)
    }

    /// The `details` that a `summary` is a child of.
    pub fn details_of(&self, node: DomNodeId) -> Option<DomNodeId> {
        self.parent(node)
            .filter(|parent| self.tag_name(*parent) == Some("details"))
    }

    /// Whether this `summary` opens and closes the `details` it is in, which
    /// is what its first one does.
    pub fn is_disclosure(&self, node: DomNodeId) -> bool {
        self.details_of(node).is_some_and(|parent| {
            self.tag_name(node) == Some("summary")
                && self
                    .document
                    .children(parent)
                    .find(|child| self.tag_name(*child) == Some("summary"))
                    == Some(node)
        })
    }

    /// Whether sectioning content, or `main`, is around the element.
    fn is_sectioned(&self, node: DomNodeId) -> bool {
        self.is_sectioned_by(node, true)
    }

    fn is_sectioned_by(&self, node: DomNodeId, main: bool) -> bool {
        self.ancestors(node).any(|node| {
            matches!(
                self.tag_name(node),
                Some("article" | "aside" | "nav" | "section")
            ) || matches!(
                self.role(node),
                Role::Article | Role::Complementary | Role::Navigation | Role::Region
            ) || main && self.role(node) == Role::Main
        })
    }

    pub fn table_of(&self, node: DomNodeId) -> Option<DomNodeId> {
        std::iter::once(node)
            .chain(self.ancestors(node))
            .find(|node| self.tag_name(*node) == Some("table"))
    }

    fn table_role(&self, node: DomNodeId, name: &str) -> Role {
        let Some(table) = self.table_of(node) else {
            return Role::GenericContainer;
        };
        if self.is_presentational(table) {
            return Role::GenericContainer;
        }
        let data = self.is_data_table(table);
        match name {
            "table" if data => Role::Table,
            "table" => Role::LayoutTable,
            "tr" if data => Role::Row,
            "tr" => Role::LayoutTableRow,
            "td" | "th" if !data => Role::LayoutTableCell,
            // A cell of a table with an interactive role is a grid cell.
            "td" => match self.role(table) {
                Role::Grid | Role::TreeGrid => Role::GridCell,
                _ => Role::Cell,
            },
            "th" => self.header_role(node),
            "thead" | "tfoot" if data => Role::RowGroup,
            // Chromium shows a table body only when something can refer to
            // it or names it.
            "tbody"
                if data
                    && (self.attribute(node, "id").is_some() || self.is_named_by_author(node)) =>
            {
                Role::RowGroup
            }
            _ => Role::GenericContainer,
        }
    }

    fn header_role(&self, node: DomNodeId) -> Role {
        match self
            .attribute(node, "scope")
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("row" | "rowgroup") => Role::RowHeader,
            Some("col" | "colgroup") => Role::ColumnHeader,
            _ => {
                let beside_data = self.parent(node).is_some_and(|row| {
                    self.document
                        .children(row)
                        .any(|cell| self.tag_name(cell) == Some("td"))
                });
                if beside_data {
                    Role::RowHeader
                } else {
                    Role::ColumnHeader
                }
            }
        }
    }

    /// Whether a `table` holds data, rather than only placing its content.
    fn is_data_table(&self, table: DomNodeId) -> bool {
        if let Some(known) = self.data_tables.borrow().get(&table) {
            return *known;
        }
        let holds_data = self.looks_like_data(table);
        self.data_tables.borrow_mut().insert(table, holds_data);
        holds_data
    }

    fn looks_like_data(&self, table: DomNodeId) -> bool {
        if matches!(self.authored_role(table), Some(Token::Role(_)))
            || self
                .engine_semantics(table)
                .is_some_and(|semantics| semantics.role.is_some())
        {
            return true;
        }
        let mut cells = 0_usize;
        let mut rows = 0_usize;
        let mut headers = false;
        for node in self.descendants(table) {
            if self.table_of(node) != Some(table) {
                continue;
            }
            match self.tag_name(node) {
                Some("tr") => rows += 1,
                Some("caption" | "thead" | "tfoot" | "colgroup" | "col") => return true,
                Some("th") => {
                    cells += 1;
                    headers = true;
                }
                Some("td") => {
                    cells += 1;
                    headers |= ["headers", "scope", "abbr"]
                        .iter()
                        .any(|name| self.attribute(node, name).is_some());
                }
                _ => {}
            }
        }
        let bordered = self
            .attribute(table, "border")
            .is_some_and(|value| value.trim() != "0");
        // Chromium takes a table of many rows for data; 21 are captured.
        rows > 20 || cells > 1 && (headers || bordered)
    }

    /// The states of a native control that a form control role stands for.
    pub fn native_control(&self, node: DomNodeId) -> Option<FormControlRole> {
        self.document.node(node).form_control
    }
}
