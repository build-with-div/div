# Platform builds, C dimensions, and HTML table spans

- The headless platform now exposes the window icon value type without a native backend. Window-system icon creation stays feature-gated. Windows time-zone discovery keeps its existing system binding in the headless build.
- The C native app uses the default window icon. Supplying a custom icon from C is still an API gap; this change does not touch the ABI.
- The C dimension assertions use the real-scale `integer_api` observations in `tests/fidelity/fixtures/scroll-metrics-v1/chromium-windows.json`. The captioned table's `clientHeight` and `offsetHeight` are 36/35/36/35/36 at 1/1.25/1.5/1.75/2; its internal parts are 116/117/116/117/116 wide. Integer getters and exact raw-metric checks are separate. No production rounding, capture file, or tolerance changed.
- In CSS table layout only `td`/`th` contribute cell spans; only `col`/`colgroup` contribute spans to column and column-group boxes. The colgroup-as-cell test failed 2 vs. 1 before the repair. Merging input events also made six form observations match the oracle exactly; they no longer need exceptions.
- Evidence: HTML §4.9.11 and CSS Tables Level 3's table model. Two identical headless Linux Chromium 147.0.7727.50 passes for each probe. SHA-256: Chrome `0ba87684df0afc11faaea40ac57bd2f1d68b67191443b38215a36b90e6f08848`, caption input `b8bc44ac625de8ce5cd72605d4eca25c22ec73f1205de7181edd62197b947ff6`, span input `906a215fcfd59f16d2e8cfa6d31a4d2678bc048d29a0172605605e4faa930195`.
- Windows and Linux: platform test targets build with default and the host's runtime feature alone; icon tests 1 headless/2 native each; FFI runtime checks and 3 named native-app tests each; FFI lib 149 each, including 4 named dimension tests; layout table unit/integration 22+1 each. Divui's table, blockify, offset/scroll metrics, conformance, forms, input, access-key and drag/drop targets passed on both hosts.
- Table-related WPT subset against the post-input-merge base: 1,428 comparisons per side, 1,343 exact, 85 different, zero errors each, no changes. The subset kit does not name a dedicated `css_tables` area. A full census is still required for the layout change.
- Existing Linux gap: `number_fields_draw_the_arrows_chromium_draws` differs from the zoom oracle by 52 rows on both the original base and the fix. No exceptions were added.

## Sources

- Original work, HTML §4.9.11, CSS Tables Level 3, and the Chromium observations listed above.
