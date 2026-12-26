//! Limits on what the references in an SVG lead to.
//!
//! A `use`, `mask`, `pattern`, `marker` or `clipPath` shows elements that are
//! written once in as many places as refer to it, and what it shows may hold
//! references itself. So a file of a few lines can ask for more elements than
//! could ever be painted, or for elements nested deeper than the stack goes.
//! Files come from anyone: past these limits a reference is one to nothing.
//!
//! Only what is reached through references counts. The elements a document
//! writes out are limited by its size, and each one allows for more work, so a
//! large drawing with many symbols is painted in full.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use div_dom::{Document, NodeId};
use div_style::SvgReference;
use div_svg::shapes::Shape;

use super::style::Viewport;
use super::Painter;

/// How deep elements may nest once references show them, all those around
/// them included: as deep as the elements of a file may.
pub(super) const MAX_NESTING: usize = super::xml::MAX_DEPTH;
/// How deep masks, patterns and markers may nest, and clips. Each one holds a
/// picture or layers while the next is drawn.
pub(super) const MAX_EFFECT_NESTING: usize = 32;
/// How deep a file may be a picture in another one.
const MAX_FILE_NESTING: usize = 8;
/// The work one painting, or one hit test, may do for references. An element
/// shown through one is a unit.
const MAX_WORK: i64 = 1 << 20;
/// The work each element that is painted in its own place adds to that.
const WORK_PER_ELEMENT: i64 = 64;
/// The work of an effect that is drawn in a layer or a picture of its own.
const LAYER_WORK: usize = 64;
/// How many bytes of a `path`'s or a polygon's data are a unit of work.
const DATA_PER_WORK: usize = 1024;
/// How many transforms of the markers around an element are a unit of work.
pub(super) const TRANSFORMS_PER_WORK: usize = 4;

/// What the walks of one painting have done.
pub(super) struct Limits {
    /// The elements being visited, each inside the one before.
    nesting: Cell<usize>,
    /// The references being followed.
    references: Cell<usize>,
    /// The pictures of files being painted, each inside the one before.
    files: Cell<usize>,
    work_left: Cell<i64>,
}

thread_local! {
    /// The limits of the SVG whose content is being painted, which also hold
    /// for the SVGs in it.
    static SURROUNDING: RefCell<Option<Rc<Limits>>> = const { RefCell::new(None) };
    /// How many files are being read, each a picture in the one before.
    static READING: Cell<usize> = const { Cell::new(0) };
}

/// Counts one level for as long as it lives.
pub(super) struct Level<'l>(&'l Cell<usize>);

impl<'l> Level<'l> {
    fn of(count: &'l Cell<usize>) -> Self {
        count.set(count.get() + 1);
        Self(count)
    }
}

impl Drop for Level<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

pub(crate) fn off(what: &str) -> bool {
    static OFF: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    OFF.get_or_init(|| std::env::var("DIV_SVG_OFF").unwrap_or_default()) == what
}

impl Limits {
    fn new() -> Self {
        Self {
            nesting: Cell::new(0),
            references: Cell::new(0),
            files: Cell::new(0),
            work_left: Cell::new(MAX_WORK),
        }
    }

    /// The limits for a painting that starts now.
    pub fn current() -> Rc<Self> {
        SURROUNDING
            .with_borrow(Clone::clone)
            .unwrap_or_else(|| Rc::new(Self::new()))
    }

