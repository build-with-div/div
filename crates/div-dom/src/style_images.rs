//! Which images the styles of a document name.

use std::collections::HashSet;

use div_style::{ComputedStyle, CssImage, ImageResourceId};

use crate::Document;

/// Every raster image in `style` and in the pseudo-element styles it holds.
pub fn visit_style_images(style: &ComputedStyle, visit: &mut dyn FnMut(ImageResourceId)) {
    let layers = style.background_layers.iter().chain(&style.mask_layers);
    let border = style.border_image.as_ref().map(|image| &image.source);
    for image in layers.map(|layer| &layer.image).chain(border) {
        if let CssImage::Raster(id) = image {
            visit(*id);
        }
    }
    for part in [
        &style.first_line_style,
        &style.first_letter_style,
        &style.marker_style,
        &style.placeholder_style,
    ]
    .into_iter()
    .flatten()
    {
        visit_style_images(part, visit);
    }
}

fn images<'a>(styles: impl Iterator<Item = &'a ComputedStyle>) -> Vec<ImageResourceId> {
    let mut found = Vec::new();
    for style in styles {
        visit_style_images(style, &mut |id| found.push(id));
    }
    found
}

impl Document {
    /// Note that a style with the images `before` went, and one with the
    /// images `after` is there instead.
    pub(crate) fn note_style_images(
        &mut self,
        before: &[ImageResourceId],
        after: &[ImageResourceId],
    ) {
        if before.is_empty() || before == after {
            return;
        }
        let sizes = before.iter().filter_map(|id| self.image_resource(*id));
        let size: usize = sizes.map(|image| image.bytes.len()).sum();
        let (count, bytes) = &mut self.image_resources.let_go;
        *count = count.saturating_add(before.len());
        *bytes = bytes.saturating_add(size);
    }

    /// The images of the style `node` has now.
    pub(crate) fn images_of_node(&self, node: crate::NodeId) -> Vec<ImageResourceId> {
        images(std::iter::once(&self.node(node).style))
    }

    /// The images of the backdrops in the top layer.
    pub(crate) fn images_of_backdrops(&self) -> Vec<ImageResourceId> {
        images(self.top_layer().iter().map(|entry| &entry.used_backdrop))
    }

    /// The most images, and bytes of them, that no style names any more since
    /// [`Self::style_images`] was last asked for: those of each style that was
    /// replaced or went with its node.
    pub fn let_go_style_images(&self) -> (usize, usize) {
        self.image_resources.let_go
    }

    /// Every image a node, in the page or out of it, or a backdrop names. It
    /// reads all nodes.
    pub fn style_images(&mut self) -> HashSet<ImageResourceId> {
        self.image_resources.let_go = (0, 0);
        let mut found = HashSet::new();
        let mut visit = |id| {
            found.insert(id);
        };
        for index in 0..self.node_count() {
            let node = self.node(crate::NodeId(index as u32));
            visit_style_images(&node.style, &mut visit);
            if let Some(style) = &node.computed {
                visit_style_images(style, &mut visit);
            }
        }
        for entry in self.top_layer() {
            visit_style_images(&entry.backdrop, &mut visit);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ElementTag, TopLayerBox};
    use div_style::BackgroundLayer;

    fn shown(id: u32) -> ComputedStyle {
        let mut style = ComputedStyle::default();
        style.update_derived(|fields| {
            let image = CssImage::Raster(ImageResourceId::new(id));
            fields.background_layers = vec![BackgroundLayer::new(image)];
        });
        style
    }

    fn let_go(doc: &mut Document) -> bool {
        let (images, _) = doc.let_go_style_images();
        doc.style_images();
        images > 0
    }

    #[test]
    fn a_style_that_loses_an_image_is_noted() {
        for zoom in [1.0, 1.5] {
            let mut doc = Document::new();
            doc.set_zoom(Default::default(), zoom);
            let node = doc.create_node(ElementTag::Div);
            doc.install_computed_style(node, shown(1));
            assert!(!let_go(&mut doc));
            let mut faded = shown(1);
            faded.update_derived(|fields| fields.opacity = 0.5);
            doc.install_computed_style(node, faded);
            assert!(!let_go(&mut doc));
            doc.install_computed_style(node, shown(2));
            assert!(let_go(&mut doc));
            assert!(doc.release_detached_node(node));
            assert!(let_go(&mut doc));
        }
    }

    #[test]
    fn images_that_go_are_counted_with_their_bytes() {
        let mut doc = Document::new();
        let file = doc.register_shown_image("one", "image/png", "1", [0; 10]);
        doc.name_image_resource(ImageResourceId::new(7), file);
        for _ in 0..3 {
            let node = doc.create_node(ElementTag::Div);
            doc.install_computed_style(node, shown(7));
            doc.release_detached_node(node);
        }
        assert_eq!(doc.let_go_style_images(), (3, 30));
        assert!(doc.style_images().is_empty());
        assert_eq!(doc.let_go_style_images(), (0, 0));
    }

    #[test]
    fn images_are_found_wherever_a_style_is() {
        let mut doc = Document::new();
        let [page, away, gone] = [(); 3].map(|()| doc.create_node(ElementTag::Div));
        doc.append_child(doc.root(), page);
        let mut with_parts = shown(1);
        with_parts.update_derived(|fields| {
            fields.mask_layers = shown(2).background_layers.clone();
            fields.marker_style = Some(Box::new(shown(3)));
        });
        doc.install_computed_style(page, with_parts);
        doc.install_computed_style(away, shown(4));
        doc.install_computed_style(gone, shown(5));
        doc.release_detached_node(gone);
        doc.set_top_layer(vec![TopLayerBox::new(page, shown(6), 1.0)]);
        let expected = [1, 2, 3, 4, 6].map(ImageResourceId::new);
        assert_eq!(doc.style_images(), HashSet::from(expected));
        let_go(&mut doc);
        doc.set_top_layer(vec![TopLayerBox::new(page, shown(6), 1.0)]);
        assert!(!let_go(&mut doc));
        doc.set_top_layer(Vec::new());
        assert!(let_go(&mut doc));
    }
}
