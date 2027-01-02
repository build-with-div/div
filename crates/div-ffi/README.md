# Div C ABI v0.2

Div for C and C++ programs: one library, `div_ffi`, and one header,
`include/divui.h`, which works in both languages.

## Quick start

There is no download yet, so build the library from this repository. You need
the tools of [the development guide](../../docs/DEVELOPMENT.md). All commands
run in the repository's folder.

**1. A picture, without a window.** On Windows, use a Visual Studio native
tools prompt for the architecture shown by `rustc -vV`. For Windows on ARM
use the ARM64 C++ tools, Windows SDK and ARM64 LLVM with
`aarch64-pc-windows-msvc`. For x64 use `x86_64-pc-windows-msvc`.

```bat
set PATH=%PATH%;C:\Program Files\LLVM\bin
cargo build --locked -p div-ffi
clang -std=c11 -Iinclude examples\c\hello.c target\debug\div_ffi.dll.lib "-Wl,/STACK:8388608" -o target\debug\hello_c.exe
target\debug\hello_c.exe
```

On x64 and ARM64 Linux the shared library uses the LLD linker included with Rustup.
If your distribution's Rust omits it, install LLD (`sudo apt install lld`
on Ubuntu). Build and run the C example with the following commands.

```bash
cargo build --locked -p div-ffi
ln -sf libdiv_ffi.so target/debug/libdivui.so.0
cc -std=c11 -Iinclude examples/c/hello.c target/debug/libdiv_ffi.so -Wl,-rpath,"$PWD/target/debug" -o target/debug/hello_c
target/debug/hello_c
```

On macOS (see [Div on macOS](../../docs/macos.md) for its tools):

```bash
cargo build --locked -p div-ffi
ln -sf libdiv_ffi.dylib target/debug/libdivui.0.dylib
cc -std=c11 -Iinclude examples/c/hello.c target/debug/libdiv_ffi.dylib -Wl,-rpath,"$PWD/target/debug" -o target/debug/hello_c
target/debug/hello_c
```

The program prints `Hello from Div:` and the size of the picture it drew.
`examples/c/hello.c` calls `divui_example_render` in `examples/c/common.h`,
which has the whole way from an empty document to a PNG.

At run time the system has to find the library. Windows looks beside the
program. On Linux the library's own name is `libdivui.so.0`, and on macOS
`libdivui.0.dylib`, hence the link. The Windows command reserves a stack of
8 MiB, which Linux and macOS give by default: a debug build of a large page can
need more than Windows' 1 MiB.

**2. A window.** Build the library again with your system's window feature,
`windows`, `linux` or `macos`:

```bash
cargo build --locked -p div-ffi --features windows
```

Save this as `counter.c` in the repository's folder:

```c
#include <stdio.h>
#include <string.h>

#include "divui.h"

static DivUiUtf8 utf8(const char* text) {
  DivUiUtf8 result = {(const uint8_t*)text, strlen(text)};
  return result;
}

/* Every call returns a status. After an error, the message says why. */
static int ok(DivUiStatus status) {
  char message[512] = "";
  size_t length = 0;
  if (status == DIVUI_OK)
    return 1;
  divui_error_copy_message((uint8_t*)message, sizeof(message) - 1, &length);
  fprintf(stderr, "Div error %d: %s\n", (int)status, message);
  return 0;
}

static void style(DivUiElement* element, DivUiStyleProperty property, const char* css) {
  DivUiStyleValue value;
  if (!ok(divui_style_value_parse(property, utf8(css), &value)))
    return;
  ok(divui_element_set_property(element, property, &value));
  if (value.tag == DIVUI_STYLE_VALUE_COMPOUND)
    ok(divui_style_compound_destroy((DivUiStyleCompound*)value.data.compound));
}

static void clicked(DivUiEvent* event, void* user_data) {
  int* count = (int*)user_data;
  char text[32];
  snprintf(text, sizeof(text), "Clicked %d times", ++*count);
  ok(divui_element_set_text(event->current_target, utf8(text)));
}

int main(void) {
  DivUiAppConfig config = {
      sizeof(config), DIVUI_ABI_VERSION, utf8("Counter"), 480, 240, DIVUI_BACKEND_AUTO, 0};
  DivUiAppRunConfig run = {sizeof(run), DIVUI_ABI_VERSION, 0, 0, NULL, NULL};
  DivUiApp* app = NULL;
  DivUiDocument* document = NULL;
  DivUiElement* body = NULL;
  DivUiElement* button = NULL;
  DivUiListener* listener = NULL;
  int count = 0;

  if (!ok(divui_app_create(&config, &app)) || !ok(divui_app_document(app, &document)) ||
      !ok(divui_document_root(document, &body)) ||
      !ok(divui_element_create(document, DIVUI_ELEMENT_BUTTON, &button)) ||
      !ok(divui_element_set_text(button, utf8("Click me"))) ||
      !ok(divui_element_append_child(body, button)) ||
      !ok(divui_element_add_event_listener(button, DIVUI_EVENT_CLICK, 0, clicked, &count,
                                           &listener)))
    return 1;
  style(button, DIVUI_STYLE_PROPERTY_FONT_SIZE, "24px");
  style(button, DIVUI_STYLE_PROPERTY_BACKGROUND_COLOR, "#dbeafe");

  /* Opens the window and returns when it is closed. */
  int closed = ok(divui_app_run(app, &run));

  divui_listener_destroy(listener);
  divui_element_destroy(button);
  divui_element_destroy(body);
  divui_document_destroy(document);
  divui_app_destroy(app);
  return closed ? 0 : 1;
}
```

Compile and start it on Windows:

```bat
clang -std=c11 -Iinclude counter.c target\debug\div_ffi.dll.lib "-Wl,/STACK:8388608" -o target\debug\counter_c.exe
target\debug\counter_c.exe
```

On Linux:

```bash
cc -std=c11 -Iinclude counter.c target/debug/libdiv_ffi.so -Wl,-rpath,"$PWD/target/debug" -o target/debug/counter_c
target/debug/counter_c
```

On macOS:

```bash
cc -std=c11 -Iinclude counter.c target/debug/libdiv_ffi.dylib -Wl,-rpath,"$PWD/target/debug" -o target/debug/counter_c
target/debug/counter_c
```

If it prints `the native platform runtime is not enabled in this build`, the
library was built without the window feature. For C++, compile the same file
with `clang++ -std=c++17` or `c++ -std=c++17`.

What to know before you write more:

- Every call returns a `DivUiStatus`. After an error,
  `divui_error_copy_message` has the text.
- A handle that a call hands you is yours to release: `divui_element_destroy`
  releases the handle, not the element in the page. The handles in an event are
  only lent for the callback.
- `divui_document_root` is the page's `body`. Elements start without the
  browser's styles.
- Styles are set one property at a time, with the CSS text of the value through
  `divui_style_value_parse`. The C ABI has no style sheets, no `view!` and no
  signals, and `DivUiElementTag` lists the elements it can create.
- All calls on a document belong to the thread that created it.

More programs are in [`examples/c`](../../examples/c). To hand the library to
others, [the SDK](../../docs/v02/packaging.md) packs it with its headers, a
CMake package and, on Linux, a pkg-config file.

## Reference

`div-ffi` is the native `staticlib`/`cdylib` surface over the same retained
Rust engine used by the safe `divui` crate. It has no dependency on the old
Blink application backend.

The checked-in public contract is generated from the canonical style and event
schemas:

- `include/divui.h`
- `include/divui_style_properties.h`
- `docs/v02/generated/div-ffi-symbols.txt`
- `docs/v02/generated/div-ffi-layout.json`
- `docs/v02/generated/div-ffi-checksum.txt`

Regenerate with `python3 tools/ffi/generate_ffi.py`, or verify without writing
with `python3 tools/ffi/generate_ffi.py --check`. After building the crate,
`python3 tools/ffi/verify_abi.py` checks exact exports, compiles C and C++
consumers, and runs every C and C++ program in `examples/c`. On Windows pass
`--library target\debug\div_ffi.dll`.