    /// Visit an element for as long as the result lives. `None` for one that
    /// references have led too far to.
    pub fn visit(&self) -> Option<Level<'_>> {
        let is_shown_again = self.references.get() > 0;
        if (is_shown_again || self.files.get() > 0) && self.nesting.get() >= MAX_NESTING && !off("nest") {
            return None;
        }
        if !is_shown_again {
            self.work_left.set(self.work_left.get() + if off("credit") { 0 } else { WORK_PER_ELEMENT });
        } else if self.work_left.get() <= 0 && !off("work") {
            return None;
        }
        Some(Level::of(&self.nesting))
    }

    /// Follow a reference, which takes `work` itself, for as long as the
    /// result lives. `None` for one that is not followed.
    pub fn follow(&self, work: usize) -> Option<Level<'_>> {
        if self.nesting.get() >= MAX_NESTING && !off("nest") || self.work_left.get() <= 0 && !off("work") {
            return None;
        }
        let level = Level::of(&self.references);
        self.spend(work);
        Some(level)
    }

    /// Count work, if it is done for a reference.
    pub fn spend(&self, work: usize) {
        if self.references.get() > 0 {
            let work = i64::try_from(work).unwrap_or(i64::MAX);
            self.work_left
                .set(self.work_left.get().saturating_sub(work));
        }
    }

    /// Count an effect that takes a layer or a picture of its own.
    pub fn spend_layer(&self) {
        self.spend(LAYER_WORK);
    }

    /// Paint a file that is a picture in the SVG, within the same limits. One
    /// that is too deep in others is left out.
    pub fn paint_picture(self: &Rc<Self>, paint: impl FnOnce()) {
        if self.files.get() < MAX_FILE_NESTING || off("nest") {
            let _file = Level::of(&self.files);
            self.within(paint);
        }
    }

    /// Paint what is inside an element within the same limits.
    pub fn within(self: &Rc<Self>, paint: impl FnOnce()) {
        /// Puts the limits before it back.
        struct Surrounded(Option<Rc<Limits>>);
        impl Drop for Surrounded {
            fn drop(&mut self) {
                SURROUNDING.set(self.0.take());
            }
        }
        let _outer = Surrounded(SURROUNDING.replace(Some(self.clone())));
        paint();
    }
}

/// Read a file that is a picture in another one. `None` when too many are
/// inside each other already.
pub(super) fn read_picture<R>(read: impl FnOnce() -> R) -> Option<R> {
    READING.with(|reading| {
        if reading.get() >= MAX_FILE_NESTING && !off("nest") {
            return None;
        }
        let _file = Level::of(reading);
        Some(read())
    })
}

/// The elements of a document by their `id`. It is read once, and only as far
/// as what was asked for.
pub(super) struct Ids<'a> {
    /// The elements whose subtrees are still to be read, the next one last.
    pending: Vec<NodeId>,
    found: HashMap<&'a str, NodeId>,
}

impl<'a> Ids<'a> {
    pub fn new(doc: &'a Document) -> Self {
        Self {
            pending: vec![doc.root()],
            found: HashMap::new(),
        }
    }

    /// The first element of the document with this `id`.
    fn find(&mut self, doc: &'a Document, id: &str) -> Option<NodeId> {
        if id.is_empty() {
            return None;
        }
        if let Some(node) = self.found.get(id) {
            return Some(*node);
        }
        while let Some(node) = self.pending.pop() {
            let start = self.pending.len();
            self.pending.extend(doc.children(node));
            self.pending[start..].reverse();
            if let Some(own) = doc.node(node).plain_attribute("id") {
                self.found.entry(own).or_insert(node);
                if own == id {
                    return Some(node);
                }
            }
        }
        None
    }
}

impl<'a> Painter<'a> {
    /// The first element of the document with this `id`.
    pub(super) fn by_id(&self, id: &str) -> Option<NodeId> {
        self.ids.borrow_mut().find(self.source.doc, id)
    }

    /// The SVG element of this name a reference is to.
    pub(super) fn referenced(&self, reference: &SvgReference, name: &str) -> Option<NodeId> {
        self.by_id(reference.fragment()?)
            .filter(|node| self.source.name(*node) == name)
    }

    /// Whether the mask, pattern or marker `node` may be painted inside those
    /// that are being painted.
    pub(super) fn may_nest(&self, node: NodeId) -> bool {
        let active = self.active.borrow();
        (active.len() < MAX_EFFECT_NESTING || off("nest")) && !active.contains(&node)
    }

    /// A shape in its own user space.
    pub(super) fn geometry(&self, node: NodeId, viewport: Viewport) -> Shape {
        let data = ["d", "points"]
            .into_iter()
            .find_map(|name| self.source.attribute(node, name));
        self.limits.spend(data.map_or(0, str::len) / DATA_PER_WORK);
        self.source.shape(node, viewport)
    }
}

