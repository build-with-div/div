---
title: Is Div for me?
description: When to take Div and when not, how it differs from other Rust UI frameworks, and short answers to common questions.
---

Div is a UI framework for desktop apps in Rust. You write elements with HTML's
names in Rust and style them with CSS. There is no HTML file, no JavaScript and
no browser in your app. Div is a first alpha: something to try, not yet something
to depend on.

## Take Div when

- you know CSS and want to use it in a Rust desktop app: style sheets, flexbox,
  grid, media queries, animations;
- you have a design made for the web and want to carry it over and check the
  result against Chrome;
- your app is made of forms, lists, menus, dialogs and text;
- you want tests that click and type without a window, and compare pictures;
- Windows and Linux on a 64-bit x86 PC are enough.

## Take something else when

- you ship a product now: the API changes from one alpha to the next;
- you need macOS, ARM, a phone or the browser;
- your users need a screen reader: the parts are there and tested, but nobody has
  recorded a session with a real one;
- you draw very large scenes that move all the time: Div paints with the
  processor, not with the graphics card;
- you show long lists of styled components: they are slow today;
- you don't care for CSS.

## How it differs from other Rust frameworks

What each project says about itself, looked up on 29 December 2026 in the pages
linked here. We did not try these points out ourselves, and all of these projects
change quickly.

