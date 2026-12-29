#!/usr/bin/env python3
"""Capture formatted text on pinned Chromium 147's clipboard.

- `parse`: what the HTML parser makes of a fragment inside `body`.
- `copy`: the `text/html` and `text/plain` that Ctrl+C gives for a selection.
- `events`: which `copy`, `cut` and `paste` events the keys send where, what
  their `clipboardData` holds, and what the clipboard holds afterwards.
- `paste`: what an editing host holds after `text/html` and `text/plain` are
  pasted, and the events it saw.
- `drop`: the same for a drop from outside the page.

Run it under `unshare --user --map-root-user --net`, with loopback up. Every
part runs twice and must match. `crates/divui/tests/rich_clipboard_oracle.rs`
and `crates/div-engine/tests/html_fragment_oracle.rs` read the results.
"""
import argparse
import hashlib
import json
from pathlib import Path

from capture_touch_and_caret_oracle import Browser, VERSION

OUTPUT = (Path(__file__).resolve().parents[2]
          / 'tests/fidelity/fixtures/rich-clipboard-v1')

PARSE = [
    'a<b>b</b>c', '<p>a<p>b', '<p>a<div>b</div>c', '<b><p>a</b>b</p>c', '<b>a<i>b</b>c</i>d',
    '<a href=x>a<a href=y>b</a>c', '<a>a<div>b<a>c</a>d</div>', '<b><b><b><b>x</b></b></b></b>y',
    '<p><b><b><b><b><p>x', '<b>1<p>2<i>3</p>4</b>5</i>', '<ul><li>a<li>b<ul><li>c</ul><li>d</ul>e',
    '<li>a<li>b', '<dl><dt>a<dd>b<dt>c</dl>', '<table><tr><td>a<td>b<tr><td>c</table>',
    '<table>x<tr><td>a</table>y', '<table><b>x<tr><td>a</b>b</table>c',
    '<table><td>a<table><td>b</table>c</table>', '<tr><td>a</td></tr>b', '<td>a</td><td>b</td>',
    '<table><caption>a<tr><td>b</table>', '<table><colgroup><col><col><tr><td>a</table>',
    '<table><tbody><tr><td>a</tbody><tfoot><tr><td>b</table>',
    '<table><tr><td><p>a</table>b', '<table><a href=x>a<tr><td>b</a>c</table>d',
    '<h1>a<h2>b</h1>c', '<h1>a<p>b</h1>c', '<button>a<button>b</button>c', '<nobr>a<nobr>b</nobr>c',
    '<select><option>a<option>b<optgroup label=x><option>c</select>d', '<ruby>a<rt>b<rt>c</ruby>',
    '<ruby>a<rp>(<rt>b<rp>)</ruby>', '<pre>\n\na</pre>', '<textarea>\n<b>a</b></textarea>b',
    '<script>a<b></script>c', '<style>a<b></style>c', '<title>a<b></title>c', '<!-- a -->b<!-->c',
    '<!DOCTYPE html><html><head><title>x</title></head><body class=y><p>a</p></body></html>',
    '<html><body>\r\n<!--StartFragment--><p>a</p><!--EndFragment-->\r\n</body></html>',
    'a</p>b', 'a</br>b', 'a</div>b</span>c', '<div>a</span>b</div>c', '<span><div>a</span>b</div>c',
    '<img src=a>b<br/>c<hr>d', '<image src=a>', '<p>a<hr>b', '<p>a<table><tr><td>b</table>c',
    '<svg><path d="M0"/><title>a</title></svg>b', '<svg><p>a</p></svg>b', '<math><mi>a</mi></math>b',
    '&amp;&lt;&gt;&quot;&apos;&nbsp;&copy;&copy &notit; &notin; &hellip;&mdash;&#8217;&#x41;&#128;&#0;',
    '<p title="a&ampb&amp=c&copy=d&copy;">&ampx &am;', '<P CLASS=A ID="b" id=c data-X=\'1"2\'>a</P>',
    '<p a b=>c</p>', '<p a/b="1"c>d</p>', '<a<b>c</a<b>', '<1>a', '< b>a', '</>a', '</ b>a', '<?x y?>a', '<!x>a',
    '<p\tx="1"\ny>a', 'a\r\nb\rc', '<o:p>a</o:p>b', '<my-tag>a<p>b</my-tag>c', '<center>a<p>b</center>c',
    '<form>a<form>b</form>c</form>d', '<b><div>a</div></b>b', '<i><ul><li>a</i>b</ul>c',
    '<font color=red>a<p>b</font>c', '<p><font><b><i>a</p>b', '<b>a<table><tr><td>b</table>c</b>d',
    '<div><b>a</div>b', '<em><p>a</p><p>b</p></em>c', '<a>b<table><tr><td><a>c</table>d',
    '<template><p>a</template>b', '<iframe><b>a</b></iframe>b', '<noscript><b>a</b></noscript>b',
    '<xmp><b>a</b></xmp>b', '<plaintext><b>a</b>', '<object><b>a</object>b', '<marquee><b>a</marquee>b',
    '<b id=1>a<b id=1>b<b id=1>c<b id=1>d</b></b></b></b>', '<table><tr><td><b>a<tr><td>b</table>c',
    '<table><input type=hidden><input><tr><td>a</table>', '<div>a<!-- x', '<div title="a', '<p>a<', 'a&',
    '<ul><li><p>a<li><b>b</ul>c', '<dd>a<div><dd>b', '<li>a<div><li>b', '<details><summary>a<p>b</details>c',
]

