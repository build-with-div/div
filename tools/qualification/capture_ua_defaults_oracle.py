#!/usr/bin/env python3
"""Record how pinned Chromium 147 shows plain HTML with no author CSS.

The browser style preset (`StylePreset::BROWSER`) must give the same computed
values, boxes and list markers. Each case is a fragment of HTML in the body of
its own standards-mode page. The script records the parsed tree, and for every
element with an `id`:

- every longhand `getComputedStyle` enumerates whose value differs from a
  `x-ref` element (which no user-agent rule names) that is the body's child;
- its box from `getBoundingClientRect()`;
- with `ink`, the bounding box of the drawn pixels beside or inside it, which
  is how a list marker's place is measured.

Chromium is the oracle only: none of its source is read. Cases with `probe`
load the repository's DejaVu Sans as a web font, so their geometry is the same
on every machine.

Usage, on each system:

    python tools/qualification/capture_ua_defaults_oracle.py --chrome CHROME --output FILE
"""

from __future__ import annotations

import argparse
import base64
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SHEET_ORACLE = ROOT / "tools/qualification/capture_ua_sheet_oracle.py"
FONT = ROOT / "crates/div-text/fonts/DejaVuSans.ttf"
WIDTH, HEIGHT = 800, 600
PROBE = "font-family: Probe;"


def text_cases() -> dict[str, dict]:
    cases: dict[str, dict] = {}
    weights = "".join(
        f'<div style="font-weight:{w}"><b id=b{w}>x</b><span id=l{w} style="font-weight:lighter">x</span></div>'
        for w in (1, 100, 200, 300, 349, 350, 400, 500, 549, 550, 600, 700, 749, 750, 800, 899, 900, 950))
    cases["weights"] = {"html": weights + "<b><b id=bb>x</b></b><h1><b id=hb>x</b></h1>"}
    sizes = "".join(
        f'<div style="font-size:{s}px"><small id=s{i}>x</small><big id=g{i}>x</big><sub id=u{i}>x</sub></div>'
        for i, s in enumerate((9, 10, 12, 13, 15, 16, 17, 20, 24, 32, 48)))
    cases["relative-sizes"] = {"html": sizes + "<small><small id=ss>x</small></small>"}
    keywords = ("xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large")
    cases["size-keywords"] = {"html": "".join(
        f'<span id=p-{k} style="font-size:{k}">x</span>'
        f'<span id=m-{k} style="font-size:{k};font-family:monospace">x</span>' for k in keywords)}
    cases["monospace"] = {"html": """
<pre id=pre>x<code id=pre-code>x</code></pre>
<code id=code>x<span id=code-span>x</span><span id=code-serif style="font-family:serif">x</span></code>
<div style="font-size:20px"><code id=code20>x</code></div>
<div style="font-size:1em"><code id=code1em>x</code></div>
<div style="font-size:medium"><code id=codemedium>x</code></div>
<div style="font-size:large"><code id=codelarge>x<b id=codelargeb style="font-family:serif">x</b></code></div>
<div style="font-size:150%"><code id=code150>x</code></div>
<div style="font-size:larger"><code id=codelarger>x</code></div>
<h1 id=h1>x<code id=h1code>x</code></h1>
<small id=small>x<code id=smallcode>x</code></small>
<span id=two style="font-family:monospace,monospace">x</span>
<span id=named style="font-family:Courier New,monospace">x</span>
<span id=last style="font-family:monospace,serif">x</span>
<code id=em2 style="font-size:2em">x</code>
<code id=pct200 style="font-size:200%">x</code>
<code id=px16 style="font-size:16px">x<kbd id=px16kbd>x</kbd></code>
<code id=initial style="font-size:initial">x</code>
<code id=rem style="font-size:1rem">x</code>
<div style="font-family:monospace" id=mono><p id=monop>x<span id=monoserif style="font-family:serif">x</span></p>
<span id=monoem style="font-size:1.5em">x<span id=monoemserif style="font-family:serif">x</span></span></div>
<code id=important style="font-family:serif">x</code>"""}
    cases["links"] = {"html": """
<a id=plain>x</a><a id=link href="https://example.invalid/never">x<b id=in>x</b></a>
<div style="color:green"><a id=green href="https://example.invalid/never">x</a></div>
<a id=focus href="https://example.invalid/never">x</a>""", "focus": "focus"}
    cases["focus"] = {"html": """
<button id=button>x</button><div id=div tabindex=0>x</div>""", "focus": "div"}
    cases["focus-button"] = {"html": "<button id=button>x</button>", "focus": "button"}
    cases["hr"] = {"html": """
<hr id=plain><hr id=color color=red><hr id=noshade noshade><hr id=size size=10><hr id=size1 size=1>
<hr id=size0 size=0><hr id=colorsize color="#0f0" size=7><hr id=noshadesize noshade size=6>
<hr id=width width=100><hr id=pct width="50%"><hr id=left width=100 align=left>
<hr id=badcolor color=zqbttv><hr id=both color=blue noshade>"""}
    cases["font-element"] = {"html": """
<font id=color color=red>x</font><font id=hex color="0f0">x</font><font id=face face="Courier New, monospace">x</font>
""" + "".join(f'<font id=size{i} size="{v}">x</font>' for i, v in
              enumerate(("1", "2", "3", "4", "5", "6", "7", "9", "+1", "-1", "+9", "-9", "x")))}
    cases["align"] = {"html": "".join(
        f'<{t} id={t}-{a} align={a}>x</{t}>' for t in ("p", "h2", "div") for a in ("left", "right", "center", "justify"))
        + "<center id=center>x<p id=centerp>x</p></center>"}
    cases["misc"] = {"html": """
<bdi id=bdi>x</bdi><bdo id=bdo>x</bdo><bdo id=bdortl dir=rtl>x</bdo><div id=rtl dir=rtl>x</div>
<ruby id=ruby>x<rp id=rp>(</rp><rt id=rt>x</rt></ruby><q id=q>x</q><nobr id=nobr>x</nobr>
<details id=closed><summary id=closedsum>x</summary><p id=closedp>x</p></details>
<details id=open open><summary id=opensum>x</summary><p id=openp>x</p></details>
<img id=img><iframe id=iframe></iframe><video id=video></video><canvas id=canvas></canvas>"""}
    cases["css-wide"] = {"html": """
<h1 id=revert style="font-size:revert;margin:revert">x</h1><h1 id=unset style="all:unset">x</h1>
<button id=brevert style="padding:revert">x</button><ul id=ulrevert style="padding:0;list-style:revert">x</ul>"""}
    return cases


