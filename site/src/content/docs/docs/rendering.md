---
title: Rendering
description: How Div draws your views, and how it is checked against a browser.
---

Div has its own layout and paint engine, written in Rust and drawing
with Skia. It follows the same CSS rules a browser does, so that a view
styled with CSS looks the way it would on the web, without a browser in the
app. Where it does not yet, the differences are listed below. The processor does
the drawing; OpenGL only puts the finished picture on the screen.

## How it is checked

Chromium is the reference. The test suites render the same page twice, once
in a pinned build of Chromium and once in Div, and compare the two
images pixel by pixel, with no tolerance. The
[last comparison](https://github.com/build-with-div/div/blob/main/docs/progress/2026-12-29-comparison.md),
of 29 December 2026, found 22,931 of 23,728 pictures equal, and 3,699 of 4,204 for
CSS grid. It does not only go forward: 48 pictures of the first group were equal
on 10 December and are not now. The suites are drawn from the Web
Platform Tests (block layout, flexbox, grid, positioning, backgrounds,
overflow, fragmentation and more) and from shadcn/ui's components rendered
both ways.

The home page shows one of these pairs: the card from the code example,
drawn by Chromium from HTML and by Div from Rust.

## A finished Skia

Pixels depend on how Skia is compiled, so Div fixes its options. Where a finished
Skia fits your system, a new project installs one that was compiled on GitHub's
machines with these options, and `div` checks its SHA-256 first. There is one for each system, for debug and
release builds alike: Skia is compiled at the optimization level Chromium uses,
`-O2`, whatever level your project has, and so is a Skia that
[you compile yourself](/docs/getting-started/#compiling-skia-yourself). What can
differ there is the compiler: another version of clang may round a color or an
edge differently. We have not measured how often that happens.

## Where it still differs

- **Components.** Nine simple ones at rest match shadcn/ui in 251 of 336 pictures,
  components in use in 654 of 920, and ten with a popup in 72 of 160. All 72 show
  the popup closed; no open one matches yet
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