STYLE = ('body{margin:0;font:16px/20px sans-serif}#side{color:rgb(200,0,0);background:rgb(240,240,0);'
         'text-transform:uppercase;letter-spacing:1px}.big{font-size:24px;font-weight:700}')
# Each: the markup in `body`, then the selection's ends as paths from `body`.
COPY = {
    'words': ('<p>one two three</p>', [0, 0], 4, [0, 0], 7),
    'escapes': ('<p>a &lt;b&gt; &amp; "c"&nbsp;d</p>', [0, 0], 0, [0, 0], 13),
    'bold-part': ('<p>one <b>two</b> three</p>', [0, 1, 0], 1, [0, 1, 0], 3),
    'across-bold': ('<p>one <b>two</b> three</p>', [0, 0], 2, [0, 2], 3),
    'into-bold': ('<p>one <b>two</b> three</p>', [0, 0], 2, [0, 1, 0], 2),
    'nested': ('<p>one <b>two <i>x</i></b> three</p>', [0, 1, 1, 0], 0, [0, 1, 1, 0], 1),
    'link-part': ('<p>go <a href="https://example.com/a" title="t">to here</a> now</p>', [0, 1, 0], 3, [0, 1, 0], 7),
    'link-in': ('<p>go <a href="https://example.com/a">to here</a> now</p>', [0, 0], 0, [0, 2], 4),
    'whole-paragraph': ('<p>one</p><p>two</p>', [0, 0], 0, [0, 0], 3),
    'two-paragraphs': ('<p>one</p><p>two</p>', [0, 0], 1, [1, 0], 2),
    'paragraph-end': ('<p>one</p><p>two</p>', [0, 0], 1, [1, 0], 0),
    'three-paragraphs': ('<p>one</p><p id="m" class="big">two</p><p>three</p>', [0, 0], 1, [2, 0], 2),
    'heading': ('<h2>one two</h2><p>x</p>', [0, 0], 0, [0, 0], 3),
    'heading-paragraph': ('<h2>one two</h2><p>xyz</p>', [0, 0], 4, [1, 0], 2),
    'list-items': ('<ul><li>one</li><li>two</li><li>three</li></ul>', [0, 0, 0], 0, [0, 1, 0], 3),
    'list-item-part': ('<ul><li>one</li><li>two</li></ul>', [0, 0, 0], 1, [0, 0, 0], 3),
    'list-paragraph': ('<ul><li>one</li><li>two</li></ul><p>x</p>', [0, 1, 0], 0, [1, 0], 1),
    'table-cells': ('<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>',
                    [0, 0, 0, 0, 0], 0, [0, 0, 1, 1, 0], 1),
    'table-cell-part': ('<table><tr><td>abc</td><td>b</td></tr></table>', [0, 0, 0, 0, 0], 1, [0, 0, 0, 0, 0], 2),
    'styled': ('<div id="side">one <span style="color:blue">two</span></div>', [0, 0], 0, [0, 1, 0], 3),
    'styled-block': ('<div id="side"><p>one</p><p>two</p></div>', [0, 0, 0], 0, [0, 1, 0], 3),
    'class-span': ('<p>one <span class="big">two</span></p>', [0, 0], 0, [0, 1, 0], 3),
    'own-style': ('<p style="margin: 3px; color: green">one</p><p>two</p>', [0, 0], 0, [1, 0], 3),
    'break': ('<p>one<br>two</p>', [0, 0], 0, [0, 2], 3),
    'image': ('<p>a<img alt="x" width="5" height="5">b</p>', [0, 0], 0, [0, 2], 1),
    'hidden': ('<p>one<span style="display:none">no</span>two</p>', [0, 0], 0, [0, 2], 3),
    'no-select': ('<p>one<span style="user-select:none">no</span>two</p>', [0, 0], 0, [0, 2], 3),
    'pre': ('<pre>a\n  b</pre>', [0, 0], 0, [0, 0], 5),
    'code': ('<p>a <code>b c</code></p>', [0, 1, 0], 0, [0, 1, 0], 1),
    'deep-inline': ('<p><i>a <u>b <s>c</s></u></i></p>', [0, 0, 1, 1, 0], 0, [0, 0, 1, 1, 0], 1),
    'event-attribute': ('<p onclick="x()" data-a="1">one</p><p>two</p>', [0, 0], 0, [1, 0], 3),
    'colours': ('<p style="color:rgba(1,2,3,.5);font:italic small-caps 300 13.333px \'My Font\',Georgia,monospace;'
                'text-align:center;text-indent:7px;word-spacing:2px;white-space:pre-wrap">one</p>', [0, 0], 0, [0, 0], 3),
    'host-part': ('<div contenteditable="true"><p>a <b>bcd</b></p></div>', [0, 0, 1, 0], 1, [0, 0, 1, 0], 2),
    'host-paragraphs': ('<div contenteditable="true"><p>one</p><p>two</p></div>', [0, 0, 0], 0, [0, 1, 0], 3),
}