def line_cases() -> dict[str, dict]:
    """Where text and its decorations sit on a line. The decorated text is
    no-break spaces, so the decorations are all that is drawn."""
    cases: dict[str, dict] = {}
    for name, height in (("normal", "normal"), ("loose", "30.3px"), ("tight", "10.3px"), ("number", "1.4")):
        cases[f"line-{name}"] = {"probe": True, "html": f'<div style="{PROBE}font-size:16px;line-height:{height}">' + "".join(
            f"<p id=p{index}>x{inner}<u id=u{index}>x</u></p>" for index, inner in enumerate((
                "<sup id=sup>x</sup>", "<sub id=sub>x</sub>", '<sup id=small style="font-size:10px">x</sup>',
                '<span id=big style="font-size:23px">x</span>',
                '<span id=box style="display:inline-block;height:20.3px;width:9px"></span>'))) + "</div>"}
    cases["line-scrollers"] = {"probe": True, "html": f'<div style="{PROBE}font-size:16px">' + "".join(
        f'x<span id={name} style="display:inline-block;height:30px;{style}">x</span>' for name, style in (
            ("visible", ""), ("hidden", "overflow:hidden"), ("clip", "overflow:clip"), ("auto", "overflow:auto"),
            ("scroll", "overflow-y:scroll"), ("both", "overflow:scroll"), ("margin", "overflow:hidden;margin-bottom:5px"),
            ("flex", "display:inline-flex;overflow:hidden"), ("grid", "display:inline-grid;overflow:hidden"))) + "</div>"}
    text = "\u00a0" * 7
    rows = {
        "elements": [f"<u>{text}</u>", f"<s>{text}</s>", f"<ins>{text}</ins>", f"<del>{text}</del>", f"<strike>{text}</strike>",
                     f'<a href="https://example.invalid/never">{text}</a>', f"<abbr title=x>{text}</abbr>"],
        "nested": [f"<u>{text}<b>{text}</b></u>", f'<u>{text}<span style="display:inline-block">{text}</span></u>',
                   f"<u>{text}<s>{text}</s></u>", f'<u style="color:red">{text}<b style="color:blue">{text}</b></u>',
                   f'<span style="text-decoration:overline"><u>{text}</u></span>'],
    }
    for style in ("solid", "double", "dotted", "dashed"):
        rows[style] = [f'<span style="font-size:{size}px;text-decoration:{line} {style}">{text}</span>'
                       for size in (10, 16, 20, 32) for line in ("underline", "overline", "line-through")]
    rows["lengths"] = [f'<span style="text-decoration:underline;{extra}">{text}</span>' for extra in (
        "text-decoration-thickness:3px", "text-underline-offset:4px", "text-decoration-thickness:from-font",
        "text-decoration-thickness:3px;text-underline-offset:1px", "text-decoration-color:red")]
    for name, lines in rows.items():
        cases[f"decoration-{name}"] = {"probe": True, "ink": True, "height": 1200, "html": "".join(
            f'<p id=p{index} style="{PROBE}font-size:16px;line-height:50px;margin:0">{line}</p>'
            for index, line in enumerate(lines))}
    return cases


