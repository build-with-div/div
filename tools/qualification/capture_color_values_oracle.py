"""Record the computed values of colour functions in pinned Chromium 147.

For every colour function of CSS Color 4 and every space of `color()` it sets
`color` to the function with plain numbers, with percentages (which show the
number that 100% stands for), with `none` in each place, with channels out of
range, with hues out of range and in every angle unit, and with an alpha that is
a number, a percentage, out of range or `none`; then some `color-mix()` values,
relative colours with a channel out of range, what a mix and a relative colour
keep of the colours inside them, nearly grey colours that are converted to a
space with a hue, the curves and primaries of two spaces, and very large and small numbers.
Each record is the text and the computed `color`, or null when the declaration
is refused.

The test `crates/divui/tests/color_values_oracle.rs` reads the JSON.
"""

from __future__ import annotations

import json

import recorded_pages

# Function, three plain channels, and which channel is a hue.
FUNCTIONS = [
    ("rgb", ("10", "120", "230"), None),
    ("rgba", ("10", "120", "230"), None),
    ("hsl", ("30", "40", "60"), 0),
    ("hsla", ("30", "40", "60"), 0),
    ("hwb", ("30", "20", "40"), 0),
    ("lab", ("40", "50", "-60"), None),
    ("lch", ("40", "50", "60"), 2),
    ("oklab", ("0.4", "0.1", "-0.2"), None),
    ("oklch", ("0.4", "0.1", "60"), 2),
]
SPACES = ["srgb", "srgb-linear", "display-p3", "a98-rgb", "prophoto-rgb", "rec2020", "xyz",
          "xyz-d50", "xyz-d65"]
PERCENTAGES = ["0%", "12.5%", "50%", "100%", "-50%", "150%"]
NUMBERS = ["0", "-0.5", "1.5", "150", "-150", "1000", "1e-7"]
HUES = ["0", "360", "370", "-30", "720.5", "90deg", "0.25turn", "100grad", "1rad", "-90deg", "50%"]
ALPHAS = ["0", "0.5", "1", "2", "-1", "0.2", "1%", "50%", "150%", "-50%", "none", "0.123456789",
          "calc(0.25 + 25%)", "50deg"]
MIXES = [
    "color-mix(in {space}, {a}, {b})",
    "color-mix(in {space}, {a} 25%, {b})",
    "color-mix(in {space}, {a} 25%, {b} 25%)",
]
MIX_SPACES = ["srgb", "srgb-linear", "display-p3", "a98-rgb", "prophoto-rgb", "rec2020", "lab",
              "oklab", "xyz", "xyz-d50", "hsl", "hwb", "lch", "oklch", "oklch longer hue",
              "oklch increasing hue", "oklch decreasing hue"]
MIX_COLORS = [
    ("oklch(0.4 0.1 60)", "oklch(0.8 0.2 300)"),
    ("oklch(0.4 none 60)", "oklch(0.8 0.2 none)"),
    ("oklab(none 0.1 0.1 / 0.4)", "oklab(0.8 none 0.1 / none)"),
    ("oklch(0.4 0.1 60 / none)", "oklch(0.8 0.2 300 / none)"),
    ("red", "transparent"),
    # Which missing components another space takes over.
    ("lch(40 50 none)", "lch(80 none 120)"),
    ("lab(40 none 30)", "color(srgb none 0.5 0.2)"),
    ("lab(none 20 30)", "color(display-p3 0.3 none 0.2)"),
    ("lab(40 20 none)", "color(xyz 0.3 0.2 none)"),
    # What is left of the old functions inside a mix: their hue, `none`, channels
    # that are no whole bytes, and alpha.
    ("hsl(210.7 41.3% 33.3% / 0.3)", "hsl(none 50% 50%)"),
    ("hwb(none 20% 40%)", "rgb(10.4 20.6 30.5 / 0.3)"),
    ("hsl(30 0% 50%)", "blue"),
    ("hwb(30 50% 50%)", "blue"),
    ("hsl(from gray h s l)", "blue"),
]

# Relative colours with a channel out of range.
RELATIVE = ["hwb(from red h -50% 20%)", "hwb(from red h -50 20)", "hwb(from red h 20 -50)",
            "hsl(from red h -50 50)", "hsl(from red h -50% 50%)", "lch(from red l -5 h)",
            "oklab(from red -1 a b)", "lab(from red 150 a b)",
            # Nearly grey origins.
            "oklch(from #808182 l c h)", "oklch(from #808080 l c h)", "lch(from #808182 l c h)",
            "lch(from oklab(0.5 0.00004 0) l c h)", "hsl(from #808182 h s l)",
            "hsl(from #808080 h s l)", "hwb(from #808182 h w b)", "hwb(from #808080 h w b)",
            "lch(from lab(50 0 0) l 20 h)", "oklch(from oklab(0.5 0 0) l 0.1 h)",
            "oklch(from color(display-p3 0.5 0.5 0.5) l 0.1 h)",
            # What is left of the origin: channels that are no whole bytes, alpha,
            # the hue of a grey, and `none`.
            "rgb(from rgb(10.4 20.6 30.5) r g b)", "rgb(from rgb(10% 20% 30% / 0.3) r g b)",
            "rgb(from hsl(30 50% 50% / 0.3) r g b)", "rgb(from hwb(30 20% 40% / 0.3) r g b)",
            "hsl(from hsl(30 0% 50%) h 50% 50%)", "hwb(from hwb(30 50% 50%) h 20% 20%)",
            "rgb(from rgb(none 20 30) r g b)", "oklch(from hsl(none 50% 50%) l c h)",
            "oklch(from oklch(0.5 none 30) l c h)", "oklch(from oklch(0.5 0.1 30 / none) l c h)",
            "lab(from oklab(none 0.1 0.1) l a b)", "color(from color(srgb none 0.5 0.2) srgb r g b)"]
