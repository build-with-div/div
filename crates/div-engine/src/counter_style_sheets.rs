//! The `@counter-style` rules of adopted sheets.
//!
//! [`Engine::sync_counter_styles`] keeps the document's counter styles in step
//! with the rules: of the rules for one name whose media queries match, the
//! last in cascade order counts (CSS Counter Styles 3, section 3).

use div_style::counter_names::styles::{CounterStyleRule, CounterStyles};
use div_style::media_query::{MediaQueryListData, MediaValues};
use div_style::stylesheet::StyleSheet;

use crate::rule_cascade::{origin_index, RuleSet};
use crate::{Engine, InvalidationClass};

/// An `@counter-style` rule of an adopted sheet.
pub(crate) struct SheetCounterStyle {
    rule: CounterStyleRule,
    /// The layer's index in the sheet.
    layer: Option<usize>,
    pub(crate) media: Vec<MediaQueryListData>,
}

pub(crate) fn rules_of(sheet: &StyleSheet) -> Vec<SheetCounterStyle> {
    let index_of = |name: &String| sheet.layers().iter().position(|layer| layer == name);
    sheet
        .counter_styles()
        .iter()
        .map(|style| SheetCounterStyle {
            rule: style.rule.clone(),
            layer: style.layer.as_ref().and_then(index_of),
            media: style.media.clone(),
        })
        .collect()
}

impl RuleSet {
    fn counter_styles(&self, media: &MediaValues) -> CounterStyles {
        let mut ranked: Vec<((usize, u32), &CounterStyleRule)> = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            for style in &sheet.counter_styles {
                if style.media.iter().all(|list| list.matches(media)) {
                    let layer = style
                        .layer
                        .map_or(u32::MAX, |layer| self.layer_ranks[index][layer]);
                    ranked.push(((origin_index(sheet.origin), layer), &style.rule));
                }
            }
        }
        // A stable sort keeps the order of appearance within a layer.
        ranked.sort_by_key(|(rank, _)| *rank);
        CounterStyles::new(ranked.into_iter().map(|(_, rule)| rule))
    }
}

impl Engine {
    /// Put the counter styles that apply now in force.
    pub(crate) fn sync_counter_styles(&mut self) {
        let none = self
            .rule_set
            .sheets
            .iter()
            .all(|sheet| sheet.counter_styles.is_empty());
        let styles = if none {
            CounterStyles::default()
        } else {
            self.rule_set.counter_styles(&self.media_values())
        };
        if *self.document.counter_styles() != styles {
            self.document.set_counter_styles(styles);
            self.generated.renumber();
            self.mark_dirty(InvalidationClass::Subtree);
        }
    }
}