def list_cases() -> dict[str, dict]:
    cases: dict[str, dict] = {}
    cases["lists"] = {"html": """
<ul id=ul><li id=li>x<ul id=ul2><li id=li2>x<ul id=ul3><li>x<ul id=ul4><li>x</ul></ul></ul><li id=li3>x</ul>
<ol id=ol><li id=oli>x<ol id=ol2><li>x<ul id=olul><li>x</ul></ol><li>x<ul id=olul1><li>x</ul></ol>
<menu id=menu><li id=mli>x<li>x</menu><dir id=dir><li>x</dir>
<dl id=dl><dt id=dt>x<dd id=dd>x<dl id=dl2><dt>x<dd id=dd2>x</dl></dl>
<ul><li>x<dl id=uldl><dt>x</dl></ul><div style="text-align:center"><ul id=cul><li id=cli>x</ul></div>
<li id=stray>x</li><div dir=rtl><ul id=rul><li id=rli>x</ul></div>"""}
    cases["list-types"] = {"html": "".join(
        f'<ol id=ol{i} type="{t}"><li id=oli{i} type="{t}">x</ol><ul id=ul{i} type="{t}"><li>x</ul>'
        for i, t in enumerate(("1", "a", "A", "i", "I", "disc", "circle", "SQUARE", "none", "bad")))}
    # Marker geometry. Every item is 40px high on its own row, so the drawn
    # pixels left of an item's text are its marker.
    def markers(style: str, items: str, tag: str = "ol", attrs: str = "") -> str:
        return (f'<{tag} {attrs} style="{PROBE}margin:0;padding:0 0 0 200px;{style}">{items}</{tag}>')
    sizes = (8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 22, 24, 28, 32, 36, 40)
    for kind in ("disc", "circle", "square", "disclosure-open", "disclosure-closed"):
        for position in ("outside", "inside"):
            cases[f"marker-{kind}-{position}"] = {"probe": True, "ink": True, "height": 1200, "html": "".join(
                markers(f"font-size:{size}px;line-height:60px;list-style:{kind} {position}",
                        f"<li id=s{size}>&nbsp;</li>", "ul") for size in sizes)}
    decimals = "".join(f"<li id=n{i} value={v}>&nbsp;</li>" for i, v in
                       enumerate((-12, -1, 0, 1, 7, 9, 10, 25, 99, 100, 999, 1000, 4000)))
    for size in (13, 16, 24):
        cases[f"marker-decimal-{size}"] = {"probe": True, "ink": True, "height": 1200, "html": markers(
            f"font-size:{size}px;line-height:60px", decimals)}
    cases["marker-decimal-inside"] = {"probe": True, "ink": True, "height": 1200, "html": markers(
        "font-size:16px;line-height:60px;list-style-position:inside", decimals)}
    for kind in ("a", "A", "i", "I"):
        cases[f"marker-type-{'lower' if kind.islower() else 'upper'}-{'alpha' if kind in 'aA' else 'roman'}"] = {
            "probe": True, "ink": True, "height": 1200,
            "html": markers("font-size:16px;line-height:60px", decimals, attrs=f'type="{kind}"')}
    for name, kind in (("lower-greek", "lower-greek"), ("string", "'- '"), ("unknown", "foo"), ("empty", "''")):
        cases[f"marker-type-{name}"] = {"probe": True, "ink": True, "height": 1200, "html": markers(
            f"font-size:16px;line-height:60px;list-style-type:{kind}", decimals)}
    item = "<li{0}>&nbsp;</li>"
    def numbered(prefix: str, attrs: list[str]) -> str:
        return "".join(f"<li id={prefix}{i} {a}>&nbsp;</li>" for i, a in enumerate(attrs))
    line = "font-size:16px;line-height:40px"
    cases["marker-ordinals"] = {"probe": True, "ink": True, "height": 2400, "html":
        markers(line, numbered("start", ["", "", "value=40", ""]), attrs="start=8")
        + markers(line, numbered("rev", ["", "", ""]), attrs="reversed")
        + markers(line, numbered("revstart", ["", "value=30", ""]), attrs="reversed start=11")
        + markers(line, "<li>&nbsp;" + markers(line, numbered("nest", ["", ""])) + "</li>"
                  + numbered("after", ["", ""]))
        + markers(line, "<div>" + numbered("div", ["", ""]) + "</div>" + numbered("post", [""]))
        + markers(line, numbered("hid", ["", "hidden", "", 'style="display:block"', ""]))
        + markers(line, numbered("bad", ["value=x", "value=' +5z'", ""]), attrs="start=x")}
    cases["marker-rtl"] = {"probe": True, "ink": True, "height": 600, "html":
        f'<div dir=rtl style="width:400px">{markers("font-size:16px;line-height:60px;padding:0 200px 0 0", numbered("d", ["", "value=100"]))}'
        f'{markers("font-size:16px;line-height:60px;padding:0 200px 0 0", numbered("c", [""]), "ul")}</div>'}
    cases["item-heights"] = {"probe": True, "html":
        markers("font-size:16px", "<li id=empty></li><li id=text>x</li><li id=block><p id=p>x</p></li>"
                "<li id=nested><ul id=inner><li id=innerli>x</li></ul></li>")
        + markers("font-size:16px;list-style-position:inside", "<li id=iempty></li><li id=itext>x</li>"
                  "<li id=iblock><p id=ip>x</p></li>")
        + '<ul id=natural><li id=n1>x</li><li id=n2>x x</li></ul>'
        + '<details id=dclosed><summary id=dsum>x</summary><p>x</p></details>'
        + '<details id=dopen open><summary id=dosum>x</summary><p id=dop>x</p></details>'}
    return cases


def table_cases() -> dict[str, dict]:
    cases: dict[str, dict] = {}
    body = ("<caption id=caption>x</caption><colgroup id=colgroup><col id=col><col></colgroup>"
            "<thead id=thead><tr id=trh><th id=th>x<th>y</thead><tbody id=tbody><tr id=tr><td id=td>x<td>yy"
            "<tr><th id=rowth>x<td>y</tbody><tfoot id=tfoot><tr><td id=ftd>x<td>y</tfoot>")
    cases["table"] = {"probe": True, "html": f"<table id=table>{body}</table>"}
    for name, attrs in {
        "border": "border=1", "border-empty": "border", "border-0": "border=0", "border-5": "border=5",
        "spacing": "cellspacing=0", "spacing-8": "cellspacing=8 cellpadding=6", "padding-0": "cellpadding=0",
        "all": "border=1 cellspacing=0 cellpadding=4 width=300 bgcolor='#eeeeff' align=center",
        "width-pct": "width='50%'", "height": "height=200", "right": "align=right", "left": "align=left",
        "bordercolor": "border=2 bordercolor=red",
        "rules-all": "rules=all", "rules-none": "rules=none", "rules-rows": "rules=rows", "rules-cols": "rules=cols",
        "rules-groups": "rules=groups", "frame-box": "frame=box", "frame-above": "frame=above",
        "frame-hsides": "frame=hsides", "frame-void-border": "frame=void border=1", "rules-border": "rules=rows border=1",
    }.items():
        cases[f"table-{name}"] = {"probe": True, "html": f"<table id=table {attrs}>{body}</table>"}
    cases["table-cells"] = {"probe": True, "html": """<table id=table><tr id=tr align=right bgcolor=yellow valign=top height=50>
<td id=td align=center bgcolor=red width=100 height=60>x<td id=top valign=top>x<td id=bottom valign=bottom>x
<td id=baseline valign=baseline>x<td id=middle valign=middle align=middle nowrap>x x<th id=thr>x<th id=thleft align=left>x
<td id=just align=justify width="20%">x</table>"""}
    cases["table-text"] = {"probe": True, "html": """<div style="text-align:right;font-weight:bold;font-size:20px;color:red;line-height:30px;white-space:pre;text-indent:9px">
<table id=table><tr id=tr><th id=th>x<td id=td>x</table></div>
<table style="text-align:right"><tr><th id=th2>x</table><table><tr style="text-align:left"><th id=th3>x</table>
<table><tr style="text-align:start"><th id=th4>x</table>"""}
    cases["table-hidden"] = {"probe": True, "html": """<table id=table><tr id=row1><td>x<tr id=hidden hidden><td>x<tr id=row3><td>x</table>
<table hidden id=hiddentable><tr><td>x</table>"""}
    return cases


