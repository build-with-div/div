---
title: Is Div for me?
description: What Div gives you, where the first alpha stands, how it differs from other Rust UI frameworks, and answers to common questions.
---

Div is for building desktop apps in Rust with the CSS you already know. You write
elements with HTML's names, style them with real style sheets, and ship one native
program: no browser inside, no JavaScript.

## What you get

- **Your CSS skills, put to use.** Flexbox and grid, custom properties, media and
  container queries, layers, transitions, keyframes and scroll animations. A style
  sheet is a normal `.css` file, and a mistake in it stops the build and names the
  line.
- **Designs that come out as drawn.** Div is checked against Chrome, pixel by pixel
  and without tolerance: 26,630 of 27,932 pictures of web test pages are identical.
- **A finished look on day one.** Buttons, forms, dialogs, menus, tables, toasts, a
  command palette and more: 46 components after the designs of shadcn/ui, light and
  dark, and yours to restyle.
- **Code that feels familiar.** Components, props, signals and a `view!` macro that
  reads like JSX, checked by the Rust compiler.
- **A real desktop app.** Several windows, menus, file dialogs, a tray icon,
  notifications, drag and drop, the clipboard, printing to PDF, HTTP and WebSockets.
- **Room to draw.** SVG, a 2D canvas, video frames and smooth animations in the same
  page as your interface.
- **One file to ship.** A small app is a single program of about 24 MB.
- **Tests that use your app like a person.** They find a button by its name, click it
  and type, with no window needed.

## Where it is today

This is the first alpha, made to be tried and to hear what you think.

- The alpha targets Windows and Linux on x64 and ARM64, and macOS on Apple
  Silicon. Automated tests run on a Mac. Desktop integration is still in testing.
- **API:** it will still change between alphas, so a product that ships this month
  should wait for a later version.

