#!/usr/bin/env python3
"""
run_all_pixel_comparisons.py — Run pixel comparisons for ALL test patterns.

For each test in the pixel_compare binary:
1. Render with our engine → openui.png
2. Generate matching HTML → test.html
3. Render with Chrome → chromium.png
4. Diff → result.json + diff.png
"""

import base64
from contextlib import ExitStack
import html
import hashlib
import json
import os
import re
import socket
import signal
import struct
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_ROOT = os.path.dirname(os.path.dirname(SCRIPT_DIR))
RESULTS_DIR = os.path.join(SCRIPT_DIR, "data", "pixel_comparison", "results")
PIXEL_COMPARE = os.environ.get(
    "DIV_PIXEL_COMPARE",
    os.path.join(PROJECT_ROOT, "target", "release", "pixel_compare"),
)
PIXEL_DIFF = os.path.join(SCRIPT_DIR, "pixel_diff.py")
# SP14: fontconfig that renders Ahem with zero antialiasing (binary {0,255}
# coverage, matching DivUi's rasterizer). It is applied only to IDs in the
# authoritative text-port manifest; the historical Ahem corpus keeps its
# existing environment. See data/fonts/ahem_noaa.conf and memory 0027.
AHEM_FONTCONFIG = os.path.join(SCRIPT_DIR, "data", "fonts", "ahem_noaa.conf")
REAL_FONTCONFIG = os.path.join(SCRIPT_DIR, "data", "fonts", "sp16_real_font.conf")
REAL_FONT_FREETYPE_DIR = os.path.join(
    SCRIPT_DIR, "data", "fonts", "sp16_linux_x86_64"
)
TEXT_PORTED_LIST = os.path.join(
    SCRIPT_DIR, "data", "wpt_ported", "text_ported_tests.json"
)
REAL_FONT_LIST = os.path.join(
    SCRIPT_DIR, "data", "wpt_ported", "sp16_real_font_tests.json"
)
FREETYPE_TEXT_LIST = os.path.join(
    SCRIPT_DIR, "data", "wpt_ported", "sp17_freetype_text_tests.json"
)
SP18_TARGET_LIST = os.path.join(
    PROJECT_ROOT, "tools", "wpt", "sp18_targets.json"
)
SP18_BLINK_FEATURES = (
    "CSSLineClamp,CSSLineClampLineBreakingEllipsis,"
    "CSSLineClampLinesAndHeight,CSSListCounterAccounting"
)

# Chrome binary detection
CHROME_DIRS = [
    os.path.join(PROJECT_ROOT, "chrome", "linux-147.0.7727.50", "chrome-linux64"),
    os.path.join(PROJECT_ROOT, "chrome"),
]

ANIMATION_FREEZE_STYLE = "*, *::before, *::after { animation-play-state: paused !important; }"
BODY_STYLE = f"* {{ margin: 0; padding: 0; box-sizing: content-box; }} {ANIMATION_FREEZE_STYLE} ::-webkit-scrollbar {{ display: none; }} html {{ overflow: hidden; }} body {{ margin: 0; padding: 20px; font-family: DejaVu Sans, sans-serif; font-size: 16px; color: black; background-color: white; }}"
ROOT_BODY_STYLE = f"* {{ margin: 0; padding: 0; box-sizing: content-box; }} {ANIMATION_FREEZE_STYLE} ::-webkit-scrollbar {{ display: none; }} body {{ margin: 0; padding: 20px; font-family: DejaVu Sans, sans-serif; font-size: 16px; }}"
RASTER_TIMEOUT_SECONDS = 300