INPUT_TYPES = ("text", "search", "tel", "url", "email", "password", "number", "date", "time", "datetime-local",
               "month", "week", "range", "color", "checkbox", "radio", "file", "submit", "reset", "button", "image", "hidden")


def form_cases() -> dict[str, dict]:
    cases: dict[str, dict] = {}
    for kind in INPUT_TYPES:
        cases[f"input-{kind}"] = {"html": f"<input id=plain type={kind}><input id=disabled type={kind} disabled>"
                                          f"<input id=value type={kind} value=5 checked>"}
    cases["input-attrs"] = {"html": "<input id=none><input id=size size=10><input id=ro readonly value=a>"
                                    "<input id=ph placeholder=abc><input id=bad type=bogus><button id=b>x</button>"}
    for name, tag in {
        "button": "<button id=plain>Save</button><button id=disabled disabled>Save</button><button id=empty></button>",
        "textarea": "<textarea id=plain></textarea><textarea id=size rows=5 cols=40>a</textarea><textarea id=disabled disabled>a</textarea>",
        "select": "<select id=plain><option id=o1>One<option>Two words</select><select id=disabled disabled><option>One</select>"
                  "<select id=multiple multiple><option id=mo>One<option>Two</select><select id=size size=3><option>One<optgroup id=og label=G><option id=goo>Two</select><select id=empty></select>",
        "progress": "<progress id=plain></progress><progress id=value value=.4></progress>",
        "meter": "<meter id=plain></meter><meter id=value value=.4></meter>",
        "fieldset": "<fieldset id=plain><legend id=legend>Name</legend><p id=p>x</p></fieldset><fieldset id=bare>x</fieldset>"
                    "<fieldset id=disabled disabled><legend id=dl align=center>N</legend><input id=di><button id=db>x</button></fieldset>",
        "label": "<label id=label>x<input id=in type=checkbox></label><output id=output>x</output><form id=form><input id=fi></form><datalist id=dl></datalist>",
    }.items():
        cases[name] = {"html": tag}
    cases["control-inherit"] = {"html": """<div style="font:italic bold 30px/50px serif;color:red;letter-spacing:3px;word-spacing:4px;text-transform:uppercase;text-indent:20px;text-align:right;text-shadow:1px 1px red;cursor:move;white-space:pre">
<button id=button>x</button><input id=input value=x><textarea id=textarea>x</textarea><select id=select><option>x</select>
<input id=submit type=submit value=x><input id=checkbox type=checkbox></div>"""}
    author = {"background": "background:yellow", "border": "border:1px solid red", "radius": "border-radius:8px",
              "none": "appearance:none", "padding": "padding:10px", "color": "color:red",
              "borderbg": "border:0;background:none", "width": "width:200px;height:50px"}
    for name, style in author.items():
        cases[f"author-{name}"] = {"html": f"""<button id=button style="{style}">x</button><input id=input style="{style}">
<textarea id=textarea style="{style}"></textarea><select id=select style="{style}"><option>One</select>
<input id=submit type=submit style="{style}"><input id=checkbox type=checkbox style="{style}">
<input id=radio type=radio style="{style}"><input id=range type=range style="{style}">
<progress id=progress style="{style}"></progress><meter id=meter style="{style}"></meter>"""}
    cases["checkbox-line"] = {"probe": True, "html": f'<div id=line style="{PROBE}font-size:16px"><input id=checkbox type=checkbox><span id=text>x</span></div>'
                              f'<div id=line2 style="{PROBE}font-size:16px"><input id=radio type=radio><span id=text2>x</span></div>'
                              f'<div id=line3 style="{PROBE}font-size:16px"><button id=button>x</button><input id=input value=x><span id=text3>x</span></div>'}
    return cases


# Labels are no-break spaces, so a look is the same pixels on every system.
LABEL = "\u00a0" * 5
LOOKS = {
    "button": f"<button%s>{LABEL}</button>", "submit": f'<input type=submit value="{LABEL}"%s>',
    "lines": f'<input type=button value="{LABEL}&#10;{LABEL}"%s>', "tiny": "<button%s></button>",
    "select": f"<select%s><option>{LABEL}<option>{LABEL}{LABEL}</select>", "noselect": "<select%s></select>",
    "input": "<input%s>", "textarea": "<textarea%s></textarea>",
    "listbox": f"<select size=3%s><option>{LABEL}<option selected>{LABEL}<option>{LABEL}</select>",
    "checkbox": "<input type=checkbox%s>", "radio": "<input type=radio%s>", "color": "<input type=color%s>",
    "swatch": '<input type=color value="#ff8000"%s>', "file": "<input type=file%s>",
    "meter": "<meter value=.6%s></meter>", "track": "<progress value=0%s></progress>",
}
ACCENTED = {
    "checked": "<input type=checkbox checked%s>", "chosen": "<input type=radio checked%s>",
    "range": "<input type=range%s>", "progress": "<progress value=.4%s></progress>",
    "max": "<progress value=3 max=4%s></progress>",
}
LOOK_STYLES = {
    "disabled": " disabled", "sized": "width:90px;height:40px", "padded": "padding:7px", "background": "background:yellow",
    "border": "border:3px solid red", "radius": "border-radius:8px", "large": "font-size:20px", "shadow": "box-shadow:3px 3px red",
}


