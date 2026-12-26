#!/usr/bin/env python3
"""Record editing-host keyboard defaults in pinned Linux Chrome 147 over CDP.

Run under `unshare --user --map-root-user --net`, with loopback up. The only
scripted actions are setup, selection placement and observation; edits are
keyboard, clipboard keyboard shortcuts or CDP composition input.
"""
import argparse
import hashlib
import json
from pathlib import Path

from capture_touch_and_caret_oracle import Browser, VERSION

OUTPUT = (Path(__file__).resolve().parents[2]
          / 'tests/fidelity/fixtures/editing-host-keys-v1/chromium-linux.json')
CASES = {
    'characters': ('true', 'Aé👩‍💻B', [
        ['select', [0], 7], ['key', 'Backspace'], ['key', 'Delete'],
        ['prevent', 'deleteContentBackward'], ['key', 'Backspace'], ['prevent', None],
        ['key', 'Backspace'], ['key', 'Backspace'], ['key', 'Backspace'], ['key', 'Delete'],
    ]),
    'words': ('true', 'one two, three', [
        ['select', [0], 7], ['key', 'Control+Backspace'], ['key', 'Control+Delete'],
        ['key', 'Control+Delete'], ['key', 'Control+Backspace'],
    ]),
    'spans-backward': ('true', '<span>abc</span><b>def</b>', [
        ['select', [1, 0], 0], ['key', 'Backspace'], ['key', 'Control+Backspace'],
    ]),
    'spans-forward': ('true', '<span>abc</span><b>def</b>', [
        ['select', [0, 0], 3], ['key', 'Delete'], ['key', 'Control+Delete'],
    ]),
    'blocks': ('true', '<div>abc</div><div>def</div>', [
        ['select', [1, 0], 0], ['key', 'Backspace'], ['key', 'Control+Delete'],
    ]),
    'word-across-inline': ('true', '<span>ab</span><b>cd ef</b>', [
        ['select', [1, 0], 2], ['key', 'Control+Backspace'],
    ]),
    'word-across-block': ('true', '<div>abc</div><div>def</div>', [
        ['select', [0, 0], 3], ['key', 'Control+Delete'],
    ]),
    'plaintext-deletion': ('plaintext-only', 'one two xyz', [
        ['select', [0], 7], ['key', 'Control+Backspace'], ['key', 'Delete'],
        ['select', [0], 0, [0], 4], ['key', 'Backspace'], ['key', 'Control+Delete'],
    ]),
    'replace-selection': ('true', '<span>abc</span><i>mid</i><b>def</b>', [
        ['select', [1, 0], 2, [0, 0], 1], ['prevent', 'insertText'], ['key', 'x'],
        ['prevent', None], ['key', 'x'],
    ]),
    'delete-selection': ('true', '<div>abc</div><div>mid</div><div>def</div>', [
        ['select', [0, 0], 1, [2, 0], 2], ['key', 'Delete'],
    ]),
    'linebreak': ('true', 'abc<br>def', [
        ['select', [2], 0], ['key', 'Backspace'], ['key', 'Shift+Enter'], ['key', 'Enter'],
    ]),
    'list': ('true', '<ul><li>abc</li><li>def</li></ul>', [
        ['select', [0, 1, 0], 0], ['key', 'Backspace'], ['key', 'Enter'],
    ]),
    'empty': ('true', '', [['key', 'Backspace'], ['key', 'Enter'], ['key', 'Shift+Enter']]),
    'trailing-space': ('true', 'one two&nbsp;', [
        ['select', [0], 8], ['key', 'Control+Backspace'], ['key', 'Enter'], ['key', ' '],
    ]),
    'clipboard': ('plaintext-only', 'abc def', [
        ['select', [0], 0, [0], 3], ['key', 'Control+x'], ['key', 'Control+v'],
        ['clipboard', 'a\nb'], ['key', 'Control+v'], ['key', 'Enter'], ['key', 'Shift+Enter'],
    ]),
    'history': ('true', 'abc', [
        ['select', [0], 3], ['key', 'x'], ['key', 'y'], ['key', 'Backspace'],
        ['key', 'Control+z'], ['key', 'Control+Shift+z'],
    ]),
    'ime': ('true', 'abc', [
        ['select', [0], 1, [0], 2], ['compose', 'n'], ['compose', 'に'], ['commit', '日本'],
    ]),
}
# Keep the original sequences intact. Probe splits at the start, middle and
# end independently so that each begins with the same authored tree.
for name, mode, markup, path, offsets in [
    ('text', 'true', 'abc', [0], [0, 1, 3]),
    ('inline', 'true', '<span><b>abc</b></span><i>def</i>', [0, 0, 0], [0, 1, 3]),
    ('block', 'true', '<div>abc</div><div>def</div>', [0, 0], [0, 1, 3]),
    ('item', 'true', '<ul><li>abc</li><li>def</li></ul>', [0, 0, 0], [0, 1, 3]),
    ('break', 'true', 'abc<br>def', [0], [3]),
    ('plain', 'plaintext-only', 'abc', [0], [0, 1, 3]),
    ('empty-plain', 'plaintext-only', '', [], [0]),
    ('empty-rich', 'true', '', [], [0]),
    ('space', 'true', 'ab cd', [0], [2, 3]),
]:
    for offset in offsets:
        for key in ['Enter', 'Shift+Enter']:
            CASES[f'enter-{name}-{offset}-{key}'] = (mode, markup, [
                ['select', path, offset], ['key', key],
            ])