#[cfg(test)]
mod tests {
    use skia_safe::{surfaces, Color};

    use super::super::image::SvgImage;
    use super::super::style::Source;
    use super::*;

    const SIDE: i32 = 20;

    /// The colour in the middle of the top and of the bottom half of a file
    /// painted 20 by 20.
    fn halves(view_box: &str, content: &str) -> [Color; 2] {
        let text =
            format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='{view_box}'>{content}</svg>");
        let file = SvgImage::read(text.as_bytes()).unwrap();
        let mut surface = surfaces::raster_n32_premul((SIDE, SIDE)).unwrap();
        surface.canvas().clear(Color::TRANSPARENT);
        file.paint(surface.canvas(), SIDE as f32, SIDE as f32, 1.0);
        let image = surface.image_snapshot();
        let pixels = image.peek_pixels().unwrap();
        [SIDE / 4, SIDE * 3 / 4].map(|y| pixels.get_color((SIDE / 2, y)))
    }

    /// `length` links that each name the next one, `end` as the last one, and
    /// `first` in the top half, which names the first. The bottom half is a
    /// plain rectangle after them.
    fn chain(length: usize, link: &str, end: &str, first: &str) -> [Color; 2] {
        let mut content = String::from("<defs>");
        for index in 0..length {
            content += &link
                .replace("OWN", &format!("e{index}"))
                .replace("NEXT", &format!("e{}", index + 1));
        }
        content += &end.replace("OWN", &format!("e{length}"));
        content += "</defs>";
        content += &first.replace("NEXT", "e0");
        content += "<rect y='10' width='20' height='10' fill='blue'/>";
        halves("0 0 20 20", &content)
    }

    const LIME: &str = "<rect id='OWN' width='20' height='10' fill='lime'/>";
    /// Longer than any stack takes, one frame or more for each link.
    const ENDLESS: usize = 20_000;

    #[test]
    fn a_chain_of_uses_ends_at_the_limit() {
        let uses = |length| {
            chain(
                length,
                "<use id='OWN' href='#NEXT'/>",
                LIME,
                "<use href='#NEXT'/>",
            )
        };
        // The first `use` and the rectangle are levels too.
        let longest = MAX_NESTING - 2;
        assert_eq!(uses(longest), [Color::GREEN, Color::BLUE]);
        assert_eq!(uses(longest + 1), [Color::TRANSPARENT, Color::BLUE]);
        assert_eq!(uses(ENDLESS), [Color::TRANSPARENT, Color::BLUE]);
        // Groups around each `use` count as well.
        let groups = |length| {
            chain(
                length,
                "<g id='OWN'><g><use href='#NEXT'/></g></g>",
                LIME,
                "<use href='#NEXT'/>",
            )
        };
        assert_eq!(groups(longest / 3), [Color::GREEN, Color::BLUE]);
        assert_eq!(groups(ENDLESS), [Color::TRANSPARENT, Color::BLUE]);
    }

    /// Every link is painted for itself, as in a file without `defs`.
    #[test]
    fn a_flat_file_of_uses_is_painted_to_its_end() {
        let mut content = String::new();
        for index in 0..ENDLESS {
            content += &format!("<use id='e{index}' href='#e{}'/>", index + 1);
        }
        content += &LIME.replace("OWN", &format!("e{ENDLESS}"));
        content += "<rect y='10' width='20' height='10' fill='blue'/>";
        assert_eq!(halves("0 0 20 20", &content), [Color::GREEN, Color::BLUE]);
    }

