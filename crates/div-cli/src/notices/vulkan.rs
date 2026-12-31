//! The allocator and headers have no separate library in the Skia build.
use super::{Component, Text};

pub(super) fn append(components: &mut [Component], registry: bool) {
    // The normal Cargo package walk already collects both licences of ash.
    if components.iter().any(|item| item.name == "ash") {
        if let Some(skia) = components.iter_mut().find(|item| item.name == "Skia") {
            skia.texts.push(Text {
                file: "LICENSE-vulkan".into(),
                body: if registry {
                    include_str!("../licences/skia/LICENSE-vulkan-0.97.2")
                } else {
                    include_str!("../licences/skia/LICENSE-vulkan")
                }
                .into(),
            });
        }
    }
}

#[test]
fn static_skia_gets_the_allocator_and_header_notices_with_ash() {
    let mut components = vec![Component {
        name: "Skia".into(),
        ..Default::default()
    }];
    append(&mut components, false);
    assert!(components[0].texts.is_empty());
    components.push(Component {
        name: "ash".into(),
        ..Default::default()
    });
    append(&mut components, false);
    let text = &components[0].texts[0].body;
    for part in [
        "Vulkan Memory Allocator",
        "Advanced Micro Devices",
        "Permission is hereby granted",
        "Khronos",
        "VK_HEADER_VERSION 313",
        "Google Inc.",
        "Apache License",
    ] {
        assert!(text.contains(part), "missing {part}");
    }
    components[0].texts.clear();
    append(&mut components, true);
    let text = &components[0].texts[0].body;
    assert!(text.contains("VK_HEADER_VERSION 347"));
    assert!(!text.contains("VK_HEADER_VERSION 313"));
}
