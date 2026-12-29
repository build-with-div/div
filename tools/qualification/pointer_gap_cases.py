"""Additional trusted mouse inputs for capture_scroll_bar_oracle.py --pointer-gaps."""

import json


def write_record(path, record):
    """Keep every value from the two matching captures in compact JSON."""
    data = json.dumps(record, ensure_ascii=False, separators=(",", ":")) + "\n"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data.encode("utf-8"))
    return path.stat().st_size


def middle_pan(thumb, track):
    """Probe the scale dependence of middle drags, and the next hover."""
    result = {}
    for name, start, moves, before in [
        ("thumb", thumb, [(227, y) for y in (61, 65, 70, 75, 80, 90, 100, 120)], []),
        ("across", (60, 227), [(80, 227), (120, 227)], []),
        ("track", track, [(227, 200), (227, 300)], []),
        ("offset", (227, 120), [(227, 140), (227, 100)], [("do", "scroll-300")]),
        ("outside", thumb, [(100, 80), (100, 140), (300, 140)], []),
        ("sideways", thumb, [(300, 60)], []),
    ]:
        steps = before + [("move", *start), ("down", *start, 4)]
        steps.extend(("move", *point) for point in moves)
        steps.extend([("up", *moves[-1], 4), ("move", 100, 90)])
        result[name] = ("box", steps)
    return result


def cases(div, box, drag, thumb, track, arrow):
    handle = "position:absolute;width:32px;height:64px;top:44px;"
    words = div("in", "width:800px;height:800px;font:16px/20px monospace;white-space:pre",
                "\n".join(f"row {i:02} with words" for i in range(40)))
    pages = {
        "beside": [box(), div("handle", handle + "left:240px")],
        "over": [box(), div("handle", handle + "left:196px")],
        "over-text": [box("", words), div("handle", handle + "left:80px")],
        "none": [box("user-select:none", words)],
        "text": [box("", words)],
    }
    scenarios = {
        "empty-beside": ("beside", drag((250, 60), (270, 80))),
        "empty-over": ("over", drag((212, 60), (260, 80))),
        "empty-over-text": ("over-text", drag((90, 60), (260, 80))),
        "empty-inside": ("box", drag((100, 100), (260, 80))),
        "beside-all": ("box", drag((260, 60), (280, 80))),
        "inert": ("inert", drag(thumb, (227, 80))),
        "through": ("no-pointer-events", drag(thumb, (227, 80))),
        "user-select-none": ("none", drag((40, 50), (40, 260))),
        "text-outside": ("text", drag((40, 50), (70, 90), (70, 260))),
        "text-beside-line": ("text", drag((200, 50), (200, 260))),
    }
    for name, start, end in [
        ("thumb", thumb, (227, 80)),
        ("track", track, (227, 160)),
        ("arrow", arrow, arrow),
        ("across", (180, 227), (160, 227)),
        ("off-bar", thumb, (100, 80)),
    ]:
        steps = [("move", *start), ("down", *start, 4)]
        if start != end:
            steps.append(("move", *end))
        steps.append(("up", *end, 4))
        scenarios[f"middle-{name}"] = ("box", steps)
    return pages, scenarios


# Include the caret even when String(getSelection()) is empty. These pages
# have a single text child per element.
SELECTION = """
(() => {
  const s = getSelection();
  const point = (n, offset) => !n ? null :
    [n.nodeType === Node.TEXT_NODE ? name(n.parentElement) + '/0' : name(n), offset];
  return {type: s.type, anchor: point(s.anchorNode, s.anchorOffset),
    focus: point(s.focusNode, s.focusOffset)};
})()
"""
