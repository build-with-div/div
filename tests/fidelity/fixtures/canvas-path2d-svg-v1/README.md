# Canvas SVG path-data constructor

`svg-path.jsonl` exercises absolute and relative commands, implicit repetition,
arc flags and radius correction, prefix recovery, and empty paths through
canvas fill, stroke and hit testing. Its SHA-256 is
`edbf26759cf4dbc8203722a11f238132f29e2a5edbfd2aa1b30489cab1c64178`.

Captured twice with `tools/canvas/capture_canvas_traces.py --platform linux`
in a network namespace with only loopback. Chrome 147.0.7727.50 binary SHA-256:
`0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`.
The JSON and PNG matched byte-for-byte across runs. Their SHA-256 hashes are
`18270a532068fc1aa0dc1eb4818c3729043b9f4c548a3a4c1e8d41608d723a29` and
`fd814780a8a3a358917016ca83f9974df7cb32f2a2a16ac594f062d50fd0afc4`.

Both platforms use this oracle in `div-canvas --test path2d_svg`.
Native Windows `svg-path` observations and `svg-path.paint.png` are pending.