CASES['enter-prevented'] = ('true', '<span>abc</span><b>def</b>', [
    ['select', [0, 0], 1, [1, 0], 2],
    ['prevent', 'insertParagraph'], ['key', 'Enter'],
    ['prevent', 'insertLineBreak'], ['key', 'Shift+Enter'],
    ['prevent', None], ['key', 'Enter'],
])

CASES['clipboard-rich'] = ('true', 'abc def', [
    ['select', [0], 0, [0], 3], ['key', 'Control+c'],
    ['prevent', 'deleteByCut'], ['key', 'Control+x'], ['prevent', None],
    ['key', 'Control+x'], ['key', 'Control+v'],
    ['clipboard', 'x\ny\n\nz'], ['prevent', 'insertFromPaste'], ['key', 'Control+v'],
    ['prevent', None], ['key', 'Control+v'],
])
CASES['clipboard-rich-copy'] = ('true', 'abcd', [
    ['select', [0], 1, [0], 3], ['key', 'Control+c'],
    ['select', [0], 4], ['key', 'Control+v'],
])
CASES['clipboard-rich-block'] = ('true', '<div><b>abc</b></div>', [
    ['select', [0, 0, 0], 3], ['clipboard', 'x\ny\n'], ['key', 'Control+v'],
])
CASES['clipboard-rich-empty'] = ('true', '', [
    ['clipboard', 'x\ny'], ['key', 'Control+v'],
])

for position in [0, 1, 3]:
    for name, pasted in [('pair', 'x\ny'), ('trailing', 'x\n'), ('leading', '\nx')]:
        CASES[f'clipboard-rich-{position}-{name}'] = ('true', 'abc', [
            ['select', [0], position], ['clipboard', pasted], ['key', 'Control+v'],
        ])

CASES['history-typing'] = ('true', 'abc', [
    ['select', [0], 3], ['key', 'x'], ['key', 'y'],
    ['prevent', 'historyUndo'], ['key', 'Control+z'], ['prevent', None],
    ['key', 'Control+z'], ['key', 'Control+Shift+z'],
    ['select', [0], 0], ['key', 'w'], ['key', 'Control+z'], ['key', 'Control+z'],
])
CASES['history-structure'] = ('true', '<span>abc</span><b>def</b>', [
    ['select', [0, 0], 1, [1, 0], 2], ['key', 'Enter'],
    ['key', 'Control+z'], ['key', 'Control+Shift+z'],
])
CASES['history-programmatic'] = ('true', '<span>abc</span><b>def</b>', [
    ['set-text', [1, 0], 'script'], ['key', 'Control+z'],
    ['select', [0, 0], 3], ['key', 'x'], ['set-text', [1, 0], 'changed'],
    ['key', 'Control+z'], ['key', 'Control+Shift+z'],
])
CASES['history-programmatic-same-text'] = ('true', 'abc', [
    ['select', [0], 3], ['key', 'x'], ['set-text', [0], 'abcx!'],
    ['key', 'Control+z'], ['key', 'Control+Shift+z'],
])

CASES['ime-empty-commit'] = ('true', 'abc', [
    ['select', [0], 1, [0], 2], ['compose', 'n'], ['empty-composition'],
])
CASES['ime-empty-commit-caret'] = ('plaintext-only', 'abc', [
    ['select', [0], 1], ['compose', 'n'], ['empty-composition'],
])
CASES['ime-history'] = ('true', 'abcdef', [
    ['select', [0], 1, [0], 4], ['compose', 'xy'], ['commit', 'Z'],
    ['key', 'Control+z'], ['key', 'Control+Shift+z'],
])
CASES['ime-inline'] = ('true', '<span>abc</span><b>def</b>', [
    ['select', [0, 0], 1, [1, 0], 2], ['prevent', 'insertCompositionText'],
    ['compose', 'n'], ['compose', 'に'], ['commit', '日本'], ['key', 'Control+z'],
])