# Colours in the XYZ space, which show the curve and the primaries of a colour space.
RELATIVE += [f"color(from color({space} {value} {value} {value}) xyz-d50 x y z)"
             for space in ("a98-rgb", "prophoto-rgb") for value in ("0.01", "0.02", "0.1", "0.5", "0.9")]
RELATIVE += [f"color(from color({space} {primary}) xyz-d50 x y z)"
             for space in ("a98-rgb", "prophoto-rgb") for primary in ("1 0 0", "0 1 0", "0 0 1")]
RELATIVE += [f"color(from color(xyz-d50 0.0005 0.001 0.0015) {space} r g b)"
             for space in ("a98-rgb", "prophoto-rgb")]
# On each side of the chroma up to which a converted colour has no hue. The other
# colour has none either, so the mix shows it.
HUELESS = [f"color-mix(in {space}, {function}({lightness} {chroma} 0), "
           f"{space}({lightness} {other} none))"
           for space, function, lightness, other in (("oklch", "oklab", "0.5", "0.1"),
                                                     ("lch", "lab", "50", "10"))
           for chroma in ("0", "0.0199", "0.0201")]
# `hsl` and `hwb` mixes are sRGB colours: a grey takes the other colour's hue.
HUELESS += [f"color-mix(in {space}, color(srgb 0.5 0.5 {blue}), color(srgb 0.9 0.2 0.2))"
            for space in ("hsl", "hwb") for blue in ("0.5", "0.500001", "0.51")]
# Just below a full turn.
HUELESS += ["lch(50 20 359.99999)", "oklch(0.5 0.1 -0.000001)", "lch(from lch(50 20 -0.000001) l c h)",
            "color-mix(in lch, lch(50 20 359.99999), lch(50 20 359.99999))",
            "color-mix(in lch, lch(50 20 10.00001), lch(50 20 349.99998))"]
# How large, small and long numbers are printed.
PRINTED = ["color(srgb 1e-6 1.234567e-6 9.999996e-7)", "color(srgb 999999.5 1000000 1234567)",
           "color(srgb 1e20 1e21 -1e21)", "color(srgb 1e-10 -1e-7 1e-45)",
           "color(srgb 0.0000012345678 0.00001 0.00012345678)",
           "color(xyz 123456.7 -999999.6 1e10)", "color(srgb 3e38 1e39 1e-38)"]


def texts() -> list[str]:
    result = []
    shapes = [(lambda channels, name=name: f"{name}({channels})", channels, hue)
              for name, channels, hue in FUNCTIONS]
    shapes += [(lambda channels, space=space: f"color({space} {channels})",
                ("0.1", "0.4", "0.7"), None) for space in SPACES]
    for call, channels, hue in shapes:
        result.append(call(" ".join(channels)))
        for index in range(3):
            tried = HUES if index == hue else PERCENTAGES + NUMBERS
            for value in [*tried, "none", f"calc({channels[index]} + 1)"]:
                changed = list(channels)
                changed[index] = value
                result.append(call(" ".join(changed)))
        for value in ["0%", "50%", "100%"]:
            result.append(call(" ".join(channel if index == hue else value
                                        for index, channel in enumerate(channels))))
        result.append(call("none none none"))
        result.append(call("none none none / none"))
        for alpha in ALPHAS:
            result.append(call(" ".join(channels) + f" / {alpha}"))
        result.append(call(" ".join(channels) + "/0.5"))
        result.append(call(", ".join(channels)))
        result.append(call(", ".join(channels) + ", 0.5"))
        result.append(call(" ".join(channels[:2])))
        result.append(call(" ".join(channels) + " 0.5"))
    for space in MIX_SPACES:
        for a, b in MIX_COLORS:
            result.extend(mix.format(space=space, a=a, b=b) for mix in MIXES)
    return list(dict.fromkeys(result + RELATIVE + HUELESS + PRINTED))


SCRIPT = """
JSON.stringify(TEXTS.map(text => {
  const style = document.body.style;
  style.color = '';
  style.color = text;
  return style.color === '' ? null : getComputedStyle(document.body).color;
}))
"""


def main() -> int:
    args = recorded_pages.parser(__doc__.splitlines()[0]).parse_args()
    listed = texts()
    page = "<!DOCTYPE html><html><body></body></html>"
    results = recorded_pages.run(args, page, SCRIPT.replace("TEXTS", json.dumps(listed)))
    header = {"record": "the text and the computed color, or null when it is refused"}
    recorded_pages.write(args, "color-values-v1", header, "colors",
                         [list(row) for row in zip(listed, results, strict=True)])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
