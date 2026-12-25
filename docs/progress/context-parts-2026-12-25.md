# Tabs and dialog parts find their root through context (components, 25 December 2026)

- **What:** RFC 0003's amendment of 11 December, on lazy children (#210). `Tabs` provides its `TabsState`, then builds its children. `TabsList`, `TabsTrigger` and `TabsContent` take `#[prop(optional, into)] state` and otherwise read the nearest `Tabs`'s. New headless `Dialog` (provides its state and renders no element), `DialogTrigger`, `DialogContent`, `DialogTitle`, `DialogDescription` and `DialogClose` in `primitives::dialog`, written the same way.
- **Without a root:** a part with no root and no `state` panics, naming itself, for example "TabsTrigger must be inside a Tabs, or be given state".
- **Compatibility:** existing `state={..}` markup is unchanged, including the fixture renderer's.
- **Tests:** in `crates/div-components/src/tabs.rs` and `primitives/dialog/parts.rs`. Markup without part state builds the same DOM as markup with it, up to the counters in generated ids. The dialog's relations, open and close, and controlled tests run in both markups. Nested tabs each find their own root. A given `state` overrides the root's. One panic test per part.
- **Verification:** `div.py cargo context-parts test -p div-components --lib`: 38 passed (Windows). The fixture renderer's tests, traces and pixel comparison run on `next` (fast mode).
- **Not done:** the shadcn-styled Dialog (C3) waits for its vendored source.
