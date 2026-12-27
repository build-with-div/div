#!/usr/bin/env python3
"""Record editing-host keyboard defaults in pinned Linux Chrome 147 over CDP.

Run under `unshare --user --map-root-user --net`, with loopback up. The only
scripted actions are setup, selection placement and observation; edits are
keyboard, clipboard keyboard shortcuts or CDP composition input.
"""
import argparse
import hashlib
import json
import time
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

# Caret keys, block joins and selections that start or end outside the host,
# in a fixture of their own (`--moves-output`). A case can add options: blocks
# `before` and `after` the host, its `dir` and `style`, more `events`.
MOVES = {}


def move(name, markup, steps, mode='true', **options):
    MOVES[name] = (mode, markup, [['key', step] if isinstance(step, str) else step
                                  for step in steps], {'names': True, **options})


AROUND = {'before': '<h1>Title</h1>', 'after': '<p>After</p>'}
LINES = 'hello<div>hello</div><div><br></div><div>hello</div>'

# The caret by itself, in each kind of line boundary.
move('caret-text', 'one two three', [
    ['select', [0], 13], 'ArrowLeft', 'ArrowRight', 'ArrowRight', 'Home', 'ArrowLeft', 'End',
    'Control+ArrowLeft', 'Control+ArrowLeft', 'Control+ArrowRight', 'ArrowUp', 'ArrowDown',
    'Control+Home', 'Control+End', ['select', [0], 5], 'ArrowUp',
    ['select', [0], 5], 'ArrowDown', ['select', [0], 5], 'Home', ['select', [0], 5], 'End', 'x',
], **AROUND)
move('caret-grapheme', 'Aé👩‍💻B', [
    ['select', [0], 0], 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft'])
move('caret-lines', LINES, [
    ['select', [0], 2], 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp',
    'Home', 'ArrowLeft', 'ArrowRight', 'End', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft',
    'Control+Home', 'Control+End', ['select', [2], 0], 'Home', 'End',
    'Control+ArrowRight', 'Control+ArrowRight', 'Control+ArrowLeft', 'Control+ArrowLeft',
], **AROUND)
move('caret-paragraph-keys', LINES, [
    ['select', [0], 2], 'Control+ArrowDown', 'Control+ArrowDown', 'Control+ArrowDown',
    'Control+ArrowDown', 'Control+ArrowUp', 'Control+ArrowUp', 'Control+ArrowUp',
    'Control+ArrowUp'], **AROUND)
move('caret-page-keys', LINES, [
    ['select', [0], 2], 'PageDown', 'PageUp', 'Shift+PageDown'], **AROUND)
move('caret-breaks', 'hello<br><br>hello<br>', [
    ['select', [0], 5], 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft', 'ArrowDown',
    'ArrowDown', 'End', 'ArrowDown', 'ArrowUp', 'Home', 'Control+End'], **AROUND)
move('caret-inline', '<span>abc</span><b>def</b>', [
    ['select', [0, 0], 2], 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft', 'End', 'Home'])
move('caret-list', '<ul><li>hello</li><li>hello</li></ul>', [
    ['select', [0, 0, 0], 5], 'ArrowRight', 'ArrowLeft', 'ArrowDown', 'Home', 'ArrowUp'])
move('caret-wrap', 'aaa bbb', [
    ['select', [0], 0], 'End', 'ArrowRight', 'ArrowLeft', 'ArrowDown', 'Home', 'ArrowUp',
    'ArrowDown', 'End', 'ArrowLeft', 'End', 'ArrowUp', 'End', ['select', [0], 7], 'ArrowUp',
    ['select', [0], 0], 'Shift+End', ['select', [0], 0], 'End', 'Shift+ArrowRight',
    ['select', [0], 0], 'End', 'Shift+ArrowLeft', ['select', [0], 0], 'End', 'x'],
     style='width:min-content')
move('caret-plaintext', 'ab\nab\n\nab', [
    ['select', [0], 1], 'ArrowDown', 'ArrowDown', 'ArrowDown', 'Home', 'ArrowLeft', 'ArrowLeft',
    'End', 'ArrowUp', 'Control+Home', 'Control+End'], mode='plaintext-only', **AROUND)
move('caret-empty', '', ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End',
                         'Shift+ArrowLeft'], **AROUND)
move('caret-island', 'ab<span contenteditable="false">X</span>cd', [
    ['select', [0], 1], 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft'])
for name, text, direction in [('rtl', 'אבג דהו', 'rtl'), ('latin-in-rtl', 'abc def', 'rtl'),
                              ('hebrew-in-ltr', 'אבג דהו', 'ltr')]:
    move(f'caret-{name}', text, [
        ['select', [0], 1], 'ArrowLeft', 'ArrowRight', 'ArrowRight', ['select', [0], 1],
        'Control+ArrowLeft', 'Control+ArrowRight', 'Home', 'End', ['select', [0], 2],
        'Shift+ArrowLeft', 'ArrowLeft', ['select', [0], 2], 'Shift+ArrowLeft', 'ArrowRight',
    ], dir=direction)

# Shift extends from the caret; without Shift a selection collapses.
move('extend-text', 'one two three', [
    ['select', [0], 7], 'Shift+ArrowLeft', 'Shift+ArrowLeft', 'ArrowLeft', 'Shift+ArrowRight',
    'Shift+ArrowRight', 'ArrowRight', 'Control+Shift+ArrowLeft', 'ArrowRight', 'Shift+Home',
    'ArrowLeft', 'Shift+End', 'Home', 'Shift+End', 'End', 'Control+Shift+Home', 'ArrowRight',
    ['select', [0], 3], 'Shift+ArrowUp', 'ArrowRight', 'Shift+ArrowDown', 'ArrowDown',
    ['select', [0], 0], 'Shift+ArrowLeft', 'Control+Shift+End', 'Backspace',
], events=['selectstart'], **AROUND)
move('extend-lines', LINES, [
    ['select', [0], 2], 'Shift+ArrowDown', 'Shift+ArrowDown', 'Shift+ArrowDown',
    'Shift+ArrowDown', 'Shift+ArrowUp', 'ArrowUp', ['select', [1, 0], 5], 'Shift+ArrowRight',
    'Shift+ArrowRight', 'Shift+ArrowLeft', ['select', [0], 2], 'Shift+ArrowDown', 'ArrowDown',
    ['select', [0], 2], 'Control+Shift+End', ['select', [0], 2], 'Control+Shift+ArrowDown',
], events=['selectstart'], **AROUND)

# A key without Shift, on a selection of several lines in both directions.
for name, ends in [('forward', ([0], 2, [1, 0], 3)), ('backward', ([1, 0], 3, [0], 2))]:
    move(f'collapse-{name}', LINES, [
        step for key in ['ArrowUp', 'ArrowDown', 'Home', 'End', 'Control+ArrowLeft',
                         'Control+ArrowRight', 'Control+Home', 'Control+End', 'Control+ArrowUp',
                         'Control+ArrowDown', 'PageUp', 'PageDown']
        for step in [['select', *ends], key]], **AROUND)

# At the ends of the host, the keys that scroll the page elsewhere.
move('caret-scroll', 'hello', [
    'ArrowUp', 'ArrowDown', 'ArrowDown', 'ArrowRight', 'End', 'Control+End', 'PageDown',
    'PageDown', 'ArrowUp', 'ArrowUp', 'Control+Home', 'PageUp', 'Shift+ArrowUp', 'Shift+PageUp',
], scroll=True, before='<h1>Title</h1>', after='<p style="height:3000px">After</p>')

# A line break that Enter made, and that Backspace or Delete takes away.
for name, markup, path, offset in [
    ('bare', 'abc', [0], 3), ('paragraph', '<p>abc</p>', [0, 0], 3),
    ('middle', 'abcdef', [0], 3), ('start', 'abc', [0], 0)]:
    move(f'join-enter-{name}', markup, [
        ['select', path, offset], 'Enter', 'Backspace', 'x', 'Enter', 'Enter', 'Backspace',
        'Backspace', 'Backspace'])
# A second Enter in a list would leave it: not covered here.
move('join-enter-item', '<ul><li>abc</li></ul>', [
    ['select', [0, 0, 0], 3], 'Enter', 'Backspace', 'x', 'Enter', 'y', 'Backspace', 'Backspace',
    'Backspace'])
move('join-blank-inline', '<b>abc</b><div><b><br></b></div><div><b><br></b></div>', [
    ['select', [2, 0], 0], 'Backspace', 'Backspace', 'x'])
move('join-typed', '', ['a', 'Enter', 'b', 'Enter', 'c', 'Backspace', 'Backspace', 'Backspace',
                        'Backspace', 'Backspace', 'Backspace'])
for name, markup, before, after in [
    ('bare-block', 'abc<div>def</div><div>ghi</div>', ([0], 3), ([1, 0], 0)),
    ('block-bare', '<div>abc</div>def<div>ghi</div>', ([0, 0], 3), ([1], 0)),
    ('block-bare-inline', '<div>abc</div>de<b>f</b>', ([0, 0], 3), ([1], 0)),
    ('bare-empty', 'abc<div><br></div><div>def</div>', ([0], 3), ([1], 0)),
    ('block-empty', '<div>abc</div><div><br></div><div>def</div>', ([0, 0], 3), ([1], 0)),
    ('empty-block', '<div><br></div><div>abc</div>', ([0], 0), ([1, 0], 0)),
    ('empty-empty', '<div><br></div><div><br></div>', ([0], 0), ([1], 0)),
    ('blank-between', 'abc<div><br></div><div><br></div>', ([1], 0), ([2], 0)),
    ('inline-tail', '<div><b>abc</b></div><div><i>def</i>g</div>', ([0, 0, 0], 3), ([1, 0, 0], 0)),
    ('nested-inner', '<div>abc<div>def</div></div><div>ghi</div>', ([0, 0], 3), ([0, 1, 0], 0)),
    ('nested-outer', '<div><div>abc</div>def</div>', ([0, 0, 0], 3), ([0, 1], 0)),
    ('into-list', '<div>abc</div><ul><li>def</li><li>ghi</li></ul>', ([0, 0], 3), ([1, 0, 0], 0)),
    ('from-list', '<ul><li>abc</li><li>def</li></ul><div>ghi</div>', ([0, 1, 0], 3), ([1, 0], 0)),
    ('from-list-bare', '<ul><li>abc</li></ul>def', ([0, 0, 0], 3), ([1], 0)),
    ('from-quote', '<blockquote><p>abc</p></blockquote><p>def</p>', ([0, 0, 0], 3), ([1, 0], 0)),
    ('into-quote', '<p>abc</p><blockquote><p>def</p></blockquote>', ([0, 0], 3), ([1, 0, 0], 0)),
    ('empty-into-list', '<div><br></div><ul><li>def</li></ul>', ([0], 0), ([1, 0, 0], 0)),
    ('list-to-empty', '<ul><li>abc</li></ul><div><br></div>', ([0, 0, 0], 3), ([1], 0)),
]:
    move(f'join-{name}-Backspace', markup, [['select', *after], 'Backspace', 'x', 'Control+z',
                                            'Control+z'])
    move(f'join-{name}-Delete', markup, [['select', *before], 'Delete', 'x'])
for name, markup, ends in [
    ('bare', 'abc<div>def</div><div>ghi</div>', ([0], 1, [1, 0], 2)),
    ('bare-whole', 'abc<div>def</div>', ([0], 0, [1, 0], 3)),
    ('bare-line', 'abc<div>def</div><div>ghi</div>', ([0], 3, [2, 0], 0)),
    ('over-empty', '<div>abc</div><div><br></div><div>def</div>', ([0, 0], 1, [2, 0], 2)),
    ('to-empty', '<div>abc</div><div><br></div><div>def</div>', ([0, 0], 1, [1], 0)),
    ('from-empty', '<div><br></div><div>abc</div>', ([0], 0, [1, 0], 2)),
    ('empties', 'abc<div><br></div><div><br></div>', ([1], 0, [2], 0)),
    ('into-list', '<div>abc</div><ul><li>def</li><li>ghi</li></ul>', ([0, 0], 1, [1, 0, 0], 2)),
    ('from-list', '<ul><li>abc</li><li>def</li></ul><div>ghi</div>', ([0, 0, 0], 1, [1, 0], 2)),
    ('backwards', 'abc<div>def</div>', ([1, 0], 2, [0], 1)),
    ('bare-start', 'abc<div>def</div><div>ghi</div>', ([0], 0, [1, 0], 2)),
    ('bare-start-only', 'abc<div>def</div>', ([0], 0, [1, 0], 2)),
    ('bare-start-far', 'abc<div>def</div><div>ghi</div>', ([0], 0, [2, 0], 2)),
    ('bare-start-line', 'abc<div>def</div><div>ghi</div>', ([0], 0, [1, 0], 3)),
    ('bare-start-boundary', 'abc<div>def</div>', ([0], 0, [1, 0], 0)),
    ('bare-start-item', 'abc<ul><li>def</li><li>ghi</li></ul>', ([0], 0, [1, 0, 0], 2)),
    ('bare-start-class', 'abc<p>def</p>', ([0], 0, [1, 0], 3)),
]:
    move(f'range-{name}-type', markup, [['select', *ends], 'x', 'y', 'Control+z'])
    move(f'range-{name}-Delete', markup, [['select', *ends], 'Delete', 'x'])
# Two kinds of block, to tell which of them a deletion keeps.
MIXED, BLANK = '<p>abc</p><h2>def</h2>', '<p><br></p><h2>def</h2>'
for key in ['Delete', 'x']:
    move(f'mixed-start-{key}', MIXED, [['select', [0, 0], 0, [1, 0], 1], key, 'y'])
    move(f'mixed-all-{key}', MIXED, [['select', [0, 0], 0, [1, 0], 3], key, 'y'])
    move(f'mixed-tail-{key}', MIXED, [['select', [0, 0], 1, [1, 0], 3], key, 'y'])
    move(f'mixed-line-{key}', MIXED, [['select', [0, 0], 0, [1, 0], 0], key, 'y'])
    move(f'mixed-blank-{key}', BLANK, [['select', [0], 0, [1, 0], 1], key, 'y'])
move('mixed-blank-Delete-key', BLANK, [['select', [0], 0], 'Delete'])
move('mixed-blank-Backspace', BLANK, [['select', [1, 0], 0], 'Backspace'])
move('mixed-to-blank-Backspace', '<h2>def</h2><p><br></p>', [['select', [1], 0], 'Backspace'])
move('mixed-bare-blank', 'ab<p><br></p>cd', [['select', [1], 0], 'Backspace', 'Enter', 'Delete'])
move('first-blank-Backspace', '<div><br></div><div>abc</div>', [['select', [0], 0], 'Backspace'])
move('first-item-Backspace', '<ul><li>abc</li><li>def</li></ul>', [['select', [0, 0, 0], 0], 'Backspace'])
move('only-item-Backspace', '<ul><li><br></li></ul>', [['select', [0, 0], 0], 'Backspace', 'x'])
move('middle-item-Backspace', '<ul><li>ab</li><li><br></li><li>cd</li></ul>', [
    ['select', [0, 1], 0], 'Backspace', 'x'])
move('source-lines', '\n  <p>abc</p>\n  <p>def</p>\n', [
    ['select', [3, 0], 0], 'ArrowLeft', 'ArrowRight', 'Backspace', 'Control+a', 'Backspace'])

BLANK_END = '<p>abc</p><h2><br></h2>'
for key in ['Delete', 'x']:
    move(f'mixed-to-blank-all-{key}', BLANK_END, [['select', [0, 0], 0, [1], 0], key, 'y'])
for tag in ['div', 'p', 'div class="x"', 'h1']:
    move(f'single-{tag[:3]}{len(tag)}-Backspace', f'<{tag}>a</{tag.split()[0]}>', [
        ['select', [0, 0], 1], 'Backspace', 'x', 'Control+a', 'Backspace', 'y'])
move('bare-first-emptied', 'a<div>def</div>', [['select', [0], 1], 'Backspace', 'x'])
move('bare-first-selected', 'ab<div>def</div>', [['select', [0], 0, [0], 2], 'Delete', 'x'])
move('bare-between', 'ab<div>cd</div>ef', [['select', [1, 0], 0], 'Backspace', 'x'])
for name, markup in [('block', '<div>abc</div><div>de<br>fg</div>'), ('bare', 'abc<div>de<br>fg</div>')]:
    path = [0, 0] if name == 'block' else [0]
    move(f'break-after-{name}', markup, [['select', [1, 0], 0], 'Backspace', 'x'])
    move(f'break-range-{name}', markup, [['select', path, 1, [1, 2], 1], 'x'])
move('break-before', '<div>abc<br></div><div>def</div>', [['select', [1, 0], 0], 'Backspace', 'x'])
move('rule-bare', 'abc<hr>def', [['select', [2], 0], 'Backspace', 'x'])
move('rule-blocks', '<p>abc</p><hr><p>def</p>', [['select', [2, 0], 0], 'Backspace', 'x'])

# Content that is not text and not editable, with a caret stop on each side.
for name, thing in [('island', '<span contenteditable="false">X</span>'),
                    ('image', '<img width="10" height="10">')]:
    move(f'atom-{name}-keys', f'ab{thing}cd', [
        ['select', [0], 1], 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft'])
    move(f'atom-{name}-Backspace', f'ab{thing}cd', [['select', [2], 0], 'Backspace', 'x', 'Control+z'])
    move(f'atom-{name}-Delete', f'ab{thing}cd', [['select', [0], 2], 'Delete', 'x'])
    move(f'atom-{name}-range', f'ab{thing}cd', [['select', [0], 1, [2], 1], 'x'])
    move(f'atom-{name}-all', f'ab{thing}', ['Control+a', 'Backspace', 'x'], **AROUND)

# From a place that a script can name just behind a rule or a block that can't
# be edited.
ISLAND = '<div contenteditable="false">XY</div>'
for name, markup, place, end in [
        ('island', f'<p>ab</p>{ISLAND}<p>cd</p>', [[], 2], [[2, 0], 1]),
        ('island-bare', f'ab{ISLAND}cd', [[], 2], [[2], 1]),
        ('island-inside', f'<h1>ab{ISLAND}</h1>cd', [[0], 2], [[1], 1]),
        ('rule', '<p>ab</p><hr><p>cd</p>', [[], 2], [[2, 0], 1]),
        ('first', f'{ISLAND}<p>cd</p>', [[], 1], [[1, 0], 1]),
        ('lines', f'{ISLAND}<p>cd</p><p>ef</p>', [[], 1], [[2, 0], 1])]:
    move(f'behind-{name}-range', markup, [['select', *place, *end], 'Delete', 'x'])
    move(f'behind-{name}-typed', markup, [['select', *place, *end], 'x'])
    move(f'behind-{name}-Delete', markup, [['select', *place], 'Delete', 'x'])

# What is beside the tables of a deletion stays, in its order.
CELL, BLANK = '<table><tbody><tr><td>gh</td></tr></tbody></table>', '<td></td>'
move('beside-blank-cell', f'ab{CELL.replace("</tr>", BLANK + "</tr>")}<p>cd</p><p>ef</p>', [
    ['select', [0], 1, [1, 0, 0, 1], 0], 'Delete', 'x'])
move('beside-blank-heading', f'<h1></h1>{CELL}cd', [['select', [0], 0, [2], 1], 'x'])
move('beside-two', f'{CELL}{CELL}cd', [['select', [0, 0, 0, 0, 0], 0, [1, 0, 0, 0, 0], 2], 'Delete', 'x'])
move('beside-only-two', f'{CELL}{CELL}', [
    ['select', [0, 0, 0, 0, 0], 0, [1, 0, 0, 0, 0], 2], 'Delete', 'x'])
move('beside-island', f'ab{CELL}{ISLAND}<p>cd</p>', [
    ['select', [0], 1, [1, 0, 0, 0, 0], 2], 'Delete', 'x'])
move('beside-next-table', f'ab{CELL}<b>cde</b>{CELL}', [
    ['select', [0], 1, [2, 0], 1], 'Delete', 'x'])
# A line break before something that takes no caret.
CHIP = '<span contenteditable="false">XY</span>'
move('chip-break', f'ab{CHIP}', [['select', [0], 2], 'Shift+Enter', 'x'])
move('chip-enter', f'ab{CHIP}', [['select', [0], 2], 'Enter', 'x'])
move('chip-cell', f'<table><tbody><tr><td>ab{CHIP}</td></tr></tbody></table>', [
    ['select', [0, 0, 0, 0, 0], 2], 'Enter', 'x'])
move('paste-before-table', f'<b>ab{CELL}</b>', [
    ['clipboard', 'x\ny\nz'], ['select', [0, 0], 2], 'Control+v'])
move('paste-after-break', '<b>ab<br><br></b>', [
    ['clipboard', 'x\ny\nz'], ['select', [0], 2], 'Control+v'])
move('range-bare-cut', 'abc<div>def</div>', [['select', [0], 1, [1, 0], 2], 'Control+x', 'Control+v'])
move('range-bare-paste', 'abc<div>def</div>', [
    ['select', [0], 0, [1, 0], 2], ['clipboard', 'xy'], 'Control+v'])
move('range-bare-enter', 'abc<div>def</div>', [['select', [0], 1, [1, 0], 2], 'Enter'])

# Ctrl+A in the host, with text around it.
for name, markup in [('text', 'Hello'), ('lines', LINES), ('blocks', '<div>abc</div><p>def</p>'),
                     ('empty', ''), ('blank', '<div><br></div>'), ('blank-end', 'ab<div><br></div>'),
                     ('inline', '<b>abc</b><i>def</i>'), ('list', '<ul><li>ab</li><li>cd</li></ul>')]:
    move(f'all-{name}-type', markup, ['Control+a', 'x', 'y'], events=['selectstart'], **AROUND)
    # Typing after `<b>` was deleted whole continues in bold: not covered here.
    move(f'all-{name}-Backspace', markup,
         ['Control+a', 'Backspace', *([] if name == 'inline' else ['x'])], **AROUND)
move('all-plaintext', 'ab\ncd', ['Control+a', 'x', 'Control+z'], mode='plaintext-only', **AROUND)
move('all-move', 'Hello', ['Control+a', 'ArrowLeft', 'Control+a', 'ArrowRight', 'Control+a',
                           'Shift+ArrowLeft', 'Control+a', 'Control+x'], **AROUND)

# A selection that leaves the host, by the pointer or by a script. The drags
# that stay inside show that the pointer selects at all.
TWO = '<div>hello</div><div>hello</div>'


def drag(name, *points, markup=TWO, **options):
    move(f'drag-{name}', markup, [['select', [0, 0] if markup == TWO else [0], 0],
                                  ['drag', *points], 'x'], **options)


drag('inside-down', 'start', 'other', **AROUND)
drag('inside-up', 'end', 'other', **AROUND)
drag('inside-back', 'start', 'other', 'start', **AROUND)
for end in ['before', 'after']:
    start = 'end' if end == 'before' else 'start'
    drag(end, start, end, **AROUND)
    drag(f'over-{end}', start, 'other', end, **AROUND)
    drag(f'{end}-far-side', start, f'{end}-far', **AROUND)
    drag(f'{end}-and-back', start, end, 'other', **AROUND)
    move(f'script-into-{end}', 'hello', [
        ['select', [0], 2], ['outside', end, 2, True], 'x', 'Backspace', 'ArrowRight'], **AROUND)
    move(f'script-{end}', 'hello', [['select', [0], 2], ['outside', end, 2], 'x'], **AROUND)

for end in ['margin', 'below', 'right', 'above']:
    for name, around in [('alone', {}), ('around', AROUND)]:
        start = 'end' if end == 'above' else 'start'
        drag(f'{end}-{name}', start, 'other', end, **around)

ISLAND = 'ab<span contenteditable="false">XXXXXX</span>cd'
for part in ['island-left', 'island-right']:
    drag(part, 'start', part, markup=ISLAND)
    drag(f'{part}-back', 'end', part, markup=ISLAND)
    move(f'click-{part}', ISLAND, [['select', [0], 0], ['drag', part, part], 'x'])

# A script can put the caret into a `<br>`.
for name, markup, at in [('line', 'ab<br>cd', [1]), ('blank', '<p>ab</p><p><br></p>', [1, 0])]:
    for key in ['x', 'Enter', 'Backspace', 'Delete', 'ArrowRight']:
        move(f'in-break-{name}-{key}', markup, [['select', at, 0], key, 'y', 'Control+z'], **AROUND)

# Table cells: no key joins two of them or takes one away.
TABLE = ('<p>ab</p><table><tbody><tr><td>cd</td><td>ef</td></tr><tr><td>gh</td><td>ij</td></tr>'
         '</tbody></table><p>kl</p>')


def cell(row, column, *inside):
    return [1, 0, row, column, *(inside or [0])]


BLOCK_CELLS = '<table><tbody><tr><td><p>ab</p></td><td><p>cd</p></td></tr></tbody></table>'
MIXED_CELLS = '<table><tbody><tr><td><p>ab</p></td><td>cd</td></tr></tbody></table>'
LONG_CELLS = ('<table><tbody><tr><td><p>ab</p><p>cd</p></td><td><p>ef</p><p>gh</p></td></tr>'
              '</tbody></table>')
SPACED_TABLE = ('<p>ab</p>\n<table>\n<tbody>\n<tr>\n<td>cd</td>\n<td>ef</td>\n</tr>\n<tr>\n'
                '<td>gh</td>\n<td>ij</td>\n</tr>\n</tbody>\n</table>\n<p>kl</p>')


def in_cell(column, *inside):
    return [0, 0, 0, column, *inside]


move('table-keys', TABLE, [['select', [0, 0], 2], 'ArrowRight', 'ArrowRight', 'ArrowRight',
                           'ArrowRight', 'End', 'Home', 'ArrowLeft'], **AROUND)
for name, at in [('cell', cell(0, 1)), ('row', cell(1, 0)), ('first', cell(0, 0)), ('after', [2, 0])]:
    move(f'table-{name}-backspace', TABLE, [['select', at, 0], 'Backspace', 'x', 'Control+z'], **AROUND)
    move(f'table-{name}-word', TABLE, [['select', at, 0], 'Control+Backspace'], **AROUND)
for name, at in [('cell', cell(0, 0)), ('row', cell(0, 1)), ('last', cell(1, 1)), ('before', [0, 0])]:
    move(f'table-{name}-delete', TABLE, [['select', at, 2], 'Delete', 'x', 'Control+z'], **AROUND)
    move(f'table-{name}-word-delete', TABLE, [['select', at, 2], 'Control+Delete'], **AROUND)
move('table-empty-cell', TABLE, [['select', cell(0, 1), 0, cell(0, 1), 2], 'Backspace', 'x'], **AROUND)
move('table-letters', TABLE, [['select', cell(0, 1), 2], 'Backspace', 'Backspace', 'Backspace',
                              'Delete', 'x', 'Control+z'], **AROUND)
for name, ends in {
    'cells': [cell(0, 0), 1, cell(0, 1), 1],
    'whole-cells': [cell(0, 0), 0, cell(0, 1), 2],
    'first-cell-whole': [cell(0, 0), 0, cell(0, 1), 1],
    'last-cell-whole': [cell(0, 0), 1, cell(0, 1), 2],
    'rows': [cell(0, 0), 1, cell(1, 1), 1],
    'row-whole': [cell(0, 0), 0, cell(1, 0), 0],
    'rows-whole': [cell(0, 0), 0, cell(1, 1), 2],
    'into': [[0, 0], 1, cell(0, 0), 1],
    'into-second': [[0, 0], 1, cell(0, 1), 1],
    'into-last': [[0, 0], 1, cell(1, 1), 2],
    'out': [cell(1, 1), 1, [2, 0], 1],
    'out-of-first': [cell(0, 0), 1, [2, 0], 1],
    'out-whole': [cell(0, 0), 0, [2, 0], 1],
    'over': [[0, 0], 1, [2, 0], 1],
}.items():
    move(f'table-{name}-range', TABLE, [['select', *ends], 'Delete', 'x', 'Control+z', 'Control+z'],
         **AROUND)
    move(f'table-{name}-type', TABLE, [['select', *ends], 'x', 'Control+z'], **AROUND)
move('table-cells-cut', TABLE, [['select', cell(0, 0), 1, cell(0, 1), 1], 'Control+x', 'Control+z'],
     **AROUND)
move('table-cells-enter', TABLE, [['select', cell(0, 0), 1, cell(0, 1), 1], 'Enter', 'x'], **AROUND)
move('table-all-type', TABLE, ['Control+a', 'x'], **AROUND)
for name, markup, at in [('blocks', BLOCK_CELLS, [0, 0]), ('mixed', MIXED_CELLS, [0])]:
    first, second = in_cell(0, 0, 0), in_cell(1, *at)
    move(f'cells-{name}-backspace', markup, [['select', second, 0], 'Backspace', 'x', 'Control+z'], **AROUND)
    move(f'cells-{name}-delete', markup, [['select', first, 2], 'Delete', 'x', 'Control+z'], **AROUND)
    move(f'cells-{name}-range', markup, [['select', first, 1, second, 1], 'Delete', 'x', 'Control+z',
                                         'Control+z'], **AROUND)
    move(f'cells-{name}-type', markup, [['select', first, 1, second, 1], 'x', 'Control+z'], **AROUND)
    move(f'cells-{name}-whole', markup, [['select', first, 0, second, 2], 'Delete', 'x', 'Control+z'], **AROUND)
move('cells-long-join', LONG_CELLS, [['select', in_cell(0, 1, 0), 0], 'Backspace', 'x', 'Control+z'], **AROUND)
move('cells-long-join-delete', LONG_CELLS, [['select', in_cell(1, 0, 0), 2], 'Delete', 'x'], **AROUND)
move('cells-long-next', LONG_CELLS, [['select', in_cell(1, 0, 0), 0], 'Backspace'], **AROUND)
for name, ends in {'near': [in_cell(0, 1, 0), 1, in_cell(1, 0, 0), 1],
                   'far': [in_cell(0, 0, 0), 1, in_cell(1, 1, 0), 1],
                   'far-whole': [in_cell(0, 0, 0), 0, in_cell(1, 1, 0), 2],
                   'left': [in_cell(0, 0, 0), 1, in_cell(1, 0, 0), 1],
                   'right': [in_cell(0, 1, 0), 1, in_cell(1, 1, 0), 1]}.items():
    move(f'cells-long-{name}', LONG_CELLS, [['select', *ends], 'Delete', 'x', 'Control+z'], **AROUND)
SPACED = {'backspace': [[2, 1, 1, 3, 0], 0], 'range': [[2, 1, 1, 1, 0], 1, [2, 1, 1, 3, 0], 1],
          'over': [[0, 0], 1, [4, 0], 1], 'rows': [[2, 1, 1, 3, 0], 1, [2, 1, 3, 1, 0], 1]}
for name, ends in SPACED.items():
    move(f'table-spaced-{name}', SPACED_TABLE, [['select', *ends], 'Backspace', 'x', 'Control+z'], **AROUND)
move('table-spaced-keys', SPACED_TABLE, [['select', [2, 1, 1, 1, 0], 1], 'ArrowRight', 'ArrowRight',
                                         'ArrowRight', 'ArrowDown'], **AROUND)
move('table-blank-cell', '<table><tbody><tr><td><br></td><td>ab</td></tr></tbody></table>', [
    ['select', in_cell(0), 0], 'Backspace', 'Delete', 'x', 'Backspace'], **AROUND)
move('table-caption', '<table><caption>ab</caption><tbody><tr><td>cd</td></tr></tbody></table>', [
    ['select', [0, 1, 0, 0, 0], 0], 'Backspace', ['select', [0, 0, 0], 2], 'Delete',
    ['select', [0, 0, 0], 1, [0, 1, 0, 0, 0], 1], 'Delete'], **AROUND)
move('table-in-cell', '<table><tbody><tr><td>ab' + BLOCK_CELLS + 'cd</td></tr></tbody></table>', [
    ['select', in_cell(0, 0), 1, in_cell(0, 2), 1], 'Delete', 'Control+z',
    ['select', in_cell(0, 0), 1, in_cell(0, 1, *in_cell(0, 0, 0)[1:]), 1], 'Delete', 'x',
    'Control+z', 'Control+z'], **AROUND)

ROWS = ('<table><tbody><tr><td>ab</td><td>cd</td></tr><tr><td>ef</td><td>gh</td></tr>'
        '<tr><td>ij</td><td>kl</td></tr></tbody></table>')


def row(number, column):
    return [0, 0, number, column, 0]


for name, ends in {
    'over-row': [row(0, 1), 1, row(2, 0), 1],
    'over-row-from-start': [row(0, 0), 0, row(2, 0), 1],
    'to-row-end': [row(0, 0), 1, row(1, 1), 2],
    'one-row': [row(1, 0), 0, row(1, 1), 2],
    'first-row': [row(0, 0), 0, row(0, 1), 2],
    'to-table-end': [row(0, 1), 1, row(2, 1), 2],
    'last-rows': [row(1, 0), 0, row(2, 1), 2],
    'whole': [row(0, 0), 0, row(2, 1), 2],
}.items():
    move(f'rows-{name}-range', ROWS, [['select', *ends], 'Delete', 'x', 'Control+z'], **AROUND)
    move(f'rows-{name}-type', ROWS, [['select', *ends], 'x'], **AROUND)
move('rows-into-second', '<p>xy</p>' + ROWS, [
    ['select', [0, 0], 1, [1, 0, 1, 0, 0], 1], 'Delete', 'x', 'Control+z'], **AROUND)
move('rows-out-of-second', ROWS + '<p>xy</p>', [
    ['select', row(1, 0), 1, [1, 0], 1], 'Delete', 'x', 'Control+z'], **AROUND)
SMALL = '<table><tbody><tr><td>ab</td><td>cd</td></tr></tbody></table>'
for tag in ['p', 'div']:
    blank = f'<{tag}><br></{tag}>'
    move(f'table-blank-{tag}-after', SMALL + blank, [['select', [1], 0], 'Backspace', 'x'], **AROUND)
    move(f'table-blank-{tag}-before', blank + SMALL, [['select', [0], 0], 'Delete', 'x'], **AROUND)
    move(f'table-last-delete-blank-{tag}', SMALL + blank, [['select', row(0, 1), 2], 'Delete', 'x'], **AROUND)
    move(f'table-first-backspace-blank-{tag}', blank + SMALL, [
        ['select', [1, 0, 0, 0, 0], 0], 'Backspace', 'x'], **AROUND)
    move(f'table-into-blank-{tag}-range', SMALL + blank, [['select', row(0, 1), 1, [1], 0], 'Delete', 'x'], **AROUND)
    move(f'table-{tag}-after-backspace', f'{SMALL}<{tag}>ef</{tag}>', [['select', [1, 0], 0], 'Backspace'], **AROUND)
ONE_CELL = '<table><tbody><tr><td>abcd</td></tr></tbody></table>'
move('table-one-cell-whole', ONE_CELL, [['select', in_cell(0, 0), 0, in_cell(0, 0), 4], 'Delete', 'x'], **AROUND)
for name, at in {'start': 0, 'middle': 2, 'end': 4}.items():
    move(f'table-enter-{name}', ONE_CELL, [['select', in_cell(0, 0), at], 'Enter', 'x', 'Backspace',
                                           'Backspace'], **AROUND)
    move(f'table-paste-{name}', ONE_CELL, [
        ['clipboard', 'x\ny'], ['select', in_cell(0, 0), at], 'Control+v'], **AROUND)
move('table-enter-blank', '<table><tbody><tr><td><br></td></tr></tbody></table>', [
    ['select', in_cell(0), 0], 'Enter', 'x'], **AROUND)
move('table-text-after-backspace', SMALL + 'ef', [['select', [1], 0], 'Backspace', 'x'], **AROUND)
move('table-text-before-delete', 'ef' + SMALL, [['select', [0], 2], 'Delete', 'x'], **AROUND)

# Blocks inside inline elements: what is joined is the line, not the element
# around it.
INLINE = {
    'span': '<span><div>ab</div>cd</span>',
    'styled': '<span style="color:red"><div>ab</div>cd</span>',
    'bold': '<b><p>ab</p>cd</b>',
    'nested': '<b><i><p>ab</p>cd</i></b>',
    'link': '<a href="#"><h2>ab</h2>cd</a>',
}
for name, markup in INLINE.items():
    outer = [0, 0] if name == 'nested' else [0]
    first, second = [*outer, 0, 0], [*outer, 1]
    move(f'inline-{name}-backspace', markup, [['select', second, 0], 'Backspace', 'x', 'Control+z',
                                              'Control+z'], **AROUND)
    move(f'inline-{name}-delete', markup, [['select', first, 2], 'Delete', 'x', 'Control+z'], **AROUND)
    move(f'inline-{name}-range', markup, [['select', first, 1, second, 1], 'x', 'Control+z'], **AROUND)
for name, markup, first, second in [
    ('bold-after', '<div><b>ab<p>cd</p></b></div>', [0, 0, 0], [0, 0, 1, 0]),
    ('bold-out', '<p>ab</p><b>cd<p>ef</p></b>', [0, 0], [1, 0]),
    ('bold-out-more', '<p>ab</p><b>cd<i>gh</i><p>ef</p></b>', [0, 0], [1, 0]),
    ('bold-both', '<b><p>ab</p><p>cd</p></b>', [0, 0, 0], [0, 1, 0]),
    ('span-both', '<span><div>ab</div><div>cd</div></span>', [0, 0, 0], [0, 1, 0]),
    ('span-between', '<span><div>ab</div>cd<div>ef</div></span>', [0, 0, 0], [0, 1]),
    ('span-between-end', '<span><div>ab</div>cd<div>ef</div></span>', [0, 1], [0, 2, 0]),
    ('bold-between-end', '<b><p>ab</p>cd<p>ef</p></b>', [0, 1], [0, 2, 0]),
    ('bold-spaced', '<b><p>ab</p>\n<p>cd</p></b>', [0, 0, 0], [0, 2, 0]),
    ('span-next', '<span><div>ab</div></span><span>cd</span>', [0, 0, 0], [1, 0]),
    ('span-mixed', '<span><div>ab</div>cd<b>ef</b><br>gh</span>', [0, 0, 0], [0, 1]),
]:
    move(f'inline-{name}-backspace', markup, [['select', second, 0], 'Backspace', 'x', 'Control+z'], **AROUND)
    move(f'inline-{name}-delete', markup, [['select', first, 2], 'Delete'], **AROUND)
    move(f'inline-{name}-range', markup, [['select', first, 1, second, 1], 'Delete', 'x', 'Control+z'], **AROUND)
    move(f'inline-{name}-whole', markup, [['select', first, 0, second, 2], 'Delete', 'x', 'Control+z'], **AROUND)

for tag in ['em', 'u', 'strong', 's', 'small', 'sub', 'code', 'mark']:
    move(f'inline-{tag}-around', f'<{tag}><p>ab</p>cd</{tag}>', [['select', [0, 1], 0], 'Backspace'], **AROUND)
for name, markup in {
    'span': '<p>ab</p><p><span>cd</span></p>', 'span-class': '<p>ab</p><p><span class="c">cd</span></p>',
    'span-style': '<p>ab</p><p><span style="color:red">cd</span></p>',
    'span-bold': '<p>ab</p><p><span><b>cd</b>ef</span></p>', 'bold-span': '<p>ab</p><p><b><span>cd</span></b></p>',
    'span-out': '<p>ab</p><span>cd<p>ef</p></span>',
    'span-style-out': '<p>ab</p><span style="color:red">cd<p>ef</p></span>',
    'link-out': '<p>ab</p><a href="#">cd<p>ef</p></a>',
}.items():
    inside = [1, 0, 0] if name in ('span-bold', 'bold-span') else [1, 0]
    inside = [*inside, 0] if '<p><' in markup else inside
    move(f'inline-moved-{name}', markup, [['select', inside, 0], 'Backspace'], **AROUND)

# More of lists, links, headings, inline formatting, images and preserved text.
NESTED = '<ul><li>ab<ul><li>cd</li></ul></li><li>ef</li></ul>'
move('nest-keys', NESTED, [['select', [0, 0, 0], 1], 'ArrowRight', 'ArrowRight', 'ArrowDown', 'ArrowUp',
                           'Home', 'ArrowLeft'], **AROUND)
move('nest-inner', NESTED, [['select', [0, 0, 1, 0, 0], 0], 'Backspace'], **AROUND)
move('nest-outer', NESTED, [['select', [0, 1, 0], 0], 'Backspace', 'x', 'Control+z'], **AROUND)
move('nest-delete', NESTED, [['select', [0, 0, 0], 2], 'Delete'], **AROUND)
ITEMS = '<ol><li>abc</li><li>def</li><li>ghi</li></ol>'
move('items-type', ITEMS, [['select', [0, 0, 0], 1, [0, 2, 0], 1], 'x', 'Control+z'], **AROUND)
move('items-delete', ITEMS, [['select', [0, 0, 0], 1, [0, 1, 0], 1], 'Delete'], **AROUND)
move('items-enter', ITEMS, [['select', [0, 0, 0], 1, [0, 1, 0], 1], 'Enter', 'x'], **AROUND)
LINK = 'ab<a href="#">cd</a>ef'
move('link-keys', LINK, [['select', [0], 1], *['ArrowRight'] * 5], **AROUND)
move('link-type-end', LINK, [['select', [1, 0], 2], 'x'], **AROUND)
move('link-backspace', LINK, [['select', [2], 0], 'Backspace', 'Backspace', 'x'], **AROUND)
HEADING = '<h1>abc</h1><p>def</p>'
move('heading-backspace', HEADING, [['select', [1, 0], 0], 'Backspace', 'x', 'Control+z', 'Control+z',
                                    'Control+y'], **AROUND)
move('heading-delete', HEADING, [['select', [0, 0], 3], 'Delete', 'x'], **AROUND)
move('heading-enter', HEADING, [['select', [0, 0], 3], 'Enter', 'x', 'Backspace', 'Backspace'], **AROUND)
RICH = '<p>ab <b>cd</b></p><p><i>ef</i> gh</p>'
move('rich-backspace', RICH, [['select', [1, 0, 0], 0], 'Backspace', 'x'], **AROUND)
move('rich-range', RICH, [['select', [0, 1, 0], 1, [1, 1], 2], 'x'], **AROUND)
move('rich-range-delete', RICH, [['select', [0, 0], 1, [1, 1], 1], 'Delete', 'x', 'Control+z'], **AROUND)
move('rich-cut', RICH, [['select', [0, 1, 0], 1, [1, 0, 0], 1], 'Control+x', 'Control+z'], **AROUND)
move('rich-words', RICH, [['select', [1, 1], 3], *['Control+ArrowLeft'] * 4, *['Control+ArrowRight'] * 2],
     **AROUND)
move('rich-word-backspace', RICH, [['select', [1, 0, 0], 0], 'Control+Backspace'], **AROUND)
move('rich-word-delete', RICH, [['select', [0, 1, 0], 2], 'Control+Delete'], **AROUND)
PRESERVED = {'style': 'white-space:pre-wrap'}
move('preserved-keys', 'ab\ncd\n\nef', [['select', [0], 1], 'ArrowDown', 'End', 'ArrowRight', 'ArrowRight',
                                        'ArrowUp', 'Home', 'ArrowLeft'], **PRESERVED, **AROUND)
move('preserved-backspace', 'ab\ncd', [['select', [0], 3], 'Backspace', 'x', 'Enter', 'y', 'Backspace',
                                       'Backspace'], **PRESERVED, **AROUND)
move('space-join', '<p>ab </p><p> cd</p>', [['select', [1, 0], 1], 'Backspace', 'x'], **AROUND)
move('space-join-left', '<p>ab </p><p>cd</p>', [['select', [1, 0], 0], 'Backspace'], **AROUND)
move('space-typed-join', 'ab', [['select', [0], 2], ' ', 'Enter', 'c', 'ArrowLeft', 'Backspace', 'x'], **AROUND)
move('column', '<div>abcdef</div><div>a</div><div>abcdef</div>', [
    ['select', [0, 0], 5], 'ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp', 'Shift+ArrowDown',
    'Shift+ArrowDown', 'Backspace'], **AROUND)
move('break-typed', 'ab', [['select', [0], 1], 'Shift+Enter', 'Backspace', 'x', 'Shift+Enter', 'Shift+Enter',
                           'ArrowUp', 'ArrowDown', 'Backspace'], **AROUND)
move('edge-backspace', '<p>ab</p><p>cd</p>', [['select', [0, 0], 0], 'Backspace', 'x'], **AROUND)
move('edge-delete', '<p>ab</p><p>cd</p>', [['select', [1, 0], 2], 'Delete', 'x'], **AROUND)
PICTURE = '<p>ab</p><p><img width="10" height="10"></p><p>cd</p>'
move('picture-keys', PICTURE, [['select', [0, 0], 2], 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowLeft',
                               'ArrowDown'], **AROUND)
move('picture-backspace', PICTURE, [['select', [2, 0], 0], 'Backspace', 'Backspace', 'x'], **AROUND)
move('picture-delete', PICTURE, [['select', [0, 0], 2], 'Delete', 'x'], **AROUND)
CHIP = '<span contenteditable="false">X</span>'
move('chip-end', f'ab{CHIP}', [['select', [0], 2], 'ArrowRight', 'x', 'Backspace', 'Backspace', 'y'], **AROUND)
move('chip-start', f'{CHIP}ab', [['select', [1], 0], 'ArrowLeft', 'x', 'Backspace'], **AROUND)
move('chip-only', CHIP, ['Control+a', 'x'], **AROUND)
move('typed-lines', '', ['a', 'b', 'Enter', 'c', 'd', 'ArrowUp', 'End', 'Enter', 'e', 'Control+a',
                         'Backspace', 'f', 'Control+z', 'Control+z'], **AROUND)

SETUP = r"""(mode, markup, recordCopy, options = {}) => {
  const host = document.createElement('div');
  host.contentEditable = mode;
  host.innerHTML = markup;
  if (options.dir) host.dir = options.dir;
  if (options.style) host.style.cssText = options.style;
  document.body.innerHTML = options.before ?? '';
  document.body.append(host);
  host.insertAdjacentHTML('afterend', options.after ?? '');
  const outside = {before: host.previousElementSibling, after: host.nextElementSibling};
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
    : [node.localName, Array.from(node.childNodes, tree), ...(node.attributes.length
      ? [Object.fromEntries(Array.from(node.attributes, a => [a.name, a.value]))] : [])];
  // The replay compares elements and text, not the attributes of a case.
  const html = () => options.names ? host.innerHTML.replace(/<(\w+)[^>]*>/g, '<$1>') : host.innerHTML;
  window.hostTree = () => Array.from(host.childNodes, tree);
  window.outsideTree = () => Object.fromEntries(Object.entries(outside)
    .filter(([, element]) => element).map(([name, element]) => [name, tree(element)]));
  // `into` starts the selection outside and ends it at its old anchor.
  window.selectOutside = (end, i, into) => {
    const s = getSelection(), node = outside[end].firstChild;
    if (into) s.setBaseAndExtent(node, i, s.anchorNode, s.anchorOffset); else s.extend(node, i);
  };
  window.dragPoints = names => names.map(name => {
    const own = host.getBoundingClientRect();
    if (name === 'start') return [own.left + 1, own.top + 5];
    if (name === 'end') return [own.right - 2, own.bottom - 5];
    // The middle line of the other end of the host.
    if (name === 'other') return names[0] === 'start' ? [own.right - 2, own.bottom - 5]
      : [own.left + 1, own.top + 5];
    // Beside the last line and well below it, where there is no element, then
    // beside the first line and above it.
    if (name === 'margin') return [own.left - 4, own.bottom - 5];
    if (name === 'below') return [own.right - 2, own.bottom + 150];
    if (name === 'right') return [own.right + 4, own.top + 5];
    if (name === 'above') return [own.right - 2, own.top - 4];
    // The left or right part of the noneditable element in the host.
    if (name.startsWith('island')) {
      const island = host.querySelector('[contenteditable=false]').getBoundingClientRect();
      const part = name === 'island-left' ? 0.2 : 0.8;
      return [island.left + island.width * part, island.top + island.height / 2];
    }
    // An element beside the host, or the far side of it.
    const [end, far] = name.split('-');
    const to = outside[end].getBoundingClientRect();
    return [(end === 'before') !== !!far ? to.left + 1 : to.right - 2, to.top + to.height / 2];
  });
  window.snapshot = () => ({...(options.scroll ? {scroll: scrollY} : {}), html: html(), text: host.textContent,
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
                      'compositionupdate', 'compositionend', ...(recordCopy ? ['copy'] : []),
                      ...(options.events ?? [])]) {
    host.addEventListener(type, e => {
      if (type === 'beforeinput' && window.preventInput === e.inputType) e.preventDefault();
      events.push({type, inputType: e.inputType ?? null, data: e.data ?? null,
        clipboard: (e.clipboardData ?? e.dataTransfer)?.getData('text/plain') ?? null,
        composing: e.isComposing ?? false, cancelable: e.cancelable,
        prevented: e.defaultPrevented, html: html(), selection: selection()});
    });
  }
  host.focus();
}"""


def capture(browser, cases):
    result = {}
    for name, (mode, markup, steps, *rest) in cases.items():
        options = rest[0] if rest else {}
        browser.open([], [], False)
        try:
            browser.evaluate(f'({SETUP})(...{json.dumps([mode, markup, name.startswith('clipboard-rich'), options])})')
            initial = browser.evaluate('snapshot()')
            tree = browser.evaluate('hostTree()')
            outside = browser.evaluate('outsideTree()')
            taken = []
            for action in steps:
                kind, *args = action
                if kind == 'select':
                    browser.evaluate(f'selectHost(...{json.dumps(args)})')
                elif kind == 'prevent':
                    browser.evaluate(f'void (window.preventInput = {json.dumps(args[0])})')
                elif kind == 'key':
                    browser.press(args[0])
                elif kind == 'outside':
                    browser.evaluate(f'selectOutside(...{json.dumps(args)})')
                elif kind == 'drag':
                    first, *rest_points = browser.evaluate(f'dragPoints({json.dumps(args)})')
                    browser.held = False
                    for phase, point in [('move', first), ('down', first),
                                         *(('move', point) for point in rest_points),
                                         ('up', rest_points[-1])]:
                        browser.step(['mouse', phase, *point])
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
                if options.get('scroll'):
                    time.sleep(0.6)
                taken.append({'action': action, **browser.evaluate('snapshot()')})
            result[name] = {'mode': mode, 'markup': markup, 'children': tree, 'initial': initial, 'steps': taken}
            if rest:
                result[name] |= {'options': options, 'outside': outside}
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
    parser.add_argument('--moves-output', type=Path)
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
            cases = MOVES if args.moves_output else CASES
            first, second = capture(browser, cases), capture(browser, cases)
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
    if args.moves_output:
        lines = ',\n'.join(f'{json.dumps(name)}: {json.dumps(case, ensure_ascii=False, separators=(",", ":"))}'
                           for name, case in first.items())
        header = json.dumps({'chromium': VERSION, 'chrome_sha256': digest})[:-1]
        args.moves_output.write_text(f'{header}, "cases": {{\n{lines}\n}}}}\n', encoding='utf-8')
        return
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps({'chromium': VERSION, 'chrome_sha256': digest, 'cases': first},
                                      ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()