def look_cases() -> dict[str, dict]:
    """Controls as they are drawn, in each state and under an author's style."""
    def page(looks: dict[str, str], extra: str) -> str:
        style, attribute = ("", extra) if extra.startswith(" ") else (";" + extra, "")
        return "".join(
            f'<div style="position:absolute;left:{40 + index % 3 * 250}px;top:{20 + index // 3 * 90}px">'
            + html % f' id={name} style="font-family:Probe{style}"{attribute}' + "</div>"
            for index, (name, html) in enumerate(looks.items()))
    cases: dict[str, dict] = {}
    for name, extra in {"rest": "", **LOOK_STYLES}.items():
        # A file field's own text is no system's but its own.
        looks = {k: v for k, v in LOOKS.items() if k != "file"}
        cases[f"look-{name}"] = {"probe": True, "pixels": True, "html": page(looks, extra)}
        cases[f"look-accent-{name}"] = {"probe": True, "pixels": True, "accent": True, "html": page(ACCENTED, extra)}
    cases["look-file"] = {"probe": True, "html": page({"file": LOOKS["file"]}, "")}
    cases["look-black"] = {"probe": True, "pixels": True,
                           "html": f'<div style="position:absolute;inset:0;background:black"></div>{page({k: v for k, v in LOOKS.items() if k != "file"}, " disabled")}'}
    for state in ("hover", "press"):
        for name, html in {**LOOKS, **ACCENTED}.items():
            if name in ("lines", "tiny", "noselect", "listbox", "swatch", "file", "max") or (
                    state == "press" and name in ("select", "input", "textarea")):
                continue
            cases[f"look-{state}-{name}"] = {"probe": True, "pixels": True, "state": [state, name],
                                             **({"accent": True} if name in ACCENTED else {}), "html": page({name: html}, "")}
    # The same under `color-scheme: dark` on the root element.
    # There even an empty bar's track depends on the accent.
    plain = {k: v for k, v in LOOKS.items() if k not in ("file", "track")}
    dark_accented = {**ACCENTED, "track": LOOKS["track"]}
    for name, extra in {"rest": "", "disabled": " disabled", "background": "background:yellow"}.items():
        cases[f"dark-look-{name}"] = {"probe": True, "pixels": True, "dark": True, "html": page(plain, extra)}
        cases[f"dark-look-accent-{name}"] = {"probe": True, "pixels": True, "accent": True, "dark": True,
                                             "html": page(dark_accented, extra)}
    # An author's accent, which stands out from the surface or does not.
    colours = ("red", "yellow", "navy", "gray", "rgb(0 117 255 / .5)", "white")
    kinds = {**ACCENTED, "empty": LOOKS["checkbox"]}
    def accents(back: str) -> str:
        return f"<div style='position:absolute;inset:0;background:{back}'></div>" + "".join(
            f"<div style='position:absolute;left:{left}px;top:{20 + row * 40}px'>"
            + kinds[kind] % f" id={kind}-{row}{off} style='accent-color:{colour}'{off and ' disabled'}" + "</div>"
            for row, colour in enumerate(colours) for left, kind, off in (
                (40, "checked", ""), (80, "range", ""), (240, "progress", ""), (430, "chosen", ""), (470, "chosen", "-off"), (510, "empty", "")))
    for name, back in (("color", "transparent"), ("backdrop", "green")):
        cases[f"look-accent-{name}"] = {"probe": True, "pixels": True, "html": accents(back)}
        cases[f"dark-look-accent-{name}"] = {"probe": True, "pixels": True, "dark": True, "html": accents(back)}
    for state in ("hover", "press"):
        for name in ("button", "select", "input", "checkbox", "checked", "range", "meter"):
            if state == "press" and name in ("select", "input"):
                continue
            cases[f"dark-look-{state}-{name}"] = {
                "probe": True, "pixels": True, "state": [state, name], "dark": True,
                **({"accent": True} if name in ACCENTED else {}), "html": page({name: {**LOOKS, **ACCENTED}[name]}, "")}
    cases["look-focus-listbox"] = {"probe": True, "pixels": True, "focus": "listbox",
                                   "html": page({"listbox": LOOKS["listbox"]}, "")}
    return cases


SHEET_CASES = False
# A page of plain HTML under shadcn/ui's compiled style sheet (`--sheet`).
SHEET = ROOT / "tests/fidelity/components/reference/pages/reference.css"


def sheet_cases() -> dict[str, dict]:
    text = """<main id=main>
<h1 id=h1>Heading</h1><h2 id=h2>Heading</h2><h3 id=h3>Heading</h3><h6 id=h6>Heading</h6>
<p id=p>Text <a id=a href="https://example.com/">link</a> <b id=b>bold</b> <strong id=strong>strong</strong>
<em id=em>em</em> <small id=small>small</small> x<sub id=sub>2</sub> x<sup id=sup>2</sup> <code id=code>code</code>
<kbd id=kbd>kbd</kbd> <abbr id=abbr title=t>abbr</abbr> <abbr id=plain>abbr</abbr> <u id=u>u</u> <mark id=mark>mark</mark></p>
<pre id=pre>pre  text
line</pre><hr id=hr><blockquote id=quote>Quote</blockquote><figure id=figure><figcaption id=caption>Caption</figcaption></figure>
<address id=address>Address</address><dl id=dl><dt id=dt>Term<dd id=dd>Details</dl><p id=hidden hidden>Hidden</p></main>"""
    lists = """<ul id=ul><li id=one>One<ul id=inner><li id=nested>Two</ul></ul><ol id=ol start=3><li id=three>Three</ol>
<menu id=menu><li id=item>Item</menu><details id=details open><summary id=summary>Summary</summary><p id=content>Content</p></details>"""
    table = """<table id=table><caption id=caption>Caption</caption><thead id=head><tr id=row><th id=th>Head<th id=th2>B</thead>
<tbody id=body><tr id=row2><td id=td>Cell<td id=td2>B</tbody></table>"""
    forms = """<form id=form><label id=label>Label <input id=input></label><button id=button>Button</button>
<input type=submit id=submit value=Send><input type=checkbox id=checkbox><input type=radio id=radio><input type=range id=range>
<select id=select><option id=option>One<option>Two</select><textarea id=textarea></textarea>
<fieldset id=fieldset><legend id=legend>Legend</legend><input type=email id=email></fieldset>
<progress id=progress value=.5></progress><meter id=meter value=.5></meter></form>"""
    dark = """<div id=dark class=dark><p id=p>Dark</p><hr id=hr><button id=button>Button</button>
<div id=card style="background-color:var(--card);color:var(--card-foreground);border:1px solid;border-radius:var(--radius)">Card</div>
<div id=primary style="background-color:var(--primary);color:var(--primary-foreground);padding:calc(var(--spacing) * 4)">Primary</div></div>
<div id=light style="background-color:var(--muted);color:var(--muted-foreground);font-size:var(--text-sm)">Light</div>"""
    media = """<img id=img width=40 height=30><p id=p>x<img id=inner width=20 height=10></p><canvas id=canvas width=30 height=20></canvas>"""
    return {name: {"probe": True, "html": html} for name, html in (
        ("text", text), ("lists", lists), ("table", table), ("forms", forms), ("dark", dark), ("media", media))}


