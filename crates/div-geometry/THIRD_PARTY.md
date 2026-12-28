# Third-party notices for div-geometry

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

`div-geometry` contains code ported from the upstream files below, at the revisions
shown. Their notices follow, as their licences require. Each row's ledger id is
its entry in `licensing/ledger.toml`.

## Files under the Chromium licence

These files say they are governed by a BSD-style licence found in Chromium's
`LICENSE` file, which follows the table.

| Ledger id | File | Revision | Copyright | Ported to |
| --- | --- | --- | --- | --- |
| L0007 | `skia/BUILD.gn` | 147.0.7727.50 | The Chromium Authors | `src/raster.rs` |
| L0052 | `third_party/blink/renderer/core/layout/geometry/bfc_offset.h` | 147.0.7727.50 | The Chromium Authors | `src/bfc_offset.rs` |
| L0053 | `third_party/blink/renderer/core/layout/geometry/bfc_rect.h` | 147.0.7727.50 | The Chromium Authors | `src/bfc_offset.rs` |
| L0054 | `third_party/blink/renderer/core/layout/geometry/box_strut.h` | 147.0.7727.50 | The Chromium Authors | `src/box_strut.rs` |
| L0055 | `third_party/blink/renderer/core/layout/geometry/logical_offset.h` | 147.0.7727.50 | The Chromium Authors | `src/logical_offset.rs` |
| L0056 | `third_party/blink/renderer/core/layout/geometry/logical_rect.h` | 147.0.7727.50 | The Chromium Authors | `src/logical_rect.rs` |
| L0057 | `third_party/blink/renderer/core/layout/geometry/logical_size.h` | 147.0.7727.50 | The Chromium Authors | `src/logical_size.rs` |
| L0058 | `third_party/blink/renderer/core/layout/geometry/margin_strut.h` | 147.0.7727.50 | The Chromium Authors | `src/margin_strut.rs` |
| L0059 | `third_party/blink/renderer/core/layout/geometry/physical_rect.h` | 147.0.7727.50 | The Chromium Authors | `src/physical_rect.rs` |
| L0060 | `third_party/blink/renderer/core/layout/geometry/writing_mode_converter.h` | 147.0.7727.50 | The Chromium Authors | `src/writing_mode.rs` |
| L0211 | `third_party/blink/renderer/core/layout/min_max_sizes.h` (Cited under its path before it moved; the file is at this path at 147.) | 147.0.7727.50 | The Chromium Authors | `src/min_max_sizes.rs` |
| L0212 | `third_party/blink/renderer/platform/geometry/physical_offset.h` (Cited under its path before it moved; the file is at this path at 147.) | 147.0.7727.50 | The Chromium Authors | `src/physical_offset.rs` |
| L0213 | `third_party/blink/renderer/platform/geometry/physical_size.h` (Cited under its path before it moved; the file is at this path at 147.) | 147.0.7727.50 | The Chromium Authors | `src/physical_size.rs` |
| L0365 | `third_party/blink/renderer/core/layout/geometry/margin_strut.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/margin_strut.rs` |
| L0366 | `third_party/blink/renderer/core/layout/geometry/physical_rect.cc` | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/physical_rect.rs` |
| L0380 | `base/numerics/safe_conversions.h` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/layout_unit.rs` |

```text
Copyright 2015 The Chromium Authors

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * Neither the name of Google LLC nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Files with their own notices

### `third_party/blink/renderer/platform/geometry/layout_unit.h` (L0137)

Revision 147.0.7727.50. Ported to `src/layout_unit.rs`.

The header of `third_party/blink/renderer/platform/geometry/layout_unit.h` at 147.0.7727.50.

```text
Copyright (c) 2012, Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

    * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
    * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
    * Neither the name of Google Inc. nor the names of its
contributors may be used to endorse or promote products derived from
this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