SETUP = r"""(mode, markup, recordCopy) => {
  const host = document.createElement('div');
  host.contentEditable = mode;
  host.innerHTML = markup;
  document.body.replaceChildren(host);
  const events = [];
  const path = node => node === host ? [] : node?.parentNode && host.contains(node)
    ? [...path(node.parentNode), Array.from(node.parentNode.childNodes).indexOf(node)] : null;
  const selection = () => {
    const s = getSelection();
    return [[path(s.anchorNode), s.anchorOffset], [path(s.focusNode), s.focusOffset]];
  };
  window.selectHost = (a, i, f = a, j = i) => {
    const node = path => path.reduce((parent, child) => parent.childNodes[child], host);
    getSelection().setBaseAndExtent(node(a), i, node(f), j);
  };
  const tree = node => node.nodeType === Node.TEXT_NODE ? node.data
    : [node.localName, Array.from(node.childNodes, tree)];
  window.hostTree = () => Array.from(host.childNodes, tree);
  window.snapshot = () => ({html: host.innerHTML, text: host.textContent,
    rendered: host.innerText, selection: selection(), events: events.splice(0)});
  window.setHostText = (path, text) => {
    path.reduce((parent, child) => parent.childNodes[child], host).data = text;
  };
  window.seedClipboard = text => {
    const box = document.createElement('textarea');
    box.value = text;
    document.body.append(box);
    const s = getSelection();
    const ends = [s.anchorNode, s.anchorOffset, s.focusNode, s.focusOffset];
    box.focus(); box.select();
    window.restoreHost = () => { box.remove(); host.focus(); s.setBaseAndExtent(...ends); };
  };
  for (const type of ['beforeinput', 'input', 'paste', 'cut', 'compositionstart',
                      'compositionupdate', 'compositionend', ...(recordCopy ? ['copy'] : [])]) {
    host.addEventListener(type, e => {
      if (type === 'beforeinput' && window.preventInput === e.inputType) e.preventDefault();
      events.push({type, inputType: e.inputType ?? null, data: e.data ?? null,
        clipboard: (e.clipboardData ?? e.dataTransfer)?.getData('text/plain') ?? null,
        composing: e.isComposing ?? false, cancelable: e.cancelable,
        prevented: e.defaultPrevented, html: host.innerHTML, selection: selection()});
    });
  }
  host.focus();
}"""


def capture(browser):
    result = {}
    for name, (mode, markup, steps) in CASES.items():
        browser.open([], [], False)
        try:
            browser.evaluate(f'({SETUP})(...{json.dumps([mode, markup, name.startswith('clipboard-rich')])})')
            initial = browser.evaluate('snapshot()')
            tree = browser.evaluate('hostTree()')
            taken = []
            for action in steps:
                kind, *args = action
                if kind == 'select':
                    browser.evaluate(f'selectHost(...{json.dumps(args)})')
                elif kind == 'prevent':
                    browser.evaluate(f'void (window.preventInput = {json.dumps(args[0])})')
                elif kind == 'key':
                    browser.press(args[0])
                elif kind == 'set-text':
                    browser.evaluate(f'setHostText(...{json.dumps(args)})')
                elif kind == 'clipboard':
                    browser.evaluate(f'seedClipboard({json.dumps(args[0])})')
                    browser.press('Control+c')
                    browser.evaluate('restoreHost()')
                elif kind == 'compose':
                    text = args[0]
                    end = len(text.encode('utf-16-le')) // 2
                    browser.call('Input.imeSetComposition', {
                        'text': text, 'selectionStart': end, 'selectionEnd': end,
                    })
                elif kind == 'empty-composition':
                    browser.call('Input.imeSetComposition', {
                        'text': '', 'selectionStart': 0, 'selectionEnd': 0,
                    })
                elif kind == 'commit':
                    browser.call('Input.insertText', {'text': args[0]})
                taken.append({'action': action, **browser.evaluate('snapshot()')})
            result[name] = {'mode': mode, 'markup': markup, 'children': tree, 'initial': initial, 'steps': taken}
        finally:
            browser.shut()
    return result