# What stays around text that is only a part of an element.
for name in ('abbr address big blockquote center cite code del dfn em font ins kbd mark ol q s samp small span strike '
             'strong sub sup tt u var').split():
    COPY[f'in-{name}'] = (f'<div><{name}>one two</{name}></div>', [0, 0, 0], 0, [0, 0, 0], 3)
COPY['in-dl'] = ('<dl><dt>one</dt><dd>two</dd></dl>', [0, 0, 0], 0, [0, 1, 0], 3)
COPY['whole-item'] = ('<ul><li>one</li><li>two</li></ul>', [0, 0, 0], 0, [0, 0, 0], 3)
COPY['item-end-of'] = ('<ul><li>one</li><li>two</li></ul>', [0, 0, 0], 0, [0, 1, 0], 0)
COPY['cells-of-row'] = ('<table><tr><td>a</td><td>b</td></tr></table>', [0, 0, 0, 0, 0], 0, [0, 0, 0, 1, 0], 1)
COPY['inner-spaces'] = ('<p>a <b>b</b> c</p><p>d  e</p>', [0, 0], 0, [1, 0], 4)
COPY['inner-class'] = ('<ul><li class="big">one</li><li>two <span class="big">x</span></li></ul>',
                       [0, 0, 0], 0, [0, 1, 1, 0], 1)
COPY['backwards'] = ('<p>one <b>two</b></p>', [0, 1, 0], 2, [0, 0], 1)

FIELDS = ('<p id="p">some text</p><input id="field" value="abcdef"><input id="fixed" readonly value="abcdef">'
          '<input id="secret" type="password" value="abcdef"><textarea id="area">abc\ndef</textarea>'
          '<button id="button">b</button><input id="check" type="checkbox">'
          '<div id="host" contenteditable="true">a <b>bcd</b> e</div><div id="plain" contenteditable="plaintext-only">abc</div>')
SELECT_ALL_OF = "(id => getSelection().selectAllChildren(document.getElementById(id)))"
# Each: what is focused or selected, the keys, and what the listeners do.
EVENTS = {}
for spot, prepare in {
    'nothing': '',
    'page-text': f"{SELECT_ALL_OF}('p')",
    'field-caret': "field.focus(); field.setSelectionRange(2, 2)",
    'field-text': "field.focus(); field.setSelectionRange(1, 3)",
    'fixed-text': "fixed.focus(); fixed.setSelectionRange(1, 3)",
    'secret-text': "secret.focus(); secret.setSelectionRange(1, 3)",
    'area-text': "area.focus(); area.setSelectionRange(1, 5)",
    'button': "button.focus()",
    'check': "check.focus()",
    'host-caret': "host.focus(); getSelection().collapse(host.firstChild, 1)",
    'host-text': f"host.focus(); {SELECT_ALL_OF}('host')",
    'plain-text': f"plain.focus(); {SELECT_ALL_OF}('plain')",
}.items():
    for key in 'cxv':
        EVENTS[f'{spot}-{key}'] = (prepare, key, '')
        EVENTS[f'{spot}-{key}-prevent'] = (prepare, key, 'e.preventDefault()')
        if key != 'v':
            EVENTS[f'{spot}-{key}-data'] = (
                prepare, key, "e.clipboardData.setData('text/html', '<u>own</u>');"
                "e.clipboardData.setData('text/plain', 'own'); e.clipboardData.setData('app/x', 'own x')")
            EVENTS[f'{spot}-{key}-own'] = (
                prepare, key, "e.preventDefault(); e.clipboardData.setData('text/html', '<u>own</u>');"
                "e.clipboardData.setData('Text', 'own'); e.clipboardData.setData('app/x', 'own x')")