def _consume_openui_directives(template):
    """Decode inert fixture metadata from the start of a WPT template."""
    root_aware = False
    values = {
        "FINAL_HTML_ATTRS": {},
        "FINAL_BODY_ATTRS": {},
        "FINAL_SCROLLS": [],
        "FINAL_MODALS": [],
    }
    while True:
        if template.startswith("<!--OPENUI_ROOT_AWARE-->\n"):
            root_aware = True
            template = template[len("<!--OPENUI_ROOT_AWARE-->\n"):]
            continue
        match = re.match(
            r"<!--OPENUI_(FINAL_HTML_ATTRS|FINAL_BODY_ATTRS|FINAL_SCROLLS|FINAL_MODALS):"
            r"([A-Za-z0-9_=-]+)-->\n?",
            template,
        )
        if match is None:
            break
        try:
            values[match.group(1)] = json.loads(
                base64.urlsafe_b64decode(match.group(2)).decode("utf-8")
            )
        except (ValueError, UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise ValueError("invalid DivUi final-state directive") from exc
        template = template[match.end():]
    if not isinstance(values["FINAL_HTML_ATTRS"], dict):
        raise ValueError("final html attributes must be an object")
    if not isinstance(values["FINAL_BODY_ATTRS"], dict):
        raise ValueError("final body attributes must be an object")
    if not isinstance(values["FINAL_SCROLLS"], list):
        raise ValueError("final scroll state must be an array")
    if not isinstance(values["FINAL_MODALS"], list) or not all(
        isinstance(marker, str) and re.fullmatch(r"[0-9]+", marker)
        for marker in values["FINAL_MODALS"]
    ):
        raise ValueError("final modal dialogs must be an array of ranks")
    return template, root_aware, values


def _html_attributes(values):
    result = []
    for name, value in values.items():
        if not isinstance(name, str) or re.fullmatch(r"on[a-z]+", name, re.I):
            raise ValueError("invalid final-state attribute name")
        if value is None:
            result.append(f" {name}")
        else:
            result.append(f' {name}="{html.escape(str(value), quote=True)}"')
    return "".join(result)


def build_html_document(template):
    """Wrap a comparison template without exposing reset CSS as renderable text."""
    # Tests such as `* { display: contents }` can otherwise override the UA
    # display:none of the injected <style> element and paint BODY_STYLE itself.
    # Inline !important is runner-owned and keeps the reset node non-rendered
    # while its stylesheet continues to participate normally.
    template, root_aware, directives = _consume_openui_directives(template)
    harness_style = ROOT_BODY_STYLE if root_aware else BODY_STYLE
    html_attrs = _html_attributes(directives["FINAL_HTML_ATTRS"])
    body_attrs = _html_attributes(directives["FINAL_BODY_ATTRS"])
    modal_script = ""
    if directives["FINAL_MODALS"]:
        # The lowered script's modal dialogs, in top-layer order (RFC 0015).
        modal_json = json.dumps(directives["FINAL_MODALS"], separators=(",", ":"))
        modal_script = (
            '<script style="display:none!important">'
            f"for(const m of {modal_json}){{document.querySelector("
            "`dialog[data-openui-final-modal=\"${m}\"]`).showModal()}"
            "</script>"
        )
    scroll_script = ""
    if directives["FINAL_SCROLLS"]:
        scroll_json = json.dumps(
            directives["FINAL_SCROLLS"], separators=(",", ":")
        ).replace("<", "\\u003c")
        scroll_script = (
            '<script style="display:none!important">'
            f"for(const s of {scroll_json}){{const n=document.querySelector("
            "`[data-openui-final-scroll=\"${s.marker}\"]`);"
            "if(n){n.scrollLeft=s.left;n.scrollTop=s.top}}"
            "</script>"
        )
    return (
        f"<!DOCTYPE html><html{html_attrs}><head>"
        f'<style style="display:none!important">{harness_style}</style>'
        f"</head><body{body_attrs}>{template}{modal_script}{scroll_script}</body></html>"
    )

# HTML templates for each test pattern.
# Each template is the inner <body> content.  BODY_STYLE provides the CSS reset
# (* { margin:0; padding:0; box-sizing:content-box }) and body defaults that
# mirror base_doc() in pixel-compare/src/main.rs.
#
# Rules applied when generating these templates:
#   - add_block(doc, parent, w, h, color) → <div style='width:Wpx;height:Hpx;background-color:COLOR;'>
#   - add_text_block(doc, parent, text)   → <div style='margin-bottom:10px;'>TEXT</div>
#   - ElementTag::Div  → <div>   (display:block by default)
#   - ElementTag::Span → <span>  (display:inline by default)
#   - Only use <p>/<pre> if the Rust builder explicitly creates them (none do).
#   - When the viewport (vp) needs extra styles (e.g. position:relative), a
#     <style>body{…}</style> override is prepended to the template.

HTML_TEMPLATES = {
    # ── SP12 Display ─────────────────────────────────────────────────
    "sp12/display_outer_block": "<div style='width:200px;height:100px;background-color:red;'></div>",
    "sp12/display_outer_inline": "<div style='display:inline-block;width:120px;height:30px;background-color:rgb(0,128,0);'></div>",
    "sp12/display_outer_inline_block": "<div style='display:inline-block;width:150px;height:80px;background-color:blue;'></div>",
    "sp12/display_outer_none": "<div style='display:none;width:200px;height:100px;background-color:red;'></div>",
    "sp12/display_inner_flow_root": "<div style='display:flow-root;width:200px;height:100px;background-color:teal;'></div>",

    # ── SP12 Position ────────────────────────────────────────────────
    "sp12/position_static": "<div style='width:200px;height:100px;background-color:red;'></div><div style='width:200px;height:100px;background-color:blue;'></div>",
    "sp12/position_relative": "<div style='width:100px;height:100px;background-color:blue;position:relative;top:20px;left:30px;'></div>",
    "sp12/position_absolute": "<style>body{position:relative;}</style><div style='width:100px;height:100px;background-color:red;position:absolute;top:50px;left:50px;'></div>",
    "sp12/position_fixed": "<div style='width:100px;height:100px;background-color:red;position:fixed;top:10px;right:10px;'></div>",

    # ── SP12 Float ───────────────────────────────────────────────────
    "sp12/float_left": "<div style='width:100px;height:100px;background-color:green;float:left;'></div><div style='overflow:hidden;height:50px;background-color:rgb(33,150,243);'></div>",
    "sp12/float_right": "<div style='width:100px;height:100px;background-color:green;float:right;'></div><div style='overflow:hidden;height:50px;background-color:rgb(33,150,243);'></div>",
    "sp12/float_none": "<div style='width:100px;height:100px;background-color:green;float:none;'></div>",
    "sp12/clear_left": "<div style='width:100px;height:80px;background-color:red;float:left;'></div><div style='width:200px;height:50px;background-color:blue;clear:left;'></div>",
    "sp12/clear_right": "<div style='width:100px;height:80px;background-color:red;float:right;'></div><div style='width:200px;height:50px;background-color:blue;clear:right;'></div>",
    "sp12/clear_both": "<div style='width:100px;height:80px;background-color:red;float:left;'></div><div style='width:100px;height:60px;background-color:green;float:right;'></div><div style='width:200px;height:50px;background-color:blue;clear:both;'></div>",

    # ── SP12 Box Model ───────────────────────────────────────────────
    "sp12/margin_positive": "<div style='width:100px;height:100px;background-color:red;margin:20px;'></div><div style='width:100px;height:50px;background-color:blue;'></div>",
    "sp12/margin_negative": "<div style='width:200px;height:100px;background-color:red;'></div><div style='width:200px;height:100px;background-color:blue;margin-top:-30px;'></div>",
    "sp12/margin_auto": "<div style='width:200px;height:100px;background-color:red;margin-left:auto;margin-right:auto;'></div>",
    "sp12/margin_collapsing_siblings": "<div style='width:200px;height:50px;background-color:red;margin-bottom:30px;'></div><div style='width:200px;height:50px;background-color:blue;margin-top:20px;'></div>",
    "sp12/padding_basic": "<div style='background-color:rgb(200,200,200);padding:20px 30px;'><div style='width:100px;height:60px;background-color:red;'></div></div>",
    "sp12/border_basic": "<div style='width:150px;height:100px;background-color:rgb(240,240,240);border:3px solid black;'></div>",
    "sp12/box_sizing_content_box": "<div style='width:200px;height:100px;background-color:red;box-sizing:content-box;padding:10px;border:2px solid black;'></div>",
    "sp12/box_sizing_border_box": "<div style='width:200px;height:100px;background-color:red;box-sizing:border-box;padding:10px;border:2px solid black;'></div>",

    # ── SP12 Sizing ──────────────────────────────────────────────────
    "sp12/width_fixed_px": "<div style='width:300px;height:100px;background-color:red;'></div>",
    "sp12/height_fixed_px": "<div style='width:200px;height:150px;background-color:blue;'></div>",
    "sp12/width_percent": "<div style='width:50%;height:100px;background-color:red;'></div>",
    "sp12/min_width": "<div style='width:50px;min-width:200px;height:100px;background-color:red;'></div>",
    "sp12/max_width": "<div style='width:500px;max-width:200px;height:100px;background-color:red;'></div>",
    "sp12/min_height": "<div style='width:200px;height:30px;min-height:100px;background-color:blue;'></div>",
    "sp12/max_height": "<div style='width:200px;height:500px;max-height:100px;background-color:blue;'></div>",

    # ── SP12 Overflow ────────────────────────────────────────────────
    "sp12/overflow_visible": "<div style='width:100px;height:50px;overflow:visible;background-color:rgb(200,200,200);'><div style='width:200px;height:200px;background-color:red;'></div></div>",
    "sp12/overflow_hidden": "<div style='width:100px;height:50px;overflow:hidden;background-color:rgb(200,200,200);'><div style='width:200px;height:200px;background-color:red;'></div></div>",

    # ── SP12 Flexbox ─────────────────────────────────────────────────
    "sp12/flex_direction_row": "<div style='display:flex;flex-direction:row;width:400px;height:100px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_direction_column": "<div style='display:flex;flex-direction:column;width:200px;height:300px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_justify_start": "<div style='display:flex;justify-content:flex-start;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:60px;height:60px;background-color:red;'></div><div style='width:60px;height:60px;background-color:blue;'></div></div>",
    "sp12/flex_justify_center": "<div style='display:flex;justify-content:center;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:60px;height:60px;background-color:red;'></div><div style='width:60px;height:60px;background-color:blue;'></div></div>",
    "sp12/flex_justify_space_between": "<div style='display:flex;justify-content:space-between;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:60px;height:60px;background-color:red;'></div><div style='width:60px;height:60px;background-color:blue;'></div><div style='width:60px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_align_center": "<div style='display:flex;align-items:center;width:400px;height:150px;background-color:rgb(220,220,220);'><div style='width:80px;height:40px;background-color:red;'></div><div style='width:80px;height:80px;background-color:blue;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_align_stretch": "<div style='display:flex;align-items:stretch;width:400px;height:150px;background-color:rgb(220,220,220);'><div style='width:80px;background-color:red;'></div><div style='width:80px;background-color:blue;'></div></div>",
    "sp12/flex_wrap_basic": "<div style='display:flex;flex-wrap:wrap;width:200px;background-color:rgb(220,220,220);'><div style='width:80px;height:50px;background-color:red;'></div><div style='width:80px;height:50px;background-color:blue;'></div><div style='width:80px;height:50px;background-color:green;'></div><div style='width:80px;height:50px;background-color:orange;'></div></div>",
    "sp12/flex_grow_equal": "<div style='display:flex;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='flex-grow:1;height:60px;background-color:red;'></div><div style='flex-grow:1;height:60px;background-color:blue;'></div><div style='flex-grow:1;height:60px;background-color:green;'></div></div>",
    "sp12/flex_gap": "<div style='display:flex;column-gap:20px;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",

    # ── SP12 Visual / Stacking ───────────────────────────────────────
    "sp12/z_index_stacking": "<style>body{position:relative;}</style><div style='width:150px;height:150px;background-color:red;position:absolute;top:20px;left:20px;z-index:1;'></div><div style='width:150px;height:150px;background-color:blue;position:absolute;top:60px;left:60px;z-index:2;'></div>",
    "sp12/opacity_basic": "<div style='width:200px;height:100px;background-color:red;opacity:0.5;'></div><div style='width:200px;height:100px;background-color:blue;'></div>",
    "sp12/border_radius": "<div style='width:200px;height:200px;background-color:red;border-radius:20px;'></div>",
    "sp12/visibility_hidden": "<div style='width:200px;height:50px;background-color:red;'></div><div style='width:200px;height:50px;background-color:blue;visibility:hidden;'></div><div style='width:200px;height:50px;background-color:green;'></div>",
    "sp12/nested_blocks": "<div style='width:300px;padding:10px;background-color:rgb(200,200,200);'><div style='padding:10px;background-color:rgb(150,150,200);'><div style='width:100px;height:60px;background-color:red;'></div><div style='width:100px;height:60px;background-color:blue;'></div></div></div>",

    # ── SP12 Sticky Positioning ──────────────────────────────────────
    "sp12/position_sticky_top": "<div style='width:400px;height:300px;background-color:#f0f0f0;'><div style='position:sticky;top:10px;width:100px;height:30px;background-color:#4CAF50;'></div></div>",
    "sp12/position_sticky_bottom": "<div style='width:400px;height:300px;background-color:#f0f0f0;'><div style='position:sticky;bottom:10px;width:100px;height:30px;background-color:#4CAF50;'></div></div>",

    # ── SP12 Multicol ────────────────────────────────────────────────
    "sp12/multicol_2_columns": "<div style='column-count:2;column-gap:20px;width:400px;background-color:#f0f0f0;'><div style='width:180px;height:50px;background-color:#F44336;'></div><div style='width:180px;height:50px;background-color:#4CAF50;'></div><div style='width:180px;height:50px;background-color:#2196F3;'></div><div style='width:180px;height:50px;background-color:#FF9800;'></div></div>",
    "sp12/multicol_column_width": "<div style='column-width:150px;width:400px;background-color:#f0f0f0;'><div style='width:140px;height:50px;background-color:#F44336;'></div><div style='width:140px;height:50px;background-color:#4CAF50;'></div><div style='width:140px;height:50px;background-color:#2196F3;'></div><div style='width:140px;height:50px;background-color:#FF9800;'></div></div>",
    "sp12/multicol_column_gap": "<div style='column-count:2;column-gap:40px;width:400px;background-color:#f0f0f0;'><div style='width:170px;height:50px;background-color:#F44336;'></div><div style='width:170px;height:50px;background-color:#4CAF50;'></div><div style='width:170px;height:50px;background-color:#2196F3;'></div><div style='width:170px;height:50px;background-color:#FF9800;'></div></div>",

    # ── SP12 Flex Advanced ───────────────────────────────────────────
    "sp12/flex_direction_row_reverse": "<div style='display:flex;flex-direction:row-reverse;width:400px;height:100px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:#F44336;'></div><div style='width:80px;height:60px;background-color:#4CAF50;'></div><div style='width:80px;height:60px;background-color:#2196F3;'></div></div>",
    "sp12/flex_direction_column_reverse": "<div style='display:flex;flex-direction:column-reverse;width:200px;height:300px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:#F44336;'></div><div style='width:80px;height:60px;background-color:#4CAF50;'></div><div style='width:80px;height:60px;background-color:#2196F3;'></div></div>",
    "sp12/flex_wrap_reverse": "<div style='display:flex;flex-wrap:wrap-reverse;width:200px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:#F44336;'></div><div style='width:80px;height:60px;background-color:#4CAF50;'></div><div style='width:80px;height:60px;background-color:#2196F3;'></div><div style='width:80px;height:60px;background-color:#FF9800;'></div></div>",
    "sp12/flex_justify_space_around": "<div style='display:flex;justify-content:space-around;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:60px;height:40px;background-color:#F44336;'></div><div style='width:60px;height:40px;background-color:#4CAF50;'></div><div style='width:60px;height:40px;background-color:#2196F3;'></div></div>",
    "sp12/flex_justify_space_evenly": "<div style='display:flex;justify-content:space-evenly;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:60px;height:40px;background-color:#F44336;'></div><div style='width:60px;height:40px;background-color:#4CAF50;'></div><div style='width:60px;height:40px;background-color:#2196F3;'></div></div>",

    # ── SP12 Margin Collapsing Advanced ──────────────────────────────
    "sp12/margin_collapsing_parent_child": "<div style='width:200px;background-color:rgb(200,200,200);'><div style='width:100px;height:50px;background-color:#F44336;margin-top:30px;'></div></div><div style='width:200px;height:50px;background-color:#2196F3;'></div>",
    "sp12/margin_collapsing_through_empty": "<div style='width:200px;height:50px;background-color:#F44336;margin-bottom:20px;'></div><div style='margin-top:15px;margin-bottom:25px;'></div><div style='width:200px;height:50px;background-color:#2196F3;margin-top:10px;'></div>",

    # ── SP12 Overflow Axes ───────────────────────────────────────────
    "sp12/overflow_scroll": "<style>::-webkit-scrollbar{display:none}</style><div style='width:200px;height:100px;overflow:scroll;background-color:#f0f0f0;'><div style='width:180px;height:200px;background-color:#F44336;'></div></div>",
    "sp12/overflow_auto": "<style>::-webkit-scrollbar{display:none}</style><div style='width:200px;height:100px;overflow:auto;background-color:#f0f0f0;'><div style='width:180px;height:200px;background-color:#F44336;'></div></div>",

    # ── SP12 Aspect Ratio ────────────────────────────────────────────
    "sp12/aspect_ratio_basic": "<div style='width:200px;aspect-ratio:2/1;background-color:#9C27B0;'></div>",

    # ── SP11 Text Decoration ─────────────────────────────────────────
    "sp11/text_decoration_underline": "<div style='margin-bottom:10px;text-decoration-line:underline;'>This text has an underline decoration</div>",
    "sp11/text_decoration_overline": "<div style='margin-bottom:10px;text-decoration-line:overline;'>This text has an overline decoration</div>",
    "sp11/text_decoration_line_through": "<div style='margin-bottom:10px;text-decoration-line:line-through;'>This text has a line-through decoration</div>",
    "sp11/text_decoration_combined": "<div style='margin-bottom:10px;text-decoration-line:underline overline line-through;'>This text has underline + overline + line-through</div>",

    # ── SP11 Font Weight & Style ─────────────────────────────────────
    "sp11/font_weight_normal": "<div style='margin-bottom:10px;font-weight:normal;'>Normal weight (400) text sample</div>",
    "sp11/font_weight_bold": "<div style='margin-bottom:10px;font-weight:bold;'>Bold weight (700) text sample</div>",
    "sp11/font_style_normal": "<div style='margin-bottom:10px;font-style:normal;'>Normal style text sample</div>",
    "sp11/font_style_italic": "<div style='margin-bottom:10px;font-style:italic;'>Italic style text sample</div>",

    # ── SP11 Font Size ───────────────────────────────────────────────
    "sp11/font_size_small": "<div style='margin-bottom:10px;font-size:12px;'>Small text at 12px font size</div>",
    "sp11/font_size_medium": "<div style='margin-bottom:10px;font-size:16px;'>Medium text at 16px font size (default)</div>",
    "sp11/font_size_large": "<div style='margin-bottom:10px;font-size:24px;'>Large text at 24px font size</div>",
    "sp11/font_size_xlarge": "<div style='margin-bottom:10px;font-size:32px;'>Extra large text at 32px</div>",

    # ── SP11 Text Align ──────────────────────────────────────────────
    "sp11/text_align_left": "<div style='margin-bottom:10px;text-align:left;width:400px;background-color:rgb(230,230,230);'>Left-aligned text in a block</div>",
    "sp11/text_align_center": "<div style='margin-bottom:10px;text-align:center;width:400px;background-color:rgb(230,230,230);'>Center-aligned text in a block</div>",
    "sp11/text_align_right": "<div style='margin-bottom:10px;text-align:right;width:400px;background-color:rgb(230,230,230);'>Right-aligned text in a block</div>",
    "sp11/text_align_justify": "<div style='margin-bottom:10px;text-align:justify;width:300px;background-color:rgb(230,230,230);'>Justified text stretches words across the full width of the container block so that both edges are flush.</div>",

    # ── SP11 Text Transform ──────────────────────────────────────────
    "sp11/text_transform_uppercase": "<div style='margin-bottom:10px;text-transform:uppercase;'>this text should be uppercase</div>",
    "sp11/text_transform_lowercase": "<div style='margin-bottom:10px;text-transform:lowercase;'>THIS TEXT SHOULD BE LOWERCASE</div>",
    "sp11/text_transform_capitalize": "<div style='margin-bottom:10px;text-transform:capitalize;'>capitalize each word in this sentence</div>",

    # ── SP11 Text Indent ─────────────────────────────────────────────
    "sp11/text_indent_positive": "<div style='margin-bottom:10px;text-indent:40px;width:300px;background-color:rgb(230,230,230);'>This paragraph has a positive 40px text-indent on the first line. The second line wraps normally without indent.</div>",
    "sp11/text_indent_negative": "<div style='margin-bottom:10px;text-indent:-20px;width:300px;padding-left:30px;background-color:rgb(230,230,230);'>This paragraph has a negative -20px text-indent (hanging indent) on the first line.</div>",

    # ── SP11 Letter & Word Spacing ───────────────────────────────────
    "sp11/letter_spacing_positive": "<div style='margin-bottom:10px;letter-spacing:5px;'>Wide letter spacing</div><div style='margin-bottom:10px;'>Normal letter spacing for comparison</div>",
    "sp11/letter_spacing_negative": "<div style='margin-bottom:10px;letter-spacing:-1px;'>Tight letter spacing</div><div style='margin-bottom:10px;'>Normal letter spacing for comparison</div>",
    "sp11/word_spacing_positive": "<div style='margin-bottom:10px;word-spacing:15px;'>Extra space between words in this sentence</div><div style='margin-bottom:10px;'>Normal word spacing for comparison</div>",

    # ── SP11 Line Height ─────────────────────────────────────────────
    "sp11/line_height_normal": "<div style='margin-bottom:10px;line-height:normal;width:300px;background-color:rgb(230,230,230);'>Line height normal. This is a multi-line paragraph to demonstrate the default line spacing between lines of text.</div>",
    "sp11/line_height_number": "<div style='margin-bottom:10px;line-height:2;width:300px;background-color:rgb(230,230,230);'>Line height 2.0. This is a multi-line paragraph to demonstrate double line spacing between lines of text.</div>",
    "sp11/line_height_length": "<div style='margin-bottom:10px;line-height:30px;width:300px;background-color:rgb(230,230,230);'>Line height 30px. This is a multi-line paragraph to demonstrate fixed 30px line spacing between lines.</div>",

    # ── SP11 White Space ─────────────────────────────────────────────
    "sp11/white_space_normal": "<div style='margin-bottom:10px;white-space:normal;width:300px;background-color:rgb(230,230,230);'>White space   normal:   multiple    spaces   and\nnewlines   collapse   into   single   spaces.</div>",
    "sp11/white_space_nowrap": "<div style='margin-bottom:10px;white-space:nowrap;width:200px;background-color:rgb(230,230,230);'>White space nowrap: this long text should not wrap to the next line even if it overflows the container.</div>",
    "sp11/white_space_pre": "<div style='margin-bottom:10px;white-space:pre;background-color:rgb(230,230,230);'>White space pre:\n  indented line\n  preserves   spaces\n    and newlines</div>",
    "sp11/white_space_pre_wrap": "<div style='margin-bottom:10px;white-space:pre-wrap;width:300px;background-color:rgb(230,230,230);'>White space pre-wrap:\n  preserves   spaces\n  but also   wraps   long lines when they exceed the container width limit.</div>",
    "sp11/white_space_pre_line": "<div style='margin-bottom:10px;white-space:pre-line;width:300px;background-color:rgb(230,230,230);'>White space pre-line:\n  collapses   spaces\n  but   preserves\n  newlines and wraps.</div>",

    # ── SP11 Color ───────────────────────────────────────────────────
    "sp11/color_red": "<div style='margin-bottom:10px;color:red;'>This text is rendered in red color</div>",
    "sp11/color_blue": "<div style='margin-bottom:10px;color:blue;'>This text is rendered in blue color</div>",
    "sp11/color_green": "<div style='margin-bottom:10px;color:green;'>This text is rendered in green color</div>",
    "sp11/color_custom": "<div style='margin-bottom:10px;color:rgb(139,0,139);'>This text is rendered in custom purple (#8B008B)</div>",

    # ── SP11 Text Shadow & Overflow ──────────────────────────────────
    "sp11/text_shadow_basic": "<div style='margin-bottom:10px;font-size:24px;text-shadow:2px 2px 4px rgba(0,0,0,0.502);'>Text with a shadow effect</div>",
    "sp11/text_overflow_ellipsis": "<div style='margin-bottom:10px;width:200px;white-space:nowrap;overflow-x:hidden;text-overflow:ellipsis;background-color:rgb(230,230,230);'>This text overflows its container and should show an ellipsis at the end</div>",

    # ── SP11 Text Decoration Style ──────────────────────────────────
    "sp11/text_decoration_style_solid": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-style:solid;'>Hello World</div>",
    "sp11/text_decoration_style_double": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-style:double;'>Hello World</div>",
    "sp11/text_decoration_style_dotted": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-style:dotted;'>Hello World</div>",
    "sp11/text_decoration_style_dashed": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-style:dashed;'>Hello World</div>",
    "sp11/text_decoration_style_wavy": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-style:wavy;'>Hello World</div>",

    # ── SP11 Text Decoration Skip-Ink ───────────────────────────────
    "sp11/text_decoration_skip_ink_auto": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-skip-ink:auto;'>Typography</div>",
    "sp11/text_decoration_skip_ink_none": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-skip-ink:none;'>Typography</div>",

    # ── SP11 Text Decoration Metrics ────────────────────────────────
    "sp11/text_decoration_color_red": "<div style='margin-bottom:10px;color:blue;text-decoration:underline;text-decoration-color:red;'>Hello World</div>",
    "sp11/text_decoration_thickness_3px": "<div style='margin-bottom:10px;text-decoration:underline;text-decoration-thickness:3px;'>Hello World</div>",
    "sp11/text_underline_offset_5px": "<div style='margin-bottom:10px;text-decoration:underline;text-underline-offset:5px;'>Hello World</div>",

    # ── SP11 Font Family ────────────────────────────────────────────
    "sp11/font_family_serif": "<div style='margin-bottom:10px;font-family:serif;'>Hello World</div>",
    "sp11/font_family_monospace": "<div style='margin-bottom:10px;font-family:monospace;'>Hello World</div>",

    # ── SP11 Word Spacing Negative ──────────────────────────────────
    "sp11/word_spacing_negative": "<div style='margin-bottom:10px;word-spacing:-3px;'>The quick brown fox</div>",

    # ── SP11 Line Height Percentage ─────────────────────────────────
    "sp11/line_height_percentage": "<div style='margin-bottom:10px;line-height:200%;width:300px;background-color:rgb(230,230,230);'>Line height 200%. This is a multi-line paragraph to demonstrate percentage-based line spacing between lines of text.</div>",

    # ── SP11 Text Shadow Offset ─────────────────────────────────────
    "sp11/text_shadow_offset": "<div style='margin-bottom:10px;text-shadow:3px 3px 0 red;'>Shadow</div>",

    # ── SP13 Inline Basic ────────────────────────────────────────────
    "sp13/inline_single_span": "<span style='font-family:Ahem;font-size:20px;color:black;'>Xpqg</span>",
    "sp13/inline_multiple_spans": "<span style='color:red;'>First span </span><span style='color:blue;'>Second span </span><span style='color:green;'>Third span</span>",
    "sp13/inline_nested_spans": "<span style='color:blue;'>Outer <span style='color:red;font-weight:bold;'>inner bold red</span></span><span style='color:blue;'> outer again</span>",

    # ── SP13 Line Breaking ───────────────────────────────────────────
    "sp13/line_breaking_normal_wrap": "<div style='width:200px;background-color:rgb(230,230,230);'><span>This is a long line of text that should naturally wrap at word boundaries within the container</span></div>",
    "sp13/line_breaking_nowrap": "<div style='width:200px;white-space:nowrap;overflow-x:hidden;background-color:rgb(230,230,230);'><span>This text should not wrap and may be clipped by overflow hidden</span></div>",
    "sp13/line_breaking_break_word": "<div style='width:150px;overflow-wrap:break-word;background-color:rgb(230,230,230);'><span>Supercalifragilisticexpialidocious should break mid-word</span></div>",

    # ── SP13 Vertical Align ──────────────────────────────────────────
    "sp13/vertical_align_baseline": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:baseline;background-color:rgb(255,200,200);'>baseline</span></div>",
    "sp13/vertical_align_middle": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:middle;background-color:rgb(255,200,200);'>middle</span></div>",
    "sp13/vertical_align_top": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:top;background-color:rgb(255,200,200);'>top</span></div>",
    "sp13/vertical_align_bottom": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:bottom;background-color:rgb(255,200,200);'>bottom</span></div>",
    "sp13/vertical_align_super": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:super;background-color:rgb(255,200,200);'>super</span></div>",
    "sp13/vertical_align_sub": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:sub;background-color:rgb(255,200,200);'>sub</span></div>",

    # ── SP13 Inline Block ────────────────────────────────────────────
    "sp13/inline_block_basic": "<span>Text before </span><div style='display:inline-block;width:80px;height:40px;background-color:red;'></div><span> text after</span>",
    "sp13/inline_block_vertical_align": "<div style='background-color:rgb(230,230,230);'><span>Aligned: </span><div style='display:inline-block;width:60px;height:60px;background-color:blue;vertical-align:middle;'></div><span> middle-aligned inline-block</span></div>",

    # ── SP13 Mixed Content ───────────────────────────────────────────
    "sp13/mixed_block_inline": "<div style='width:300px;height:40px;background-color:rgb(200,220,255);'><span>Block element with text</span></div><span style='color:red;'>Inline span after block </span><div style='width:300px;height:40px;background-color:rgb(220,255,200);'></div>",

    # ── SP13 White Space Handling ────────────────────────────────────
    "sp13/white_space_collapsing": "<div style='width:300px;background-color:rgb(230,230,230);'><span>  Multiple  </span><span>  spaces  </span><span>  should  </span><span>  collapse  </span></div>",
    "sp13/white_space_preserving": "<div style='width:400px;white-space:pre;background-color:rgb(230,230,230);'><span>  Preserved   spaces   and\n  newlines  </span></div>",

    # ── SP13 Inline Decoration ───────────────────────────────────────
    "sp13/inline_background_color": "<span>Normal text </span><span style='background-color:yellow;'>highlighted span</span><span> normal text</span>",
    "sp13/inline_padding": "<span>Before </span><span style='padding:4px 12px;background-color:rgb(200,230,255);'>padded inline</span><span> after</span>",
    "sp13/inline_border": "<span>Before </span><span style='border:2px solid red;padding-left:6px;padding-right:6px;'>bordered inline</span><span> after</span>",

    # ── SP13 First-Letter / First-Line ─────────────────────────────────
    "sp13/first_letter_basic": "<div><span style='font-size:2em;color:#F44336;'>L</span>orem ipsum dolor sit amet</div>",
    "sp13/first_line_basic": "<div style='width:250px;'><div style='width:250px;'><span style='color:#2196F3;font-weight:bold;'>The first line is styled differently</span> and the remaining text uses the default paragraph style for subsequent lines</div></div>",

    # ── SP13 Word Break ────────────────────────────────────────────────
    "sp13/word_break_break_all": "<div style='width:100px;word-break:break-all;background-color:rgb(230,230,230);'>Supercalifragilisticexpialidocious</div>",
    "sp13/overflow_wrap_break_word": "<div style='width:100px;overflow-wrap:break-word;background-color:rgb(230,230,230);'>Supercalifragilisticexpialidocious</div>",

    # ── SP13 Vertical Align Extended ───────────────────────────────────
    "sp13/vertical_align_text_top": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:text-top;background-color:rgb(255,200,200);'>text-top</span></div>",
    "sp13/vertical_align_text_bottom": "<div style='background-color:rgb(230,230,230);line-height:60px;'><span style='font-size:32px;'>Big </span><span style='font-size:12px;vertical-align:text-bottom;background-color:rgb(255,200,200);'>text-bottom</span></div>",

    # ── SP13 Line Breaking Extended ────────────────────────────────────
    "sp13/line_breaking_overflow_wrap": "<div style='width:150px;overflow-wrap:anywhere;background-color:rgb(230,230,230);'>https://example.com/very/long/path/to/resource/that/should/break</div>",
    "sp13/line_breaking_hyphens_auto": "<div style='width:120px;hyphens:auto;background-color:rgb(230,230,230);' lang='en'>Incomprehensibilities and internationalization are long words</div>",

    # ── SP13 Box Decoration Break ──────────────────────────────────────
    "sp13/inline_box_multiline": "<div style='width:200px;'><span style='background-color:rgb(200,230,255);padding:4px 8px;box-decoration-break:clone;-webkit-box-decoration-break:clone;'>This inline span has background and padding and wraps to multiple lines</span></div>",

    # ── SP13 Float Interaction ─────────────────────────────────────────
    "sp13/inline_with_float": "<div style='width:300px;overflow:hidden;'><div style='float:left;width:80px;height:80px;background-color:rgb(255,200,200);margin-right:10px;'></div><span>Inline text wraps around the floated box. More text to ensure wrapping below the float.</span></div>",

    # ── SP12 Sticky Positioning Extended ──────────────────────────────
    "sp12/position_sticky_left": "<div style='width:400px;height:300px;background-color:#f0f0f0;'><div style='position:sticky;left:20px;width:50px;height:50px;background-color:#4CAF50;'></div></div>",
    "sp12/position_sticky_right": "<div style='width:400px;height:300px;background-color:#f0f0f0;'><div style='position:sticky;right:20px;width:50px;height:50px;background-color:#4CAF50;'></div></div>",

    # ── SP12 Multicol Extended ────────────────────────────────────────
    "sp12/multicol_column_rule": "<div style='column-count:2;column-gap:20px;column-rule:2px solid red;width:400px;background-color:#f0f0f0;'><div style='width:180px;height:50px;background-color:#F44336;'></div><div style='width:180px;height:50px;background-color:#4CAF50;'></div><div style='width:180px;height:50px;background-color:#2196F3;'></div><div style='width:180px;height:50px;background-color:#FF9800;'></div></div>",
    "sp12/multicol_column_span": "<div style='column-count:2;column-gap:20px;width:400px;background-color:#f0f0f0;'><div style='width:380px;height:20px;background-color:#2196F3;column-span:all;'></div><div style='width:180px;height:50px;background-color:#F44336;'></div><div style='width:180px;height:50px;background-color:#4CAF50;'></div></div>",
    "sp12/multicol_column_fill_auto": "<div style='column-count:2;column-fill:auto;height:150px;width:400px;background-color:#f0f0f0;'><div style='width:180px;height:50px;background-color:#F44336;'></div><div style='width:180px;height:50px;background-color:#4CAF50;'></div><div style='width:180px;height:50px;background-color:#2196F3;'></div></div>",
    "sp12/multicol_column_fill_balance": "<div style='column-count:2;column-fill:balance;width:400px;background-color:#f0f0f0;'><div style='width:180px;height:50px;background-color:#F44336;'></div><div style='width:180px;height:50px;background-color:#4CAF50;'></div><div style='width:180px;height:50px;background-color:#2196F3;'></div></div>",

    # ── SP12 Position Offsets ─────────────────────────────────────────
    "sp12/position_absolute_top_left": "<style>body{position:relative;}</style><div style='width:100px;height:100px;background-color:red;position:absolute;top:10px;left:10px;'></div>",
    "sp12/position_absolute_bottom_right": "<div style='position:relative;width:400px;height:300px;background-color:rgb(240,240,240);'><div style='width:100px;height:100px;background-color:blue;position:absolute;bottom:10px;right:10px;'></div></div>",
    "sp12/position_relative_top_left": "<div style='width:100px;height:100px;background-color:#4CAF50;position:relative;top:10px;left:10px;'></div>",
    "sp12/position_absolute_percent": "<div style='position:relative;width:400px;height:300px;background-color:rgb(240,240,240);'><div style='width:100px;height:100px;background-color:#9C27B0;position:absolute;top:10%;left:10%;'></div></div>",

    # ── SP12 Overflow Axis ────────────────────────────────────────────
    "sp12/overflow_x_hidden": "<div style='width:150px;height:80px;overflow-x:hidden;background-color:rgb(200,200,200);'><div style='width:300px;height:60px;background-color:red;'></div></div>",
    "sp12/overflow_y_hidden": "<div style='width:150px;height:80px;overflow-y:hidden;background-color:rgb(200,200,200);'><div style='width:130px;height:200px;background-color:blue;'></div></div>",
    "sp12/overflow_x_scroll": "<style>::-webkit-scrollbar{display:none}</style><div style='width:150px;height:80px;overflow-x:scroll;background-color:rgb(200,200,200);'><div style='width:300px;height:60px;background-color:red;'></div></div>",
    "sp12/overflow_y_scroll": "<style>::-webkit-scrollbar{display:none}</style><div style='width:150px;height:80px;overflow-y:scroll;background-color:rgb(200,200,200);'><div style='width:130px;height:200px;background-color:blue;'></div></div>",

    # ── SP12 Flex Alignment Extended ──────────────────────────────────
    "sp12/flex_align_self_start": "<div style='display:flex;width:400px;height:150px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;align-self:flex-start;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_align_self_end": "<div style='display:flex;width:400px;height:150px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;align-self:flex-end;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_align_self_center": "<div style='display:flex;width:400px;height:150px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;align-self:center;'></div><div style='width:80px;height:60px;background-color:green;'></div></div>",
    "sp12/flex_align_content_center": "<div style='display:flex;flex-wrap:wrap;align-content:center;width:300px;height:200px;background-color:rgb(220,220,220);'><div style='width:100px;height:50px;background-color:red;'></div><div style='width:100px;height:50px;background-color:blue;'></div><div style='width:100px;height:50px;background-color:green;'></div><div style='width:100px;height:50px;background-color:orange;'></div></div>",
    "sp12/flex_align_content_space_between": "<div style='display:flex;flex-wrap:wrap;align-content:space-between;width:300px;height:200px;background-color:rgb(220,220,220);'><div style='width:100px;height:50px;background-color:red;'></div><div style='width:100px;height:50px;background-color:blue;'></div><div style='width:100px;height:50px;background-color:green;'></div><div style='width:100px;height:50px;background-color:orange;'></div></div>",
    "sp12/flex_order": "<div style='display:flex;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='width:80px;height:60px;background-color:red;order:3;'></div><div style='width:80px;height:60px;background-color:blue;order:2;'></div><div style='width:80px;height:60px;background-color:green;order:1;'></div></div>",
    "sp12/flex_basis_100px": "<div style='display:flex;width:400px;height:80px;background-color:rgb(220,220,220);'><div style='flex-basis:100px;height:60px;background-color:red;'></div><div style='width:80px;height:60px;background-color:blue;'></div></div>",
    "sp12/flex_shrink_basic": "<div style='display:flex;width:200px;height:80px;background-color:rgb(220,220,220);'><div style='width:150px;height:60px;flex-shrink:1;background-color:red;'></div><div style='width:150px;height:60px;flex-shrink:2;background-color:blue;'></div></div>",

    # ── SP12 Border Variants ──────────────────────────────────────────
    "sp12/border_style_dashed": "<div style='width:200px;height:100px;background-color:rgb(240,240,240);border:3px dashed black;'></div>",
    "sp12/border_style_dotted": "<div style='width:200px;height:100px;background-color:rgb(240,240,240);border:3px dotted black;'></div>",
    "sp12/border_color_per_side": "<div style='width:200px;height:100px;background-color:white;border-width:5px;border-style:solid;border-top-color:red;border-right-color:blue;border-bottom-color:green;border-left-color:orange;'></div>",

    # ── SP12 Fragmentation ────────────────────────────────────────────
    "sp12/fragmentation_break_before_column": "<div style='column-count:2;column-gap:20px;width:400px;background-color:#f0f0f0;'><div style='width:180px;height:50px;background-color:#F44336;'></div><div style='width:180px;height:50px;background-color:#2196F3;break-before:column;'></div></div>",
    "sp12/fragmentation_break_inside_avoid": "<div style='column-count:2;column-gap:20px;height:120px;width:400px;background-color:#f0f0f0;'><div style='width:180px;height:50px;background-color:#F44336;break-inside:avoid;'></div><div style='width:180px;height:50px;background-color:#2196F3;break-inside:avoid;'></div></div>",

    # ── SP13 First-Letter / First-Line Extended ───────────────────────
    "sp13/first_letter_color": "<div><span style='color:red;'>H</span>ello World</div>",
    "sp13/first_letter_font_size": "<div><span style='font-size:2em;'>H</span>ello World</div>",
    "sp13/first_line_font_weight": "<div style='width:300px;'><span style='font-weight:bold;'>The first line of text is bold</span> and the remaining text is normal weight for the second line.</div>",
    "sp13/first_line_color": "<div style='width:300px;'><span style='color:blue;'>The first line of text is blue colored</span> and the remaining text is the default black color for subsequent lines.</div>",

    # ── SP13 Inline Advanced ──────────────────────────────────────────
    "sp13/initial_letter_basic": "<div><span style='display:inline-block;font-size:3em;float:left;line-height:1;margin-right:4px;'>L</span>orem ipsum dolor sit amet, consectetur adipiscing elit.</div>",
    "sp13/ruby_basic": "<div style='display:inline-block;font-size:20px;'><div style='display:block;font-size:10px;'>かん</div><div style='display:block;'>漢</div></div><div style='display:inline-block;font-size:20px;'><div style='display:block;font-size:10px;'>じ</div><div style='display:block;'>字</div></div>",
    "sp13/text_combine_upright": "<div style='text-combine-upright:all;'>年</div>",
    "sp13/inline_direction_rtl": "<div style='direction:rtl;width:300px;'>Hello World</div>",
    "sp13/tab_size_4": "<div style='white-space:pre;tab-size:4;'>&#9;Indented with tab</div>",
    "sp13/text_align_last_center": "<div style='width:300px;text-align-last:center;background-color:rgb(230,230,230);'>Last line centered</div>",

    # ── SP11 Text Emphasis ────────────────────────────────────────────
    "sp11/text_emphasis_dot": "<div style='margin-bottom:10px;text-emphasis:dot;'>Hello World</div>",
    "sp11/text_emphasis_circle": "<div style='margin-bottom:10px;text-emphasis:circle;'>Hello World</div>",
    "sp11/text_emphasis_position_over": "<div style='margin-bottom:10px;text-emphasis:dot;text-emphasis-position:over right;'>Hello World</div>",
    "sp11/text_emphasis_color_red": "<div style='margin-bottom:10px;text-emphasis:dot;text-emphasis-color:red;'>Hello World</div>",
}


def find_chrome():
    """Find Chrome binary."""
    for d in CHROME_DIRS:
        chrome = os.path.join(d, "chrome")
        if os.path.isfile(chrome):
            return chrome, d
    # Try system chrome
    for name in ["google-chrome", "chrome", "chromium-browser"]:
        try:
            path = subprocess.check_output(["which", name], stderr=subprocess.DEVNULL).decode().strip()
            return path, os.path.dirname(path)
        except (subprocess.CalledProcessError, FileNotFoundError):
            pass
    return None, None


def chrome_environment(chrome_dir, use_ahem_noaa=False, use_real_font=False):
    """Build Chrome's manifest-scoped font environment.

    Precedence is SP16 real-font, SP14 deterministic Ahem, then legacy.
    """
    env = os.environ.copy()
    if chrome_dir:
        env["LD_LIBRARY_PATH"] = chrome_dir + ":" + env.get("LD_LIBRARY_PATH", "")
    # The existing Ahem WPT corpus predates SP14 and must retain its historical
    # Chrome environment. Only surgically text-ported tests opt into binary
    # Ahem coverage through the authoritative manifest.
    if use_real_font:
        if not os.path.isfile(REAL_FONTCONFIG):
            raise FileNotFoundError(REAL_FONTCONFIG)
        env["FONTCONFIG_FILE"] = REAL_FONTCONFIG
    elif use_ahem_noaa:
        if not os.path.isfile(AHEM_FONTCONFIG):
            raise FileNotFoundError(AHEM_FONTCONFIG)
        env["FONTCONFIG_FILE"] = AHEM_FONTCONFIG
    return env


class _CdpWebSocket:
    """Small dependency-free WebSocket client for Chromium's local CDP port."""

    def __init__(self, url, timeout=RASTER_TIMEOUT_SECONDS):
        parsed = urllib.parse.urlsplit(url)
        if parsed.scheme != "ws" or parsed.hostname is None or parsed.port is None:
            raise ValueError(f"invalid CDP WebSocket URL: {url}")
        self.socket = socket.create_connection(
            (parsed.hostname, parsed.port), timeout=timeout
        )
        self.socket.settimeout(timeout)
        key = base64.b64encode(os.urandom(16)).decode("ascii")
        path = parsed.path or "/"
        if parsed.query:
            path += "?" + parsed.query
        request = (
            f"GET {path} HTTP/1.1\r\n"
            f"Host: {parsed.hostname}:{parsed.port}\r\n"
            "Upgrade: websocket\r\n"
            "Connection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\n"
            "Sec-WebSocket-Version: 13\r\n\r\n"
        )
        self.socket.sendall(request.encode("ascii"))
        response = self._read_headers()
        expected = base64.b64encode(
            hashlib.sha1(
                (key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode("ascii")
            ).digest()
        ).decode("ascii")
        if not response.startswith(b"HTTP/1.1 101 "):
            raise RuntimeError(f"CDP WebSocket upgrade failed: {response[:200]!r}")
        headers = {}
        for raw_line in response.split(b"\r\n")[1:]:
            if b":" in raw_line:
                name, value = raw_line.split(b":", 1)
                headers[name.strip().lower()] = value.strip().decode("ascii")
        if headers.get(b"sec-websocket-accept") != expected:
            raise RuntimeError("CDP WebSocket returned an invalid accept token")
        self.next_id = 1

    def _read_exact(self, length):
        chunks = []
        remaining = length
        while remaining:
            chunk = self.socket.recv(remaining)
            if not chunk:
                raise EOFError("CDP WebSocket closed unexpectedly")
            chunks.append(chunk)
            remaining -= len(chunk)
        return b"".join(chunks)

    def _read_headers(self):
        response = bytearray()
        while b"\r\n\r\n" not in response:
            chunk = self.socket.recv(4096)
            if not chunk:
                raise EOFError("CDP WebSocket closed during upgrade")
            response.extend(chunk)
            if len(response) > 64 * 1024:
                raise RuntimeError("CDP WebSocket upgrade response is too large")
        return bytes(response)

    def _send_frame(self, payload, opcode=1):
        mask = os.urandom(4)
        length = len(payload)
        header = bytearray([0x80 | opcode])
        if length < 126:
            header.append(0x80 | length)
        elif length <= 0xFFFF:
            header.append(0x80 | 126)
            header.extend(struct.pack("!H", length))
        else:
            header.append(0x80 | 127)
            header.extend(struct.pack("!Q", length))
        header.extend(mask)
        masked = bytes(value ^ mask[index % 4] for index, value in enumerate(payload))
        self.socket.sendall(header + masked)

    def _read_message(self):
        parts = []
        message_opcode = None
        while True:
            first, second = self._read_exact(2)
            final = bool(first & 0x80)
            opcode = first & 0x0F
            masked = bool(second & 0x80)
            length = second & 0x7F
            if length == 126:
                length = struct.unpack("!H", self._read_exact(2))[0]
            elif length == 127:
                length = struct.unpack("!Q", self._read_exact(8))[0]
            mask = self._read_exact(4) if masked else None
            payload = self._read_exact(length)
            if mask is not None:
                payload = bytes(
                    value ^ mask[index % 4] for index, value in enumerate(payload)
                )
            if opcode == 8:
                raise EOFError("CDP WebSocket closed")
            if opcode == 9:
                self._send_frame(payload, opcode=10)
                continue
            if opcode in (1, 2):
                message_opcode = opcode
                parts = [payload]
            elif opcode == 0 and message_opcode is not None:
                parts.append(payload)
            else:
                continue
            if final:
                return b"".join(parts)

    def command(self, method, params=None):
        command_id = self.next_id
        self.next_id += 1
        request = {"id": command_id, "method": method}
        if params is not None:
            request["params"] = params
        self._send_frame(json.dumps(request, separators=(",", ":")).encode("utf-8"))
        while True:
            message = json.loads(self._read_message())
            if message.get("id") != command_id:
                continue
            if "error" in message:
                raise RuntimeError(f"CDP {method} failed: {message['error']}")
            return message.get("result", {})

    def close(self):
        try:
            self._send_frame(b"", opcode=8)
        finally:
            self.socket.close()


def _wait_for_devtools_endpoint(profile_dir, process, timeout=10):
    endpoint_file = os.path.join(profile_dir, "DevToolsActivePort")
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise RuntimeError("Chromium exited before exposing its DevTools endpoint")
        try:
            with open(endpoint_file, encoding="utf-8") as source:
                lines = source.read().splitlines()
            if lines:
                return int(lines[0])
        except (FileNotFoundError, OSError, ValueError):
            pass
        time.sleep(0.02)
    raise TimeoutError("Chromium did not expose its DevTools endpoint")


def _page_websocket_url(port, timeout=10):
    deadline = time.monotonic() + timeout
    url = f"http://127.0.0.1:{port}/json/list"
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1) as response:
                targets = json.load(response)
            for target in targets:
                if target.get("type") == "page" and target.get("webSocketDebuggerUrl"):
                    return target["webSocketDebuggerUrl"]
        except (OSError, ValueError):
            pass
        time.sleep(0.02)
    raise TimeoutError("Chromium did not expose a page target")


def _device_metrics_match(value, logical_width, logical_height, device_scale):
    """Return whether CDP installed the exact requested layout viewport."""
    if not isinstance(value, dict):
        return False
    try:
        width = float(value["width"])
        height = float(value["height"])
        dpr = float(value["dpr"])
    except (KeyError, TypeError, ValueError):
        return False
    return (
        width == float(logical_width)
        and height == float(logical_height)
        and abs(dpr - float(device_scale)) <= 1e-9
    )


def _close_chromium_client(client):
    try:
        client.close()
    except Exception:
        pass


def _chromium_group_has_live_processes(group):
    # Zombie children have exited and cannot write the profile. Linux's
    # process-group identity distinguishes this browser from other captures.
    if not os.path.isdir("/proc"):
        listing = subprocess.run(
            ["/bin/ps", "-Ao", "pgid=,stat="], capture_output=True, text=True, check=True
        )
        rows = (line.split() for line in listing.stdout.splitlines())
        return any(int(pgid) == group and state[0] != "Z" for pgid, state in rows)
    for entry in os.scandir("/proc"):
        if not entry.name.isdigit():
            continue
        try:
            with open(os.path.join(entry.path, "stat")) as status:
                fields = status.read().rsplit(")", 1)[1].split()
        except (FileNotFoundError, ProcessLookupError, PermissionError):
            continue
        if int(fields[2]) == group and fields[0] not in ("Z", "X"):
            return True
    return False


def _stop_chromium_process(process):
    # Popen gives this browser a new session. Retire its writers as well as
    # the parent before TemporaryDirectory attempts to remove their profile.
    if os.name == "posix":
        try:
            os.killpg(process.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    else:
        process.terminate()
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
    if os.name == "posix":
        try:
            os.killpg(process.pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            # macOS answers EPERM for a group that has only zombies left.
            pass
        deadline = time.monotonic() + 5
        while _chromium_group_has_live_processes(process.pid):
            if time.monotonic() >= deadline:
                raise TimeoutError("Chromium profile writers did not exit")
            time.sleep(0.01)


def device_scale_method(device_scale):
    """Name how a capture at this scale sets the page's device scale.

    RFC 0010: at scale 1 nothing is emulated (`none`); at any other scale the
    browser runs at real zoom, `--force-device-scale-factor` (`forced`).
    """
    return "none" if float(device_scale) == 1.0 else "forced"


def device_scale_launch(logical_width, logical_height, device_scale):
    """Return the window flags and CDP viewport override for one capture.

    At scale 1 the window holds the physical frame and CDP installs the
    viewport at DPR 1, as before RFC 0010. At any other scale Chromium runs
    at real zoom: `--force-device-scale-factor` sets the browser's own device
    scale, so Blink lays out in device pixels as on a high-DPI display, and
    the CDP override fixes only the viewport size (`deviceScaleFactor: 0`
    keeps the forced scale). Headless window sizing alone cannot give the
    viewport, because it snaps to device pixels (a 1278 or 1279 DIP window is
    1279.2 or 1281.6 CSS px wide at 1.25x); the window is made large enough
    to hold it.
    """
    width, height = int(logical_width), int(logical_height)
    if device_scale_method(device_scale) == "none":
        physical_width = int(logical_width * device_scale + 0.5)
        physical_height = int(logical_height * device_scale + 0.5)
        flags = [f"--window-size={physical_width},{physical_height + 87}"]
        scale_override = float(device_scale)
    else:
        flags = [
            f"--force-device-scale-factor={float(device_scale):g}",
            f"--window-size={max(width, 500) + 16},{max(height, 300) + 160}",
        ]
        scale_override = 0
    override = {
        "width": width,
        "height": height,
        "deviceScaleFactor": scale_override,
        "mobile": False,
        "screenWidth": width,
        "screenHeight": height,
    }
    return flags, override


def render_chrome(
    html_file, output_png, chrome_bin, chrome_dir, use_ahem_noaa=False,
    use_real_font=False, use_freetype_backend=False, use_sp18_features=False,
    logical_width=800, logical_height=600, device_scale=1.0,
):
    """Render HTML with Chrome headless.

    The viewport is installed through CDP before navigation. Chromium's
    command-line window sizing has a 500-CSS-pixel minimum, which would make a
    nominal 375px profile render a 500px layout viewport and merely crop the
    result. Capturing the CDP viewport also avoids virtual-toolbar and
    platform-window-size dependencies. The device scale comes from
    `device_scale_launch`: real zoom at any scale other than 1 (RFC 0010).
    """
    try:
        env = chrome_environment(chrome_dir, use_ahem_noaa, use_real_font)
    except FileNotFoundError:
        return False
    if logical_width <= 0 or logical_height <= 0 or device_scale <= 0:
        return False
    physical_width = int(logical_width * device_scale + 0.5)
    physical_height = int(logical_height * device_scale + 0.5)
    scale_flags, viewport_override = device_scale_launch(
        logical_width, logical_height, device_scale
    )
    process = None
    client = None
    try:
        with tempfile.TemporaryDirectory(prefix="openui-chrome-profile-") as profile_dir, ExitStack() as runtime:
            cmd = [
                chrome_bin,
                "--headless",
                "--disable-gpu",
                "--no-sandbox",
                "--no-first-run",
                "--no-default-browser-check",
                "--remote-debugging-port=0",
                f"--user-data-dir={profile_dir}",
                # The window holds the viewport; see device_scale_launch.
                *scale_flags,
                "about:blank",
            ]
            if use_sp18_features:
                # Modern line-clamp is runtime-guarded in pinned Chromium 147.
                cmd.insert(5, f"--enable-blink-features={SP18_BLINK_FEATURES}")
            if use_real_font or use_freetype_backend:
                # Pin Chromium's supported FreeType path for matching faces.
                cmd.insert(
                    5,
                    "--enable-features=FontDataServiceLinux:typeface/Freetype",
                )
            process = subprocess.Popen(
                cmd,
                env=env,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            runtime.callback(_stop_chromium_process, process)
            port = _wait_for_devtools_endpoint(profile_dir, process)
            client = _CdpWebSocket(_page_websocket_url(port))
            runtime.callback(_close_chromium_client, client)
            client.command("Page.enable")
            client.command("Emulation.setDeviceMetricsOverride", viewport_override)
            page_url = "file:" + urllib.request.pathname2url(os.path.abspath(html_file))
            client.command("Page.navigate", {"url": page_url})
            metrics_result = client.command(
                "Runtime.evaluate",
                {
                    "expression": (
                        "new Promise(resolve => {"
                        "const done = () => document.fonts.ready.then(() => "
                        "requestAnimationFrame(() => requestAnimationFrame(resolve)));"
                        "if (document.readyState === 'complete') done();"
                        "else addEventListener('load', done, {once:true});"
                        "}).then(() => ({width:innerWidth,height:innerHeight,dpr:devicePixelRatio}))"
                    ),
                    "awaitPromise": True,
                    "returnByValue": True,
                },
            )
            metrics = metrics_result.get("result", {}).get("value")
            if not _device_metrics_match(
                metrics, logical_width, logical_height, device_scale
            ):
                return False
            capture_options = {
                "format": "png",
                "fromSurface": True,
                "captureBeyondViewport": False,
            }
            result = client.command("Page.captureScreenshot", capture_options)
            confirmation = client.command("Page.captureScreenshot", capture_options)
            # A newly allocated headless surface can very rarely expose a
            # stale backing tile on its first read. Never cache such a frame;
            # when the first two disagree, require a third capture to agree
            # byte-for-byte with one of them.
            if result.get("data") != confirmation.get("data"):
                third = client.command("Page.captureScreenshot", capture_options)
                if confirmation.get("data") == third.get("data"):
                    result = confirmation
                elif result.get("data") != third.get("data"):
                    # Media controls can briefly repaint their loading state
                    # after document/font readiness. Give that transient one
                    # bounded settling interval, then still require a strict
                    # byte-identical pair before accepting the oracle frame.
                    time.sleep(1.0)
                    settled = client.command("Page.captureScreenshot", capture_options)
                    settled_confirmation = client.command(
                        "Page.captureScreenshot", capture_options
                    )
                    if settled.get("data") != settled_confirmation.get("data"):
                        settled_third = client.command(
                            "Page.captureScreenshot", capture_options
                        )
                        if (
                            settled_confirmation.get("data")
                            != settled_third.get("data")
                        ):
                            return False
                        settled_confirmation = settled_third
                    result = settled_confirmation
            png = base64.b64decode(result["data"], validate=True)
            from PIL import Image
            from io import BytesIO
            with Image.open(BytesIO(png)) as captured:
                if captured.size != (physical_width, physical_height):
                    return False
            with open(output_png, "wb") as output:
                output.write(png)
        return True
    except Exception:
        return False


def openui_environment(
    use_real_font=False,
):
    """Build process state only; raster policy is an explicit CLI option."""
    env = os.environ.copy()
    if use_real_font:
        pinned_freetype = os.path.join(REAL_FONT_FREETYPE_DIR, "libfreetype.so.6")
        if not os.path.isfile(pinned_freetype):
            raise FileNotFoundError(pinned_freetype)
        env["LD_LIBRARY_PATH"] = (
            REAL_FONT_FREETYPE_DIR + ":" + env.get("LD_LIBRARY_PATH", "")
        )
    return env


def render_openui(
    test_id,
    output_png,
    use_ahem_noaa=False,
    use_real_font=False,
    preserve_subpixel_positioning=False,
    logical_width=800,
    logical_height=600,
    device_scale=1.0,
    raster_backend="cpu-skia",
):
    """Render test pattern with our engine."""
    try:
        command = [PIXEL_COMPARE, "render", test_id, output_png]
        raster_profile = "default"
        if use_real_font:
            raster_profile = "chromium-linux-lcd"
        elif use_ahem_noaa:
            raster_profile = (
                "deterministic-alias-subpixel"
                if preserve_subpixel_positioning
                else "deterministic-alias"
            )
        command.extend(["--raster-config", raster_profile])
        command.extend(["--backend", raster_backend])
        if (logical_width, logical_height, device_scale) != (800, 600, 1.0):
            command.extend(
                [
                    "--viewport",
                    f"{logical_width}x{logical_height}",
                    "--scale",
                    str(device_scale),
                ]
            )
        result = subprocess.run(
            command,
            env=openui_environment(use_real_font),
            capture_output=True,
            # High-DPR ultrawide profiles rasterize tens of millions of
            # physical pixels. Keep the renderer timeout aligned with the CDP
            # capture timeout so valid large-profile work is not mislabeled as
            # an engine failure.
            timeout=RASTER_TIMEOUT_SECONDS,
        )
        return result.returncode == 0 and os.path.isfile(output_png)
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return False


def pixel_diff(img_a, img_b, diff_out, result_out):
    """Compare two images pixel-by-pixel."""
    try:
        result = subprocess.run(
            ["python3", PIXEL_DIFF, img_a, img_b, diff_out, result_out],
            capture_output=True, timeout=30
        )
    except subprocess.TimeoutExpired:
        return None
    # pixel_diff.py exits 0 for pass, 1 for fail — both produce valid JSON
    if os.path.isfile(result_out):
        with open(result_out) as f:
            return json.load(f)
    return None


def select_tests(all_tests, args):
    """Select an exact manifest or one legacy prefix from registered tests."""
    args = list(args)
    resume_mode = False
    if "--resume" in args:
        args.remove("--resume")
        resume_mode = True

    ids_file = None
    if "--ids-file" in args:
        index = args.index("--ids-file")
        if index + 1 >= len(args):
            raise ValueError("--ids-file requires a JSON path")
        ids_file = args[index + 1]
        del args[index:index + 2]

    partition = None
    if "--partition" in args:
        index = args.index("--partition")
        if index + 1 >= len(args):
            raise ValueError("--partition requires a key")
        partition = args[index + 1]
        del args[index:index + 2]

    unknown = [arg for arg in args if arg.startswith("--")]
    if unknown:
        raise ValueError(f"unknown option: {unknown[0]}")
    if ids_file and args:
        raise ValueError("--ids-file cannot be combined with a prefix")
    if partition and not ids_file:
        raise ValueError("--partition requires --ids-file")
    if len(args) > 1:
        raise ValueError("expected at most one prefix")

    if ids_file:
        with open(ids_file, encoding="utf-8") as f:
            selected_data = json.load(f)
        if partition is not None:
            if not isinstance(selected_data, dict) or partition not in selected_data:
                raise ValueError(
                    f"exact-ID manifest has no partition {partition!r}: {ids_file}"
                )
            selected_data = selected_data[partition]
        if (
            not isinstance(selected_data, list)
            or any(not isinstance(test_id, str) or not test_id for test_id in selected_data)
            or len(selected_data) != len(set(selected_data))
        ):
            raise ValueError(f"invalid exact-ID manifest: {ids_file}")
        registered = set(all_tests)
        unknown_ids = set(selected_data) - registered
        if unknown_ids:
            raise ValueError(
                f"exact-ID manifest contains {len(unknown_ids)} unregistered tests"
            )
        selected = set(selected_data)
        return [test_id for test_id in all_tests if test_id in selected], resume_mode, (
            f"exact IDs from '{ids_file}'"
        )

    prefix = args[0] if args else None
    if prefix:
        return [test_id for test_id in all_tests if test_id.startswith(prefix)], resume_mode, (
            f"prefix '{prefix}'"
        )
    return all_tests, resume_mode, None


def extract_summary_file(args):
    """Remove and resolve an optional summary destination from command arguments."""
    args = list(args)
    summary_file = os.path.join(RESULTS_DIR, "summary.json")
    if "--summary-file" in args:
        index = args.index("--summary-file")
        if index + 1 >= len(args):
            raise ValueError("--summary-file requires a JSON path")
        summary_file = os.path.abspath(args[index + 1])
        del args[index:index + 2]
    return args, summary_file


def main():
    chrome_bin, chrome_dir = find_chrome()
    if not chrome_bin:
        print("ERROR: Chrome binary not found", file=sys.stderr)
        sys.exit(1)
    print(f"Chrome: {chrome_bin}")

    if not os.path.isfile(PIXEL_COMPARE):
        print(f"ERROR: pixel_compare binary not found at {PIXEL_COMPARE}", file=sys.stderr)
        print("Build with: cargo build --release --package pixel-compare", file=sys.stderr)
        sys.exit(1)

    # Load WPT HTML templates from JSON and merge into HTML_TEMPLATES
    wpt_templates_path = os.path.join(SCRIPT_DIR, "data", "wpt_ported", "all_wpt_templates.json")
    if os.path.isfile(wpt_templates_path):
        with open(wpt_templates_path) as f:
            wpt_templates = json.load(f)
        HTML_TEMPLATES.update(wpt_templates)
        print(f"Loaded {len(wpt_templates)} WPT HTML templates")

    text_ported_tests = set()
    if os.path.isfile(TEXT_PORTED_LIST):
        with open(TEXT_PORTED_LIST) as f:
            text_ported_data = json.load(f)
        if (
            not isinstance(text_ported_data, list)
            or any(not isinstance(t, str) or not t for t in text_ported_data)
            or len(text_ported_data) != len(set(text_ported_data))
        ):
            print(f"ERROR: invalid text-port manifest: {TEXT_PORTED_LIST}", file=sys.stderr)
            sys.exit(1)
        text_ported_tests = set(text_ported_data)
        missing_templates = text_ported_tests - set(HTML_TEMPLATES)
        if missing_templates:
            print(
                f"ERROR: {len(missing_templates)} text-ported tests lack templates",
                file=sys.stderr,
            )
            sys.exit(1)

    real_font_tests = set()
    if os.path.isfile(REAL_FONT_LIST):
        with open(REAL_FONT_LIST) as f:
            real_font_data = json.load(f)
        if (
            not isinstance(real_font_data, list)
            or any(not isinstance(t, str) or not t for t in real_font_data)
            or real_font_data != sorted(set(real_font_data))
        ):
            print(f"ERROR: invalid real-font manifest: {REAL_FONT_LIST}", file=sys.stderr)
            sys.exit(1)
        real_font_tests = set(real_font_data)
        missing_templates = real_font_tests - set(HTML_TEMPLATES)
        if missing_templates:
            print(
                f"ERROR: {len(missing_templates)} real-font tests lack templates",
                file=sys.stderr,
            )
            sys.exit(1)
    freetype_text_tests = set()
    if os.path.isfile(FREETYPE_TEXT_LIST):
        with open(FREETYPE_TEXT_LIST) as f:
            freetype_text_data = json.load(f)
        if (
            not isinstance(freetype_text_data, list)
            or any(not isinstance(t, str) or not t for t in freetype_text_data)
            or freetype_text_data != sorted(set(freetype_text_data))
        ):
            print(
                f"ERROR: invalid FreeType text manifest: {FREETYPE_TEXT_LIST}",
                file=sys.stderr,
            )
            sys.exit(1)
        freetype_text_tests = set(freetype_text_data)
        invalid_profiles = freetype_text_tests - text_ported_tests
        if invalid_profiles or freetype_text_tests & real_font_tests:
            print(
                "ERROR: FreeType text tests must be text-ported and not real-font tests",
                file=sys.stderr,
            )
            sys.exit(1)
    sp18_feature_tests = set()
    if os.path.isfile(SP18_TARGET_LIST):
        with open(SP18_TARGET_LIST) as f:
            sp18_feature_data = json.load(f)
        if (
            not isinstance(sp18_feature_data, list)
            or any(not isinstance(t, str) or not t for t in sp18_feature_data)
            or sp18_feature_data != sorted(set(sp18_feature_data))
        ):
            print(
                f"ERROR: invalid SP18 target manifest: {SP18_TARGET_LIST}",
                file=sys.stderr,
            )
            sys.exit(1)
        sp18_feature_tests = set(sp18_feature_data)
    # Get all test IDs
    result = subprocess.run([PIXEL_COMPARE, "list"], capture_output=True, text=True)
    all_tests = result.stdout.strip().split("\n")
    registered_tests = set(all_tests)
    print(f"Total tests: {len(all_tests)}")

    try:
        selection_args, summary_file = extract_summary_file(sys.argv[1:])
        all_tests, resume_mode, selection = select_tests(all_tests, selection_args)
    except (OSError, json.JSONDecodeError, ValueError) as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        sys.exit(2)
    if selection:
        print(f"Filtered to {len(all_tests)} tests matching {selection}")

    # Filter to only tests with HTML templates
    tests_with_html = [t for t in all_tests if t in HTML_TEMPLATES]
    tests_without_html = [t for t in all_tests if t not in HTML_TEMPLATES]

    if tests_without_html:
        print(f"\nERROR: {len(tests_without_html)} tests WITHOUT HTML templates:")
        for t in tests_without_html:
            print(f"  - {t}")
        print("\nEvery registered test MUST have a matching HTML template.")
        print("Add missing templates to HTML_TEMPLATES dict.")
        sys.exit(1)

    # Check for orphaned templates (in HTML but not in registry)
    orphaned = [t for t in HTML_TEMPLATES if t not in registered_tests]
    if orphaned:
        print(f"\nWARNING: {len(orphaned)} orphaned HTML templates (not in registry):")
        for t in orphaned:
            print(f"  - {t}")
        print("These templates will never be compared. Remove or register them.")

    print(f"\nRunning {len(all_tests)} pixel comparisons...\n")

    passed = 0
    failed = 0
    errors = 0
    results_summary = []

    for test_id in tests_with_html:
        sp, name = test_id.split("/", 1)
        test_dir = os.path.join(RESULTS_DIR, sp, name)
        os.makedirs(test_dir, exist_ok=True)

        openui_png = os.path.join(test_dir, "openui.png")
        chromium_png = os.path.join(test_dir, "chromium.png")
        diff_png = os.path.join(test_dir, "diff.png")
        result_json = os.path.join(test_dir, "result.json")
        html_file = os.path.join(test_dir, "test.html")

        # Resume mode: skip tests that already have valid result.json
        if resume_mode and os.path.isfile(result_json):
            try:
                with open(result_json) as f:
                    existing = json.load(f)
                status = existing.get("status", "")
                mismatch = existing.get("mismatch_pct", 100.0)
                if status in ("pass", "fail"):
                    if status == "pass":
                        print(f"  ✅ SKIP  {test_id} (cached)")
                        passed += 1
                    else:
                        print(f"  ❌ SKIP  {test_id} — {existing.get('mismatched_pixels', '?')}px ({mismatch:.2f}%) (cached)")
                        failed += 1
                    results_summary.append((test_id, status, mismatch))
                    continue
            except (json.JSONDecodeError, KeyError):
                pass

        # Write HTML (strip CDATA wrappers that break CSS in HTML5 mode)
        template = re.sub(r'<!\[CDATA\[|\]\]>', '', HTML_TEMPLATES[test_id])
        html_content = build_html_document(template)
        with open(html_file, "w") as f:
            f.write(html_content)

        # Render our engine
        if not render_openui(
            test_id,
            openui_png,
            use_ahem_noaa=(
                test_id in text_ported_tests and test_id not in real_font_tests
            ),
            use_real_font=test_id in real_font_tests,
            preserve_subpixel_positioning=bool(
                re.search(
                    r'<input\b[^>]*\btype\s*=\s*["\']?range\b',
                    template,
                    re.IGNORECASE,
                )
            ),
        ):
            print(f"  ERROR  {test_id} — openui render failed")
            errors += 1
            results_summary.append((test_id, "error", 0.0))
            continue

        # Render Chrome
        if not render_chrome(
            html_file,
            chromium_png,
            chrome_bin,
            chrome_dir,
            use_ahem_noaa=(
                test_id in text_ported_tests and test_id not in real_font_tests
            ),
            use_real_font=test_id in real_font_tests,
            use_freetype_backend=test_id in freetype_text_tests,
            use_sp18_features=test_id in sp18_feature_tests,
        ):
            print(f"  ERROR  {test_id} — chrome render failed")
            errors += 1
            results_summary.append((test_id, "error", 0.0))
            continue

        # Compare
        diff_result = pixel_diff(chromium_png, openui_png, diff_png, result_json)
        if diff_result is None:
            print(f"  ERROR  {test_id} — diff failed")
            errors += 1
            results_summary.append((test_id, "error", 0.0))
            continue

        status = diff_result.get("status", "fail")
        mismatch = diff_result.get("mismatch_pct", 100.0)

        if status == "pass":
            print(f"  ✅ PASS  {test_id}")
            passed += 1
        else:
            print(f"  ❌ FAIL  {test_id} — {diff_result.get('mismatched_pixels', '?')}px ({mismatch:.2f}%)")
            failed += 1

        results_summary.append((test_id, status, mismatch))

    total = len(all_tests)
    print(f"\n{'='*60}")
    print(f"PIXEL COMPARISON RESULTS")
    print(f"{'='*60}")
    print(f"  Total:   {total}")
    print(f"  Passed:  {passed}")
    print(f"  Failed:  {failed}")
    print(f"  Errors:  {errors}")
    print(f"  Rate:    {passed}/{total} ({100*passed/total if total > 0 else 0:.1f}%)")

    if failed > 0:
        print(f"\nFailing tests:")
        for tid, status, mismatch in results_summary:
            if status == "fail":
                print(f"  {tid} — {mismatch:.2f}% mismatch")

    if errors > 0:
        print(f"\nError tests:")
        for tid, status, mismatch in results_summary:
            if status == "error":
                print(f"  {tid}")

    # Compute near-miss (anti-aliasing) and reference-test breakdowns
    AA_THRESHOLD = 0.5  # % mismatch threshold for anti-aliasing near-misses
    near_miss = sum(1 for _, st, mp in results_summary if st == "fail" and 0 < mp <= AA_THRESHOLD)
    ref_total = sum(1 for tid, _, _ in results_summary if "-ref" in tid or "-notref" in tid)
    ref_pass = sum(1 for tid, st, _ in results_summary if ("-ref" in tid or "-notref" in tid) and st == "pass")

    # Write summary JSON
    summary_parent = os.path.dirname(summary_file)
    if summary_parent:
        os.makedirs(summary_parent, exist_ok=True)
    with open(summary_file, "w") as f:
        json.dump({
            "total": total,
            "passed": passed,
            "failed": failed,
            "errors": errors,
            "near_miss_aa": near_miss,
            "aa_threshold_pct": AA_THRESHOLD,
            "reference_tests": ref_total,
            "reference_tests_pass": ref_pass,
            "tests": [{"id": tid, "status": st, "mismatch_pct": mp} for tid, st, mp in results_summary]
        }, f, indent=2)
    print(f"\nSummary written to {summary_file}")

    # Validate summary.json
    with open(summary_file) as f:
        written = json.load(f)
    written_ids = {t["id"] for t in written.get("tests", [])}
    expected_ids = set(all_tests)
    if len(written.get("tests", [])) != len(all_tests):
        print(f"\nERROR: summary.json has {len(written.get('tests', []))} entries "
              f"but expected {len(all_tests)}", file=sys.stderr)
        sys.exit(1)
    missing = expected_ids - written_ids
    if missing:
        print(f"\nERROR: summary.json is missing {len(missing)} test IDs:", file=sys.stderr)
        for m in sorted(missing):
            print(f"  - {m}", file=sys.stderr)
        sys.exit(1)
    print("summary.json validated OK")


if __name__ == "__main__":
    main()
