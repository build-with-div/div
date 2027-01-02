//! How much an engine keeps besides its nodes, for tests that look for leaks.

use crate::Engine;

impl Engine {
    /// The number of entries in each table and queue that can outlive what it
    /// was made for, by name. With the same page shown again and again, none
    /// of them grows. For diagnostics; the names are not a stable interface.
    #[doc(hidden)]
    pub fn retained_sizes(&self) -> Vec<(&'static str, usize)> {
        let buttons = &self.scroll_buttons;
        vec![
            ("arena nodes", self.document.node_count()),
            (
                "handle slots",
                self.node_slots.len() + self.free_slots.len(),
            ),
            ("node slots", self.node_slots.len()),
            ("removed nodes", self.removed_nodes.retained()),
            ("scene identities", self.scene_registry.retained()),
            ("fragment rectangles", self.hit_map().rects.retained()),
            ("fragment transforms", self.hit_map().worlds.retained()),
            ("controls", self.controls.len()),
            ("radio groups", self.radio_associations.len()),
            ("semantics", self.semantics.len()),
            ("accessibility nodes", self.accessibility_nodes.len()),
            ("hover paths", self.hover_paths.len()),
            ("active pointers", self.active_pointers.len()),
            ("active chains", self.active_chains.len()),
            ("pointer captures", self.pointer_capture.len()),
            ("pointers", self.pointers.retained()),
            ("canvases", self.canvases.retained()),
            (
                "scroll buttons",
                buttons.bindings.len()
                    + buttons.directions.len()
                    + buttons.snap_targets.len()
                    + buttons.targeted_areas.len()
                    + buttons.pending_end_axes.len(),
            ),
            ("dialogs", self.top_layer.dialogs.len()),
            ("top layer", self.top_layer.elements.len()),
            ("popovers", self.popovers.retained()),
            ("leaving elements", self.top_layer_exits.len()),
            ("anchored boxes", self.anchors.retained()),
            ("canvas focus places", self.canvas_focus_places.len()),
            ("announcements", self.announcements.retained()),
            ("backdrops", self.backdrops.retained()),
            ("generated boxes", self.generated.retained()),
            ("image fallbacks", self.image_fallbacks.retained()),
            ("image resources", self.document.image_resource_count()),
            ("video frames", self.document.video_frame_count()),
            ("image URLs", self.css_images.retained()),
            ("image playback", self.image_playback.retained()),
            ("animations", self.animations.len()),
            ("scroll animations", self.scroll_animations.len()),
            ("animation events", self.animation_events.len()),
            (
                "element effects",
                self.css_animations.retained()
                    + self.slots.iter().filter(|slot| slot.unrendered).count(),
            ),
            ("scroll notifications", self.scroll_notifications.retained()),
            ("style sheets", self.rule_set.sheets.len()),
            ("pending restyles", self.rule_set.pending_count()),
            ("crossed elements", self.state_restyle.retained()),
            ("font problems", self.font_face_problems.len()),
        ]
    }
}
