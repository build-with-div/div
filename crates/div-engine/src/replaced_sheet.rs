//! A new text for an adopted style sheet, as `CSSStyleSheet.replaceSync()`
//! gives one (CSSOM): the sheet keeps its place and its id.

use std::mem;

use div_style::stylesheet::StyleSheet;

use crate::font_face_sheet::move_loaded_fonts;
use crate::{Engine, StyleSheetError, StyleSheetId};

impl Engine {
    /// Give an adopted sheet other rules. It keeps its id and its place among
    /// the sheets, and the document is restyled once, so running animations,
    /// scroll offsets and state stay as they are. On error nothing changes.
    pub fn replace_style_sheet(
        &mut self,
        id: StyleSheetId,
        sheet: &StyleSheet,
    ) -> Result<(), StyleSheetError> {
        let position = self
            .rule_set
            .sheets
            .iter()
            .position(|sheet| sheet.id == id)
            .ok_or(StyleSheetError::UnknownSheet)?;
        let mut compiled = self.rule_set.compile(sheet)?;
        compiled.id = id;
        let mut old = mem::replace(&mut self.rule_set.sheets[position], compiled);
        move_loaded_fonts(
            &mut old.font_faces,
            &mut self.rule_set.sheets[position].font_faces,
        );
        let media = self.media_values();
        self.rule_set.rebuild(&media);
        self.sync_counter_styles();
        let result = self
            .sync_font_faces()
            .and_then(|()| self.restyle_document_for_rules());
        if let Err(error) = result {
            let mut failed = mem::replace(&mut self.rule_set.sheets[position], old);
            move_loaded_fonts(
                &mut failed.font_faces,
                &mut self.rule_set.sheets[position].font_faces,
            );
            self.rule_set.rebuild(&media);
            self.sync_counter_styles();
            self.release_font_faces(&failed.font_faces)?;
            return Err(error.into());
        }
        self.release_font_faces(&old.font_faces)?;
        Ok(())
    }
}
