//! Frame upload, image scaling and SVG coverage in one recording.
use div::prelude::*;
use div::video::{VideoFrame, VideoSource};
use div::Image;

fn checked_image() -> Image {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let mut pixels = Vec::new();
        for i in 0..64 {
            pixels.extend_from_slice(if (i / 8 + i % 8) % 2 == 0 {
                &[255, 90, 20, 180]
            } else {
                &[20, 50, 150, 255]
            });
        }
        writer.write_image_data(&pixels).unwrap();
    }
    Image::from_bytes(bytes).unwrap()
}

#[test]
fn picture_media() {
    div::drawing_bench::run("media", (400., 160.), |app| {
        let source = VideoSource::new();
        let video = source.clone();
        let image = checked_image();
        app.mount(move || {
            view! {
                <div style="display:flex;gap:12px;padding:8px;background:#dbeaf4">
                    <video src={video} width="128" height="96"></video>
                    <img src={image} width="96" height="96" />
                    <svg width="96" height="96" viewBox="0 0 48 48">
                        <circle cx="24" cy="24" r="22" fill="#03715c" />
                        <path d="M7 25L19 37L41 13" stroke="white" stroke-width="4" fill="none" />
                    </svg>
                </div>
            }
        })
        .unwrap();
        move |_: &div::Document, i: u32| {
            let mut pixels = Vec::with_capacity(64 * 48 * 4);
            for y in 0..48 {
                for x in 0..64 {
                    let r = if (x + i) % 32 < 16 { 235 } else { 28 };
                    pixels.extend_from_slice(&[r, 5 * y, 80, 255]);
                }
            }
            source.push(VideoFrame::rgba(64, 48, &pixels).unwrap());
        }
    });
}