    #[test]
    fn a_chain_of_clips_ends_at_the_limit() {
        // Each clip lets the top half through, the last one nothing.
        let end = "<clipPath id='OWN'/>";
        let first = "<rect width='20' height='10' fill='lime' clip-path='url(#NEXT)'/>";
        for link in [
            "<clipPath id='OWN' clip-path='url(#NEXT)'><rect width='20' height='10'/></clipPath>",
            "<clipPath id='OWN'><rect width='20' height='10' clip-path='url(#NEXT)'/></clipPath>",
        ] {
            let clips = |length| chain(length, link, end, first);
            assert_eq!(
                clips(MAX_EFFECT_NESTING - 1),
                [Color::TRANSPARENT, Color::BLUE]
            );
            assert_eq!(clips(MAX_EFFECT_NESTING), [Color::GREEN, Color::BLUE]);
            assert_eq!(clips(ENDLESS), [Color::GREEN, Color::BLUE]);
        }
    }

    #[test]
    fn a_chain_of_masks_ends_at_the_limit() {
        let masks = |length| {
            chain(
                length,
                "<mask id='OWN'><rect width='20' height='10' fill='white' mask='url(#NEXT)'/>\
                 </mask>",
                "<mask id='OWN'/>",
                "<rect width='20' height='10' fill='lime' mask='url(#NEXT)'/>",
            )
        };
        assert_eq!(
            masks(MAX_EFFECT_NESTING - 1),
            [Color::TRANSPARENT, Color::BLUE]
        );
        assert_eq!(masks(MAX_EFFECT_NESTING), [Color::GREEN, Color::BLUE]);
        assert_eq!(masks(ENDLESS), [Color::GREEN, Color::BLUE]);
    }

    #[test]
    fn a_chain_of_patterns_ends_at_the_limit() {
        let patterns = |length| {
            chain(
                length,
                "<pattern id='OWN' width='20' height='10' patternUnits='userSpaceOnUse'>\
                 <rect width='20' height='10' fill='url(#NEXT) red'/></pattern>",
                "<pattern id='OWN' width='20' height='10' patternUnits='userSpaceOnUse'>\
                 <rect width='20' height='10' fill='lime'/></pattern>",
                "<rect width='20' height='10' fill='url(#NEXT)'/>",
            )
        };
        assert_eq!(
            patterns(MAX_EFFECT_NESTING - 1),
            [Color::GREEN, Color::BLUE]
        );
        assert_eq!(patterns(MAX_EFFECT_NESTING), [Color::RED, Color::BLUE]);
        assert_eq!(patterns(ENDLESS), [Color::RED, Color::BLUE]);
    }

    #[test]
    fn a_chain_of_markers_ends_at_the_limit() {
        // Every marker has the size of the drawing and lies at its origin.
        let marker = "<marker id='OWN' markerUnits='userSpaceOnUse' markerWidth='20' \
                      markerHeight='20'>";
        let line = "<path d='M0 0h1' marker-start='url(#NEXT)'/>";
        let markers = |length| {
            chain(
                length,
                &format!("{marker}{line}</marker>"),
                &format!("{marker}<rect width='20' height='10' fill='lime'/></marker>"),
                line,
            )
        };
        assert_eq!(markers(MAX_EFFECT_NESTING - 1), [Color::GREEN, Color::BLUE]);
        assert_eq!(
            markers(MAX_EFFECT_NESTING),
            [Color::TRANSPARENT, Color::BLUE]
        );
        assert_eq!(markers(ENDLESS), [Color::TRANSPARENT, Color::BLUE]);
    }

    #[test]
    fn a_chain_of_gradients_ends_at_the_limit() {
        // Without stops a gradient paints nothing.
        let gradients = |length| {
            chain(
                length,
                "<linearGradient id='OWN' href='#NEXT'/>",
                "<linearGradient id='OWN'><stop stop-color='lime'/></linearGradient>",
                "<rect width='20' height='10' fill='url(#NEXT)'/>",
            )
        };
        assert_eq!(gradients(MAX_NESTING), [Color::GREEN, Color::BLUE]);
        assert_eq!(
            gradients(MAX_NESTING + 1),
            [Color::TRANSPARENT, Color::BLUE]
        );
        assert_eq!(gradients(ENDLESS), [Color::TRANSPARENT, Color::BLUE]);
    }

