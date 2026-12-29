//! The static reference is a DOM dump loaded in a new tab. It retains
//! attributes, but neither a focused element nor the scripts that opened
//! the popup. State pictures and traces use their own input sequences.

use div::prelude::HeadlessApp;

pub(super) fn settle(app: &HeadlessApp, id: &str) -> Result<f64, Box<dyn std::error::Error>> {
    let time = super::settle_popup(app, id)?;
    if !id.starts_with("popup-") {
        return Ok(time);
    }
    let document = app.document();
    let Some(element) = document.focused_element()? else {
        return Ok(time);
    };
    element.blur()?;
    document.update_all()?;
    // Let focus transitions finish, as for the opening animation.
    let mut next = time;
    while next < time + 1000.0 {
        document.begin_frame(next)?;
        next += 16.0;
    }
    if document.focused_element()?.is_some() {
        return Err(format!("{id} retained focus on the static page").into());
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mount_fixture, popup_fixture_ids, settle_popup, trace::slotted};

    #[test]
    fn static_pages_keep_the_open_panels_without_focus() {
        let mut checked = 0;
        for id in popup_fixture_ids()
            .into_iter()
            .filter(|id| id.ends_with("-open-light"))
        {
            let app = mount_fixture(&id, 800.0, 600.0, 1.0).unwrap();
            let time = settle(&app, &id).unwrap();
            let document = app.document();
            document.begin_frame(time).unwrap();
            assert!(document.focused_element().unwrap().is_none(), "{id}");
            let parts = slotted(document, true).unwrap();
            assert!(
                parts.iter().any(|(name, element)| {
                    name.ends_with("-content#0")
                        && element
                            .bounding_rect()
                            .unwrap()
                            .is_some_and(|rect| rect.width > 0.0 && rect.height > 0.0)
                }),
                "{id} lost its panel"
            );
            checked += 1;
        }
        assert_eq!(checked, 10);
    }

    #[test]
    fn live_pictures_still_start_with_opening_focus() {
        for id in [
            "popup-dialog-open-light",
            "popup-alert-dialog-open-light",
            "popup-sheet-open-light",
            "popup-select-open-light",
        ] {
            let app = mount_fixture(id, 800.0, 600.0, 1.0).unwrap();
            settle_popup(&app, id).unwrap();
            assert!(app.document().focused_element().unwrap().is_some(), "{id}");
        }
    }
}