FRAGMENT = '<html>\r\n<body>\r\n<!--StartFragment-->{}<!--EndFragment-->\r\n</body>\r\n</html>'
PASTED = {
    'text': 'x', 'spaces': ' x ', 'bold': '<b>x</b>', 'mixed': 'x <i>y</i> z', 'break': 'x<br>y',
    'one-paragraph': '<p>x</p>', 'one-div': '<div>x</div>', 'paragraphs': '<p>x</p><p>y</p>',
    'three': '<p>x</p><p><b>y</b></p><p>z</p>', 'divs': '<div>x</div><div>y</div>',
    'text-paragraph': 'x<p>y</p>', 'paragraph-text': '<p>x</p>y', 'heading': '<h2>x</h2>',
    'heading-paragraph': '<h2>x</h2><p>y</p>', 'list': '<ul><li>x</li><li>y</li></ul>',
    'one-item': '<ul><li>x</li></ul>', 'nested-list': '<ul><li>x<ul><li>y</li></ul></li></ul>',
    'link': 'x <a href="https://example.com/">y</a>', 'table': '<table><tbody><tr><td>x</td><td>y</td></tr></tbody></table>',
    'quote': '<blockquote>x</blockquote>', 'preformatted': '<pre>x\n  y</pre>', 'rule': 'x<hr>y',
    'styled': '<span style="color: rgb(255, 0, 0); font-weight: 700;">x</span>',
    'styled-paragraph': '<p style="color: rgb(255, 0, 0); margin: 3px;">x</p><p>y</p>',
}
PLACES = {
    'bare': ('abcd', [0], 2), 'bare-start': ('abcd', [0], 0), 'bare-end': ('abcd', [0], 4), 'empty': ('', [], 0),
    'paragraph': ('<p>abcd</p>', [0, 0], 2), 'paragraph-start': ('<p>abcd</p>', [0, 0], 0),
    'paragraph-end': ('<p>abcd</p>', [0, 0], 4), 'paragraph-empty': ('<p>ab</p><p><br></p><p>cd</p>', [1], 0),
    'item': ('<ul><li>abcd</li><li>e</li></ul>', [0, 0, 0], 2), 'item-end': ('<ul><li>abcd</li><li>e</li></ul>', [0, 0, 0], 4),
    'item-empty': ('<ul><li>ab</li><li><br></li></ul>', [0, 1], 0), 'bold': ('<p>a<b>bcd</b>e</p>', [0, 1, 0], 1),
}
# Each: the host's markup, the selection, the HTML, the text and the mode.
PASTE = {f'{place}/{name}': (markup, [path, offset], html, None, 'true')
         for place, (markup, path, offset) in PLACES.items() for name, html in PASTED.items()}


def more(name, html, text=None, markup='<p>abcd</p>', selection=([0, 0], 2), mode='true'):
    PASTE[name] = (markup, list(selection), html, text, mode)


more('replace-word', '<b>x</b>', selection=([0, 0], 1, [0, 0], 3))
more('replace-across', '<b>x</b>', markup='<p>abc</p><p>def</p>', selection=([0, 0], 1, [1, 0], 2))
more('replace-across-paragraphs', '<p>x</p><p>y</p>', markup='<p>abc</p><p>def</p>', selection=([0, 0], 1, [1, 0], 2))
more('replace-all', '<p>x</p><p>y</p>', selection=([0, 0], 0, [0, 0], 4))
more('plaintext-only', '<b>x</b><p>y</p>', 'plain x\ny', 'abcd', ([0], 2), 'plaintext-only')
more('plaintext-only-html-alone', '<b>x</b>', None, 'abcd', ([0], 2), 'plaintext-only')
more('text-alone', None, 'x <b>y</b>')
more('text-and-html', '<b>x</b>', 'other')
more('empty-html', '', 'other')
more('fragment', FRAGMENT.format('<b>x</b>'))
more('fragment-paragraphs', FRAGMENT.format('<p>x</p>\r\n<p>y</p>'))
more('fragment-in-list', '<html><body><ul><!--StartFragment--><li>x</li><li>y</li><!--EndFragment--></ul></body></html>')
more('fragment-in-bold', '<html><body><p>no<b><!--StartFragment-->x<!--EndFragment--></b></p></body></html>')
more('fragment-in-cell', '<table><tr><!--StartFragment--><td>x</td><td>y</td><!--EndFragment--></tr></table>')
more('script', 'x<script>window.ran = 1</script>y')
more('event-attribute', '<b onclick="ran = 1" onfoo="1">x</b><img src="data:," onerror="window.ran = 1">')
more('script-link', '<a href="javascript:ran=1">x</a><a href="java&#10;script:ran=1">y</a>')
more('style-element', '<style>p { color: red }</style><p class="a">x</p>')
more('page', '<!DOCTYPE html><html><head><meta charset="utf-8"><title>t</title><link rel="stylesheet" href="x.css">'
     '<base href="https://example.com/"></head><body bgcolor="red">x</body></html>')
