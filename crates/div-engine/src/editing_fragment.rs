//! Putting pasted or dropped elements in an editing host.
//!
//! The nodes come from outside the document and are in no tree yet. Inline
//! content goes in at the caret. Blocks split the paragraph the caret is in:
//! the first one joins the text before the caret, the last one takes the text
//! after it, and the others stand between them. Inline styles that say what
//! the place already gives go, so that text copied from a document comes back
//! as plain text.

use super::*;
use crate::html_clean::split_declarations;
use div_style::ComputedStyle;

/// Where inserted nodes go.
struct Place {
    point: PagePoint,
    block: NodeHandle,
    /// There is content before or after the caret in its block.
    before: bool,
    after: bool,
    /// The line break that keeps the empty block open.
    placeholder: Option<NodeHandle>,
}

impl Engine {
    /// Insert detached nodes at the host's caret, replacing its selection.
    /// The caret goes after them, or with `select` they are selected. Returns
    /// whether they went in; if not, they are still detached.
    pub fn insert_in_editing_host(
        &mut self,
        host: NodeHandle,
        nodes: &[NodeHandle],
        select: bool,
    ) -> Result<bool, EngineError> {
        if nodes.is_empty() {
            return Ok(false);
        }
        self.update()?;
        let root = self.resolve(host)?;
        if self.editing_host_selection_text(host, false)?.is_some()
            && !self.change_editing_host(host, "", None)?
        {
            return Ok(false);
        }
        self.update()?;
        let Some(place) = self.editing_place(host, root)? else {
            return Ok(false);
        };
        let mut nodes = nodes.to_vec();
        if nodes.len() == 1 && (place.before || place.after) && self.is_plain_paragraph(nodes[0])? {
            nodes = self.unpack(nodes[0])?;
        }
        if nodes.is_empty() {
            return Ok(false);
        }
        let mut blocks = false;
        for node in &nodes {
            blocks |= self.is_block(*node)?;
        }
        let (first, last) = if blocks {
            self.insert_blocks(host, place, nodes)?
        } else {
            self.insert_inline(place, nodes)?
        };
        self.set_page_selection(if select { first } else { last }, last)?;
        self.reveal_editing_caret()?;
        Ok(true)
    }

    fn editing_place(
        &self,
        host: NodeHandle,
        root: NodeId,
    ) -> Result<Option<Place>, EngineError> {
        let point = self.editing_host_caret(host, root);
        let mut flow = HostFlow::default();
        flow.walk(self, root, host);
        if flow.index(point).is_none() {
            return Ok(None);
        }
        let mut block = flow.places[&point.node].block;
        // A table cell holds paragraphs of its own.
        let mut node = Some(point.node);
        while let Some(current) = node.filter(|node| *node != block) {
            if matches!(self.local_name(current)?, Some("td" | "th" | "caption")) {
                block = current;
                break;
            }
            node = self.parent(current)?;
        }
        let placeholder = match self.child_nodes(block)?.as_slice() {
            [only] if self.document.node(self.resolve(*only)?).tag == ElementTag::Break => {
                Some(*only)
            }
            _ => None,
        };
        let has_content = |forward| match placeholder {
            Some(_) => Ok(false),
            None => self.has_content_beside(point, block, forward),
        };
        Ok(Some(Place {
            point,
            block,
            before: has_content(false)?,
            after: has_content(true)?,
            placeholder,
        }))
    }

