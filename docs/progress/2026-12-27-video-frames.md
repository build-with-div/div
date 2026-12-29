# 27 December 2026: `<video>` shows frames from the application

RFC 0023 is built. An application pushes RGBA frames to a `VideoSource` from any thread; `<video src={&source}>` shows the
newest one in the window's next frame. Box, `object-fit`, `poster`, attributes, events, `requestVideoFrameCallback` and
`drawImage(video)` are the web's. Guide: `examples/guides/video.rs`; application: `examples/rust/video-frames`.

- **Evidence:** `tests/fidelity/fixtures/video-frames-v1`, made by `tools/qualification/capture_video_frames_oracle.py` with
  the pinned Linux Chrome (147.0.7727.50, sha256 `0ba87684...6f08848`) in `unshare --user --map-root-user --net` with only
  loopback. The page feeds raw frames with `MediaStreamTrackGenerator`, so no decoder is part of it. Every part ran twice and
  was identical.
- **Tests:** `video_element`, `video_oracle`, `guides` and `element_pages` of `divui`, `--lib video` of `divui`, `div-dom` and
  `div-paint`, and `video-frames`.
- **28 December:** a picture past its box is cut where `overflow` and `overflow-clip-margin` say, on one axis or both, for
  frames and posters (scenes `clip`, `margins` and `edges`), and so for every `<img>`, whose margin was ignored. A press on a `<video>`
  leaves the selected text alone, as on an image (`press`).
- **Changed for every `<video>`:** without a source it is 300 by 150 and no longer 0 high, its `width` and `height`
  attributes count, and `object-fit` is `contain` without the browser's style sheet too.

Named gaps:

- **Pixels** (`GAPS` in `video_oracle.rs`): single filter steps at 1.5x and 2x, soft pixels of rounded clips, `opacity` on the
  element (2 levels, and Chrome fades the last half texel), rotated and scaled frames, a frame between two pixels with `contain: paint`, and rounded clips with an
  `overflow-clip-margin` at 1.25x and 1.5x. A `<canvas>` still ignores `overflow-clip-margin`. A poster differs as every `<img>` with
  `object-fit: cover` does at 1.25x and 1.5x. Owner: paint.
- **Flex:** a stretched item with a natural ratio shrinks below the width its height gives it; in Chrome neither a `<video>`
  nor an `<img>` does (`BOX_GAPS`). Owner: layout.
- **Events:** Chrome fires `resize` twice for the first frame of a stream; Div fires it once. `ended` follows a file in Chrome,
  because Chrome does not end a stream of generated frames.
- **Minimized windows:** the events come there too, `ended` as well, because the HTML Standard ends playback by the position in
  the media. This follows the standard's text and was not recorded in Chrome.
- **Missing:** YUV frames, frames in graphics memory, `<source>`, `play()`, `pause()`, seeking, volume and duration, working
  `controls`, fullscreen and picture-in-picture. No speed was measured.