more('embedded', 'x<iframe srcdoc="a"></iframe><object data="a">o</object><embed src="a">y')
more('meta', '<meta http-equiv="refresh" content="0;url=https://example.com/"><b>x</b>')
more('comment', 'x<!-- note -->y')
more('form', '<form action="https://example.com/"><input name="a" value="b"><button>c</button></form>')
more('attributes', '<p id="a" class="b c" data-d="e" lang="fr" dir="rtl" align="center" contenteditable="false">x</p><p>y</p>')
more('unknown-element', '<my-tag a="b">x</my-tag>')
more('office', '<p class=MsoNormal style="mso-margin-top-alt:auto;margin-bottom:8.0pt"><span lang=EN-US '
     'style="font-family:&quot;Aptos&quot;,sans-serif;mso-ansi-language:EN-US">x<o:p></o:p></span></p>'
     '<p class=MsoNormal><b>y</b><o:p>&nbsp;</o:p></p>')
more('docs', '<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><p dir="ltr" '
     'style="line-height:1.38;margin-top:0pt;margin-bottom:0pt;"><span style="font-size:11pt;font-family:Arial,sans-serif;'
     'color:#000000;background-color:transparent;font-weight:700;">x</span></p><p dir="ltr"><span>y</span></p></b>'
     '<br class="Apple-interchange-newline">')
more('editor-lines', '<div style="color: #d4d4d4;background-color: #1e1e1e;font-family: Consolas, monospace;'
     'white-space: pre;"><div><span style="color: #569cd6;">let</span><span style="color: #d4d4d4;"> x</span></div>'
     '<div>&nbsp;&nbsp;y</div></div>')
more('layout-space', '\n<ul>\n  <li>x\n   z</li>\n  <li>y</li>\n</ul>\n')
more('bold-around-blocks', '<b><p>x</p><p>y</p></b>')
more('same-style', '<span style="font-weight: 400; font-style: normal;">x</span>')
more('bold-in-bold', '<b>x</b>', markup='<p><b>abcd</b></p>', selection=([0, 0, 0], 2))
more('normal-in-bold', '<span style="font-weight: 400;">x</span>', markup='<p><b>abcd</b></p>', selection=([0, 0, 0], 2))
more('paragraph-in-heading', '<p>x</p>', markup='<h2>abcd</h2>')
more('paragraphs-in-heading', '<p>x</p><p>y</p>', markup='<h2>abcd</h2>')
more('heading-in-heading', '<h2>x</h2>', markup='<h2>abcd</h2>')
more('paragraphs-in-cell', '<p>x</p><p>y</p>', markup='<table><tbody><tr><td>abcd</td></tr></tbody></table>',
     selection=([0, 0, 0, 0, 0], 2))
more('link-in-link', '<a href="https://example.com/b">x</a>', markup='<p><a href="https://example.com/a">abcd</a></p>',
     selection=([0, 0, 0], 2))
more('paragraphs-in-pre', '<p>x</p><p>y</p>', markup='<pre>abcd</pre>')
more('paragraphs-in-quote', '<p>x</p><p>y</p>', markup='<blockquote><p>abcd</p></blockquote>', selection=([0, 0, 0], 2))