def field_cases() -> dict[str, dict]:
    dates = "".join(f"<p><input type=date id={name} style='font-family:Probe;{style}' {value}><span id={name}-after>x</span>"
                    for name, style, value in (("empty", "", ""), ("set", "", "value=2026-12-25"), ("bad", "", "value=2026-02-30"),
                                               ("wide", "width:300px;height:40px", ""), ("big", "font-size:24px", ""),
                                               ("bare", "border:0;padding:0", ""), ("off", "", "disabled")))
    times = "".join(
        f"<p><input type={kind} id={name} style='font-family:Probe;{style}' {value}><span id={name}-after>x</span>"
        for name, kind, style, value in (
            ("time", "time", "", ""), ("noon", "time", "", "value=12:00"), ("seconds", "time", "", "value=13:45:07"), ("step", "time", "", "step=1"),
            ("fine", "time", "", "step=.5"), ("base", "time", "", "min=10:00:30"), ("both", "datetime-local", "", "value=2026-12-25T00:05"),
            ("open", "datetime-local", "", ""), ("month", "month", "", "value=2026-05"), ("any", "month", "", ""), ("week", "week", "", "value=2026-W53"),
            ("no-week", "week", "", "value=2025-W53"), ("big", "time", "font-size:24px", ""), ("small", "time", "font-size:8px", ""),
            ("bare", "time", "border:0;padding:0", ""), ("tall", "time", "width:200px;height:50px", ""), ("rtl", "time", "direction:rtl", "value=13:45"),
            ("read", "time", "", "readonly value=13:45"), ("off", "time", "", "disabled")))
    # Of a hidden text only the button and the edited part are left.
    buttons = "".join(
        f"<div style='position:absolute;left:{40 + 250 * (index % 3)}px;top:{20 + index // 3 * 60}px'><input {kind} id={name} "
        f"style='font-family:Probe;color:transparent;{style}'></div>"
        for index, (name, kind, style) in enumerate((
            ("plain", "type=date", ""), ("tall", "type=date", "width:200px;height:40px"), ("bare", "type=date", "border:0"),
            ("time", "type=time", ""), ("big", "type=time", "font-size:24px"), ("month", "type=month", "font-size:20px"),
            ("rtl", "type=time", "direction:rtl"), ("read", "type=time readonly", ""), ("off", "type=date disabled", ""))))
    # The ring around what has the focus, on a ground that shows all of it.
    rings = {
        "date": "<input type=date%s>", "time": "<input type=time value=13:45%s>", "button": LOOKS["button"], "input": "<input%s>",
        "textarea": "<textarea%s></textarea>", "select": LOOKS["select"], "checkbox": LOOKS["checkbox"], "radio": "<input type=radio%s>",
        "range": "<input type=range%s>", "box": "<div tabindex=0%s></div>",
        "coloured": "<div tabindex=0%s></div>", "round": "<div tabindex=0%s></div>", "other-scheme": "<div tabindex=0%s></div>",
    }
    ring_styles = {"box": "width:60px;height:20px", "coloured": "width:60px;height:20px;outline-color:red;outline-offset:1px",
                   "round": "width:60px;height:20px;border-radius:8px;border:2px solid blue", "other-scheme": "width:60px;height:20px;color-scheme:light"}
    focused = {f"{scheme}look-focus-{name}": {
        "probe": True, "pixels": True, "focus": name, **({"dark": True} if scheme else {}),
        # The part of a field that is edited has the system's own colour.
        **({"accent": True} if name in ("date", "time", "range") else {}),
        "html": "<div style='position:absolute;inset:0;background:green'></div><div style='position:absolute;left:40px;top:20px'>"
                + html % f" id={name} style='font-family:Probe;color:transparent;caret-color:transparent;{ring_styles.get(name, '')}'" + "</div>"}
        for scheme in ("", "dark-") for name, html in rings.items()}
    groups = "".join(f"<select id={name} {attributes} style='font-family:Probe'><optgroup label=Fruit id={name}-one><option id={name}-a>Apple"
                     f"<option id={name}-b selected>Pear</optgroup><optgroup label=Vegetables id={name}-two disabled><option id={name}-c>Leek"
                     f"</optgroup></select>" for name, attributes in (("five", "size=5"), ("many", "multiple"), ("drop", "")))
    quotes = "<p id=p>a <q id=q>b <q id=inner>c</q></q> <span id=after>d</span></p>"
    return {"date-buttons": {"probe": True, "pixels": True, "html": buttons},
            **{f"dark-{key}": {**case, "dark": True} for key, case in (("date-buttons", {"probe": True, "pixels": True, "html": buttons}),)},
            **focused, "time-fields": {"probe": True, "html": times},
            "date-fields": {"probe": True, "html": dates}, "list-groups": {"probe": True, "html": groups},
            # What lies over and under the text in vertical lines, both ways.
            "vertical-lines": {"probe": True, "html": "".join(
                f"<div id=line-{number}-{mode}-{turn} style='position:absolute;left:{30 + 45 * number}px;top:{20 + 90 * row}px;"
                f"writing-mode:vertical-{mode};text-orientation:{turn};font:10px/15px Probe'><span id=text-{number}-{mode}-{turn}>x</span>"
                f"<span id=other-{number}-{mode}-{turn} style='{style}'>{text}</span></div>"
                for row, (mode, turn) in enumerate([("lr", "mixed"), ("rl", "mixed"), ("lr", "sideways"), ("rl", "sideways")])
                for number, (style, text) in enumerate([
                    ("vertical-align:super", "x"), ("vertical-align:sub", "x"), ("vertical-align:4px", "x"), ("font-size:7px", "x"),
                    ("font-size:21px", "x"), ("display:inline-block;width:7px;height:5px;vertical-align:top", ""),
                    ("display:inline-block;width:7px;height:5px;vertical-align:bottom", ""),
                    ("display:inline-block;width:7px;height:5px;margin:0 5px 0 2px", ""), ("display:inline-block;width:40px;height:5px", ""),
                    ("display:inline-block;font:12px/17px Probe", "x")]))},
            "quotes": {"probe": True, "html": f"<div style='font-family:Probe'>{quotes}</div>"}}


