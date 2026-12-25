# Replaced images above scale 1 after device-pixel layout (25 December 2026)

Since `engine: lay out and paint in device pixels at the root zoom`, a style laid out in device pixels has a device scale of 1
and keeps the display's scale in its raster configuration. The replaced-image painter chose its physical sampling path
by the style's device scale alone, so above scale 1 it fell back to the scale-1 patch, which samples differently.
`above_scale_one` now also checks the display scale; the physical path then works in the device pixels the layout uses.

Subset check, `subset.py fid-lost --base bbe2dc09 --area css_overflow --test 'wpt/*/*img*' --test 'wpt/*/*image*' --test 'wpt/*/*object-*'`
(737 pages at each scale): 11 pages now exact, 10 better, none worse; at 1x nothing changed. Now exact: `overflow-img`,
`-border-radius`, `-object-position` and their refs at 2, `overflow-img-scroll-replaced` and its ref at 1.25, 1.5 and 2.
Needs census: yes (paint output above scale 1). Clean-up: other painter branches keyed on the style's device scale (RFC 0011 follow-up).