NEWLINE = '<br class="Apple-interchange-newline">'
IN_LINK = {'markup': '<p><a href="https://example.com/a">abcd</a></p>', 'selection': ([0, 0, 0], 2)}
CELL = {'markup': '<table><tbody><tr><td>abcd</td></tr></tbody></table>', 'selection': ([0, 0, 0, 0, 0], 2)}
WRAPPED = '<div style="color: rgb(255, 0, 0); border: 1px solid;"><p>x</p><p>y</p></div>'
LINES = PASTE['editor-lines'][2]
for place in ('bare', 'bare-end', 'empty', 'paragraph', 'paragraph-start', 'paragraph-end', 'paragraph-empty', 'item',
              'item-end'):
    markup, path, offset = PLACES[place]
    for name, html in {'copied-paragraph': f'<p>x</p>{NEWLINE}', 'copied-heading': f'<h2>x</h2>{NEWLINE}',
                       'copied-item': f'<ul><li>x</li></ul>{NEWLINE}', 'last-break': 'x<br>', 'wrapped': WRAPPED,
                       'editor-lines': LINES, 'items': '<li>x</li><li>y</li>',
                       'inner-break': '<span style="color: rgb(255, 0, 0);">x<br>y</span>'}.items():
        more(f'{place}/{name}', html, markup=markup, selection=(path, offset))
more('text-in-link', '<span>x</span>', **IN_LINK)
more('bold-in-link', '<b>x</b>', **IN_LINK)
more('paragraphs-in-link', '<p>x</p><p>y</p>', **IN_LINK)
more('plain-text-in-bold', None, 'x', markup='<p>a<b>bcd</b>e</p>', selection=([0, 1, 0], 1))
more('bold-at-bold-start', '<i>x</i>', markup='<p>a<b>bcd</b>e</p>', selection=([0, 1, 0], 0))
more('bold-at-bold-end', '<i>x</i>', markup='<p>a<b>bcd</b>e</p>', selection=([0, 1, 0], 3))
more('span-in-class', '<span>x</span>', markup='<p>a<span class="k">bcd</span>e</p>', selection=([0, 1, 0], 1))
more('span-in-colour', '<span>x</span>', markup='<p>a<span style="color:red">bcd</span>e</p>', selection=([0, 1, 0], 1))
more('span-in-code', '<span>x</span>', markup='<p>a<code>bcd</code>e</p>', selection=([0, 1, 0], 1))
more('heading-in-cell', '<h2>x</h2>', **CELL)
more('list-in-cell', '<ul><li>x</li></ul>', **CELL)
more('ordered-in-item', '<ol><li>x</li></ol>', markup='<ul><li>abcd</li></ul>', selection=([0, 0, 0], 2))
more('items-at-item-start', '<ul><li>x</li><li>y</li></ul>', markup='<ul><li>abcd</li></ul>', selection=([0, 0, 0], 0))
more('list-and-paragraph-in-item', '<ul><li>x</li></ul><p>y</p>', markup='<ul><li>abcd</li></ul>', selection=([0, 0, 0], 2))
more('paragraphs-in-bare-quote', '<p>x</p><p>y</p>', markup='<blockquote>abcd</blockquote>')
more('paragraphs-in-div', '<p>x</p><p>y</p>', markup='<div>abcd</div>')
more('heading-in-other-heading', '<h3>x</h3>', markup='<h2>abcd</h2>')
more('between-blocks', '<p>x</p>', markup='<p>ab</p><p>cd</p>', selection=([], 1))
more('table-parts', '<tr><td>x</td></tr>')
more('picture-link', '<a href="https://example.com/"><img alt="p" width="5" height="5"></a>')
more('remote-picture', '<img src="https://example.com/a.png" alt="p">')
more('background', '<p style="background-color: rgb(0, 255, 0); padding: 4px; text-align: center;">x</p>')
more('spaces-run', '<pre>x   y</pre>')
more('tabs', '<pre>x\ty</pre>')
more('underlined', '<span style="text-decoration: underline;">x</span>')

SPACE = '<span>\u00a0</span>'
more('converted-spaces', f'<span>x{SPACE}</span><b>y</b><span>{SPACE}z</span>')
more('classed-space', '<b>x</b><span class="Apple-converted-space">\u00a0</span>y')
more('copied-words', '<span style="color: rgb(0, 0, 0); font-family: serif; font-size: 16px; font-style: normal; '
     'font-weight: 400; letter-spacing: normal; orphans: 2; text-align: start; text-indent: 0px; white-space: normal; '
     'display: inline !important; float: none;">x</span>')

DROP = {
    'text': ('<p>abcd</p>', [['text/plain', 'x']]),
    'html': ('<p>abcd</p>', [['text/html', '<b>x</b>'], ['text/plain', 'x']]),
    'paragraphs': ('<p>abcd</p>', [['text/html', '<p>x</p><p>y</p>'], ['text/plain', 'x\n\ny']]),
}

