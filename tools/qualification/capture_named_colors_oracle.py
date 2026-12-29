"""Record which colour names pinned Chromium 147 accepts, and their values.

Chromium doesn't accept the same names everywhere, so each name is given to
CSS, to a canvas and to HTML's `color` attribute. The script asks for the 148
names of CSS Color 4 section 6.1, `transparent` and `currentcolor`, and the
system colours of section 6.2 and appendix A. To show that other names are
refused it also asks for names it makes itself (`made_up`): each of the 148
names with 1, 2, 3 and 4 after it, and `gray` and `grey` with every whole number
from 0 to 100. CSS defines none of them.

`lightslateblue` and `violetred` are no CSS names either. They are in the list
`outside-css` because of what this recording shows: Chromium refuses them in CSS
and accepts them in a canvas and in HTML's colour attributes.

Each record has the name, the lists it is in, the computed `color` in a light
and a dark colour scheme (null when `CSS.supports()` and the style attribute
refuse the name), what a canvas's `fillStyle` reads as after it is set to the
name (null when it keeps its colour; the same in a canvas with a dark
`color-scheme`, or the script stops), and the computed `color` of
`<font color="name">`, where a text that is no colour name still gives a colour
(HTML, "rules for parsing a legacy color value"). `elsewhere` gives some names
to more entry points. The test `crates/divui/tests/named_colors_oracle.rs`
reads the JSON.

The system colours are those of the machine: on Windows, Chromium takes the
light ones from the user's Windows colour settings.
"""

from __future__ import annotations

import json

import recorded_pages

# CSS Color 4, section 6.1.
CSS = """
aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet
brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue
darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange
darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise
darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia
gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo
ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan
lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue
lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon
mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue
mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin
navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen
paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red
rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue
slategray slategrey snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white
whitesmoke yellow yellowgreen
""".split()

# CSS Color 4, sections 6.3 and 6.4.
KEYWORDS = ["transparent", "currentcolor"]

# CSS Color 4, section 6.2.
SYSTEM = """
accentcolor accentcolortext activetext buttonborder buttonface buttontext canvas canvastext field
fieldtext graytext highlight highlighttext linktext mark marktext selecteditem selecteditemtext
visitedtext
""".split()

# CSS Color 4, appendix A.
DEPRECATED = """
activeborder activecaption appworkspace background buttonhighlight buttonshadow captiontext
inactiveborder inactivecaption inactivecaptiontext infobackground infotext menu menutext scrollbar
threeddarkshadow threedface threedhighlight threedlightshadow threedshadow window windowframe
windowtext
""".split()

# No CSS names. This recording shows that Chromium accepts them in a canvas and in
# HTML's colour attributes, and Div does the same.
OUTSIDE_CSS = ["lightslateblue", "violetred"]

PAGE = """<!DOCTYPE html><html><body>
<div style="color-scheme: light; color: rgb(1, 2, 3)"><div id="light"></div></div>
<div style="color-scheme: dark; color: rgb(1, 2, 3)"><div id="dark"></div></div>
<div style="color-scheme: light; color: rgb(1, 2, 3)"><font id="font"></font>
<canvas id="canvas" style="color: rgb(1, 2, 3)"></canvas>
<canvas id="dark-canvas" style="color-scheme: dark; color: rgb(1, 2, 3)"></canvas>
<svg><rect id="rect"></rect></svg><table id="table"></table></div>
</body></html>"""