CARET_STYLE = 'margin:0;padding:4px 6px;background:white;font:20px/32px Ahem;color:black'
CARET_HOST_STYLE = 'outline:none;caret-color:red'
CARET_CASES = {
    'text': ('true', 'ab', [0], 1, None),
    'inline': ('true', '<span>ab</span>', [0, 0], 2, None),
    'empty-block': ('true', '<div><br></div>', [0], 0, None),
    'after-break': ('true', 'ab', [0], 2, 'Shift+Enter'),
    'plaintext': ('plaintext-only', 'ab', [0], 1, 'Enter'),
}
CARET_WIDTH = 112
CARET_HEIGHT = 80


def capture_carets(browser, font):
    import base64
    import io
    from itertools import groupby
    from PIL import Image

    output = {}
    for name, (mode, markup, path, offset, key) in CARET_CASES.items():
        browser.open([], [], False)
        try:
            browser.evaluate(f'({SETUP})(...{json.dumps([mode, markup, False])})')
            browser.evaluate(f'''(async () => {{
                if (!CSS.supports('caret-animation', 'manual')) throw Error('no static caret');
                const font = new FontFace('Ahem', 'url(data:font/ttf;base64,{font})');
                document.fonts.add(await font.load());
                document.body.style.cssText = {json.dumps(CARET_STYLE)};
                document.body.firstChild.style.cssText =
                    {json.dumps(CARET_HOST_STYLE + ';caret-animation:manual')};
                selectHost({json.dumps(path)}, {offset});
            }})()''')
            children = browser.evaluate('hostTree()')
            whitespace = browser.evaluate('getComputedStyle(document.body.firstChild).whiteSpace')
            if key is not None:
                browser.press(key)

            def screenshot():
                browser.evaluate('new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))')
                result = browser.call('Page.captureScreenshot', {'format': 'png', 'fromSurface': True,
                    'clip': {'x': 0, 'y': 0, 'width': CARET_WIDTH, 'height': CARET_HEIGHT, 'scale': 1}})
                data = Image.open(io.BytesIO(base64.b64decode(result['data']))).convert('RGB')
                return list(data.getdata())

            visible = screenshot()
            browser.evaluate("document.body.firstChild.style.caretColor = 'transparent'")
            hidden = screenshot()
            columns = {index % CARET_WIDTH for index, color in enumerate(visible) if color == (255, 0, 0)}
            rows = {index // CARET_WIDTH for index, color in enumerate(visible) if color == (255, 0, 0)}
            if not columns or not rows or any((a == (255, 0, 0)) != (a != b) for a, b in zip(visible, hidden)):
                raise RuntimeError(f'{name}: screenshot difference is not an isolated caret')
            output[name] = {
                'mode': mode, 'markup': markup, 'select': [path, offset], 'key': key,
                'children': children, 'whiteSpace': whitespace, 'tree': browser.evaluate('hostTree()'), 'selection': browser.evaluate('snapshot().selection'),
                'caret': [min(columns), min(rows), max(columns) + 1, max(rows) + 1],
                'visible': [[sum(1 for _ in run), bytes(color).hex()] for color, run in groupby(visible)],
                'hidden': [[sum(1 for _ in run), bytes(color).hex()] for color, run in groupby(hidden)],
            }
        finally:
            browser.shut()
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--chrome', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=OUTPUT)
    parser.add_argument('--caret-output', type=Path)
    args = parser.parse_args()
    digest = hashlib.sha256(args.chrome.read_bytes()).hexdigest()
    browser = Browser(str(args.chrome), 1)
    try:
        product = browser.call('Browser.getVersion')['product']
        if product != f'Chrome/{VERSION}':
            raise SystemExit(f'expected Chrome/{VERSION}, found {product}')
        if args.caret_output:
            import base64
            font = (OUTPUT.parents[4] / 'crates/div-text/fonts/Ahem.ttf').read_bytes()
            encoded = base64.b64encode(font).decode('ascii')
            first, second = capture_carets(browser, encoded), capture_carets(browser, encoded)
        else:
            first, second = capture(browser), capture(browser)
    finally:
        browser.close()
    if first != second:
        raise SystemExit(f'unstable cases: {[name for name in first if first[name] != second[name]]}')
    if args.caret_output:
        fixture = {'chromium': VERSION, 'chrome_sha256': digest,
                   'font_sha256': hashlib.sha256(font).hexdigest(),
                   'style': CARET_STYLE, 'host_style': CARET_HOST_STYLE,
                   'width': CARET_WIDTH, 'height': CARET_HEIGHT, 'cases': first}
        args.caret_output.write_text(json.dumps(fixture, separators=(',', ':')) + '\n', encoding='utf-8')
        return
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps({'chromium': VERSION, 'chrome_sha256': digest, 'cases': first},
                                      ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
