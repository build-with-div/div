//! The fonts of adopted sheets' `@font-face` rules.
//!
//! [`Engine::sync_font_faces`] keeps the document's font collection in step
//! with the rules: a rule whose media queries match has its face registered,
//! and the faces are ranked in cascade order, so that the last of several
//! equal ones is used. A rule of which no source can be loaded leaves the
//! family to the other rules and fallback fonts, and is reported once.

use std::sync::Arc;

use div_style::font_face_rule::{FontFaceRule, FontFaceSource, FontFaceStyle};
use div_style::media_query::MediaQueryListData;
use div_text::{
    FontAxisRange, FontFaceDescriptor, FontFaceHandle, FontFeatureDefault, FontStyleRange,
    FontUnicodeRange, SheetFaceLimits,
};

use crate::{Engine, EngineError};

/// Gives the bytes of the font file a URL names.
pub(crate) type FontFileLoader = dyn Fn(&str) -> Option<Vec<u8>>;

/// An `@font-face` rule of an adopted sheet.
#[derive(Debug, Clone)]
pub(crate) struct SheetFontFace {
    rule: FontFaceRule,
    /// The layer's index in the sheet.
    layer: Option<usize>,
    media: Vec<MediaQueryListData>,
    state: FaceState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FaceState {
    /// Its media queries don't match, or nothing looked yet.
    Unused,
    Registered(FontFaceHandle),
    /// No source could be loaded.
    Failed,
}

impl SheetFontFace {
    pub(crate) fn new(face: &div_style::stylesheet::LayeredFontFace, layer: Option<usize>) -> Self {
        Self {
            rule: face.rule.clone(),
            layer,
            media: face.media.clone(),
            state: FaceState::Unused,
        }
    }
}

impl Engine {
    /// Register the faces that apply now and unregister those that don't any
    /// more. Styles are computed again only if something changed.
    pub(crate) fn sync_font_faces(&mut self) -> Result<(), EngineError> {
        if self
            .rule_set
            .sheets
            .iter()
            .all(|sheet| sheet.font_faces.is_empty())
        {
            return Ok(());
        }
        let media = self.media_values();
        let collection = Arc::clone(self.document.font_collection());
        let loader = self.font_file_loader.as_deref();
        let mut ranked: Vec<((usize, u32), FontFaceHandle)> = Vec::new();
        let mut problems = Vec::new();
        for (index, sheet) in self.rule_set.sheets.iter_mut().enumerate() {
            let origin = crate::rule_cascade::origin_index(sheet.origin);
            for face in &mut sheet.font_faces {
                let applies = face.media.iter().all(|list| list.matches(&media));
                match face.state {
                    FaceState::Registered(handle) if !applies => {
                        let _ = collection.unregister(handle);
                        face.state = FaceState::Unused;
                    }
                    FaceState::Unused if applies => {
                        face.state = match load(&collection, &face.rule, loader) {
                            Ok(handle) => FaceState::Registered(handle),
                            Err(problem) => {
                                problems.push(problem);
                                FaceState::Failed
                            }
                        };
                    }
                    _ => {}
                }
                if let FaceState::Registered(handle) = face.state {
                    let layer = face
                        .layer
                        .map_or(u32::MAX, |layer| self.rule_set.layer_ranks[index][layer]);
                    ranked.push(((origin, layer), handle));
                }
            }
        }
        // A stable sort keeps the order of appearance within a layer.
        ranked.sort_by_key(|(rank, _)| *rank);
        let handles: Vec<FontFaceHandle> = ranked.into_iter().map(|(_, handle)| handle).collect();
        collection.order_sheet_faces(&handles);
        self.font_face_problems.append(&mut problems);
        self.synchronize_font_collection()
    }

    /// Where the font files come from that `url()` names in the sheets read
    /// while the program runs. `loader` runs while a sheet is adopted and may
    /// not use the engine.
    pub fn set_font_file_loader(&mut self, loader: impl Fn(&str) -> Option<Vec<u8>> + 'static) {
        self.font_file_loader = Some(Box::new(loader));
    }