All opaque handles are generation-checked and thread-affine. Strings are
length-delimited UTF-8. Every status failure records a thread-local structured
error. Event callbacks are synchronous, may reenter the API on the owning
thread, and remain registered until their `DivUiListener` is destroyed.
`divui_document_element_by_id` finds an attached element in document order and
returns an owned handle, or null on a successful miss. The caller destroys a
found handle with `divui_element_destroy`; detaching the node excludes it from
later lookups while preserving its existing handles for reattachment.
The owned `DivUiAccessibilitySnapshot` API exposes node metadata, ordered
relations, focus, and changed/removed IDs without retaining engine borrows.
Snapshots remain readable after document destruction on their owning thread.

## Native element reveal

`divui_element_scroll_into_view_v1` and
`divui_element_smooth_scroll_into_view_v1` use the same Engine reveal plan as
public Rust methods and accessibility. `DivUiScrollAlignment` selects start,
center, end or nearest on each logical axis; `DivUiScrollIntoViewContainer`
selects all or the nearest enclosing scrollport. These constants are passed
as `uint32_t` values. Smooth duration must be finite and non-negative.
Invalid values return `DIVUI_ERROR_INVALID_ARGUMENT` before any Engine mutation.

The [C consumer](../../examples/c/scroll_into_view.c) exercises native
callbacks, nested hidden/clip scrolling, instant and smooth endpoints, owned
geometry, invalid arguments and document teardown. Existing exports and
struct layouts remain intact. Scoped private C/C++ consumers pass; complete
API and own combined-source qualification remains open. See the
[native reveal contract](../../docs/v02/native-scroll-metrics.md#native-scroll-into-view).

## Native style operations

`divui_style_value_color_f32_v1` constructs a native sRGB color from normalized,
unpremultiplied float channels for every color longhand, including text decoration
and emphasis. It preserves `Color::from_rgba_f32` precision through the shared
Rust engine. The returned property-bound compound is owned by the creating
thread; set the property, then release the compound. The element keeps its own
copy. Invalid channels or properties leave the output unchanged. Existing
`DivUiColor` byte channels and all struct layouts are preserved. The
[`float_colors.c`](../../examples/c/float_colors.c) and C++ consumers
exercise all twelve properties, callback mutation, rendering and owned buffers
at five scales. The constructor and consumers are applied to the umbrella
branch. The v16 evidence, `native-scroll-insets-v16.json` in the archived Open UI repository,
records its own six-stage clean build, 8,528 workspace tests, five Rust runs,
eleven C and five C++ consumers. Callback mutations and owned snapshots and
frames survive teardown. All preceding 112 exports and layouts remain intact.
The C formatting correction recompiles and runs the same consumers against
the unchanged Rust library; all three hosted workflows pass, with five
hardening jobs skipped. Complete native API and renderer qualification remains open.
Existing calls and struct layouts remain compatible.

Native apps mutate retained style through public Rust setters or
`divui_element_set_property`. The shared engine now accepts author values for
35 additional primitive longhands, including independent border colors and
widths, alignment, filters, column dimensions, and optional scrollbar colors.
Relative lengths remain authored values until the engine resolves them.

`divui_style_value_parse` parses one native property value. It preserves
`currentcolor`, optional `auto` colors, safe/unsafe alignment modifiers, and
unsigned orphan/widow counts that exceed the scalar C integer range. These
values return an owned `DIVUI_STYLE_VALUE_COMPOUND` bound to the selected property.
Submit it to that property, then release it with `divui_style_compound_destroy`;
the element retains its own copy. Using the carrier for another property,
from another thread, or after release fails without mutating retained style.
Existing scalar encodings, exports, and struct layouts are unchanged.

The [Rust consumer](../divui/tests/native_primitive_styles.rs),
[C consumer](../../examples/c/primitive_styles.c), and
[C++ consumer](../../examples/c/primitive_styles.cc) exercise all 35
longhands at five scales, with callback mutations, owned snapshots, rendering,
and document teardown. This does not complete every style or element API.
Div never executes JavaScript; needed application behavior is implemented
in the shared engine and exposed through public native Rust methods.

Rust `Bitmap::pixels` and C `divui_document_render_rgba` return owned,
top-to-bottom RGBA8888 rows with premultiplied color channels. Shared CPU
readback now requests that format explicitly; platform-native Skia N32 bytes
previously swapped red and blue in these consumers and Linux presentation.
The PNG encoding path is separate. Full renderer and release-lab qualification
remain open.

## Native scroll dimensions

`divui_element_get_scroll_metrics_v1` exposes the same shared engine query as
Rust `Element::scroll_metrics`. Initialize `DivUiScrollMetricsV1.struct_size`
and `abi_version`, then pass writable, nonoverlapping metrics and presence
outputs. The call resolves pending layout and copies client and content
dimensions in logical pixels. An element without a layout box returns
`DIVUI_OK`, a zero presence flag, and four zero dimensions. Errors leave both
outputs unchanged. Larger caller structures keep their trailing bytes.

The copy needs no release operation and remains valid after mutations or
document destruction. Call the query on the document's owning thread.
`divui_element_get_scroll_offset` also resolves pending layout, so a query after
content shrink or viewport resize returns the clamped retained offset.
`DIVUI_STYLE_PROPERTY_OVERFLOW_X` and `OVERFLOW_Y` accept the existing
`DivUiOverflow` enum values independently, including values returned by
`divui_style_value_parse`.
The [C consumer](../../examples/c/scroll_metrics.c) and its C++ build
exercise these operations directly through the public native API at five
scales. Nested scrolling, scrollbar pointer/keyboard input, and accessibility
qualification remain separate work.

## Native SVG viewport

`divui_element_create(document, DIVUI_ELEMENT_SVG_FOREIGN_OBJECT, &element)` calls
the shared Rust foreignObject viewport constructor. Width and height describe
the fixed viewport, including border and padding, regardless of box sizing.
The native container uses ordinary element handles, styles, events and document
ownership; place it under a native `DIVUI_ELEMENT_SVG` parent for SVG content.
The new element-tag value is appended after the existing 0–38 values. All
110 exports, struct layouts and the ABI version remain unchanged; the generated
header checksum records the additive enum value.

The [C consumer](../../examples/c/svg_viewport.c) and its
[C++ build](../../examples/c/svg_viewport.cc) exercise viewport bounds,
border/padding and box-sizing mutation from a native click callback,
detach/reattach and document teardown at five scales. An ordinary native block
also changes from content-box to border-box sizing through the same callback;
the SVG viewport keeps its fixed dimensions. Both sizing literals use the
shared Rust style conversion and an owned C compound value. This implementation is
pending consuming-application verification and complete renderer qualification;
SVG coordinate/transform APIs and release-lab operation remain open. It does
not execute JavaScript.

## Native keyboard and text input

`divui_document_dispatch_key_input_v1` sends a logical key and separately
committed UTF-8 text through the same native Rust `Document` defaults as Linux
input. Initialize an existing `DivUiEvent` with its size, ABI version, key-down
or key-up type, zero flags, key code, modifiers, and logical key name in `text`.
Pass committed text separately. Key-up, Control/Meta shortcuts, and platform
control characters do not insert that text. Enter in a textarea inserts one
newline through the cancelable default action.

`divui_document_dispatch_text_input_v1` injects committed text directly through
cancelable `beforeinput`; a successful edit emits one `input` event after the
value changes. Read-only and disabled controls reject user edits. Both calls
use the focused retained control, run synchronously on the document's owning
thread, and permit reentrant callbacks. They are available in both headless
and Linux builds. Application interaction uses native APIs; Div executes
no JavaScript.

## Native windows

Build with `cargo build --locked -p div-ffi --features linux`, or with
`--features windows` on Windows or `--features macos` on macOS. The packaged SDKs enable the feature of their
system. A default build keeps the headless ABI and returns
`DIVUI_ERROR_INVALID_STATE` from `divui_app_run`.

`divui_app_run(app, &config)` blocks in the same event loop and Rust `App`
used by native Rust applications. It uses the app's existing retained document,
including C elements and listeners. Native controls, keyboard input, clipboard,
IME, and accessibility actions enter that shared Rust document path.
`divui_app_request_exit` ends the run from a callback on the main/UI thread.

Initialize `DivUiAppRunConfig.struct_size`, `abi_version`, and zero reserved fields.
Its optional callback receives a versioned `DivUiPlatformEvent` after document
handling and after engine and presentation borrows have ended. It can mutate
elements, render a snapshot, or request exit. Callback code and `user_data`
must remain valid until `divui_app_run` returns; event, text, and native path
bytes are borrowed only for the callback and must be copied to keep them.
Callbacks must not unwind. Full-width pointer IDs are available in the platform
event; the existing `DivUiEvent.pointer_id` retains its 32-bit layout.

Call `divui_app_run` on the process's main/UI thread. A run attempt consumes that
app's native lifecycle; repeated attempts return `DIVUI_ERROR_INVALID_STATE`,
nested runs return `DIVUI_ERROR_REENTRANT`, and app destruction during a run is
rejected. Owned document handles remain valid after the run and app destruction.

The [C](../../examples/c/native/window.c) and
[C++](../../examples/c/native/window.cc) window consumers verify
callback mutation, a second presentation, and exit. `divui_element_focus`
fires focus and blur events only while the window has the system's focus
(`DIVUI_PLATFORM_FOCUSED`), as in Chrome. Without it, for example on X11
without a window manager, the focus moves silently and the element gets its
focus event when the window does; the consumers check both. With a Linux library and
an available display, run `python3 tools/ffi/verify_native_window.py --protocol
x11 --backend software`, or `--protocol xwayland` in a Wayland session; X11 also
supports `--backend opengl`. On macOS the protocol is `cocoa`. `--require-active-window` waits for the system's
focus and fails if a window does not get it; on Xvfb, run it under
`tools/platform/x11_window_manager.sh`. `--report` writes source and binary identities
with both consumers' results. Hosted checks exercise X11 software/Mesa GL
and XWayland software; release-lab AT-SPI operation, physical GPUs, context
loss, and packaged application qualification remain separate gates.

## Named native animation timelines

The five additive named-timeline operations create an effect with typed source,
update its attachment range, seek percentage progress, and copy timeline or
attachment snapshots. They use the same Engine operations as Rust. Existing
151 exports and layouts retain their previous contracts.

`DivUiAnimationTimelineSourceV1` accepts document, scroll, or view sources; optional
logical view insets default to source scroll padding. Attachment endpoints select
cover, contain, entry, entry-crossing, exit, exit-crossing, or scroll bounds.
Finite reversed/equal endpoints retain the shared browser attachment semantics.
Lengths use finite f64 transport values checked once into existing native f32
lengths, with conversion overflow rejected. Returned descriptors reflect owned
native values. No strings, JavaScript, or caller pointers are retained.

Versioned descriptors and outputs read their initialized size word first, then
ABI word only when the declared prefix includes it. Unknown flags/reserved fields
and nonzero unused fields are rejected. Future input tails are ignored; successful
outputs preserve the caller's size/version and tail. Errors leave output bytes
unchanged. Snapshot presence bits distinguish absent/inactive geometry. A returned
source is a new owned C alias; release it with `divui_element_destroy`. It does not
keep the document alive. Callbacks run outside Engine and registry borrows; document,
animation and source identities are checked again before output ownership transfers.

`named_timelines.c` and its C++17 wrapper consume all five operations, copied easing
and range inputs, native callbacks, retained snapshot data and PNG lifetime.
The source guards and consumers require compilation/runtime qualification; this
source checkpoint does not claim a measured renderer or release result.