    /// SVG 2, section 14.2.4: what is not specified is taken from the
    /// referenced gradient, with what that one takes itself. The lengths of a
    /// linear gradient do not pass through a radial one.
    #[test]
    fn a_gradient_takes_what_its_template_resolved() {
        let content = "<linearGradient id='a' href='#b'/><radialGradient id='b' href='#c'/>\
             <linearGradient id='c' y1='1' y2='1' x1='0.9' x2='1' href='#d'/>\
             <linearGradient id='d'><stop offset='.5' stop-color='lime'/>\
             <stop offset='.5' stop-color='blue'/></linearGradient>\
             <rect x='-2' width='20' height='20' fill='url(#a)'/>\
             <rect y='10' width='20' height='10' fill='url(#c)'/>";
        // The colours meet at 8 in the first rectangle and at 19 in the other.
        assert_eq!(halves("0 0 20 20", content), [Color::BLUE, Color::GREEN]);
    }

    #[test]
    fn a_file_in_a_file_is_read_to_the_limit() {
        let nested = |files: usize| {
            let mut content = String::from("<rect width='20' height='10' fill='lime'/>");
            for _ in 0..files {
                let file = format!(
                    "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'>{content}</svg>"
                );
                // Every quote and percent sign of the file is escaped.
                let file = file.replace('%', "%25").replace('\'', "%27");
                let file = file.replace('#', "%23").replace('<', "%3C");
                content =
                    format!("<image width='20' height='20' href='data:image/svg+xml,{file}'/>");
            }
            content += "<rect y='10' width='20' height='10' fill='blue'/>";
            halves("0 0 20 20", &content)
        };
        assert_eq!(nested(MAX_FILE_NESTING), [Color::GREEN, Color::BLUE]);
        for files in [MAX_FILE_NESTING + 1, 100] {
            assert_eq!(nested(files), [Color::TRANSPARENT, Color::BLUE]);
        }
    }

    #[test]
    fn pictures_nest_to_the_limit() {
        fn read(depth: usize) -> usize {
            read_picture(|| read(depth + 1)).unwrap_or(depth)
        }
        assert_eq!(read(0), MAX_FILE_NESTING);
        assert_eq!(read(0), MAX_FILE_NESTING);
        fn paint(limits: &Rc<Limits>, deepest: &Cell<usize>, depth: usize) {
            deepest.set(depth);
            limits.paint_picture(|| {
                assert!(Rc::ptr_eq(limits, &Limits::current()));
                paint(limits, deepest, depth + 1);
            });
        }
        let (limits, deepest) = (Limits::current(), Cell::new(0));
        paint(&limits, &deepest, 0);
        assert_eq!(deepest.get(), MAX_FILE_NESTING);
        assert!(!Rc::ptr_eq(&limits, &Limits::current()));
    }

    /// Ten levels that each show the one before ten times, or two to the
    /// power of thirty: more than can be painted. What follows still is.
    #[test]
    fn references_that_multiply_end() {
        let area = "width='20' height='10'";
        let cases = [
            ("<g id='OWN'>REST</g>", "<use href='#NEXT'/>", 10, 10),
            (
                "<symbol id='OWN'>REST</symbol>",
                "<use href='#NEXT'/>",
                10,
                10,
            ),
            (
                "<g id='OWN' opacity='.99'>REST</g>",
                "<use href='#NEXT' opacity='.99'/>",
                10,
                10,
            ),
            (
                "<mask id='OWN'>REST</mask>",
                &format!("<rect {area} fill='white' mask='url(#NEXT)'/>"),
                30,
                2,
            ),
            (
                "<clipPath id='OWN'>REST</clipPath>",
                &format!("<rect {area} clip-path='url(#NEXT)'/>"),
                30,
                2,
            ),
            (
                &format!("<pattern id='OWN' {area} patternUnits='userSpaceOnUse'>REST</pattern>"),
                &format!("<rect {area} fill='url(#NEXT)'/>"),
                30,
                2,
            ),
            (
                "<marker id='OWN' overflow='visible'>REST</marker>",
                "<path d='M0 0h1h1h1' marker='url(#NEXT)' style='marker:url(#NEXT)'/>",
                30,
                1,
            ),
        ];
        for (link, reference, levels, times) in cases {
            let link = link.replace("REST", &reference.repeat(times));
            let colors = chain(levels, &link, LIME, &reference.replace("NEXT", "e0"));
            assert_eq!(colors[1], Color::BLUE, "{link}");
        }
    }