def dark_cases() -> dict[str, dict]:
    text = """<p id=p>Text <a id=a href="https://example.com/">link</a> <a id=none>no link</a> <mark id=mark>mark</mark></p>
<hr id=hr><hr id=noshade noshade><table id=table border=1><tr id=tr><td id=td>x</table><table id=plain><tr><td id=cell>x</table>
<fieldset id=fieldset><legend id=legend>x</legend></fieldset><dialog id=dialog open>x</dialog><h1 id=h1>x</h1>"""
    forms = """<button id=button>x</button><button id=off disabled>x</button><input id=input><input id=dis disabled>
<input id=readonly readonly><input type=submit id=submit><input type=file id=file><input type=color id=color>
<input type=color id=colordis disabled><input type=date id=date><input type=range id=range><input type=range id=rangedis disabled>
<input type=checkbox id=checkbox><input type=radio id=radio disabled><textarea id=textarea></textarea><textarea id=areadis disabled></textarea>
<select id=select><option id=option>x</select><select id=selectdis disabled><option>x</select>
<select size=3 id=list><option id=one>x<option id=two selected>y<option id=three disabled>z</select>
<select size=3 id=listdis disabled><option id=four>x<option id=five selected>x</select><progress id=progress></progress><meter id=meter></meter>
<button id=red style="background:red">x</button><output id=output>x</output><label id=label>x</label>"""
    return {"dark-text": {"dark": True, "html": text}, "dark-forms": {"dark": True, "html": forms},
            "dark-focus": {"dark": True, "focus": "a", "html": '<p id=p><a id=a href="https://example.com/">link</a></p>'},
            "dark-focus-list": {"dark": True, "focus": "list", "html": "<select size=3 id=list><option id=one selected>x</select>"}}


def all_cases() -> dict[str, dict]:
    if SHEET_CASES:
        return sheet_cases()
    return {**text_cases(), **line_cases(), **list_cases(), **table_cases(), **form_cases(), **look_cases(), **dark_cases(), **field_cases()}


SCRIPT = """
(async () => {
  const focus = %s;
  if (focus) {
    document.getElementById(focus).focus({focusVisible: true});
    await new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)));
  }
  const all = (element) => {
    const style = getComputedStyle(element);
    const values = {};
    for (let i = 0; i < style.length; i++) values[style[i]] = style.getPropertyValue(style[i]);
    return values;
  };
  const tree = (node) => node.nodeType === 3 ? node.data : [node.localName,
    Object.fromEntries([...node.attributes].map(a => [a.name, a.value])), [...node.childNodes].map(tree)];
  const reference = all(document.querySelector('x-ref'));
  const out = {};
  for (const element of document.querySelectorAll('[id]')) {
    const values = all(element), diff = {};
    for (const name of Object.keys(values).sort()) if (values[name] !== reference[name]) diff[name] = values[name];
    const rect = element.getBoundingClientRect();
    out[element.id] = {computed: diff, box: [rect.x, rect.y, rect.width, rect.height]};
  }
  const nodes = [...document.body.childNodes].filter(node => node.localName !== 'x-ref').map(tree);
  return JSON.stringify({reference, tree: nodes, elements: out});
})()
"""

# Longhands that repeat another one: logical names of physical longhands,
# colours that are `currentcolor`, shorthands, and halves of the used size.
DERIVED = re.compile(
    r"(border|padding|margin)-(block|inline)-|(min-|max-)?(block|inline)-size$|overflow-(block|inline)$|"
    r"border-(start|end)-|(caret|column-rule|text-emphasis)-color$|-webkit-text-(fill|stroke)-color$|"
    r"-webkit-text-decorations-in-effect$|text-decoration$|(perspective|transform)-origin$")


