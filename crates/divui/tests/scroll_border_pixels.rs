//! Chrome 147, mobile-375x667@2, css_flexbox/flexbox-min-{height,width}-auto-
//! {003,004} and their reference pages. The middle border crosses a tile.
//! The hashes cover RGB in row order, excluding only the inner rectangle.

#![cfg(feature = "testing")]

use div::{
    testing::sha256_hex, Document, Element, EngineOptions, RasterConfiguration, ViewportMetrics,
};

fn child(doc: &Document, parent: &Element, style: &str) -> Element {
    let element = Element::create(doc, "div").unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn check(vertical: bool, axis: &str, flex: bool) {
    let doc = Document::with_options(
        ViewportMetrics::from_logical_size(375., 667., 2.).unwrap(),
        EngineOptions {
            raster_configuration: RasterConfiguration::chromium_linux_lcd(),
        },
    )
    .unwrap();
    doc.body()
        .set_attribute("style", "margin:0;background:white")
        .unwrap();
    let (w, h, content, layout, ordinary, crossing) = if vertical {
        (
            88,
            60,
            "width:40px;height:80px",
            "flex-direction:column",
            "c1a73ac9de5f820f89c492c3d0ec1f804349d93e512da4c7bdf134428b981ae6",
            "27660ccdcd4c1995cdece07a449a464ac457618ef21c148c17604623be1cba68",
        )
    } else {
        (
            60,
            88,
            "width:80px;height:40px",
            "flex-direction:row",
            "4bf3ce05999d040e710eabda2166bf8b832fe7e014901aee8d4d11f3a1c40b72",
            "e5b41658c128007ddd8095f80e56eebfa1a1f2183b5ef5d76ecc099787e205c5",
        )
    };
    let boxes = [(132, "hidden"), (224, "scroll"), (316, "auto")];
    let origin = |at| if vertical { (at, 40) } else { (40, at) };
    for (at, overflow) in boxes {
        let (x, y) = origin(at);
        let display = if flex { "flex" } else { "block" };
        let wrapper = child(
            &doc,
            &doc.body(),
            &format!(
                "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;display:{display};{layout}",
                x / 2, y / 2, w / 2, h / 2
            ),
        );
        let size = if flex {
            ""
        } else {
            "box-sizing:border-box;width:100%;height:100%"
        };
        let port = child(
            &doc,
            &wrapper,
            &format!("border:2px dotted purple;overflow-{axis}:{overflow};{size}"),
        );
        child(&doc, &port, &format!("background:gray;{content}"));
    }
    let frame = doc.render_to_bitmap().unwrap();
    for (at, overflow) in boxes {
        let (left, top) = origin(at);
        let mut border = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if (4..w - 4).contains(&x) && (4..h - 4).contains(&y) {
                    continue;
                }
                let i = (top + y) * frame.stride() + (left + x) * 4;
                border.extend_from_slice(&frame.pixels()[i..i + 3]);
            }
        }
        let case = format!("{w}x{h} overflow-{axis}:{overflow} flex={flex}");
        assert_eq!(&border[..6], &[185, 114, 185, 130, 6, 130], "{case}");
        assert_eq!(
            sha256_hex(&border),
            if at == 224 { crossing } else { ordinary },
            "{case}"
        );
    }
}

#[test]
fn scroll_contents_leave_the_dotted_frame_on_the_page() {
    for flex in [false, true] {
        for vertical in [true, false] {
            for axis in ["y", "x"] {
                check(vertical, axis, flex);
            }
        }
    }
}