SETUP = r"""(markup, mode) => {
  document.head.innerHTML = '';
  document.body.innerHTML = markup === null ? '' : '<div id="host"></div>';
  window.log = [];
  window.ran = 0;
  if (markup === null) return;
  const host = window.host = document.getElementById('host');
  host.contentEditable = mode;
  host.innerHTML = markup;
  for (const type of ['beforeinput', 'input', 'paste', 'drop']) host.addEventListener(type, e => {
    const data = e.clipboardData ?? e.dataTransfer;
    log.push({type, inputType: e.inputType ?? null, data: e.data ?? null, types: data ? [...data.types] : null,
      html: data ? data.getData('text/html') : null, text: data ? data.getData('text/plain') : null,
      cancelable: e.cancelable});
  });
  host.focus();
}"""
HELPERS = r"""(() => {
  const at = (root, path) => path.reduce((node, child) => node.childNodes[child], root);
  window.choose = (root, a, i, f = a, j = i) => getSelection().setBaseAndExtent(at(root, a), i, at(root, f), j);
  const path = (root, node) => node === root ? [] : root.contains(node)
    ? [...path(root, node.parentNode), [...node.parentNode.childNodes].indexOf(node)] : null;
  window.chosen = root => { const s = getSelection();
    return s.rangeCount ? [path(root, s.anchorNode), s.anchorOffset, path(root, s.focusNode), s.focusOffset] : null; };
  const tree = node => node.nodeType === Node.TEXT_NODE ? node.data
    : [node.localName, Object.fromEntries([...node.attributes].map(a => [a.name, a.value])), [...node.childNodes].map(tree)];
  window.trees = root => [...root.childNodes].map(tree);
  window.seed = (html, text) => document.addEventListener('copy', e => {
    if (html !== null) e.clipboardData.setData('text/html', html);
    if (text !== null) e.clipboardData.setData('text/plain', text);
    e.preventDefault(); e.stopImmediatePropagation();
  }, {once: true, capture: true});
  window.readNext = () => document.addEventListener('paste', e => {
    const data = e.clipboardData;
    window.held = {types: [...data.types], html: data.getData('text/html'), text: data.getData('text/plain'),
      x: data.getData('app/x')};
    e.preventDefault(); e.stopImmediatePropagation();
  }, {once: true, capture: true});
})()"""
EVENT_SETUP = r"""(action) => {
  window.log = [];
  const run = new Function('e', action);
  const name = node => node === document ? '#document' : node.nodeType === 3 ? '#text' : node.id || node.localName;
  for (const type of ['copy', 'cut', 'paste', 'beforeinput', 'input']) document.addEventListener(type, e => {
    const data = e.clipboardData ?? e.dataTransfer, entry = {type, target: name(e.target), inputType: e.inputType ?? null,
      data: e.data ?? null, types: data ? [...data.types] : null, html: data ? data.getData('text/html') : null,
      text: data ? data.getData('text/plain') : null, cancelable: e.cancelable, bubbles: e.bubbles};
    if (e.clipboardData) run(e);
    log.push(entry);
  });
}"""


def held(browser):
    browser.evaluate('void (window.held = null), readNext()')
    browser.press('Control+v')
    return browser.evaluate('window.held')


def seed(browser, html, text):
    browser.evaluate(f'seed({json.dumps(html)}, {json.dumps(text)})')
    browser.press('Control+c')


def capture_parse(browser):
    browser.open([], [], False)
    try:
        return [[html, browser.evaluate(
            f"(() => {{ const d = document.implementation.createHTMLDocument(''); d.body.innerHTML = {json.dumps(html)};"
            ' return d.body.innerHTML; })()')] for html in PARSE]
    finally:
        browser.shut()


def fresh(browser):
    browser.open([], [], False)
    browser.evaluate(HELPERS)


def capture_copy(browser):
    result = {}
    for name, (markup, *ends) in COPY.items():
        fresh(browser)
        try:
            browser.evaluate(f'void (document.head.innerHTML = "<style>" + {json.dumps(STYLE)} + "</style>",'
                             f'document.body.innerHTML = {json.dumps(markup)})')
            seed(browser, None, 'before')
            browser.evaluate(f'choose(document.body, ...{json.dumps(ends)})')
            tree = browser.evaluate('trees(document.body)')
            browser.press('Control+c')
            result[name] = {'tree': tree, 'selection': ends, **held(browser)}
        finally:
            browser.shut()
    return result


