# Content-box background clip on scaled displays (25 December 2026)

A background clipped to the content box was painted on the rounded border box, less the rounded borders and the rounded
padding. Chromium rounds the content box as laid out: the border box, less borders and padding, then each edge snapped. At
1.25 and 1.5 the two differ by a device pixel where padding ends between pixels (25px padding is 31.25 device pixels at
1.25). `paint_box_decoration_background` now does the same for a box without border radius, fragmentation slice or block
size limit. Boxes with border radius keep the old rect: there the new one moved `background-clip-content-box-with-border-radius-003`
at 1.25 a pixel away from Chromium (238 to 467 pixels) while making it exact at 1.5; that case needs its own look.

Subset check, `subset.py fid-clip --base fab3c36b --area css_backgrounds --test '*content-box*' --test '*background-clip*'`
(856 pages at each scale): 9 now exact, none worse: `background-clip-005` and `-006` at 1.25 and 1.5,
`background-clip-content-box` and `-001` at 1.25, `border-image-outset-003-ref` at 1.25, `css3-background-clip` at 1.25,
`css3-background-clip-content-box` at 1.5. Tests: Linux `div-paint` lib, 308 passed. Needs census: yes.