    /// A drawing with many symbols is painted to its last element.
    #[test]
    fn a_large_drawing_is_within_the_limits() {
        let shapes = "<g/>".repeat(60);
        let mut content = format!(
            "<clipPath id='c'><rect width='20' height='10'/></clipPath>\
             <symbol id='s'>{shapes}</symbol>"
        );
        // More than the limit by itself, but every `use` adds to it.
        let uses = MAX_WORK as usize / 60 + 1_000;
        content += &"<use href='#s'/>".repeat(uses);
        content += &format!("<g id='g' clip-path='url(#c)'>{LIME}</g>");
        content += "<use href='#g'/><rect y='10' width='20' height='10' fill='red'/>\
                    <use href='#g' y='10'/>";
        assert_eq!(halves("0 0 20 20", &content), [Color::GREEN; 2]);
    }

    #[test]
    fn work_is_counted_for_references_alone() {
        let limits = Limits::new();
        let total = usize::try_from(MAX_WORK).unwrap();
        limits.spend(2 * total);
        assert!(limits.follow(1).is_some());
        // One unit is gone, and two references take one each.
        let outer = limits.follow(1).unwrap();
        limits.spend(total - 4);
        assert!(limits.visit().is_some());
        drop(limits.follow(1).unwrap());
        assert!(limits.visit().is_some());
        limits.spend(1);
        assert!(limits.visit().is_none());
        assert!(limits.follow(1).is_none());
        drop(outer);
        // An element in its own place is visited, and makes room for more.
        drop(limits.visit().unwrap());
        assert!(limits.follow(1).is_some());
        assert_eq!(limits.work_left.get(), WORK_PER_ELEMENT - 1);
        assert_eq!(limits.references.get(), 0);
        assert_eq!(limits.nesting.get(), 0);
    }

    /// SVG 2 has no bound on user coordinates: a drawing far from the origin
    /// looks like the one at it.
    #[test]
    fn effects_are_drawn_far_from_the_origin() {
        let area = "width='20' height='10'";
        let file = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 2 1\">\
                    <rect width=\"2\" height=\"1\" fill=\"lime\"/></svg>"
            .replace('<', "&lt;");
        for x in [0_i32, 200_000, -4_000_000] {
            let masked = format!(
                "<mask id='m' maskUnits='userSpaceOnUse' x='{x}' y='0' {area}>\
                 <rect x='{x}' {area} fill='white'/></mask>\
                 <rect x='{x}' {area} fill='lime' mask='url(#m)'/>"
            );
            let tiled = format!(
                "<pattern id='p' patternUnits='userSpaceOnUse' x='{x}' {area} \
                 viewBox='{x} 0 20 10'><rect x='{x}' {area} fill='lime'/></pattern>\
                 <rect x='{x}' {area} fill='url(#p)'/>"
            );
            let file = format!("<image x='{x}' {area} href='data:image/svg+xml,{file}'/>");
            for content in [masked, tiled, file] {
                assert_eq!(
                    halves(&format!("{x} 0 20 20"), &content),
                    [Color::GREEN, Color::TRANSPARENT],
                    "{content}"
                );
            }
        }
    }

    #[test]
    fn ids_are_found_in_document_order() {
        let text = "<svg xmlns='http://www.w3.org/2000/svg'><g><g id='a'/><path id='b'/></g>\
                    <rect id='b'/><rect id='a'/><rect id='c'/><rect id=''/></svg>";
        let file = SvgImage::read(text.as_bytes()).unwrap();
        let source = Source {
            doc: file.document(),
        };
        let painter = Painter::new(source);
        let name = |id| painter.by_id(id).map(|node| source.name(node));
        assert_eq!(name("b"), Some("path"));
        assert_eq!(name("a"), Some("g"));
        assert_eq!(name("c"), Some("rect"));
        assert_eq!(name("b"), Some("path"));
        assert_eq!(name(""), None);
        assert_eq!(name("d"), None);
        assert_eq!(name("a"), Some("g"));
    }
}