def load_module(path: Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def screenshot(browser) -> bytes:
    previous = None
    for _ in range(8):
        data = base64.b64decode(browser.client.command(
            "Page.captureScreenshot", {"format": "png", "fromSurface": True})["data"])
        if data == previous:
            return data
        previous = data
    raise RuntimeError("screenshots did not stabilize")


def ink(image, box: list[float]) -> dict | None:
    """The drawn pixels in an item's row: their bounding box relative to the
    item's box, and each row's summed darkness for small markers."""
    x, y, _, height = box
    top, bottom = round(y), round(y + height)
    row = image.crop((0, top, image.width, bottom)).convert("L").point(lambda v: 255 - v)
    bounds = row.getbbox()
    if bounds is None:
        return None
    left, first, right, last = bounds
    darkness = sum(row.crop(bounds).tobytes())
    return {"box": [left - x, first, right - x, last], "darkness": darkness}


def pixels(image, box: list[float]) -> str:
    """An element's box and three pixels around it: runs of `rrggbb*count`."""
    x, y, width, height = box
    crop = image.convert("RGB").crop((round(x) - 3, round(y) - 3, round(x + width) + 3, round(y + height) + 3))
    runs: list[list] = []
    for pixel in crop.getdata():
        if runs and runs[-1][0] == pixel:
            runs[-1][1] += 1
        else:
            runs.append([pixel, 1])
    return " ".join("%02x%02x%02x*%d" % (*pixel, count) for pixel, count in runs)


def set_state(browser, state: str, box: list[float]) -> None:
    x, y = box[0] + box[2] / 2, box[1] + box[3] / 2
    move = {"x": x, "y": y}
    browser.client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", **move})
    if state == "press":
        browser.client.command("Input.dispatchMouseEvent",
                               {"type": "mousePressed", "button": "left", "clickCount": 1, **move})


# Chromium may lay out a select before the page's font is there, and then keeps
# half of that: its text stood half a pixel too high on a Mac.
LAY_OUT_AGAIN = """document.fonts.ready.then(() => {
    const root = document.documentElement, display = root.style.display;
    root.style.display = 'none'; root.offsetHeight; root.style.display = display;
    if (!root.getAttribute('style')) root.removeAttribute('style');
    root.offsetHeight; return ''; })"""


def capture(browser_class, chrome: Path) -> dict:
    from PIL import Image

    record: dict = {}
    reference = None
    heights = sorted({case.get("height", HEIGHT) for case in all_cases().values()})
    with tempfile.TemporaryDirectory(prefix="div-ua-defaults-pages-") as directory:
        for height in heights:
            with browser_class(chrome, WIDTH, height) as browser:
                browser.client.command("Emulation.setFocusEmulationEnabled", {"enabled": True})
                for case_id, case in all_cases().items():
                    if case.get("height", HEIGHT) != height:
                        continue
                    scheme = " style='color-scheme:dark'" if case.get("dark") else ""
                    face = (f"<style>@font-face {{ font-family: Probe; src: url('{FONT.as_uri()}') }}</style>"
                            if case.get("probe") else "")
                    if SHEET_CASES:
                        face = f"<link rel=stylesheet href='{SHEET.as_uri()}'>"
                    page = Path(directory) / f"{case_id}.html"
                    page.write_text(f"<!DOCTYPE html><html{scheme}><head><title>ua</title>{face}</head>"
                                    f"<body>{case['html']}<x-ref>x</x-ref></body></html>", encoding="utf-8")
                    browser.load(page)
                    browser.evaluate(LAY_OUT_AGAIN, await_promise=True)
                    result = json.loads(browser.evaluate(SCRIPT % json.dumps(case.get("focus")), await_promise=True))
                    current = {k: v for k, v in result["reference"].items()
                               if not DERIVED.match(k) and k not in ("height", "width")}
                    if reference is None:
                        reference = current
                    if case.get("dark"):
                        result["dark"] = {k: v for k, v in current.items() if reference.get(k) != v}
                    elif current != reference:
                        raise RuntimeError(f"{case_id}: x-ref changed: "
                                           f"{ {k: v for k, v in current.items() if reference.get(k) != v} }")
                    elements = result["elements"]
                    for element in elements.values():
                        element["computed"] = {k: v for k, v in element["computed"].items() if not DERIVED.match(k)}
                    if case.get("state"):
                        state, name = case["state"]
                        set_state(browser, state, elements[name]["box"])
                    if case.get("pixels") and not (case.get("accent") and os.name == "nt"):
                        # Windows gives Chrome the user's accent colour, so
                        # only Linux records the accented controls.
                        image = Image.open(io.BytesIO(screenshot(browser)))
                        for element in elements.values():
                            element["pixels"] = pixels(image, element["box"])
                    if case.get("state") and case["state"][0] == "press":
                        browser.client.command("Input.dispatchMouseEvent", {
                            "type": "mouseReleased", "button": "left", "clickCount": 1, "x": 1, "y": 1})
                    if case.get("state"):
                        browser.client.command("Input.dispatchMouseEvent", {"type": "mouseMoved", "x": 1, "y": 1})
                    if case.get("ink"):
                        image = Image.open(io.BytesIO(screenshot(browser)))
                        for element in elements.values():
                            element["ink"] = ink(image, element["box"])
                    record[case_id] = {"tree": result["tree"], "elements": elements,
                                       **{key: case[key] for key in ("probe", "height", "focus", "state") if key in case},
                                       **({"dark": result["dark"]} if case.get("dark") else {})}
    return {"reference": reference, "cases": {name: record[name] for name in all_cases()}}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--sheet", action="store_true", help="record the pages under shadcn/ui's style sheet instead")
    args = parser.parse_args()
    global SHEET_CASES
    SHEET_CASES = args.sheet
    if args.output.exists():
        raise SystemExit(f"{args.output} exists")
    if os.name == "nt":
        module = load_module(ROOT / "tools/qualification/windows_chrome.py", "windows_chrome")

        def browser_class(chrome: Path, width: int, height: int):
            return module.WindowsChrome(chrome, width, height, 1.0)
        platform, version = "windows", module.CHROMIUM_VERSION
    else:
        module = load_module(SHEET_ORACLE, "capture_ua_sheet_oracle")

        def browser_class(chrome: Path, width: int, height: int):
            module.WIDTH, module.HEIGHT = width, height
            browser = module.LinuxChrome(chrome)
            launch = browser.harness.device_scale_launch

            def with_mouse(*size):
                # Headless Linux has no mouse, and draws no hover without one.
                flags, override = launch(*size)
                return [*flags, "--blink-settings=primaryHoverType=2,availableHoverTypes=2,"
                                "primaryPointerType=4,availablePointerTypes=4"], override
            browser.harness.device_scale_launch = with_mouse
            return browser
        platform, version = module.mac_chrome.PLATFORM, module.CHROMIUM_VERSION
    result = capture(browser_class, args.chrome)
    record = {"chromium": version, "platform": platform, "width": WIDTH, **result}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(record, ensure_ascii=False, separators=(",", ":"))
    text = text.replace('"cases":{', '"cases":{\n').replace('}}},"', '}}},\n"').replace('}},"', '}},\n"')
    json.loads(text)
    with open(args.output, "x", encoding="utf-8", newline="\n") as output:
        output.write(text + "\n")
    print(f"{len(result['cases'])} cases, "
          f"{sum(len(case['elements']) for case in result['cases'].values())} elements")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