SCRIPT = """
JSON.stringify((() => {
  const canvas = document.getElementById('canvas').getContext('2d');
  const darkCanvas = document.getElementById('dark-canvas').getContext('2d');
  const font = document.getElementById('font');
  const rect = document.getElementById('rect');
  const table = document.getElementById('table');
  const styled = (id, value) => {
    const element = document.getElementById(id);
    element.style.color = '';
    element.style.color = value;
    return element.style.color === '' ? null : getComputedStyle(element).color;
  };
  // Two different colours before, so that a refused value shows itself.
  const drawn = (property, value, context = canvas) => {
    const read = ['#010203', '#040506'].map(before => {
      context[property] = before;
      context[property] = value;
      return context[property];
    });
    return read[0] === read[1] ? read[0] : null;
  };
  const names = NAMES.map(name => {
    font.setAttribute('color', name);
    return [CSS.supports('color', name), styled('light', name), styled('dark', name),
            drawn('fillStyle', name), drawn('fillStyle', name, darkCanvas),
            getComputedStyle(font).color];
  });
  const elsewhere = ELSEWHERE.map(name => {
    let stop = true;
    try { canvas.createLinearGradient(0, 0, 1, 1).addColorStop(0, name); }
    catch (error) { stop = error.name; }
    rect.setAttribute('fill', name);
    table.setAttribute('bgcolor', name);
    document.body.setAttribute('text', name);
    const text = getComputedStyle(document.body).color;
    document.body.removeAttribute('text');
    const mixed = `color-mix(in srgb, ${name}, ${name})`;
    return [name, {
      fillStyle: drawn('fillStyle', name),
      'fillStyle, color-scheme dark': drawn('fillStyle', name, darkCanvas), strokeStyle: drawn('strokeStyle', name),
      shadowColor: drawn('shadowColor', name), addColorStop: stop,
      'fillStyle color-mix': drawn('fillStyle', mixed), 'css color-mix': styled('light', mixed),
      'css border-color': CSS.supports('border-color', name),
      'css box-shadow': CSS.supports('box-shadow', `1px 1px ${name}`),
      'css linear-gradient': CSS.supports('background-image', `linear-gradient(${name}, red)`),
      'svg fill attribute': getComputedStyle(rect).fill,
      'table bgcolor': getComputedStyle(table).backgroundColor, 'body text': text,
    }];
  });
  return [names, Object.fromEntries(elsewhere)];
})())
"""
# The names that some entry points accept and others don't, a CSS one, a made-up one
# that none accepts, and system colours.
ELSEWHERE = [*OUTSIDE_CSS, "LightSlateBlue", "VioletRed", "tomato", "tomato4", "canvastext",
             "-webkit-link"]


def made_up() -> list[str]:
    """Names that CSS doesn't define: a CSS name and a number."""
    names = [f"{name}{number}" for name in CSS for number in range(1, 5)]
    names += [f"{name}{number}" for name in ("gray", "grey") for number in range(101)]
    return list(dict.fromkeys(names))


def main() -> int:
    args = recorded_pages.parser(__doc__.splitlines()[0]).parse_args()
    if len(CSS) != 148 or len(set(CSS)) != 148:
        raise SystemExit("CSS Color 4 has 148 names")
    lists: dict[str, list[str]] = {}
    for label, names in (("css", CSS), ("keyword", KEYWORDS), ("system", SYSTEM),
                         ("deprecated-system", DEPRECATED), ("outside-css", OUTSIDE_CSS),
                         ("made-up", made_up())):
        for name in names:
            lists.setdefault(name, []).append(label)
    names = list(lists)
    script = SCRIPT.replace("NAMES", json.dumps(names)).replace("ELSEWHERE", json.dumps(ELSEWHERE))
    results, elsewhere = recorded_pages.run(args, PAGE, script)
    rows = []
    for name, (accepted, light, dark, canvas, dark_canvas, font) in zip(names, results, strict=True):
        if canvas != dark_canvas:
            raise SystemExit(f"{name}: a canvas follows color-scheme")
        if accepted != (light is not None) or accepted != (dark is not None):
            raise SystemExit(f"{name}: CSS.supports() and the style attribute differ")
        rows.append({"name": name, "lists": lists[name], "light": light, "dark": dark,
                     "canvas": canvas, "font": font})
    header = {
        "record": "the computed color in a light and a dark color-scheme, a canvas's fillStyle "
                  "(the same in both color-schemes) and the computed color of <font color>; null: the name is refused; the "
                  "inherited color and the canvas's are rgb(1, 2, 3)",
        "elsewhere": elsewhere,
    }
    recorded_pages.write(args, "named-colors-v1", header, "names", rows)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
