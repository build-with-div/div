# Components gallery with a sidebar (components, 25 December 2026)

- The gallery shows one component at a time.
  - The sidebar lists the 21 entries alphabetically.
  - The chosen component's examples are built in the light and the dark panel, only while chosen (`Show`).
  - "Both / Light / Dark" shows both panels or one.
- `COMPONENTS` in `examples/rust/components-gallery/src/main.rs` is the one list. A new component adds its `mod` line and an entry: name, `section` function and slot names. From now on the components track adds builders' modules itself.
- The headless build renders every component in each theme: `components-gallery <folder>` writes `<component>-light.png` and `<component>-dark.png`.
- Tests:
  - Each component's test mounts its examples alone on an 800×600 page.
  - `every_component_shows_in_both_themes` walks the whole gallery through the sidebar, checks each entry's slots in both panels, and checks the theme switch.
  - `div.py cargo --windows gallery-nav test -p components-gallery`: 8 passed in 23 s, down from minutes.
- The two failures on `next` 40a6685 came from the merge, not from a component:
  - "Light" and "Dark" had gone into the slot list.
  - The dialog test was the older one that pressed below the fold, where Div hit-tests fixed boxes off by the scroll distance (that engine gap is still open).
- Windows build: `build --release -p components-gallery --features windows`, copied to `C:\div-out\demo\components-gallery-2.exe`. 42 renders are in `C:\div-out\demo\components-gallery-2\`.
- Needs census: no.
