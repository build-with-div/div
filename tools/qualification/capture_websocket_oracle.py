#!/usr/bin/env python3
"""Capture pinned Chromium 147's `WebSocket` for Div's own.

- `urls-linux.json`: `new WebSocket(url).url`, or the name of the exception,
  in a document whose address can't be a base URL.
- `arguments-linux.json`: the exceptions of the constructor's subprotocols and
  of `close(code, reason)` and `send` on a socket that is connecting.
- `connections-linux.json`: scenarios with a server that follows a script. For
  each, the events a page gets with the socket's state then, and the frames
  that the server received.

A scenario's `server` is the answer to the opening handshake, in which
`ACCEPT` is the right key, and `steps`. An answer without it is all that a
connection gets; `challenge` is such an answer to the first request, before
`answer` to the second, and `request` is what the last one was. The steps: `["read"]` reads one frame,
`["write", hex]` writes bytes, `["echo"]` reads a frame and writes it back
as it is, `["pause", ms]` waits and `["end"]` ends the TCP connection. After the steps the server reads up to a Close frame or the
end of the stream, and ends the TCP connection; with `linger` it reads to the
end of the stream first, and `seconds` says how long the page waited for its
last event. `user` stands before the host in the URL. A scenario's `client`
is what the page does:
`start` right after the constructor, `open` and `closed` in those listeners
and `messages` in the listener of the first, second and later message.

Run it in a network namespace whose only interface is loopback:
`unshare --user --map-root-user --net`, then bring `lo` up. Everything runs
twice and must match. `crates/divui/tests/websocket_oracle.rs` and
`crates/divui/src/websocket/url.rs` read the JSON.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
from pathlib import Path
import socket
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture_offset_metrics_oracle as offsets  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "tests/fidelity/fixtures/websocket-v1"

URLS = [
    "ws://example.com", "WS://Example.COM", "wss://example.com:443/", "ws://example.com:80/x",
    "http://example.com:80/x", "https://example.com:8443/x", "http://example.com:443/",
    "  ws://example.com/a  ", "ws://exam\tple.com/a\nb", "\u0001ws://example.com/\u001f",
    "ws:\\\\example.com\\a\\b", "ws:example.com", "ws:/example.com/a", "ws:////example.com/a",
    "ws:\\/example.com?a\\b", "ws://example.com/a/./b/../c/%2E%2e/d", "ws://example.com/a/..",
    "ws://example.com/a/.", "ws://example.com/..", "ws://example.com/../../a", "ws://example.com/a//b/",
    "ws://example.com/a/%2e", "ws://example.com/a\\..\\b", "ws://example.com/%2f/..",
    "ws://example.com/a b?c d", "ws://example.com/\u00e9?q=\u00e9", "ws://example.com/%zz%4?%zz",
    "ws://example.com/a\"<>`{}|^[]'", "ws://example.com/?a\"<>`{}|^[]'\\", "ws://example.com/a;b=c:d@e",
    "ws://example.com?", "ws://example.com/?", "ws://example.com?a=b", "ws://example.com/a?b?c/../d",
    "ws://user:pass@example.com/", "ws://user@example.com/", "ws://user:@example.com/",
    "ws://:pass@example.com/", "ws://@example.com/", "ws://:@example.com/", "ws://u%40:p w@example.com/",
    "ws://a@b@example.com/", "ws://a:b:c@example.com/", "ws://u/x@example.com/",
    "ws://u;=[]|^:p;=[]|^@example.com/", "ws://\u00e9:\u00fc@example.com/",
    "ws://user@/", "ws://", "ws:", "ws:///", "ws://:80/", "ws://?a", "", " ", "/chat", "chat",
    "//example.com/", "example.com", "example.com:80", "ftp://example.com/", "file:///a",
    "ws://example.com/#", "ws://example.com/#top", "ws://example.com#", "ws://example.com/?a#b", "#",
    "http://example.com/#a", "ws://example.com/%23",
    "ws://example.com:", "ws://example.com:/a", "ws://example.com:0", "ws://example.com:0080",
    "ws://example.com:000000000000000000000081/", "ws://example.com:65535/", "ws://example.com:65536/",
    "ws://example.com:8o/", "ws://example.com:-1/", "ws://example.com: 80/", "ws://example.com:80:80/",
    "wss://example.com:80/",
    "ws://127.0.0.1/", "ws://127.1/", "ws://0x7f.1/", "ws://0x7F000001/", "ws://2130706433/",
    "ws://0177.0.0.1/", "ws://127.0.0.1./", "ws://127.0.0.1../", "ws://0x/", "ws://1.2.3.0x/",
    "ws://1.2.3.256/", "ws://256.2.3.4/", "ws://1.2.3.4.5/", "ws://4294967296/", "ws://4294967295/",
    "ws://1.2.65536/", "ws://1.2.65535/", "ws://08/", "ws://1.2.3.08/", "ws://a.1/", "ws://a.0x1/",
    "ws://1.a/", "ws://1..2/", "ws://0xg/", "ws://a.0xg/", "ws://1e2/", "ws://a.09/", "ws://+1/",
    "ws://%31%32%37.1/", "ws://1.2.3.99999999999999999999/",
    "ws://[::1]/", "ws://[::1]:80/", "ws://[::1]:9001/a", "ws://[::FFFF:1.2.3.4]/", "ws://[1:0:0:2:0:0:0:3]/",
    "ws://[1:0:0:2:3:0:0:4]/", "ws://[1:0:2:3:4:5:6:7]/", "ws://[0:0:0:0:0:0:0:0]/", "ws://[1:2:3:4:5:6:7::]/",
    "ws://[2001:0DB8::0001]/", "ws://[::1.2.3.4]/", "ws://[::1/", "ws://::1/", "ws://[1::2::3]/",
    "ws://[::1%25eth0]/", "ws://[::1]a/", "ws://[::12345]/", "ws://[1.2.3.4]/", "ws://[]/", "ws://[::01.2.3.4]/",
    "ws://u@[::1]/", "ws://u:[@example.com/", "ws://a]:80/",
    "ws://exam%70le.com/", "ws://EXAMPLE.com./", "ws://example..com/", "ws://.example.com/", "ws://./", "ws://../",
    "ws://a_b.example/", "ws://-a-.example/", "ws://a+b.example/", "ws://a!$&'()*,;=~b/", "ws://a\"b/", "ws://a`{}b/",
    "ws://exa mple.com/", "ws://exa%20mple.com/", "ws://exa%mple.com/", "ws://exa%25mple.com/", "ws://exa%00mple.com/",
    "ws://a<b/", "ws://a>b/", "ws://a^b/", "ws://a|b/", "ws://a%7Fb/", "ws://a%23b/", "ws://a%2Fb/", "ws://a%3Ab/",
    "ws://a%40b/", "ws://a%5Bb/", "ws://a\u007fb/",
    "ws://xn--exmple-cua.example/", "ws://XN--EXMPLE-CUA.example/", "ws://xn--/", "ws://xn--a/",
    "ws://ex\u00e4mple.example/", "ws://ex%C3%A4mple.example/", "ws://\u65e5\u672c.example/", "ws://a\u00adb.example/",
    "ws://\uff45xample.com/", "ws://a%ffb/",
]

PROTOCOLS = [
    [], "", "a", "a b", "a,b", ["a"], ["a", "b"], ["a", "a"], ["a", "A"], [""], ["a", ""], ["a/b"], ["a@b"],
    ["a:b"], ["a;b"], ["a=b"], ["(a"], ["a?"], ["a\\"], ["a\""], ["[a]"], ["{a}"], ["<a>"], ["\u00e9"], ["a\t"],
    ["a\u007f"], ["!#$%&'*+-.^_`|~0Az"],
]

CLOSES = [
    [], [0], [999], [1000], [1001], [1002], [1003], [1004], [1005], [1006], [1011], [1015], [1016], [2999], [3000],
    [4999], [5000], [65535], [1000, "a" * 123], [1000, "a" * 124], [3000, "\u00e9" * 61], [3000, "\u00e9" * 62],
    [1001, "a" * 124], [1000, ""],
]


def frame(first: int, payload: bytes = b"", length: int | None = None, size: int = 0) -> str:
    """The hex of a server's frame. `length` replaces the header's length and
    `size` is 126 or 127 for a longer form than needed."""
    length = len(payload) if length is None else length
    if size == 127 or (not size and length > 0xffff):
        head = bytes([first, 127]) + length.to_bytes(8, "big")
    elif size == 126 or length > 125:
        head = bytes([first, 126]) + length.to_bytes(2, "big")
    else:
        head = bytes([first, length])
    return (head + payload).hex()


def text(content: str) -> list:
    return ["write", frame(0x81, content.encode())]


def closing(code: int | None = None, reason: bytes = b"") -> list:
    return ["write", frame(0x88, b"" if code is None else code.to_bytes(2, "big") + reason)]


READ = ["read"]
END = ["end"]
GOOD = ("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
        "Sec-WebSocket-Accept: ACCEPT\r\n")

UNAUTHORIZED = ("HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"chat\"\r\n"
                "Content-Length: 0\r\nConnection: close\r\n\r\n")


def scenarios() -> dict:
    found = {
        # What the client sends, and echoes of it.
        "echo": {"steps": [READ, text("h\u00e9llo"), READ, text(""), READ, ["write", frame(0x82, b"\0\xff")]],
                 "client": {"open": [["send", "h\u00e9llo"], ["send", ""], ["send_bytes", "00ff"]],
                            "messages": [[], [], [["close", 3001, "enough"]]]}},
        "send_lengths": {"client": {"open": [["send", "a" * 125], ["send", "b" * 126], ["send", "c" * 65535],
                                             ["send", "d" * 65536], ["close"]]}},
        "send_when_not_open": {"client": {
            "start": [["send", "early"]],
            "open": [["send", "abc"], ["close"], ["send", "late"], ["send_bytes", "0000"], ["send", ""]],
            "closed": [["send", "gone"], ["send", "e" * 126], ["send", ""]]}},
        "fragments": {"steps": [["write", "010348656c" + frame(0x89, b"are you there")], READ,
                                ["write", "0000" + "80026c6f"]],
                      "client": {"messages": [[["close"]]]}},
        "fragments_binary": {"steps": [["write", "02020102" + "8a00" + "800103"]],
                             "client": {"messages": [[["close"]]]}},
        "character_across_fragments": {"steps": [["write", "0101c3" + "8001a9"]],
                                       "client": {"messages": [[["close"]]]}},
        "pings": {"steps": [["write", frame(0x89)], READ, ["write", frame(0x89, b"p" * 125)], READ, text("x")],
                  "client": {"messages": [[["close"]]]}},
        "lengths": {"steps": [["write", frame(0x81, b"a" * 125)], ["write", frame(0x81, b"b" * 126)],
                              ["write", frame(0x81, b"c" * 65535)], ["write", frame(0x81, b"d" * 65536)]],
                    "client": {"messages": [[], [], [], [["close"]]]}},
        "message_with_the_answer": {"answer": GOOD + "\r\n\x81\x02hi", "client": {"messages": [[["close"]]]}},

        # Who closes, and how.
        "client_close": {"client": {"open": [["close"]]}},
        "client_close_code": {"client": {"open": [["close", 4000]]}},
        "client_close_reason": {"client": {"open": [["close", 1000, "d\u00e9j\u00e0 vu"]]}},
        "client_close_twice": {"client": {"open": [["close", 3000, "first"], ["close", 3001, "second"], ["close"]]}},
        "client_close_bad_code": {"client": {"open": [["close", 1001], ["close", 1000]]}},
        "client_close_other_answer": {"answer_close": closing(4321, b"own words")[1],
                                      "client": {"open": [["close", 3000, "mine"]]}},
        "client_close_empty_answer": {"answer_close": closing()[1], "client": {"open": [["close", 3000, "mine"]]}},
        "client_close_no_answer": {"answer_close": "", "client": {"open": [["close", 3000, "mine"]]}},
        "client_close_messages_follow": {"steps": [READ, text("one"), text("two")],
                                         "client": {"open": [["close"]]}},
        "client_close_in_message": {"steps": [["write", text("one")[1] + text("two")[1] + text("three")[1]]],
                                    "client": {"messages": [[["close"]]]}},
        "client_close_server_lingers": {"linger": True, "client": {"open": [["close", 3000, "mine"]]}},
        "close_while_connecting": {"client": {"start": [["close"]]}},
        "close_while_connecting_code": {"client": {"start": [["close", 3000, "never mind"], ["close"]]}},
        "server_close": {"steps": [text("last"), closing(4001, b"bye"), text("too late")]},
        "server_close_empty": {"steps": [closing()]},
        "server_close_reason": {"steps": [closing(1000, "d\u00e9j\u00e0 vu".encode())]},
        "server_close_lingers": {"steps": [closing(1000)], "linger": True},
        "server_close_in_message": {"steps": [["write", text("one")[1] + closing(4001)[1]]],
                                    "client": {"messages": [[["send", "answer"]]]}},
        "server_close_and_more": {"steps": [["write", closing(4001)[1] + text("too late")[1]]]},
        "server_close_twice": {"steps": [closing(4001), closing(4002)]},
        "client_close_answer_and_more": {"answer_close": closing(4001)[1] + text("too late")[1],
                                         "client": {"open": [["close", 3000]]}},
        "client_close_never_answered": {"answer_close": "", "linger": True, "client": {"open": [["close", 3000]]}},
        "client_fails_server_lingers": {"steps": [["write", "8300"]], "linger": True},
        "server_close_and_end": {"steps": [closing(4001), END]},
        "server_close_with_unfinished_message": {"steps": [["write", "010161"], closing(4001)]},
        "end_without_close": {"steps": [text("one"), END]},
        "end_at_once": {"steps": [END]},
        "end_inside_a_frame": {"steps": [["write", "81056162"], END]},
        "end_after_reading": {"steps": [READ, END], "client": {"open": [["send", "x"]]}},

        "credentials": {"user": "ada:s%20cret@", "client": {"open": [["close"]]}},
        "credentials_challenged": {"user": "ada:s%20cret@", "client": {"open": [["close"]]}, "challenge": UNAUTHORIZED},
        "credentials_refused": {"user": "ada:s%20cret@", "challenge": UNAUTHORIZED, "answer": UNAUTHORIZED},
        "credentials_missing": {"answer": UNAUTHORIZED},
        "credentials_name_only": {"user": "ada@", "client": {"open": [["close"]]}},

        # What the protocol forbids.
        "masked": {"steps": [["write", "818100000000" + "61"]]},
        "reserved_bit_1": {"steps": [["write", "c100"]]},
        "reserved_bit_2": {"steps": [["write", "a100"]]},
        "reserved_bit_3": {"steps": [["write", "9100"]]},
        "unknown_opcode": {"steps": [["write", "8300"]]},
        "unknown_control_opcode": {"steps": [["write", "8b00"]]},
        "continuation_of_nothing": {"steps": [["write", "800161"]]},
        "message_inside_a_message": {"steps": [["write", "010161" + "810162"]]},
        "fragmented_ping": {"steps": [["write", "0900"]]},
        "fragmented_close": {"steps": [["write", "0800"]]},
        "long_ping": {"steps": [["write", frame(0x89, b"a" * 126)]]},
        "long_form_126": {"steps": [["write", frame(0x81, b"Hello", size=126)]], "client": {"messages": [[["close"]]]}},
        "long_form_127": {"steps": [["write", frame(0x81, b"Hello", size=127)]], "client": {"messages": [[["close"]]]}},
        "length_top_bit": {"steps": [["write", "827f8000000000000000"]]},
        "text_not_utf8": {"steps": [text("fine"), ["write", "8102c328"]]},
        "text_not_utf8_in_first_fragment": {"steps": [["write", "0102c328"], ["pause", 300]]},
        "text_unfinished_character": {"steps": [["write", "8101c3"]]},
        "text_surrogate": {"steps": [["write", "8103eda080"]]},
        "close_half_a_code": {"steps": [["write", "880103"]]},
        "close_reason_not_utf8": {"steps": [closing(1000, b"\xff")]},
        "message_before_an_error": {"steps": [["write", text("one")[1] + "8300"]],
                                    "client": {"messages": [[["send", "answer"]]]}},

        # The opening handshake.
        "status_200": {"answer": "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"},
        "status_302": {"answer": "HTTP/1.1 302 Found\r\nLocation: /other\r\nContent-Length: 0\r\n\r\n"},
        "status_404": {"answer": "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"},
        "status_101_lower_version": {"answer": GOOD.replace("HTTP/1.1", "HTTP/1.0") + "\r\n"},
        "status_no_reason": {"answer": GOOD.replace(" Switching Protocols", "") + "\r\n"},
        "not_http": {"answer": "SSH-2.0-OpenSSH_9.9\r\n\r\n"},
        "empty_answer": {"answer": ""},
        "unfinished_answer": {"answer": GOOD},
        "line_feeds_only": {"answer": GOOD.replace("\r\n", "\n") + "\n"},
        "header_case": {"answer": GOOD.replace("Upgrade: websocket", "uPgrade: WebSocket")
                        .replace("Connection: Upgrade", "connection:upgrade") + "\r\n"},
        "header_spaces": {"answer": GOOD.replace("Accept: ACCEPT", "Accept:  \t ACCEPT  ") + "\r\n"},
        "header_folded": {"answer": GOOD + "X-Long: a\r\n b\r\n\r\n"},
        "header_no_colon": {"answer": GOOD + "nonsense\r\n\r\n"},
        "header_space_before_colon": {"answer": GOOD + "X-Odd : a\r\n\r\n"},
        "header_latin1": {"answer": GOOD + "X-Odd: \u00e9\r\n\r\n"},
        "connection_list": {"answer": GOOD.replace("Connection: Upgrade", "Connection: keep-alive, Upgrade") + "\r\n"},
        "connection_twice": {"answer": GOOD.replace(
            "Connection: Upgrade", "Connection: keep-alive\r\nConnection: Upgrade") + "\r\n"},
        "connection_wrong": {"answer": GOOD.replace("Connection: Upgrade", "Connection: close") + "\r\n"},
        "connection_missing": {"answer": GOOD.replace("Connection: Upgrade\r\n", "") + "\r\n"},
        "upgrade_wrong": {"answer": GOOD.replace("Upgrade: websocket", "Upgrade: h2c") + "\r\n"},
        "upgrade_list": {"answer": GOOD.replace("Upgrade: websocket", "Upgrade: websocket, h2c") + "\r\n"},
        "upgrade_twice": {"answer": GOOD.replace(
            "Upgrade: websocket", "Upgrade: websocket\r\nUpgrade: websocket") + "\r\n"},
        "upgrade_missing": {"answer": GOOD.replace("Upgrade: websocket\r\n", "") + "\r\n"},
        "accept_wrong": {"answer": GOOD.replace("ACCEPT", "AAAAAAAAAAAAAAAAAAAAAAAAAAA=") + "\r\n"},
        "accept_missing": {"answer": GOOD.replace("Sec-WebSocket-Accept: ACCEPT\r\n", "") + "\r\n"},
        "accept_twice": {"answer": GOOD + "Sec-WebSocket-Accept: ACCEPT\r\n\r\n"},
    }
    for code in [0, 999, 1000, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1010, 1011, 1012, 1013, 1014, 1015, 1016,
                 1100, 2000, 2999, 3000, 4999, 5000, 65535]:
        found[f"server_close_{code}"] = {"steps": [closing(code)]}
    protocol = "Sec-WebSocket-Protocol: "
    for name, offered, lines in [
        ("chosen", ["chat.v2", "chat.v1"], [protocol + "chat.v1"]),
        ("not_chosen", ["chat"], []),
        ("not_offered", [], [protocol + "chat"]),
        ("another", ["chat"], [protocol + "talk"]),
        ("another_case", ["chat"], [protocol + "Chat"]),
        ("empty", ["chat"], [protocol]),
        ("empty_not_offered", [], [protocol]),
        ("two", ["chat", "talk"], [protocol + "chat, talk"]),
        ("twice", ["chat"], [protocol + "chat", protocol + "chat"]),
    ]:
        found[f"protocol_{name}"] = {"protocols": offered, "lines": lines}
    extension = "Sec-WebSocket-Extensions: "
    for name, value in [
        ("unknown", "x-unknown"), ("empty", ""), ("deflate", "permessage-deflate"),
        ("deflate_twice", "permessage-deflate, permessage-deflate"),
        ("deflate_all", "permessage-deflate; server_no_context_takeover; client_no_context_takeover; "
                        "server_max_window_bits=9; client_max_window_bits=15"),
        ("deflate_quoted", "permessage-deflate; server_max_window_bits=\"10\""),
        ("deflate_case", "Permessage-Deflate"),
        ("deflate_client_bits_bare", "permessage-deflate; client_max_window_bits"),
        ("deflate_server_bits_bare", "permessage-deflate; server_max_window_bits"),
        ("deflate_bits_7", "permessage-deflate; server_max_window_bits=7"),
        ("deflate_bits_8", "permessage-deflate; server_max_window_bits=8"),
        ("deflate_bits_16", "permessage-deflate; client_max_window_bits=16"),
        ("deflate_bits_zero", "permessage-deflate; client_max_window_bits=010"),
        ("deflate_unknown_parameter", "permessage-deflate; level=1"),
        ("deflate_repeated_parameter",
         "permessage-deflate; server_no_context_takeover; server_no_context_takeover"),
        ("deflate_value_not_wanted", "permessage-deflate; server_no_context_takeover=1"),
    ]:
        found[f"extension_{name}"] = {"lines": [extension + value]}
    # RFC 7692, section 7.2.3: the examples of compressed messages.
    deflate = [extension + "permessage-deflate"]
    done = {"messages": [[], [["close"]]]}
    found |= {
        "deflate_messages": {"lines": deflate, "client": done, "steps": [
            ["write", "c107f248cdc9c90700"], ["write", "c105f200110000"]]},
        "deflate_fragments": {"lines": deflate, "client": done, "steps": [
            ["write", "4103f248cd" + "8900" + "8004c9c90700"], text("plain")]},
        "deflate_no_takeover": {"lines": [extension + "permessage-deflate; server_no_context_takeover"],
                                "client": done, "steps": [
            ["write", "c107f248cdc9c90700"], ["write", "c107f248cdc9c90700"]]},
        "deflate_takeover_not_allowed": {"lines": [extension + "permessage-deflate; server_no_context_takeover"],
                                         "client": done, "steps": [
            ["write", "c107f248cdc9c90700"], ["write", "c105f200110000"]]},
        "deflate_stored_and_final_blocks": {"lines": deflate, "client": done, "steps": [
            ["write", "c10b000500faff48656c6c6f00"], ["write", "c108f348cdc9c9070000"]]},
        "deflate_empty": {"lines": deflate, "client": done, "steps": [["write", "c10100"], ["write", "c100"]]},
        "deflate_garbage": {"lines": deflate, "steps": [["write", "c103ffffff"]]},
        "deflate_not_utf8": {"lines": deflate, "steps": [["write", "c10700020" + "0fdffc32800"]]},
        "deflate_bit_on_continuation": {"lines": deflate, "steps": [["write", "4103f248cd" + "c004c9c90700"]]},
        "deflate_bit_on_control": {"lines": deflate, "steps": [["write", "c900"]]},
        "deflate_sent": {"lines": deflate, "steps": [["echo"]] * 5, "client": {
            "open": [["send", "a" * 1000], ["send", "Hello"], ["send", ""], ["send_bytes", "0001020304050607"],
                     ["send", "a" * 1000]], "messages": [[], [], [], [], [["close"]]]}},
        "deflate_sent_no_takeover": {
            "lines": [extension + "permessage-deflate; client_no_context_takeover"], "steps": [["echo"]] * 3,
            "client": {"open": [["send", "a" * 1000], ["send", "Hello"], ["send", "Hello"]],
                       "messages": [[], [], [["close"]]]}},
        "deflate_sent_small_window": {
            "lines": [extension + "permessage-deflate; client_max_window_bits=9"], "steps": [["echo"]] * 2,
            "client": {"open": [["send", "a" * 1000], ["send", "a" * 1000]], "messages": [[], [["close"]]]}},
        "deflate_binary_echo": {"lines": deflate, "steps": [["write", "c207f248cdc9c90700"]],
                                "client": {"messages": [[["close"]]]}},
    }
    for name, scenario in found.items():
        lines = scenario.pop("lines", [])
        scenario.setdefault("answer", GOOD + "".join(f"{line}\r\n" for line in lines) + "\r\n")
        # A scenario of the handshake alone: the page closes what opens.
        only_handshake = "steps" not in scenario and "client" not in scenario
        scenario.setdefault("client", {"open": [["close"]]} if only_handshake else {})
        scenario.setdefault("steps", [])
        scenario.setdefault("protocols", [])
    return found


RUN = """
((url, protocols, client) => new Promise(resolve => {
  const log = [];
  const bytes = hex => new Uint8Array((hex.match(/../g) || []).map(byte => parseInt(byte, 16)));
  const hex = buffer => Array.from(new Uint8Array(buffer), byte => byte.toString(16).padStart(2, "0")).join("");
  const socket = new WebSocket(url, protocols);
  socket.binaryType = "arraybuffer";
  const act = actions => {
    for (const [action, ...args] of actions || []) {
      let thrown = null;
      try {
        if (action === "send") socket.send(args[0]);
        else if (action === "send_bytes") socket.send(bytes(args[0]));
        else if (action === "close") socket.close(...args);
        else throw new Error("unknown action " + action);
      } catch (error) { thrown = error.name; }
      log.push([action, socket.readyState, socket.bufferedAmount, thrown]);
    }
  };
  let count = 0;
  socket.onopen = () => {
    log.push(["on_open", socket.readyState, socket.protocol, socket.extensions]);
    act(client.open);
  };
  socket.onmessage = event => {
    const isText = typeof event.data === "string";
    log.push([isText ? "on_text" : "on_bytes", socket.readyState, isText ? event.data : hex(event.data)]);
    act((client.messages || [])[count++]);
  };
  socket.onerror = () => log.push(["on_error", socket.readyState]);
  socket.onclose = event => {
    log.push(["on_close", socket.readyState, event.code, event.reason, event.wasClean]);
    act(client.closed);
    setTimeout(() => resolve(log), 50);
  };
  act(client.start);
}))
"""


class Server:
    """Serves one scenario after another, and an empty page at any other time."""

    def __init__(self):
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.address = "127.0.0.1:%d" % self.listener.getsockname()[1]
        self.scenario = None
        self.record = None
        self.requests = 0
        self.done = threading.Event()
        threading.Thread(target=self.accept, daemon=True).start()

    def accept(self) -> None:
        while True:
            stream, _ = self.listener.accept()
            threading.Thread(target=self.serve, args=(stream,), daemon=True).start()

    def serve(self, stream: socket.socket) -> None:
        with stream:
            stream.settimeout(100)
            head = b""
            while not head.endswith(b"\r\n\r\n"):
                byte = stream.recv(1)
                if not byte:
                    return
                head += byte
            if b"sec-websocket-key" not in head.lower():
                stream.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 15\r\n"
                               b"Connection: close\r\n\r\n<!DOCTYPE html>")
                return
            record = {"head": head.decode("latin-1"), "frames": []}
            self.requests += 1
            if self.requests == 1 and "challenge" in self.scenario:
                stream.sendall(self.scenario["challenge"].encode())
                return
            try:
                self.follow(stream, self.scenario, record)
            except (ConnectionError, TimeoutError) as error:
                record["error"] = type(error).__name__
            self.record = record
        self.done.set()

    def follow(self, stream: socket.socket, scenario: dict, record: dict) -> None:
        key = next(line.split(":", 1)[1].strip() for line in record["head"].split("\r\n")
                   if line.lower().startswith("sec-websocket-key:"))
        accept = base64.b64encode(hashlib.sha1(
            (key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        stream.sendall(scenario["answer"].replace("ACCEPT", accept).encode("latin-1"))
        if "ACCEPT" not in scenario["answer"] or not scenario["answer"].replace("\r", "").count("\n\n"):
            return
        closed = False
        for step in scenario["steps"]:
            if step[0] == "read":
                closed |= self.read(stream, record) == 8
            elif step[0] == "echo":
                closed |= self.read(stream, record) == 8
                length = len(self.payload)
                stream.sendall(bytes([self.first]) + (
                    bytes([length]) if length < 126 else bytes([126]) + length.to_bytes(2, "big")) + self.payload)
            elif step[0] == "write":
                stream.sendall(bytes.fromhex(step[1]))
            elif step[0] == "pause":
                time.sleep(step[1] / 1000)
            elif step[0] == "end":
                return
        while not closed:
            opcode = self.read(stream, record)
            if opcode is None:
                return
            closed = opcode == 8
        # The answer to a Close frame, unless one was sent already.
        if not any(step[0] == "write" and self.has_close(step[1]) for step in scenario["steps"]):
            answer = scenario.get("answer_close")
            stream.sendall(bytes.fromhex(answer) if answer is not None
                           else bytes([0x88, len(self.payload)]) + self.payload)
        if scenario.get("linger"):
            while stream.recv(4096):
                pass

    @staticmethod
    def has_close(written: str) -> bool:
        """Whether a step's frames end with a Close frame."""
        data, last = bytes.fromhex(written), None
        while len(data) >= 2:
            last, length, start = data[0] & 0x0f, data[1] & 0x7f, 2
            if length == 126:
                length, start = int.from_bytes(data[2:4], "big"), 4
            elif length == 127:
                length, start = int.from_bytes(data[2:10], "big"), 10
            data = data[start + length:]
        return last == 8

    def read(self, stream: socket.socket, record: dict) -> int | None:
        def exactly(count: int) -> bytes:
            data = b""
            while len(data) < count:
                part = stream.recv(count - len(data))
                if not part:
                    raise EOFError
                data += part
            return data
        try:
            first, second = exactly(2)
            assert second & 0x80, "a client's frame is masked"
            length = second & 0x7f
            if length >= 126:
                length = int.from_bytes(exactly(2 if length == 126 else 8), "big")
            mask = exactly(4)
            payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(exactly(length)))
        except EOFError:
            return None
        shown = payload.hex() if length <= 200 else f"{length} bytes"
        record["frames"].append([f"{first:02x}", "compressed" if first & 0x40 else shown])
        self.first, self.payload = first, payload
        return first & 0x0f