def capture_events(browser):
    result = {}
    for name, (prepare, key, action) in EVENTS.items():
        fresh(browser)
        try:
            browser.evaluate(f'void (document.body.innerHTML = {json.dumps(FIELDS)})')
            seed(browser, '<b>seeded</b>', 'seeded')
            browser.evaluate(f'(() => {{ {prepare} }})()')
            browser.evaluate(f'({EVENT_SETUP})({json.dumps(action)})')
            browser.press(f'Control+{key}')
            seen = browser.evaluate('log')
            state = browser.evaluate('[...document.querySelectorAll("#field,#fixed,#secret,#area")].map(e => e.value)'
                                     '.concat([...document.querySelectorAll("#host,#plain")].map(e => e.innerHTML))')
            result[name] = {'prepare': prepare, 'key': key, 'events': seen, 'state': state, 'held': held(browser)}
        finally:
            browser.shut()
    return result


def capture_paste(browser):
    result = {}
    for name, (markup, selection, html, text, mode) in PASTE.items():
        fresh(browser)
        try:
            browser.evaluate(f'({SETUP})({json.dumps(markup)}, {json.dumps(mode)})')
            seed(browser, html, text)
            browser.evaluate(f'choose(host, ...{json.dumps(selection)})')
            tree = browser.evaluate('trees(host)')
            browser.press('Control+v')
            result[name] = {'mode': mode, 'tree': tree, 'selection': selection, 'html': html, 'text': text,
                            'after': browser.evaluate('host.innerHTML'), 'chosen': browser.evaluate('chosen(host)'),
                            'events': browser.evaluate('log'), 'ran': browser.evaluate('ran')}
            browser.press('Control+z')
            result[name]['undone'] = browser.evaluate('host.innerHTML') == browser.evaluate(
                f"(() => {{ const d = document.createElement('div'); d.innerHTML = {json.dumps(markup)}; return d.innerHTML; }})()")
        finally:
            browser.shut()
    return result


def capture_drop(browser):
    result = {}
    for name, (markup, items) in DROP.items():
        fresh(browser)
        try:
            browser.evaluate(f'({SETUP})({json.dumps(markup)}, "true")')
            x, y = browser.evaluate('(() => { const r = document.createRange(), t = host.querySelector("p").firstChild;'
                                    'r.setStart(t, 2); r.setEnd(t, 2); const b = r.getBoundingClientRect();'
                                    'return [b.x, b.y + b.height / 2]; })()')
            data = {'items': [{'mimeType': kind, 'data': value} for kind, value in items], 'dragOperationsMask': 1}
            for kind in ('dragEnter', 'dragOver', 'dragOver', 'drop'):
                browser.call('Input.dispatchDragEvent', {'type': kind, 'x': x, 'y': y, 'data': data})
            result[name] = {'markup': markup, 'items': items, 'after': browser.evaluate('host.innerHTML'),
                            'chosen': browser.evaluate('chosen(host)'), 'events': browser.evaluate('log')}
        finally:
            browser.shut()
    return result


PARTS = {'parse': capture_parse, 'copy': capture_copy, 'events': capture_events, 'paste': capture_paste,
         'drop': capture_drop}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--chrome', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=OUTPUT)
    parser.add_argument('--part', choices=PARTS, action='append')
    args = parser.parse_args()
    digest = hashlib.sha256(args.chrome.read_bytes()).hexdigest()
    browser = Browser(str(args.chrome), 1)
    try:
        product = browser.call('Browser.getVersion')['product']
        if product != f'Chrome/{VERSION}':
            raise SystemExit(f'expected Chrome/{VERSION}, found {product}')
        taken = {part: (PARTS[part](browser), PARTS[part](browser)) for part in args.part or PARTS}
    finally:
        browser.close()
    args.output.mkdir(parents=True, exist_ok=True)
    for part, (first, second) in taken.items():
        if first != second:
            raise SystemExit(f'{part}: the two runs differ')
        items = first.items() if isinstance(first, dict) else enumerate(first)
        rows = ',\n'.join((f'{json.dumps(name)}: ' if isinstance(first, dict) else '')
                          + json.dumps(case, ensure_ascii=False, separators=(',', ':')) for name, case in items)
        header = json.dumps({'chromium': VERSION, 'chrome_sha256': digest})[:-1]
        left, right = '{}' if isinstance(first, dict) else '[]'
        (args.output / f'{part}-linux.json').write_text(
            f'{header}, "cases": {left}\n{rows}\n{right}}}\n', encoding='utf-8')
        print(part, len(first))


if __name__ == '__main__':
    main()