The [ARM64 checks](https://github.com/build-with-div/div/blob/main/docs/CI.md#arm64)
include Windows 11 on ARM and Linux ARM64 with glibc. Linux uses X11.
On a Wayland desktop it needs XWayland. All eleven demos opened and
closed through XWayland on Linux ARM64.

## How it differs from other Rust UI frameworks

What each project says about itself, looked up on 29 December 2026 in the pages
linked here. All of these projects change quickly.

| | Runs on | Licence | How you write the interface |
| --- | --- | --- | --- |
| **Div** 0.1.0-alpha.1 | Windows, Linux and experimental macOS on Apple Silicon | Apache-2.0 | `view!` in Rust with HTML's names, and CSS style sheets |
| [zgui](https://github.com/zortax/zgui) 0.1.0 | Windows, macOS, Linux (Wayland and X11), browser | Apache-2.0 | `view!` in Rust with its own small set of elements, and CSS |
| [Blitz](https://github.com/DioxusLabs/blitz) 0.3 beta, with Dioxus Native | Windows, macOS, Linux, Android | MIT or Apache-2.0 | HTML and CSS; with Dioxus as `rsx!` in Rust |
| [GPUI](https://github.com/zed-industries/gpui) 0.3.0 | macOS, Windows, Linux, FreeBSD, browser; iOS as an experiment | Apache-2.0 | Elements in Rust, styled by [method calls](https://gpui.rs/docs/concepts/views-elements/) |
| [egui](https://github.com/emilk/egui) 0.38.1 | Windows, macOS, Linux, Android, browser; inside game engines | MIT or Apache-2.0 | Rust calls that describe the interface anew for each frame (immediate mode) |
| [iced](https://github.com/iced-rs/iced) 0.14.0 | Windows, macOS, Linux, browser | MIT | State, messages and a view function in Rust, after Elm |
| [Slint](https://slint.dev/) 1.19.1 | [Windows, macOS, Linux](https://slint.dev/desktop), [Android](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/android/), [iOS](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/ios/), [browser](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/), embedded devices | [GPLv3, royalty-free or paid](https://slint.dev/pricing) | Its own language, with the logic in Rust, C++, JavaScript or Python |

| | Screen readers | Text input |
| --- | --- | --- |
| **Div** | Through UI Automation and AT-SPI, with roles, names and states from the tags and `aria-*`, as on the web. | Fields and formatted text with selection, undo and input methods. |
| **zgui** | Through AccessKit. In the browser on request, as [elements of the page](https://github.com/zortax/zgui/blob/main/docs/guide/web.md#accessibility). | Fields with [selection, undo and composition](https://github.com/zortax/zgui/blob/main/docs/guide/browser.md) for input methods. |
| **Blitz** | A basic tree through AccessKit, which its authors say [needs a lot of work](https://github.com/DioxusLabs/blitz/issues/262). | HTML form fields, with [input methods](https://github.com/DioxusLabs/blitz/pull/1694). |
| **GPUI** | Through AccessKit on [macOS, Windows and Linux](https://gpui.rs/docs/app/accessibility/). You give each control its role and name. | [Input methods](https://gpui.rs/) of the system. A text field is [an example](https://gpui.rs/docs/examples/) to build on; libraries such as [GPUI Kit](https://github.com/longbridge/gpui-kit) have editors. |
| **egui** | Through AccessKit, [on by default](https://github.com/emilk/egui/blob/main/docs/accessibility.md) in native apps made with eframe. In the browser an experimental reader of its own. | Fields of one or more lines with undo and [input methods](https://github.com/emilk/egui/blob/main/CHANGELOG.md). |
| **iced** | Not yet: the [request](https://github.com/iced-rs/iced/issues/552) of 2020 is open. | A field and an editor, with [input methods](https://github.com/iced-rs/iced/blob/master/CHANGELOG.md) since 0.14. |
| **Slint** | Yes, through [`accessible-` properties](https://docs.slint.dev/latest/docs/slint/reference/common/#accessibility-properties); [not in the browser](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/). | [Fields and editors](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/views/textedit/), with [hints for the input method](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/textinput/). |

Blitz and zgui are the closest relatives: both have real CSS and no browser, and
both use Stylo, the style engine of Firefox. Div has a style engine of its own and
puts the match with Chrome first: whole pages, pixel by pixel, with the results
published. That is what lets you carry over a design from the web and trust it.

Is something here wrong or out of date?
[Tell us](https://github.com/build-with-div/div/issues), and we correct it.

## Questions

### Why one more Rust UI framework?

Because of CSS. It is the language most interfaces are designed and built in today,
and none of that skill should be lost when an app is written in Rust. Div brings the
web's way of building interfaces to native programs, and checks its drawing against
Chrome so that you can rely on it.

### Is it a browser? Can I run my React app in it?

It is not a browser: there is no JavaScript, and Div opens no web pages. You write
the interface in Rust, with elements that have HTML's names. The
[guide for React and shadcn/ui](https://github.com/build-with-div/div/blob/main/site/src/content/docs/docs/guides/shadcn.mdx)
shows how a page moves over, piece by piece.

### What does "checked against Chrome" mean?

The same page is drawn by Div and by Chrome 147, and every pixel is compared at four
display scales. On 29 December 2026, 22,931 of 23,728 pictures of 5,932 CSS pages
were identical, and 3,699 of 4,204 for CSS grid
([record](https://github.com/build-with-div/div/blob/main/docs/progress/2026-12-29-comparison.md)).
The pages come from the web's own tests.
[Status](https://github.com/build-with-div/div/blob/main/docs/status.md#measured-against-chrome)
has every number, also those of the components.

### How much of HTML and CSS is there?

The [feature list](https://github.com/build-with-div/div/blob/main/site/src/data/features.mjs)
gives a state for each of 1,585 features. On 29 December 2026, 1,209 of them work and
128 more work partly.

### Which components are there?

Buttons, forms, dialogs, menus, tables, toasts, a command palette and more, after the
designs of shadcn/ui. A date picker, a calendar, a drawer and a data table are still to
come. The components gallery among the
[demos](https://github.com/build-with-div/div/blob/main/docs/demos.md) shows them all.

### Does it work with a screen reader and the keyboard?

Yes. Names, roles and states come from the tags and `aria-*` attributes, as on the web,
and reach the screen reader through the system's own interface. Tab, the arrow keys,
Enter and Escape work as in Chrome.
[Accessibility](https://github.com/build-with-div/div/blob/main/site/src/content/docs/docs/services/accessibility.mdx)
says what is tested.

### Can I type Chinese, Japanese or Korean? What about right-to-left text?

Yes. Fields and editable text work with the system's input methods. Arabic, Hebrew,
mixed directions and vertical text are laid out, and text on the page can be selected
and copied.

### Is it drawn by the graphics card?

Yes. Div draws with Skia, the graphics library of Chrome, on the graphics card, and
changes to the processor by itself where there is none, such as in a virtual machine.

### Does it look like a Windows or a GNOME app?

It looks the way your CSS says. Windows, file dialogs and notifications are the
system's own.

### Which licence is it, and whose code is in it?

Apache-2.0. Parts of the layout, style, text and drawing code are ported from Chromium
and other projects under their own permissive licences.
[NOTICE](https://github.com/build-with-div/div/blob/main/NOTICE) names every ported
file, and `div build` puts the notices next to your app.

### How do I install Div?

The [install page](/downloads/) shows the release status and Cargo command.
Cargo builds `div-cli` locally. The `div` command creates a project with
the matching `divui` version. For development before publication, use
the [checkout instructions](https://github.com/build-with-div/div#start-an-app).

### How do I try the demos?

The [demo gallery](/demos/) links to the Rust source for each example.
Follow the [build instructions](https://github.com/build-with-div/div/blob/main/docs/demos.md#how-to-start-one)
to run a demo on Windows or Linux.

### Can I use it from C or C++?

Yes. The [C interface](https://github.com/build-with-div/div/blob/main/crates/div-ffi/README.md)
has examples in both languages. The native ARM64 tests open windows and
check input on Windows and Linux. On Linux they also check focus under
an X11 window manager. You can
[build the SDK](https://github.com/build-with-div/div/blob/main/docs/v02/packaging.md)
from the repository.

### Can I help? How do I report a fault?

Yes, please. There are [forms](https://github.com/build-with-div/div/issues/new/choose)
for faults, for differences from Chrome and for missing features. Pull requests need a
list of their sources, because of the
[licence rules](https://github.com/build-with-div/div/blob/main/LICENSING.md). For a
security problem, read
[SECURITY.md](https://github.com/build-with-div/div/blob/main/SECURITY.md) first.