| | Runs on | Licence | How you write the interface |
| --- | --- | --- | --- |
| **Div** 0.1.0-alpha.1 | Windows, Linux (X11; on Wayland through XWayland) | Apache-2.0 | `view!` in Rust with HTML's names, and CSS style sheets |
| [zgui](https://github.com/zortax/zgui) 0.1.0 | Windows, macOS, Linux (Wayland and X11), browser | Apache-2.0 | `view!` in Rust with its own small set of elements, and CSS |
| [Blitz](https://github.com/DioxusLabs/blitz) 0.3 beta, with Dioxus Native | Windows, macOS, Linux, Android | MIT or Apache-2.0 | HTML and CSS; with Dioxus as `rsx!` in Rust |
| [GPUI](https://github.com/zed-industries/gpui) 0.3.0 | macOS, Windows, Linux, FreeBSD, browser; iOS as an experiment | Apache-2.0 | Elements in Rust, styled by [method calls](https://gpui.rs/docs/concepts/views-elements/) |
| [egui](https://github.com/emilk/egui) 0.38.1 | Windows, macOS, Linux, Android, browser; inside game engines | MIT or Apache-2.0 | Rust calls that describe the interface anew for each frame (immediate mode) |
| [iced](https://github.com/iced-rs/iced) 0.14.0 | Windows, macOS, Linux, browser | MIT | State, messages and a view function in Rust, after Elm |
| [Slint](https://slint.dev/) 1.19.1 | [Windows, macOS, Linux](https://slint.dev/desktop), [Android](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/android/), [iOS](https://docs.slint.dev/latest/docs/slint/guide/platforms/mobile/ios/), [browser](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/), embedded devices | [GPLv3, royalty-free or paid](https://slint.dev/pricing) | Its own language, with the logic in Rust, C++, JavaScript or Python |

| | Screen readers | Text input |
| --- | --- | --- |
| **Div** | Roles, names and states from the tags and `aria-*`, through UI Automation and AT-SPI. Tested, but not with a real screen reader. | Fields and formatted text with selection, undo and input methods. Input methods were tested with simulated input only. No right-click menu in fields yet. |
| **zgui** | Through AccessKit. In the browser on request, as [elements of the page](https://github.com/zortax/zgui/blob/main/docs/guide/web.md#accessibility). | Fields with [selection, undo and composition](https://github.com/zortax/zgui/blob/main/docs/guide/browser.md) for input methods. |
| **Blitz** | A basic tree through AccessKit, which its authors say [needs a lot of work](https://github.com/DioxusLabs/blitz/issues/262). | HTML form fields, with [input methods](https://github.com/DioxusLabs/blitz/pull/1694). |
| **GPUI** | Through AccessKit on [macOS, Windows and Linux](https://gpui.rs/docs/app/accessibility/). You give each control its role and name. | [Input methods](https://gpui.rs/) of the system. A text field is [an example](https://gpui.rs/docs/examples/) to build on; libraries such as [GPUI Kit](https://github.com/longbridge/gpui-kit) have editors. |
| **egui** | Through AccessKit, [on by default](https://github.com/emilk/egui/blob/main/docs/accessibility.md) in native apps made with eframe. In the browser an experimental reader of its own. | Fields of one or more lines with undo and [input methods](https://github.com/emilk/egui/blob/main/CHANGELOG.md). |
| **iced** | Not yet: the [request](https://github.com/iced-rs/iced/issues/552) of 2020 is open. | A field and an editor, with [input methods](https://github.com/iced-rs/iced/blob/master/CHANGELOG.md) since 0.14. |
| **Slint** | Yes, through [`accessible-` properties](https://docs.slint.dev/latest/docs/slint/reference/common/#accessibility-properties); [not in the browser](https://docs.slint.dev/latest/docs/slint/guide/platforms/web/). | [Fields and editors](https://docs.slint.dev/latest/docs/slint/reference/std-widgets/views/textedit/), with [hints for the input method](https://docs.slint.dev/latest/docs/slint/reference/keyboard-input/textinput/). |

The closest relatives are Blitz and zgui: both have real CSS and no browser. Both
use Stylo, the style engine of Firefox, and can draw with the graphics card. Blitz
shows HTML; matching the web is not a goal of zgui. Div has its own style engine,
paints with the processor, and puts the match with Chrome first: whole pages, pixel
by pixel, without tolerance, with the results published. GPUI proves itself in
[Zed](https://zed.dev/), a large app in daily use. Div has no app of that size.

Is something here wrong or out of date?
[Tell us](https://github.com/build-with-div/div/issues), and we correct it.

## Questions

### Why one more Rust UI framework?

Because of CSS. Div does the layout and the drawing itself and is compared with
Chrome pixel by pixel, so a design made for the web can be carried over and
checked. If CSS doesn't matter to you, egui, iced, Slint or GPUI may suit you
better today.

### Is it a browser? Can I show my website or run my React app?

No. There is no JavaScript, and Div opens no web pages. You write the interface in
Rust, with elements that have HTML's names. A
[guide](https://github.com/build-with-div/div/blob/main/site/src/content/docs/docs/guides/shadcn.mdx)
shows how to carry over a page made with React and shadcn/ui.

### What does "compared with Chrome" mean?

The same page is drawn by Div and by Chrome 147, and every pixel is compared,
without tolerance, at four display scales. On 29 December 2026, 22,931 of 23,728
pictures of 5,932 CSS pages were equal, and 3,699 of 4,204 for CSS grid
([record](https://github.com/build-with-div/div/blob/main/docs/progress/2026-12-29-comparison.md)).
The pages are chosen from the web's own tests, use test fonts and stand still. So
this is not a share of all of CSS, and says nothing about animations or your own
fonts. The components are further away:
[Status](https://github.com/build-with-div/div/blob/main/docs/status.md#measured-against-chrome)
has their numbers.

### How much of HTML and CSS is there?

The [feature list](https://github.com/build-with-div/div/blob/main/site/src/data/features.mjs)
gives a state for each feature. On 29 December 2026 it had 1,585 entries: 1,209
work, 128 work partly and 248 are not there yet. Look up what you need before you
start.

### Which components are there?

Buttons, forms, dialogs, menus, tables, toasts, a command palette and more, after
the designs of shadcn/ui: 46 work and 5 work partly. A date picker, a calendar, a
drawer and a data table are missing. The components gallery among the
[demos](https://github.com/build-with-div/div/blob/main/docs/demos.md) shows them.

### Does it work with a screen reader?

The parts are there: roles, names and states reach Windows and Linux. Tests
compare them with Chrome's, and use an app through Windows' own interface. But
nobody has recorded a session with a real screen reader, so don't count on it yet.
If you use one, your report would help the most.

### Can I use it with the keyboard only?

Tab, the arrow keys, Enter, Escape and the keys that scroll work as in Chrome in
the cases that are tested. Please report where you get stuck.

### Can I type Chinese, Japanese or Korean?

It is built, and tested with simulated input: composing, choosing and cancelling.
There is no record of a session with a real input method yet, so treat it as
untried. The text itself is drawn with the fonts of your system.

### Does it do right-to-left text? Can I select text on the page?

Yes to both. Arabic and Hebrew, mixed directions and vertical text are laid out.
Text on the page can be selected and copied, except inside an SVG.

### Is it drawn by the graphics card?

No. The processor paints every frame, with the Skia graphics library. OpenGL only
puts the finished picture on the screen, and where it is missing Div does without
it. So Div also runs in a virtual machine.

### How fast is it?

There are no published numbers. A page that stands still draws no
frames and doesn't wake the app. Pages with many thousands of elements are slow to
build, and so are long lists of styled components: give elements only to the rows
in view.

### Does it run on macOS, Wayland, ARM, phones or in the browser?

- **macOS:** the code is written and compiles, but it has never run on a Mac.
- **Wayland:** through XWayland, which can look less sharp at fractional scales.
- **ARM, phones and the browser:** no.

### Does it look like a Windows or a GNOME app?

No, it looks the way your CSS says. The windows, the file dialogs and the
notifications are the system's, and on Windows the menu bar too. On Linux Div
draws the menu bar, and it draws context menus on both.

### Can I use it for a product now? Is there a real app made with it?

Not yet, and not a large one. The API changes from one alpha to the next, and there
are no installers, signing or updates of Div's own. There are eleven demo programs
with their source, among them a notes app, a log viewer, a Markdown editor and a
drawing board.

### Which licence is it, and whose code is in it?

Apache-2.0. Parts of the layout, style, text and drawing code are ported from
Chromium and other projects under their own permissive licences.
[NOTICE](https://github.com/build-with-div/div/blob/main/NOTICE) names every
ported file, and `div build` puts the notices next to your app.

### Why is it not on crates.io?

This version is not published there, so don't install anything called Div from
crates.io. The `div` command comes from
[GitHub](https://github.com/build-with-div/div#start-an-app) and makes projects that
use the same version.

### Windows warns me about the demos. Are they safe?

The programs aren't signed, so Windows doesn't know them. The checksum beside the
download shows that it is complete, not who made it. If you would rather not run a
stranger's program, look at the pictures, or build the demos yourself.

### Can I test my interface automatically?

Yes. Tests run without a window, find things by role, label or text, and compare
[pictures](https://github.com/build-with-div/div/blob/main/site/src/content/docs/docs/services/testing.mdx).
With `DIV_RENDER_PNG=first.png` in the environment, an app draws its first frame
into a file and opens no window.

### Can I use it from C or C++?

There is a [C interface](https://github.com/build-with-div/div/blob/main/crates/div-ffi/README.md)
with examples. It isn't packaged in this version, so you build it from the
repository.

### Can I help? How do I report a fault?

Yes. There are [forms](https://github.com/build-with-div/div/issues/new/choose) for
faults, for differences from Chrome and for missing features. Pull requests need a
list of their sources, because of the
[licence rules](https://github.com/build-with-div/div/blob/main/LICENSING.md). For a
security problem, read
[SECURITY.md](https://github.com/build-with-div/div/blob/main/SECURITY.md) first.