    /// Ask again for the font files there were no bytes for.
    pub fn retry_font_files(&mut self) -> Result<(), EngineError> {
        let sheets = self.rule_set.sheets.iter_mut();
        for face in sheets.flat_map(|sheet| &mut sheet.font_faces) {
            let names_file = |source: &FontFaceSource| matches!(source, FontFaceSource::Url(_));
            if face.state == FaceState::Failed && face.rule.sources.iter().any(names_file) {
                face.state = FaceState::Unused;
            }
        }
        self.sync_font_faces()
    }

    /// Unregister the faces of a sheet that is no longer adopted.
    pub(crate) fn release_font_faces(
        &mut self,
        faces: &[SheetFontFace],
    ) -> Result<(), EngineError> {
        for face in faces {
            if let FaceState::Registered(handle) = face.state {
                let _ = self.document.font_collection().unregister(handle);
            }
        }
        self.synchronize_font_collection()
    }

    /// The `@font-face` rules that no font could be loaded for since the last
    /// call, each as a message for the developer.
    pub fn take_font_face_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.font_face_problems)
    }
}

/// Give the faces of `to` the loaded fonts of the faces of `from` with the
/// same rule, so a sheet's new text does not load its fonts again.
pub(crate) fn move_loaded_fonts(from: &mut [SheetFontFace], to: &mut [SheetFontFace]) {
    for face in to {
        let same = from
            .iter_mut()
            .find(|old| matches!(old.state, FaceState::Registered(_)) && old.rule == face.rule);
        if let Some(old) = same {
            face.state = std::mem::replace(&mut old.state, FaceState::Unused);
        }
    }
}

/// Register the first source that is a font.
fn load(
    collection: &div_text::FontCollection,
    rule: &FontFaceRule,
    loader: Option<&FontFileLoader>,
) -> Result<FontFaceHandle, String> {
    let (descriptor, limits) = descriptor(rule);
    let mut reasons = Vec::new();
    for source in &rule.sources {
        let result = match source {
            FontFaceSource::Data(bytes) => collection.register_sheet_face(
                Arc::from(&**bytes),
                descriptor.clone(),
                limits.clone(),
            ),
            FontFaceSource::Local(name) => {
                match collection.register_local_sheet_face(name, descriptor.clone(), limits.clone())
                {
                    Some(result) => result,
                    None => {
                        reasons.push(format!("`{name}` is not installed"));
                        continue;
                    }
                }
            }
            FontFaceSource::Url(url) => match loader.and_then(|loader| loader(url)) {
                Some(bytes) => collection.register_sheet_face(
                    Arc::from(bytes),
                    descriptor.clone(),
                    limits.clone(),
                ),
                None => {
                    reasons.push(format!("`{url}` could not be loaded"));
                    continue;
                }
            },
        };
        match result {
            Ok(handle) => return Ok(handle),
            Err(error) => reasons.push(error.to_string()),
        }
    }
    Err(format!(
        "no source of the `@font-face` rule for \"{}\" could be used: {}",
        rule.family,
        reasons.join("; ")
    ))
}

fn descriptor(rule: &FontFaceRule) -> (FontFaceDescriptor, SheetFaceLimits) {
    let range = |(min, max): (f32, f32)| FontAxisRange::new(min, max);
    let mut descriptor = FontFaceDescriptor::new(rule.family.as_str());
    descriptor.style = match rule.style {
        None | Some(FontFaceStyle::Normal) => FontStyleRange::Normal,
        Some(FontFaceStyle::Italic) => FontStyleRange::Italic,
        Some(FontFaceStyle::Oblique(min, max)) => {
            FontStyleRange::Oblique(FontAxisRange::new(min, max))
        }
    };
    descriptor.unicode_ranges = rule
        .unicode_ranges
        .iter()
        .map(|&(start, end)| FontUnicodeRange { start, end })
        .collect();
    descriptor.feature_defaults = rule
        .features
        .iter()
        .map(|&(tag, value)| FontFeatureDefault { tag, value })
        .collect();
    descriptor.size_adjust = rule.size_adjust;
    descriptor.metric_overrides.ascent = rule.ascent_override;
    descriptor.metric_overrides.descent = rule.descent_override;
    descriptor.metric_overrides.line_gap = rule.line_gap_override;
    let limits = SheetFaceLimits {
        weight: rule.weight.map(range),
        stretch: rule.stretch.map(range),
        variations: rule.variations.clone(),
    };
    (descriptor, limits)
}
