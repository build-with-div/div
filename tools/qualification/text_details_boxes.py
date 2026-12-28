"""The cases of the group `boxes` of `capture_text_details_oracle.py`: a style
and the markup it is for. The marker `1. ` is 30px wide."""

BASE = ("*{margin:0;padding:0}body{color:transparent}"
        "main{display:block;position:absolute;left:100px;top:40px;width:200px;font:10px/10px Ahem}"
        "li::marker,summary::marker{color:red}ol,ul{list-style-type:decimal}")

CASES = {
    # Lines that end before an inline box or in it.
    "wrap-plain": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx xx xxx xx</p>",
    ),
    "wrap-b": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>xx xxx xx</b></p>",
    ),
    "wrap-b-only": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p><b>xx xx xxx xx</b></p>",
    ),
    "wrap-b-first": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p><b>xx</b> xx xxx xx</p>",
    ),
    "wrap-b-mid": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>x<b>x xx xxx xx</b></p>",
    ),
    "wrap-b-valign": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}"
        "b{vertical-align:1px}",
        "<p>xx <b>xx xxx xx</b></p>",
    ),
    "wrap-b-50": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}p{width:50px}",
        "<p>xx <b>xx xxx xx</b></p>",
    ),
    "wrap-b-long": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>xx xxxxxxxx xx</b></p>",
    ),
    "wrap-b-long-first": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>xxxxxxxx xx</b></p>",
    ),
    "wrap-b-glued": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>xx</b>xx</p>",
    ),
    "wrap-b-glued-long": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>xx</b>xxxx</p>",
    ),
    "wrap-b-padded": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}b{padding:0 5px}",
        "<p>x <b>xx xx xxx</b></p>",
    ),
    "wrap-b-padded-tight": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}b{padding:0 10px}",
        "<p>xx <b>xx xx xxx</b></p>",
    ),
    "wrap-b-padded-one": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}b{padding:0 10px}",
        "<p>x <b>xx</b></p>",
    ),
    "wrap-b-atomic": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b><i></i>xxxxx</b></p>",
    ),
    "wrap-b-atomics": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b><i></i><i></i><i></i></b></p>",
    ),
    "wrap-b-nowrap": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}"
        "b{white-space:nowrap}",
        "<p>xx <b>xx xx</b></p>",
    ),
    "wrap-b-hyphen": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>x-xxxx xx</b></p>",
    ),
    "wrap-b-space-in": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx<b> xx xxxx</b></p>",
    ),
    "wrap-b-breakall": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}"
        "b{word-break:break-all}",
        "<p>xx <b>xxxxxxxx</b></p>",
    ),
    "wrap-b-anywhere": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}"
        "b{overflow-wrap:anywhere}",
        "<p>xx <b>xxxxxxxx</b></p>",
    ),
    "wrap-b-cjk": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>\u4e2d\u6587\u4e2d\u6587\u4e2d\u6587</b></p>",
    ),
    "wrap-b-comma": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}p{width:65px}",
        "<p>xxx <b>xx</b>, xx</p>",
    ),
    "wrap-b-in-word": (
        "b{font-weight:400}p{width:55px}i{display:inline-block;width:20px;height:5px}",
        "<p>xx <b>x</b>xx<b>x</b></p>",
    ),
    # Outside markers beside blocks, and markers without text.
    "out-p-short-two": ("ol{line-height:30px}p{line-height:10px}", "<ol><li><p>xx</p><p>xx</p><li><p>xx</p></ol>"),
    "out-p-short-margin": (
        "ol{line-height:30px}p{line-height:10px;margin:5px 0}",
        "<ol><li><p>xx</p><p>xx</p><li><p>xx</p></ol>",
    ),
    "out-p-short-bigmargin": (
        "ol{line-height:30px}p{line-height:10px;margin:20px 0}",
        "<ol><li><p>xx</p><p>xx</p><li><p>xx</p></ol>",
    ),
    "out-h3-em": (
        "ol{line-height:2}h3{font-size:8px;font-weight:400;line-height:1}",
        "<ol><li><h3>xx</h3><p>xx</p></ol>",
    ),
    "out-nested-div": ("ol{line-height:30px}p{line-height:10px}", "<ol><li><div><p>xx</p></div></ol>"),
    "out-flex": ("ol{line-height:30px}div{display:flex;line-height:10px}", "<ol><li><div><b>xx</b></div></ol>"),
    "out-flex-center": (
        "ol{line-height:30px}div{display:flex;line-height:10px;height:40px;align-items:center}",
        "<ol><li><div><b>xx</b></div></ol>",
    ),
    "out-grid": ("ol{line-height:30px}div{display:grid;line-height:10px}", "<ol><li><div><b>xx</b></div></ol>"),
    "out-padded": ("ol{line-height:30px}div{padding-top:3px;line-height:10px}", "<ol><li><div>xx</div></ol>"),
    "out-hidden": ("ol{line-height:30px}div{overflow:hidden;line-height:10px}", "<ol><li><div>xx</div></ol>"),
    "out-inline-block": (
        "ol{line-height:30px}b{display:inline-block;line-height:10px;font-weight:400}",
        "<ol><li><b>xx</b></ol>",
    ),
    "out-empty-then-p": (
        "ol{line-height:30px}div{height:5px}p{line-height:10px}",
        "<ol><li><div></div><p>xx</p></ol>",
    ),
    "out-empty-only": ("ol{line-height:30px}div{height:5px}", "<ol><li><div></div></ol>"),
    "out-zero-then-p": ("ol{line-height:30px}p{line-height:10px}", "<ol><li><div></div><p>xx</p></ol>"),
    "out-nested-list": (
        "ol{line-height:30px}ul{line-height:10px}ul{list-style:none}",
        "<ol><li><ul><li>xx<li>xx</ul></ol>",
    ),
    "out-height": ("ol{line-height:30px}li{height:20px}p{line-height:10px}", "<ol><li><p>xx</p><li><p>xx</p></ol>"),
    "out-abs": (
        "ol{line-height:30px}li{position:relative}i{position:absolute;left:0;top:0;width:5px;height:5px}"
        "p{line-height:10px}",
        "<ol><li><i></i><p>xx</p></ol>",
    ),
    "out-abs-static": (
        "ol{line-height:30px}i{position:absolute;width:5px;height:5px}p{line-height:10px}",
        "<ol><li><p>xx</p><i></i></ol>",
    ),
    "out-float": (
        "ol{line-height:30px}i{float:left;width:5px;height:5px}p{line-height:10px}",
        "<ol><li><i></i><p>xx</p></ol>",
    ),
    "out-table": (
        "ol{line-height:30px}table{line-height:10px;border-spacing:0}",
        "<ol><li><table><tbody><tr><td>xx</td></tr></tbody></table></ol>",
    ),
    "out-none": ("ol{line-height:30px;list-style:none}p{line-height:10px}", "<ol><li><p>xx</p></ol>"),
    "out-in-flex": ("ol{display:flex;line-height:30px}p{line-height:10px}", "<ol><li><p>xx</p><li><p>xx</p></ol>"),
    "out-big-marker-p": ("li::marker{font-size:20px;line-height:20px}", "<ol><li><p>xx</p><p>xx</p></ol>"),
    "out-big-marker-empty": (
        "li::marker{font-size:20px;line-height:20px}li+li{list-style:none}",
        "<ol><li><li>xx</ol>",
    ),
    "out-empty": ("ol{line-height:30px}", "<ol><li><li>xx</ol>"),
    "out-relative-p": ("ol{line-height:30px}p{line-height:10px;position:relative;top:3px}", "<ol><li><p>xx</p></ol>"),
    "out-columns": (
        "ol{line-height:30px;columns:2;column-gap:0;width:200px}p{line-height:10px}",
        "<ol><li><p>xx</p><li><p>xx</p></ol>",
    ),
    "out-content-empty": (
        "ol{line-height:30px}p{line-height:10px}li::marker{content:''}",
        "<ol><li>xx<li><p>xx</p><li></ol>",
    ),
    "out-string-empty": (
        "ol{line-height:30px}p{line-height:10px}li{list-style-type:''}",
        "<ol><li>xx<li><p>xx</p><li></ol>",
    ),
    "out-text-align-p": ("ol{text-align:center;line-height:30px}p{line-height:10px}", "<ol><li><p>xx</p></ol>"),
    "out-two-blocks": (
        "ol{line-height:30px}h3,p{font:10px/10px Ahem}",
        "<ol><li><h3>xx</h3><p>xx</p><li><h3>xx</h3><p>xx</p></ol>",
    ),
    "out-image-p": (
        "ol{line-height:30px}i{display:block;width:20px;height:20px}p{line-height:10px}",
        "<ol><li><i></i><p>xx</p></ol>",
    ),
    "out-cells": (
        "ol{list-style-position:outside;line-height:30px}b{line-height:10px}"
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}",
        "<ol><li><b>xx</b><b>x</b></ol>",
    ),
    "out-cells-text": (
        "ol{list-style-position:outside;line-height:30px}b{line-height:10px}"
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}",
        "<ol><li><b>xx</b>x<li>x<b>xx</b></ol>",
    ),
    "out-cells-block": (
        "ol{list-style-position:outside;line-height:30px}b{line-height:10px}"
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}",
        "<ol><li><b><p>xx</p></b><p>x</p></ol>",
    ),
    # Inside markers beside blocks and floats.
    "in-float": (
        "ol,ul{list-style-position:inside}li{width:70px}i{float:left;width:20px;height:10px}",
        "<ol><li><i></i>xxxx</ol>",
    ),
    "in-float-fits": (
        "ol,ul{list-style-position:inside}li{width:100px}i{float:left;width:20px;height:10px}",
        "<ol><li><i></i>xxxx xxxx</ol>",
    ),
    "in-float-after": (
        "ol,ul{list-style-position:inside}li{width:70px}i{float:left;width:20px;height:10px}",
        "<ol><li>xxxxx<i></i>xx</ol>",
    ),
    "in-float-wide": (
        "ol,ul{list-style-position:inside}li{width:50px}i{float:left;width:40px;height:10px}",
        "<ol><li><i></i>xxxx</ol>",
    ),
    "in-empty-inline": ("ol,ul{list-style-position:inside}", "<ol><li><b></b><li>xx</ol>"),
    "in-ib-big": (
        "ol,ul{list-style-position:inside}b{display:inline-block;width:20px;height:30px}",
        "<ol><li><b></b>xx</ol>",
    ),
    "in-ib-big-narrow": (
        "ol,ul{list-style-position:inside}li{width:40px}b{display:inline-block;width:20px;height:30px}",
        "<ol><li><b></b>xx</ol>",
    ),
    "in-p-short": (
        "ol,ul{list-style-position:inside}ol{line-height:30px}p{line-height:10px}",
        "<ol><li><p>xx</p></ol>",
    ),
    "in-p-tall": ("ol,ul{list-style-position:inside}p{line-height:30px}", "<ol><li><p>xx</p></ol>"),
    "in-p-margin": ("ol,ul{list-style-position:inside}p{margin:7px 0}", "<ol><li><p>xx</p><li><p>xx</p></ol>"),
    "in-p-text": ("ol,ul{list-style-position:inside}", "<ol><li><p>xx</p>xx<p>xx</p></ol>"),
    "in-text-p": ("ol,ul{list-style-position:inside}li{width:40px}", "<ol><li>xxxx<p>xx</p></ol>"),
    "in-div-p": ("ol,ul{list-style-position:inside}", "<ol><li><div><p>xx</p></div></ol>"),
    "in-float-only": (
        "ol,ul{list-style-position:inside}i{float:left;width:20px;height:20px}",
        "<ol><li><i></i></ol>",
    ),
    "in-abs-only": (
        "ol,ul{list-style-position:inside}i{position:absolute;width:20px;height:20px}",
        "<ol><li><i></i></ol>",
    ),
    "in-float-p": (
        "ol,ul{list-style-position:inside}i{float:left;width:20px;height:20px}",
        "<ol><li><i></i><p>xx</p></ol>",
    ),
    "in-empty-padding": ("ol,ul{list-style-position:inside}li{padding:3px}", "<ol><li><li>xx</ol>"),
    "in-big-marker-narrow": (
        "ol,ul{list-style-position:inside}li{width:60px}li::marker{font-size:20px;line-height:20px}",
        "<ol><li>xxxx xx<li>xx</ol>",
    ),
    "in-big-marker-p": (
        "ol,ul{list-style-position:inside}li::marker{font-size:20px;line-height:20px}",
        "<ol><li><p>xx</p></ol>",
    ),
    "in-content-empty": (
        "ol,ul{list-style-position:inside}li::marker{content:''}",
        "<ol><li>xx<li><p>xx</p><li></ol>",
    ),
    "in-content-none": (
        "ol,ul{list-style-position:inside}li::marker{content:none}",
        "<ol><li>xx<li><p>xx</p><li></ol>",
    ),
    "in-string-empty": (
        "ol,ul{list-style-position:inside}li{list-style-type:''}",
        "<ol><li>xx<li><p>xx</p><li></ol>",
    ),
    "in-center-p": ("ol,ul{list-style-position:inside}li{text-align:center}", "<ol><li><p>xx</p></ol>"),
    "in-rtl-p": ("ol,ul{list-style-position:inside}li{direction:rtl;width:60px}", "<ol><li><p>xx</p></ol>"),
    "in-indent-p": ("ol,ul{list-style-position:inside}li{text-indent:10px}", "<ol><li><p>xx</p></ol>"),
    "in-vertical": (
        "ol,ul{list-style-position:inside}ol{writing-mode:vertical-rl;height:60px}",
        "<ol><li>xxxx xx<li><p>xx</p></ol>",
    ),
    "sum": ("summary{font:10px/10px Ahem}", "<details><summary>xx</summary></details>"),
    "sum-narrow": (
        "summary{font:10px/10px Ahem}summary{width:30px}",
        "<details><summary>xxxx xx</summary></details>",
    ),
    "sum-h3": (
        "summary{font:10px/10px Ahem}h3{font:10px/10px Ahem}",
        "<details><summary><h3>xx</h3></summary></details>",
    ),
    "sum-fit": (
        "summary{font:10px/10px Ahem}summary{width:fit-content}",
        "<details><summary>xx xx</summary></details>",
    ),
    "sum-div-flex": (
        "summary{font:10px/10px Ahem}div{display:flex}",
        "<details><summary><div><b>xx</b></div></summary></details>",
    ),
    "in-right-p": ("ol,ul{list-style-position:inside}li{text-align:right}", "<ol><li><p>xx</p></ol>"),
    "in-rtl-p-wide": ("ol,ul{list-style-position:inside}li{direction:rtl}", "<ol><li><p>xx</p></ol>"),
    "in-rtl-indent-p": (
        "ol,ul{list-style-position:inside}li{direction:rtl;text-indent:10px}",
        "<ol><li><p>xx</p></ol>",
    ),
    "in-center-indent-p": (
        "ol,ul{list-style-position:inside}li{text-align:center;text-indent:10px}",
        "<ol><li><p>xx</p></ol>",
    ),
    "in-right-br": ("ol,ul{list-style-position:inside}li{text-align:right}", "<ol><li><br>xx</ol>"),
    "in-abs-text-p": (
        "ol,ul{list-style-position:inside}i{position:absolute;width:5px;height:5px}",
        "<ol><li><i></i>xx<p>xx</p></ol>",
    ),
    "in-hidden-text-p": ("ol,ul{list-style-position:inside}i{display:none}", "<ol><li><i>x</i>xx<p>xx</p></ol>"),
    "in-pre-wrap": (
        "ol,ul{list-style-position:inside}li{white-space:pre-wrap;width:60px}"
        "b{display:inline-block;font-weight:400}",
        "<ol><li>xxxx <b>xx</b></ol>",
    ),
    "in-cells": (
        "ol{list-style-position:inside;line-height:30px}b{line-height:10px}"
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}",
        "<ol><li><b>xx</b><b>x</b></ol>",
    ),
    "in-cells-text": (
        "ol{list-style-position:inside;line-height:30px}b{line-height:10px}"
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}",
        "<ol><li><b>xx</b>x<li>x<b>xx</b></ol>",
    ),
    "in-cells-block": (
        "ol{list-style-position:inside;line-height:30px}b{line-height:10px}"
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}",
        "<ol><li><b><p>xx</p></b><p>x</p></ol>",
    ),
    # What is in a box with `vertical-align: top` or `bottom`.
    "top-bigger": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{font-size:30px;line-height:40px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-bigger-normal": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{font-size:30px;line-height:normal}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-atomic-tall": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{display:inline-block;width:10px;height:50px}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "top-atomic-short": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{display:inline-block;width:10px;height:5px}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "top-atomic-only": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{display:inline-block;width:10px;height:50px}",
        "<p>xx<b><i></i></b></p>",
    ),
    "top-atomic-middle": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{display:inline-block;width:10px;height:50px;vertical-align:middle}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "top-in-top": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{vertical-align:top;line-height:60px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-in-bottom": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{vertical-align:bottom;line-height:60px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-br-only": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;line-height:40px}",
        "<p>xx<b><br>xx</b></p>",
    ),
    "top-sub": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{vertical-align:sub}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-super-big": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;}"
        "i{vertical-align:super;line-height:40px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-wraps": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;line-height:30px}"
        "p{width:65px}",
        "<p>xx <b>xx xxx xx</b></p>",
    ),
    "top-in-super": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}i{vertical-align:top;line-height:40px}"
        "b{vertical-align:super}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-smaller-font": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}"
        "b{vertical-align:top;font-size:8px;line-height:8px}",
        "<p>xx<b>xx</b></p>",
    ),
    "top-two": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:top;line-height:30px}"
        "i{vertical-align:middle;line-height:50px}",
        "<p>xx<b>x</b><i>x</i></p>",
    ),
    "bottom-bigger": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{font-size:30px;line-height:40px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-bigger-normal": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{font-size:30px;line-height:normal}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-atomic-tall": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{display:inline-block;width:10px;height:50px}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "bottom-atomic-short": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{display:inline-block;width:10px;height:5px}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "bottom-atomic-only": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{display:inline-block;width:10px;height:50px}",
        "<p>xx<b><i></i></b></p>",
    ),
    "bottom-atomic-middle": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{display:inline-block;width:10px;height:50px;vertical-align:middle}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "bottom-in-top": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{vertical-align:top;line-height:60px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-in-bottom": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{vertical-align:bottom;line-height:60px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-br-only": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}"
        "b{vertical-align:bottom;line-height:40px}",
        "<p>xx<b><br>xx</b></p>",
    ),
    "bottom-sub": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{vertical-align:sub}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-super-big": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}b{vertical-align:bottom;}"
        "i{vertical-align:super;line-height:40px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-wraps": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}"
        "b{vertical-align:bottom;line-height:30px}p{width:65px}",
        "<p>xx <b>xx xxx xx</b></p>",
    ),
    "bottom-in-super": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}"
        "i{vertical-align:bottom;line-height:40px}b{vertical-align:super}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-smaller-font": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}"
        "b{vertical-align:bottom;font-size:8px;line-height:8px}",
        "<p>xx<b>xx</b></p>",
    ),
    "bottom-two": (
        "p{line-height:20px}b,i{font-weight:400;font-style:normal}"
        "b{vertical-align:bottom;line-height:30px}i{vertical-align:middle;line-height:50px}",
        "<p>xx<b>x</b><i>x</i></p>",
    ),
    "top-atomic-top-in": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}i{display:inline-block;width:10px;height:50px;vertical-align:top}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "top-atomic-bottom-in": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}i{display:inline-block;width:10px;height:50px;vertical-align:bottom}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "top-atomic-short-top-in": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}i{display:inline-block;width:10px;height:5px;vertical-align:top}"
        "b{line-height:40px}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "top-three": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}i{vertical-align:bottom;line-height:40px}"
        "u{vertical-align:top;line-height:60px}",
        "<p>xx<b>x<i>x<u>x</u></i></b></p>",
    ),
    "top-padded": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}b{padding:4px 2px;border:1px solid blue}i{font-size:20px;line-height:30px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "top-wrap2": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}p{width:75px}b{line-height:30px}i{font-size:20px;line-height:50px}",
        "<p>xx <b>xxx <i>x</i>x xxxx</b></p>",
    ),
    "top-ib-text": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:top}i{display:inline-block;padding:10px 0}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-atomic-top-in": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}i{display:inline-block;width:10px;height:50px;vertical-align:top}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "bottom-atomic-bottom-in": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}i{display:inline-block;width:10px;height:50px;vertical-align:bottom}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "bottom-atomic-short-top-in": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}i{display:inline-block;width:10px;height:5px;vertical-align:top}"
        "b{line-height:40px}",
        "<p>xx<b>x<i></i></b></p>",
    ),
    "bottom-three": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}i{vertical-align:top;line-height:40px}"
        "u{vertical-align:bottom;line-height:60px}",
        "<p>xx<b>x<i>x<u>x</u></i></b></p>",
    ),
    "bottom-padded": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}b{padding:4px 2px;border:1px solid blue}"
        "i{font-size:20px;line-height:30px}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    "bottom-wrap2": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}p{width:75px}b{line-height:30px}i{font-size:20px;line-height:50px}",
        "<p>xx <b>xxx <i>x</i>x xxxx</b></p>",
    ),
    "bottom-ib-text": (
        "p{line-height:20px}b,i,u{font-weight:400;font-style:normal;text-decoration:none}"
        "b{vertical-align:bottom}i{display:inline-block;padding:10px 0}",
        "<p>xx<b>x<i>x</i></b></p>",
    ),
    # `text-indent` in boxes as wide as their content, and after a block.
    "indent-ib": ("b{display:inline-block;text-indent:20px;font-weight:400}", "<p><b>xxxx</b></p>"),
    "indent-ib-words": ("b{display:inline-block;text-indent:20px;font-weight:400}", "<p><b>xx xx</b></p>"),
    "indent-ib-negative": ("b{display:inline-block;text-indent:-15px;font-weight:400}", "<p><b>xx xx</b></p>"),
    "indent-inherit": ("p{text-indent:20px}b{display:inline-block;font-weight:400}", "<p><b>xxxx</b></p>"),
    "indent-inherit-nested": (
        "p{text-indent:20px;float:left}b{display:inline-block;font-weight:400}",
        "<p><b>xxxx</b></p>",
    ),
    "indent-cell": (
        "table{border-spacing:0}td{text-indent:20px}",
        "<table><tbody><tr><td>xx</td><td>xx</td></tr></tbody></table>",
    ),
    "indent-flex-item": (
        "section{display:flex}div{text-indent:20px}",
        "<section><div>xx</div><div>xx</div></section>",
    ),
    "indent-float-mixed": ("div{float:left;text-indent:20px}", "<div>xx<p>xxx</p>xx</div>"),
    "indent-float-block-first": ("div{float:left;text-indent:20px}", "<div><p>xxx</p>xx</div>"),
    "indent-float-float": (
        "div{float:left;text-indent:20px}i{float:left;width:10px;height:10px}",
        "<div><i></i>xx</div>",
    ),
    "indent-min": ("div{width:min-content;text-indent:20px}", "<div>xxx xxxx xx</div>"),
    "indent-min-negative": ("div{width:min-content;text-indent:-20px}", "<div>xxxxx xxxx xx</div>"),
    "indent-percent": ("div{float:left;text-indent:50%}", "<div>xx xx</div>"),
    "text-p-text-indent": ("div{text-indent:20px}", "<div>xx<p>xx</p>xx</div>"),
    "float-text-p-text-indent": (
        "div{text-indent:20px}i{float:left;width:5px;height:5px}",
        "<div><i></i>xx<p>xx</p>xx</div>",
    ),
    "indent-min-hang": ("div{width:min-content;text-indent:-25px}", "<div>x x xxxx xx</div>"),
    "indent-min-nested": (
        "div{width:min-content;text-indent:20px}b{font-weight:400}",
        "<div><b>xx</b><p>xxx</p></div>",
    ),
    "float-nested-inline": ("div{float:left;text-indent:20px}b{font-weight:400}", "<div><b>xx</b><p>xxx</p></div>"),
    "float-inline-between": ("div{float:left}", "<div>xxxx<p>xx</p>xxxx</div>"),
    "indent-cells": (
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}"
        "div{text-indent:20px}",
        "<div><b>xx</b><b>x</b></div>",
    ),
    "indent-cells-text": (
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}"
        "div{text-indent:20px}",
        "<div><b>xx</b>x</div>",
    ),
    "indent-rows": (
        "b{display:table-cell;font-weight:400}u{display:table-row;text-decoration:none}"
        "div{text-indent:20px}",
        "<div><u>xx</u><u><b>x</b>xx</u></div>",
    ),
    "indent-hidden": (
        "section{display:flex}div{text-indent:-9999px;overflow:hidden}",
        "<section><div>xx xx</div><div>xx</div></section>",
    ),
    # Counter styles and numbers, by the width of the marker.
    "cs-alpha-infinite": (
        "@counter-style t{system:alphabetic;symbols:a bb;range:infinite infinite}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-symbolic-infinite": (
        "@counter-style t{system:symbolic;symbols:a bb;range:infinite infinite}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-additive-zero": (
        "@counter-style t{system:additive;additive-symbols:5 aaa,0 bbbb}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-additive-gap": (
        "@counter-style t{system:additive;additive-symbols:3 aaa,2 bb;suffix:''}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-numeric-pad": (
        "@counter-style t{system:numeric;symbols:a b;pad:6 'c';negative:'(' ')'}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-pad-extends": (
        "@counter-style t{system:extends decimal;pad:3 '0'}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-pad-extends-more": (
        "@counter-style t{system:extends decimal-leading-zero;negative:'nnn'}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-prefix-fallback": (
        "@counter-style t{system:fixed;symbols:a;prefix:'pp';suffix:'ss';fallback:lower-roman}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-fixed-neg": (
        "@counter-style t{system:fixed -1;symbols:a bb ccc}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-cyclic-neg": (
        "@counter-style t{system:cyclic;symbols:a bb ccc}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-range-extends": (
        "@counter-style t{system:extends lower-alpha;range:2 3}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-range-two": (
        "@counter-style t{system:extends decimal;range:-1 0, 2 infinite;fallback:upper-roman}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-symbolic-long": (
        "@counter-style t{system:symbolic;symbols:a}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=70><li>x</ol>",
    ),
    "cs-symbolic-longest": (
        "@counter-style t{system:symbolic;symbols:a}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=200><li>x</ol>",
    ),
    "cs-pad-long": (
        "@counter-style t{system:extends decimal;pad:70 'x'}ol{list-style:t inside;white-space:nowrap}",
        "<ol><li>x</ol>",
    ),
    "cs-pad-longest": (
        "@counter-style t{system:extends decimal;pad:200 'x'}ol{list-style:t inside;white-space:nowrap}",
        "<ol><li>x</ol>",
    ),
    "cs-missing-extends": (
        "@counter-style t{system:extends nothing;suffix:'xxxx'}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-self-extends": (
        "@counter-style t{system:extends t;suffix:'xxxx'}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-extends-disc": (
        "@counter-style t{system:extends disc;suffix:'xx'}ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "cs-extends-square-more": (
        "@counter-style t{system:extends upper-roman;suffix:'';prefix:'xx'}"
        "ol{list-style:t inside;white-space:nowrap}",
        "<ol start=-1><li>x<li>x<li>x<li>x</ol>",
    ),
    "num-twice": (
        "ol{list-style:decimal inside}li{counter-increment:list-item 20 list-item 300}",
        "<ol><li>x<li>x</ol>",
    ),
    "num-zero": ("ol{list-style:decimal inside}li{counter-increment:list-item 0}", "<ol><li>x<li>x</ol>"),
    "num-none": ("ol{list-style:decimal inside}li{counter-increment:none}", "<ol start=99><li>x<li>x</ol>"),
    "content-counters": (
        "ol{list-style:decimal inside}li::marker{content:counters(list-item,'.') ' '}",
        "<ol><li>x<ol><li>x<li>x</ol><li>x</ol>",
    ),
    "content-attr": (
        "ol{list-style-position:inside}li::marker{content:attr(title) 'x'}",
        "<ol><li title=abc>x<li>x</ol>",
    ),
    "content-quotes": (
        "ol{list-style-position:inside}li::marker{content:open-quote 'x' close-quote}",
        "<ol><li>x<li>x</ol>",
    ),
    "content-none-type": ("ol{list-style:none inside}li::marker{content:'xx'}", "<ol><li>x</ol>"),
    # Lines of a block around the text's block, of tables, lists and `display: contents`.
    "dec-block-nested": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px}p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-under": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px;text-underline-position:under}"
        "p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-both": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px}"
        "p{font-size:24px;text-decoration-line:underline}",
        "<section><p>xx<b>xx</b></p></section>",
    ),
    "dec-strike-block": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:line-through;font-size:12px}p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-contents": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "a{text-decoration-line:underline;display:contents}",
        "<p>xx<a>xx</a></p>",
    ),
    "dec-li": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "li{text-decoration-line:underline}li::marker{color:transparent}",
        "<ol><li>xx</ol>",
    ),
    "dec-vertical-nested": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "p{writing-mode:vertical-rl;text-decoration-line:underline}b{font-size:12px}",
        "<p>xx<b>xx</b></p>",
    ),
    "dec-block-percent-auto": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px;text-underline-offset:50%;text-underline-position:auto}"
        "p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-inline-auto": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px;text-underline-position:auto}"
        "p{font-size:24px}b{font-size:10px}",
        "<section><p><b>xx</b></p></section>",
    ),
    "dec-block-percent-under": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px;text-underline-offset:50%;text-underline-position:under}"
        "p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-inline-under": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px;text-underline-position:under}"
        "p{font-size:24px}b{font-size:10px}",
        "<section><p><b>xx</b></p></section>",
    ),
    "dec-block-over": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:overline;font-size:12px}p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-small": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:24px}p{font-size:12px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-em": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px;text-decoration-thickness:0.5em}"
        "p{font-size:24px}",
        "<section><p>xx</p></section>",
    ),
    "dec-block-super": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "section{text-decoration-line:underline;font-size:12px}p{font-size:24px}"
        "b{vertical-align:super;font-size:14px}",
        "<section><p>xx<b>xx</b></p></section>",
    ),
    "dec-contents-in": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "p{text-decoration-line:underline}a{display:contents;font-size:10px}",
        "<p>xx<a>xx</a></p>",
    ),
    "dec-li-inside": (
        "main{font:20px/40px DejaVu;width:400px}"
        "*{text-decoration-color:red;text-decoration-skip-ink:none}"
        "b,i,u,a{font-weight:400;font-style:normal;text-decoration-line:none}"
        "li{text-decoration-line:underline;list-style:inside '--'}li::marker{color:transparent}",
        "<ol><li>xx</ol>",
    ),
}
