//! The document's starting style (RFC 0004): the sheets that rank before
//! every adopted sheet, and whether the browser's own defaults apply.

use div_style::stylesheet::StyleSheet;

use crate::{Engine, EngineError, StyleSheetError};

impl Engine {
    /// Replace the base sheets. They keep the given order and come before the
    /// sheets [`Engine::adopt_style_sheet`] added, whenever those were added,
    /// so their `@layer` statements are the document's first.
    ///
    /// `browser_defaults` turns on what a browser does outside its style
    /// sheet: monospace text defaults to 13px, and HTML's presentational
    /// attributes (`<table border>`, `<hr size>`, `<font color>`) style their
    /// elements. The document is restyled once. On error nothing changes.
    pub fn set_base_style(
        &mut self,
        sheets: &[&StyleSheet],
        browser_defaults: bool,
    ) -> Result<(), StyleSheetError> {
        let mut compiled = Vec::new();
        compiled
            .try_reserve(sheets.len())
            .map_err(|_| EngineError::AllocationFailure)?;
        for sheet in sheets {
            compiled.push(self.rule_set.compile(sheet)?);
        }
        let old_defaults = self.rule_set.browser_defaults;
        let old_count = self.rule_set.base_count;
        let new_count = compiled.len();
        let old: Vec<_> = self.rule_set.sheets.splice(..old_count, compiled).collect();
        self.rule_set.base_count = new_count;
        self.rule_set.browser_defaults = browser_defaults;
        let media = self.media_values();
        self.rule_set.rebuild(&media);
        if let Err(error) = self.restyle_document_for_rules() {
            self.rule_set.sheets.splice(..new_count, old);
            self.rule_set.base_count = old_count;
            self.rule_set.browser_defaults = old_defaults;
            self.rule_set.rebuild(&media);
            return Err(error.into());
        }
        self.dirty.paint = true;
        Ok(())
    }

    /// Whether the browser's own defaults apply ([`Engine::set_base_style`]).
    pub fn browser_defaults(&self) -> bool {
        self.rule_set.browser_defaults
    }
}