def urls(browser) -> list:
    browser.client.command("Page.navigate", {"url": "about:blank"})
    time.sleep(0.3)
    return browser.evaluate("""(urls => urls.map(url => {
      try { const socket = new WebSocket(url); const read = socket.url; socket.close(); return read; }
      catch (error) { return {error: error.name}; }
    }))(%s)""" % json.dumps(URLS))


def arguments(browser, server: Server) -> dict:
    return browser.evaluate("""((url, protocols, closes) => {
      const attempt = action => { try { action(); return null; } catch (error) { return error.name; } };
      const made = [];
      const connect = list => { const socket = new WebSocket(url, list); made.push(socket); return socket; };
      const result = {
        protocols: protocols.map(list => attempt(() => connect(list))),
        closes: closes.map(args => attempt(() => connect([]).close(...args))),
      };
      for (const socket of made) socket.close();
      return result;
    })(%s, %s, %s)""" % (json.dumps(f"ws://{server.address}/"), json.dumps(PROTOCOLS), json.dumps(CLOSES)))


def connections(browser, server: Server, cases: dict) -> dict:
    records = {}
    for name, scenario in cases.items():
        server.scenario, server.record, server.requests = scenario, None, 0
        server.done.clear()
        call = "%s(%s, %s, %s)" % (RUN, json.dumps(f"ws://{scenario.get('user', '')}{server.address}/live?room=1"),
                                   json.dumps(scenario["protocols"]), json.dumps(scenario["client"]))
        started = time.monotonic()
        events = browser.evaluate(call, await_promise=True)
        elapsed = time.monotonic() - started
        if scenario.get("linger"):
            seconds = round(elapsed)
        elif elapsed > 1:
            raise RuntimeError(f"{name} took {elapsed:.1f} s")
        # A socket closed while it connects may never reach the server.
        reached = server.done.wait(2 if "start" in scenario["client"] else 20)
        record = {"events": events}
        if scenario.get("linger"):
            record["seconds"] = seconds
        if reached and "close_while" not in name:
            record["frames"] = server.record["frames"]
        records[name] = record
        if name in ("echo", "protocol_chosen", "credentials", "credentials_name_only",
                    "credentials_challenged", "credentials_refused"):
            record["request"] = [
                line.replace(server.address, "HOST").split(": ", 1) if index else line
                for index, line in enumerate(server.record["head"].strip().split("\r\n"))
                if not line.lower().startswith(("sec-websocket-key", "user-agent"))]
    return records


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--chrome", type=Path, required=True)
    parser.add_argument("--output", type=Path, default=FIXTURES)
    args = parser.parse_args()
    cases = scenarios()

    def capture() -> tuple:
        server = Server()
        with offsets.LinuxChrome(args.chrome) as browser:
            browser.client.command("Page.navigate", {"url": f"http://{server.address}/"})
            time.sleep(0.5)
            # First, because the browser delays sockets after ones that failed.
            records = connections(browser, server, cases)
            return urls(browser), arguments(browser, server), records

    first, second = capture(), capture()
    if first != second:
        print(first[0] == second[0], first[1] == second[1], file=sys.stderr)
        for name in cases:
            if first[2][name] != second[2][name]:
                print(name, json.dumps(first[2][name]), json.dumps(second[2][name]), sep="\n", file=sys.stderr)
        raise RuntimeError("the two captures differ")
    read, refused, records = first
    args.output.mkdir(parents=True, exist_ok=True)

    def write(name: str, content: dict) -> None:
        path = args.output / f"{name}-linux.json"
        document = {"chromium": offsets.CHROMIUM_VERSION, "platform": "linux", **content}
        path.write_text(json.dumps(document, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {path}")

    write("urls", {"method": "new WebSocket(url).url on about:blank", "urls": [
        {"input": url, **({"url": found} if isinstance(found, str) else found)}
        for url, found in zip(URLS, read, strict=True)]})
    write("arguments", {"method": "the exceptions' names, null for none", "protocols": [
        {"protocols": given, "error": error} for given, error in zip(PROTOCOLS, refused["protocols"], strict=True)],
        "closes": [{"arguments": given, "error": error}
                   for given, error in zip(CLOSES, refused["closes"], strict=True)]})
    write("connections", {
        "method": "headless page on http://127.0.0.1 and a scripted server",
        "events": "actions: name, readyState, bufferedAmount and exception; on_open: readyState, protocol and "
                  "extensions; on_text, on_bytes: readyState and data; on_error: readyState; on_close: readyState, "
                  "code, reason and wasClean",
        "frames": "the first byte in hex and the payload in hex, or its length",
        "scenarios": {name: {**cases[name], **records[name]} for name in cases}})
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