#[cfg(test)]
mod temporary {
    use super::super::image::SvgImage;

    #[test]
    fn stack() {
        let Ok(case) = std::env::var("DIV_SVG_CASE") else {
            return;
        };
        let kib: usize = std::env::var("DIV_SVG_KIB").unwrap().parse().unwrap();
        let n = 1000;
        let mut c = String::from("<defs>");
        let area = "width='20' height='10'";
        for i in 0..n {
            let next = format!("e{}", i + 1);
            c += &match case.as_str() {
                "use" => format!("<use id='e{i}' href='#{next}'/>"),
                "opacity" => format!("<use id='e{i}' href='#{next}' opacity='.99'/>"),
                "g" => format!("<g id='e{i}'><g><g><g><use href='#{next}'/></g></g></g></g>"),
                "mask" => format!("<mask id='e{i}'><rect {area} fill='white' mask='url(#{next})'/></mask>"),
                "clip" => format!("<clipPath id='e{i}'><rect {area} clip-path='url(#{next})'/></clipPath>"),
                "clipown" => format!("<clipPath id='e{i}' clip-path='url(#{next})'><rect {area}/></clipPath>"),
                "pattern" => format!("<pattern id='e{i}' {area} patternUnits='userSpaceOnUse'><rect {area} fill='url(#{next})'/></pattern>"),
                "marker" => format!("<marker id='e{i}' overflow='visible'><path d='M0 0h1' style='marker-start:url(#{next})'/></marker>"),
                "gradient" => format!("<linearGradient id='e{i}' href='#{next}'/>"),
                "plain" | "big" => String::new(),
                _ => panic!(),
            };
        }
        let case_is_big = case == "big";
        for i in 0..5 {
            let what = if i == 0 {
                format!("<rect {area}/>")
            } else {
                format!("<use href='#b{}'/>", i - 1)
            };
            c += &format!(
                "<g id='b{i}'>{}</g>",
                what.repeat(if i == 0 { 1000 } else { 10 })
            );
        }
        c += "</defs>";
        c += &match case.as_str() {
            "big" => "<use href='#b4'/>".to_owned(),
            "use" | "opacity" | "g" => "<use href='#e0'/>".to_owned(),
            "mask" => format!("<rect {area} mask='url(#e0)'/>"),
            "clip" | "clipown" => format!("<rect {area} clip-path='url(#e0)'/>"),
            "marker" => "<path d='M0 0h1' style='marker-start:url(#e0)'/>".to_owned(),
            "plain" => format!("{}<rect {area}/>{}", "<g>".repeat(250), "</g>".repeat(250)),
            _ => format!("<rect {area} fill='url(#e0)'/>"),
        };
        let text = format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'>{c}</svg>");
        std::thread::Builder::new()
            .stack_size(kib * 1024)
            .spawn(move || {
                let file = SvgImage::read(text.as_bytes()).unwrap();
                if case_is_big {
                    let mut recorder = skia_safe::PictureRecorder::new();
                    let bounds = skia_safe::Rect::from_wh(20.0, 20.0);
                    let start = std::time::Instant::now();
                    file.paint(recorder.begin_recording(bounds, false), 20.0, 20.0, 1.0);
                    let picture = recorder.finish_recording_as_picture(None).unwrap();
                    eprintln!(
                        "{:?} {} bytes {} ops",
                        start.elapsed(),
                        picture.approximate_bytes_used(),
                        picture.approximate_op_count()
                    );
                    return;
                }
                let mut surface = skia_safe::surfaces::raster_n32_premul((20, 20)).unwrap();
                file.paint(surface.canvas(), 20.0, 20.0, 1.0);
            })
            .unwrap()
            .join()
            .unwrap();
        eprintln!("{case} fits {kib}");
    }
}
