# RFC 0023: Video is left to the app; Div takes the frames

**Status:** The division of work was decided by the project owner on
26 December 2026. The API below is a sketch: its names are settled when it is
built, after `v0.2.0-alpha.1`.

## Problem

Playing video needs decoders, sound output, seeking, and picture and sound in
step. The usual libraries for this, such as GStreamer and FFmpeg, are under the
LGPL or GPL, which this repository's licence rule excludes, and common formats
such as H.264 are covered by patents. Div can't carry that for every app.

Native Rust UI libraries solve it outside the library. For iced there is
[iced_video_player](https://github.com/jazzfool/iced_video_player), for GPUI
[gpui-video-player](https://lib.rs/crates/gpui-video-player). Both are separate
crates built on GStreamer that hand decoded frames to the UI library.

## Proposal

**Div does:** the box of a `<video>` element. It takes its natural size from
the frames, follows `object-fit` and `object-position`, is clipped by
`border-radius` like an image, shows a `poster` until the first frame, and is
redrawn when a new frame arrives.

**The app, or an add-on crate, does:** reading and decoding, sound, timing,
seeking and the buttons. It chooses its decoder, and carries that decoder's
licence and patent duties.

```rust
// A sketch. `frames` comes from the app's decoder, on any thread.
let video = VideoSource::new();
view! { <video source=video.clone() poster="cover.png"></video> }

video.push(VideoFrame::rgba(width, height, pixels)?);
```

- First version: frames as RGBA pixels in memory. Only the newest frame is
  kept, so a slow window drops frames and never falls behind.
- Later: YUV frames, and frames that stay in graphics memory, for large videos.
- `<audio>` stays without a player for the same reasons.

**The rule for this repository:** no crate, example, test or tool here depends
on a media decoder whose licence is outside the allowlist, also not as an
optional feature. CI reads the licence of every locked crate
(`tools/licensing/check_dependency_licences.py`). An add-on built on such a library lives in a repository of its
own, under its own name and licence notices. Our example makes its frames in
code.

Until then an app can decode a video itself and draw the frames on a
`<canvas>` with `put_image_data`. This has not been tried with real video.

## Affected tracks

- Engine and framework: the element, its natural size, and frames from another
  thread.
- Canvas: `draw_image` accepts a video element, as in browsers.
- Website: the page on embedded elements.

## Migration

One pull request after `v0.2.0-alpha.1`, with a frame test against Chrome for
the box, `object-fit`, `poster` and clipping. The placeholder panel stays for a
`<video>` that never gets a source.
