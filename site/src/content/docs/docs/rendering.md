---
title: Rendering
description: How Div draws your views, and how it is checked against a browser.
---

Div has its own layout and paint engine, written in Rust and drawing
with Skia. It follows the same CSS rules a browser does, so that a view
styled with CSS looks the way it would on the web, without a browser in the
app. Where it does not yet, the differences are listed below.

## Window drawing

`Auto` shows the first picture with a software copy. What this section says of
Vulkan is true of Metal on macOS, unless it names a system.
Div measures how long the processor spends drawing each window after that.
A hover, a blinking caret or a small spinner usually costs so little that
the app can keep its small memory footprint. Scrolling a long page on a
high-resolution display can start Vulkan on the first expensive repaint.

Div starts preparing Vulkan in the background if drawing at least a quarter
of the window takes over 8 ms. It also starts when repaints that go on for
at least 0.4 seconds, four or more of them within a quarter second, take
25 ms together in that quarter second. Each must take at
least 1 ms and cover at least 1% of the window to count. A menu that fades
in is over sooner, and does not start it. These times exclude
layout, recording and copying the picture to the display. A hidden or
minimized window pauses drawing and cancels setup.
During setup, Div paces software animation using the display's refresh rate.
Once the device is ready, Div switches in the middle of the next work of
that kind, so that the window drawn anew goes unnoticed. Creating the
window's swapchain can delay that frame. Div releases the software buffers
after Vulkan presents. An idle window stops drawing and keeps its device
until the window closes. In Windows tests, releasing the device returned
only a small part of the memory used by the driver.

The card must support Vulkan 1.1 and presentation to the window.
On Windows, Div first tries the card driving the current monitor when it
can identify that card.
Otherwise it prefers integrated graphics to save power. Moving a window
to another monitor on Windows triggers a new check. Compatible windows
share a device.
Div uses the processor if startup fails or only software drivers are
available. If the device is lost, Div tries once per window to replace it
and redraw the same frame. If replacement fails or the device is lost
again, the window switches to the processor. A line on standard error
reports the choice.

Use `.backend(BackendPreference::Software)` to keep a window on the processor.
`Vulkan`, `VulkanHighPerformance` and, on macOS, `Metal` start preparation immediately after the
first software picture, even for a still window. `VulkanHighPerformance`
tries a discrete card first. Both retain the processor fallback.
Only `OpenGl` asks OpenGL to display processor-drawn frames.
For troubleshooting, set `DIV_RENDERER` before starting the app. It overrides
the app setting.

| Value | Window drawing |
| --- | --- |
| `processor` | Processor only |
| `vulkan` | Windows and Linux: try Vulkan in the default order |
| `vulkan-high-performance` | Windows and Linux: try Vulkan, preferring discrete graphics |
| `metal` | macOS: try Metal |

Native popup windows currently use the processor. Headless rendering,
`DIV_RENDER_PNG`, `TestApp`, printing and browser comparisons also stay on
the processor. Text smoothing, controls and curved edges can look different
on Vulkan and Metal. The browser comparison numbers below cover processor drawing.

## How it is checked

Chromium is the reference. The test suites render the same page twice, once
in a pinned build of Chromium and once in Div, and compare the two
images pixel by pixel, with no tolerance. The [results](/features/#chrome)
cover the Web Platform Tests for layout, backgrounds, overflow, fragmentation,
HTML dialogs and more. The [January comparison](https://github.com/build-with-div/div/blob/main/docs/progress/2027-01-01-chrome-comparison.md)
used Linux x64 and four display scales. It still found differences in nested
columns and rounded borders. The separate component tests compare Div
with shadcn/ui in Chrome.

The home page shows one of these pairs: the card from the code example,
drawn by Chromium from HTML and by Div from Rust.

## A finished Skia

Pixels depend on how Skia is compiled, so Div fixes its options. When a
[download](/downloads/) fits your system, `div` can fetch it from a versioned
GitHub Release. It verifies the SHA-256 digest against the value packaged
with the CLI before using the library.

Debug and release builds use the same library. Both this library and a
[local build](/docs/getting-started/#compiling-skia-yourself) use Chromium's
optimization level, `-O2`. A different version of Clang may round a color or
an edge differently. We have not measured how often that happens.

## Where it still differs

- **Components.** Nine simple ones at rest match shadcn/ui in 251 of 336 pictures,
  components in use in 660 of 920, and ten with a popup in 97 of 160.
  Of those 97 matches, 72 show the popup closed and 25 show it open
  ([details](https://github.com/build-with-div/div/blob/main/docs/status.md#measured-against-chrome)).
- **Display scale.** At 1.25x and 1.5x many more test pages differ from Chrome
  than at 1x.
- **Text.** The fonts and the shaping are the browser's, but some pages
  differ in the smoothing of glyph edges.
- **Features that are not there.** Text does not follow `shape-outside`, for
  example. The [features page](/features/) lists what works and what does not,
  and each [element's page](/elements/) says what differs.

[What is measured](/reference/support/) counts the comparisons for each CSS
area and property, and how many are exact. The records behind them are in the
repository under
[`docs/progress`](https://github.com/build-with-div/div/tree/main/docs/progress).