    /// Whether the line at `point` goes on in `block` on one side.
    fn has_content_beside(
        &self,
        point: PagePoint,
        block: NodeHandle,
        forward: bool,
    ) -> Result<bool, EngineError> {
        let mut at = point;
        if self.is_editing_text(at.node) {
            let (left, right) = self.text_data(at.node)?.split_at(at.offset);
            if is_shown(if forward { right } else { left }) {
                return Ok(true);
            }
            at = self.editing_gap_before(at.node)?;
            at.offset += usize::from(forward);
        }
        loop {
            let children = self.child_nodes(at.node)?;
            let (left, right) = children.split_at(at.offset.min(children.len()));
            let mut side: Vec<NodeHandle> = if forward { right } else { left }.to_vec();
            if !forward {
                side.reverse();
            }
            for child in side {
                if self.is_block(child)? {
                    return Ok(false);
                }
                if self.shows_something(child)? {
                    return Ok(true);
                }
            }
            if at.node == block {
                return Ok(false);
            }
            at = self.editing_gap_before(at.node)?;
            at.offset += usize::from(forward);
        }
    }

    fn shows_something(&self, node: NodeHandle) -> Result<bool, EngineError> {
        if self.is_editing_text(node) {
            return Ok(is_shown(self.text_data(node)?));
        }
        let data = self.document.node(self.resolve(node)?);
        if data.tag == ElementTag::Break || data.replaced.is_some() || data.form_control.is_some() {
            return Ok(true);
        }
        for child in self.child_nodes(node)? {
            if self.shows_something(child)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn is_block(&self, node: NodeHandle) -> Result<bool, EngineError> {
        Ok(!self.is_editing_text(node)
            && self
                .document
                .node(self.resolve(node)?)
                .style
                .display
                .is_block_level())
    }

    /// Whether a block's own content can join the text of another block.
    fn is_plain_paragraph(&self, node: NodeHandle) -> Result<bool, EngineError> {
        let plain = matches!(
            self.local_name(node)?,
            Some(
                "address"
                    | "article"
                    | "aside"
                    | "center"
                    | "div"
                    | "figcaption"
                    | "footer"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
                    | "header"
                    | "main"
                    | "p"
                    | "pre"
                    | "section"
            )
        );
        if !plain || !self.is_block(node)? {
            return Ok(false);
        }
        for child in self.child_nodes(node)? {
            if self.is_block(child)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Take the children out of a pasted element and forget the element.
    fn unpack(&mut self, shell: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let children = self.child_nodes(shell)?;
        for child in &children {
            self.detach(*child)?;
        }
        self.remove(shell)?;
        Ok(children)
    }

    fn insert_before_node(
        &mut self,
        nodes: &[NodeHandle],
        next: NodeHandle,
    ) -> Result<(), EngineError> {
        for node in nodes {
            let gap = self.editing_gap_before(next)?;
            self.insert_editing_node(gap, *node)?;
        }
        Ok(())
    }

    fn insert_inline(
        &mut self,
        place: Place,
        nodes: Vec<NodeHandle>,
    ) -> Result<(PagePoint, PagePoint), EngineError> {
        let gap = self.split_editing_text(place.point)?;
        for (index, node) in nodes.iter().enumerate() {
            self.insert_editing_node(
                PagePoint {
                    offset: gap.offset + index,
                    ..gap
                },
                *node,
            )?;
        }
        if let Some(placeholder) = place.placeholder {
            self.host_edit_remove(placeholder)?;
        }
        let nodes = self.drop_redundant_styles(nodes)?;
        let (Some(&first), Some(&last)) = (nodes.first(), nodes.last()) else {
            return Ok((gap, gap));
        };
        let collapses = self
            .document
            .node(self.resolve(gap.node)?)
            .style
            .white_space_collapse
            == WhiteSpaceCollapse::Collapse;
        if collapses {
            // A space at a paragraph's edge shows only as a no-break space.
            if !place.before {
                let leading = self.editing_leading_point(first)?;
                self.preserve_editing_space(leading.node, true)?;
            }
            if !place.after {
                let trailing = self.trailing_point(last)?;
                self.preserve_editing_space(trailing.node, false)?;
            }
        }
        Ok((
            self.editing_leading_point(first)?,
            self.trailing_point(last)?,
        ))
    }

    fn insert_blocks(
        &mut self,
        host: NodeHandle,
        place: Place,
        mut nodes: Vec<NodeHandle>,
    ) -> Result<(PagePoint, PagePoint), EngineError> {
        let block = place.block;
        let in_item = self.local_name(block)? == Some("li");
        let lists = in_item && self.are_lists(&nodes)?;
        if lists {
            // Items of a pasted list become items of the list at the caret.
            let mut items = Vec::new();
            for list in nodes {
                items.extend(self.unpack(list)?);
            }
            nodes = items;
            if nodes.is_empty() {
                return Ok((place.point, place.point));
            }
            if place.before && self.has_no_blocks(nodes[0])? {
                let item = nodes.remove(0);
                let mut joined = self.unpack(item)?;
                joined.append(&mut nodes);
                nodes = joined;
            }
        }
        // Blocks go inside these, and beside any other block.
        let contains = block == host
            || in_item && !lists
            || matches!(
                self.local_name(block)?,
                Some("td" | "th" | "caption" | "dt" | "dd" | "blockquote")
            );
        if contains && !place.before && !place.after && self.child_nodes(block)?.len() <= 1 {
            let held = self.child_nodes(block)?;
            for node in &nodes {
                self.host_edit_append(block, *node)?;
            }
            for old in held {
                self.host_edit_remove(old)?;
            }
            let nodes = self.drop_redundant_styles(nodes)?;
            return self.ends_of(&nodes, place.point);
        }

        let gap = self.split_editing_text(place.point)?;
        let outer = if contains { block } else { host };
        let right = self.split_editing_paragraph(outer, block, gap, false)?;
        let right = self.editing_child_in_paragraph(right.node, outer)?;
        let mut head = Vec::new();
        if place.before {
            if self.is_plain_paragraph(nodes[0])? {
                let shell = nodes.remove(0);
                head = self.unpack(shell)?;
            } else {
                while !nodes.is_empty() && !self.is_block(nodes[0])? {
                    head.push(nodes.remove(0));
                }
            }
            if contains {
                self.insert_before_node(&head, right)?;
            } else {
                for node in &head {
                    self.host_edit_append(block, *node)?;
                }
            }
        } else if !contains {
            self.host_edit_remove(block)?;
        }
        let mut tail = Vec::new();
        while let Some(&last) = nodes.last() {
            if self.is_block(last)? {
                break;
            }
            nodes.pop();
            tail.insert(0, last);
        }
        self.insert_before_node(&nodes, right)?;
        let right_was = self.child_nodes(right)?;
        for (index, node) in tail.iter().enumerate() {
            self.insert_editing_node(
                PagePoint {
                    node: right,
                    offset: index,
                },
                *node,
            )?;
        }
        if !place.after && !tail.is_empty() {
            for old in &right_was {
                self.host_edit_remove(*old)?;
            }
        }
        let open_end = tail.is_empty();
        head.append(&mut nodes);
        head.append(&mut tail);
        let inserted = self.drop_redundant_styles(head)?;
        let ends = self.ends_of(&inserted, place.point)?;
        if open_end {
            // The text after the caret goes on in the last pasted block.
            match inserted.last() {
                _ if !place.after => self.host_edit_remove(right)?,
                Some(&last) if self.is_plain_paragraph(last)? || lists => {
                    for child in right_was {
                        self.host_edit_append(last, child)?;
                    }
                    self.host_edit_remove(right)?;
                }
                _ => {}
            }
        }
        Ok(ends)
    }

    fn are_lists(&self, nodes: &[NodeHandle]) -> Result<bool, EngineError> {
        for node in nodes {
            if !matches!(self.local_name(*node)?, Some("ul" | "ol" | "menu")) {
                return Ok(false);
            }
            for item in self.child_nodes(*node)? {
                if self.local_name(item)? != Some("li") {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn has_no_blocks(&self, node: NodeHandle) -> Result<bool, EngineError> {
        for child in self.child_nodes(node)? {
            if self.is_block(child)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn ends_of(
        &self,
        nodes: &[NodeHandle],
        otherwise: PagePoint,
    ) -> Result<(PagePoint, PagePoint), EngineError> {
        let (Some(&first), Some(&last)) = (nodes.first(), nodes.last()) else {
            return Ok((otherwise, otherwise));
        };
        Ok((
            self.editing_leading_point(first)?,
            self.trailing_point(last)?,
        ))
    }

    /// The caret's place at the end of an inserted node.
    fn trailing_point(&self, node: NodeHandle) -> Result<PagePoint, EngineError> {
        let mut node = node;
        loop {
            if self.is_editing_text(node) {
                return Ok(PagePoint {
                    node,
                    offset: self.text_data(node)?.len(),
                });
            }
            let data = self.document.node(self.resolve(node)?);
            let whole = data.replaced.is_some() || data.form_control.is_some();
            match self.child_nodes(node)?.last() {
                Some(&child) if !whole => node = child,
                _ => {
                    let gap = self.editing_gap_before(node)?;
                    return Ok(PagePoint {
                        offset: gap.offset + 1,
                        ..gap
                    });
                }
            }
        }
    }

    /// Remove the inline declarations that change nothing where the nodes
    /// are now, and the `span` elements that are left without a purpose.
    /// Returns the nodes that stand in the given ones' place.
    fn drop_redundant_styles(
        &mut self,
        nodes: Vec<NodeHandle>,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let mut styled = Vec::new();
        for node in &nodes {
            self.find_styled(*node, None, &mut styled)?;
        }
        if styled.is_empty() {
            return Ok(nodes);
        }
        self.update()?;
        let mut with = Vec::new();
        for element in &styled {
            with.push(self.computed_style(element.node)?.clone());
        }
        for element in &styled {
            self.remove_attribute(element.node, "style")?;
        }
        self.update()?;
        let mut without = Vec::new();
        for element in &styled {
            without.push(self.computed_style(element.node)?.clone());
        }
        let unchanged = |property: &str, at: usize| {
            let mut element = Some(at);
            while let Some(index) = element {
                // A pasted ancestor that changes the value makes this one
                // needed even where it says what the host says.
                if same_value(property, &with[index], &without[index]) != Some(true) {
                    return false;
                }
                element = styled[index].outer;
            }
            true
        };
        let mut kept = Vec::new();
        for (index, element) in styled.iter().enumerate() {
            let declarations: Vec<&str> = split_declarations(&element.style)
                .into_iter()
                .map(str::trim)
                .filter(|declaration| {
                    let name = declaration.split(':').next().unwrap_or_default();
                    !declaration.is_empty() && !unchanged(&name.trim().to_ascii_lowercase(), index)
                })
                .collect();
            kept.push(declarations.join("; "));
        }
        for (element, style) in styled.iter().zip(kept) {
            if !style.is_empty() {
                self.set_attribute(element.node, "style", format!("{style};"))?;
            }
        }
        self.unwrap_spans(nodes)
    }

    fn find_styled(
        &self,
        node: NodeHandle,
        outer: Option<usize>,
        styled: &mut Vec<Styled>,
    ) -> Result<(), EngineError> {
        if self.is_editing_text(node) {
            return Ok(());
        }
        let mut outer = outer;
        if let Some(style) = self.attribute(node, "style")? {
            styled.push(Styled {
                node,
                style: style.to_owned(),
                outer,
            });
            outer = Some(styled.len() - 1);
        }
        for child in self.child_nodes(node)? {
            self.find_styled(child, outer, styled)?;
        }
        Ok(())
    }

    fn unwrap_spans(&mut self, nodes: Vec<NodeHandle>) -> Result<Vec<NodeHandle>, EngineError> {
        let mut standing = Vec::new();
        for node in nodes {
            if self.is_editing_text(node) {
                standing.push(node);
                continue;
            }
            let children = self.child_nodes(node)?;
            let children = self.unwrap_spans(children)?;
            let bare = self.local_name(node)? == Some("span") && self.attributes(node)?.is_empty();
            if !bare {
                standing.push(node);
                continue;
            }
            for child in &children {
                let gap = self.editing_gap_before(node)?;
                self.insert_editing_node(gap, *child)?;
            }
            self.host_edit_remove(node)?;
            standing.extend(children);
        }
        Ok(standing)
    }
}

/// Whether text is more than white space that collapses.
fn is_shown(text: &str) -> bool {
    !text.chars().all(crate::html_tokens::is_space)
}

/// A pasted element with a `style` attribute, and the index of the nearest
/// pasted one around it.
struct Styled {
    node: NodeHandle,
    style: String,
    outer: Option<usize>,
}

/// Whether a property has one computed value in both styles. `None` for a
/// property that isn't compared, whose declaration always stays.
fn same_value(property: &str, a: &ComputedStyle, b: &ComputedStyle) -> Option<bool> {
    Some(match property {
        "color" => a.color == b.color,
        "background-color" => a.background_color == b.background_color,
        "display" => a.display == b.display,
        "float" => a.float == b.float,
        "font-family" => a.font_family == b.font_family,
        "font-size" => a.font_size == b.font_size,
        "font-style" => a.font_style == b.font_style,
        "font-weight" => a.font_weight == b.font_weight,
        "font-stretch" => a.font_stretch == b.font_stretch,
        "font-kerning" => a.font_kerning == b.font_kerning,
        "font-feature-settings" => a.font_feature_settings == b.font_feature_settings,
        "font-variation-settings" => a.font_variation_settings == b.font_variation_settings,
        "font-optical-sizing" => a.font_optical_sizing == b.font_optical_sizing,
        "font-size-adjust" => a.font_size_adjust == b.font_size_adjust,
        "font-variant-caps" => a.font_variant_caps == b.font_variant_caps,
        "font-variant-ligatures" => a.font_variant_ligatures == b.font_variant_ligatures,
        "font-variant-numeric" => a.font_variant_numeric == b.font_variant_numeric,
        "font-variant-east-asian" => a.font_variant_east_asian == b.font_variant_east_asian,
        "font-variant-position" => a.font_variant_position == b.font_variant_position,
        "font-variant-alternates" => a.font_variant_alternates == b.font_variant_alternates,
        "font-variant-emoji" => a.font_variant_emoji == b.font_variant_emoji,
        "line-height" => a.line_height == b.line_height,
        "letter-spacing" => a.letter_spacing == b.letter_spacing,
        "word-spacing" => a.word_spacing == b.word_spacing,
        "text-align" => a.text_align == b.text_align,
        "text-indent" => a.text_indent == b.text_indent,
        "text-transform" => a.text_transform == b.text_transform,
        "white-space" => {
            a.white_space_collapse == b.white_space_collapse
                && a.text_wrap_mode == b.text_wrap_mode
        }
        "white-space-collapse" => a.white_space_collapse == b.white_space_collapse,
        "text-wrap-mode" => a.text_wrap_mode == b.text_wrap_mode,
        "text-decoration" => {
            a.text_decoration_line == b.text_decoration_line
                && a.text_decoration_style == b.text_decoration_style
                && a.text_decoration_color == b.text_decoration_color
                && a.text_decoration_thickness == b.text_decoration_thickness
        }
        "text-decoration-line" => a.text_decoration_line == b.text_decoration_line,
        "text-decoration-style" => a.text_decoration_style == b.text_decoration_style,
        "text-decoration-color" => a.text_decoration_color == b.text_decoration_color,
        "text-decoration-thickness" => a.text_decoration_thickness == b.text_decoration_thickness,
        "vertical-align" => a.vertical_align == b.vertical_align,
        "orphans" => a.orphans == b.orphans,
        "widows" => a.widows == b.widows,
        "-webkit-text-stroke-width" => a.text_stroke_width == b.text_stroke_width,
        _ => return None,
    })
}
