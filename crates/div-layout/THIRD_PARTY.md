# Third-party notices for div-layout

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

`div-layout` contains code ported from the upstream files below, at the revisions
shown. Their notices follow, as their licences require. Each row's ledger id is
its entry in `licensing/ledger.toml`.

## Files under the Chromium licence

These files say they are governed by a BSD-style licence found in Chromium's
`LICENSE` file, which follows the table.

| Ledger id | File | Revision | Copyright | Ported to |
| --- | --- | --- | --- | --- |
| L0036 | `third_party/blink/renderer/core/layout/block_break_token.h` | 147.0.7727.50 | The Chromium Authors | `src/fragmentation/mod.rs` |
| L0037 | `third_party/blink/renderer/core/layout/block_layout_algorithm.cc` | 147.0.7727.50 | The Chromium Authors | `src/bfc_resolution.rs`, `src/block.rs`, `src/inline/algorithm.rs` and `src/margin_collapsing.rs` |
| L0038 | `third_party/blink/renderer/core/layout/block_layout_algorithm.h` | 147.0.7727.50 | The Chromium Authors | `src/inflow_position.rs` |
| L0039 | `third_party/blink/renderer/core/layout/break_appeal.h` | 147.0.7727.50 | The Chromium Authors | `src/fragmentation/mod.rs` |
| L0041 | `third_party/blink/renderer/core/layout/constraint_space.h` | 147.0.7727.50 | The Chromium Authors | `src/constraint_space.rs` and `src/fragmentation/mod.rs` |
| L0042 | `third_party/blink/renderer/core/layout/constraint_space_builder.h` | 147.0.7727.50 | The Chromium Authors | `src/constraint_space.rs` |
| L0043 | `third_party/blink/renderer/core/layout/exclusions/exclusion_space.h` | 147.0.7727.50 | The Chromium Authors | `src/exclusions/mod.rs` |
| L0044 | `third_party/blink/renderer/core/layout/flex/flex_child_iterator.cc` | 147.0.7727.50 | The Chromium Authors | `src/flex/algorithm.rs` |
| L0045 | `third_party/blink/renderer/core/layout/flex/flex_item.h` | 147.0.7727.50 | The Chromium Authors | `src/flex/item.rs` |
| L0046 | `third_party/blink/renderer/core/layout/flex/flex_line.h` | 147.0.7727.50 | The Chromium Authors | `src/flex/line.rs` |
| L0047 | `third_party/blink/renderer/core/layout/flex/flex_line_breaker.cc` | 147.0.7727.50 | The Chromium Authors | `src/flex/line_breaker.rs` |
| L0048 | `third_party/blink/renderer/core/layout/flex/line_flexer.cc` | 147.0.7727.50 | The Chromium Authors | `src/flex/line_flexer.rs` |
| L0049 | `third_party/blink/renderer/core/layout/floats_utils.cc` | 147.0.7727.50 | The Chromium Authors | `src/exclusions/float_utils.rs` |
| L0050 | `third_party/blink/renderer/core/layout/floats_utils.h` | 147.0.7727.50 | The Chromium Authors | `src/exclusions/float_utils.rs` |
| L0058 | `third_party/blink/renderer/core/layout/geometry/margin_strut.h` | 147.0.7727.50 | The Chromium Authors | `src/margin_collapsing.rs` |
| L0065 | `third_party/blink/renderer/core/layout/inline/inline_item.h` | 147.0.7727.50 | The Chromium Authors | `src/inline/items.rs` |
| L0066 | `third_party/blink/renderer/core/layout/inline/inline_items_builder.cc` | 147.0.7727.50 | The Chromium Authors | `src/inline/items_builder.rs` |
| L0067 | `third_party/blink/renderer/core/layout/inline/inline_layout_algorithm.cc` | 147.0.7727.50 | The Chromium Authors | `src/inline/algorithm.rs` |
| L0068 | `third_party/blink/renderer/core/layout/inline/line_breaker.cc` | 147.0.7727.50 | The Chromium Authors | `src/inline/line_breaker.rs` and `src/intrinsic_sizing.rs` |
| L0069 | `third_party/blink/renderer/core/layout/inline/line_info.h` | 147.0.7727.50 | The Chromium Authors | `src/inline/line_info.rs` |
| L0071 | `third_party/blink/renderer/core/layout/layout_result.h` | 147.0.7727.50 | The Chromium Authors | `src/fragment.rs` |
| L0072 | `third_party/blink/renderer/core/layout/layout_text_combine.cc` | 147.0.7727.50 | The Chromium Authors | `src/inline/text_combine.rs` |
| L0073 | `third_party/blink/renderer/core/layout/length_utils.cc` | 147.0.7727.50 | The Chromium Authors | `src/block.rs`, `src/inline/items_builder.rs` and `src/length_resolver.rs` |
| L0074 | `third_party/blink/renderer/core/layout/length_utils.h` | 147.0.7727.50 | The Chromium Authors | `src/length_resolver.rs` |
| L0075 | `third_party/blink/renderer/core/layout/out_of_flow_layout_part.cc` | 147.0.7727.50 | The Chromium Authors | `src/block.rs` and `src/out_of_flow.rs` |
| L0076 | `third_party/blink/renderer/core/layout/physical_fragment.h` | 147.0.7727.50 | The Chromium Authors | `src/fragment.rs` |
| L0081 | `third_party/blink/renderer/core/layout/unpositioned_float.h` | 147.0.7727.50 | The Chromium Authors | `src/exclusions/float_utils.rs` |
| L0173 | `third_party/blink/renderer/core/paint/table_painters.cc` | 147.0.7727.50 | The Chromium Authors | `src/table.rs` |
| L0174 | `third_party/blink/renderer/core/layout/flex/flex_layout_algorithm.cc` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/block.rs`, `src/flex/algorithm.rs`, `src/flex/alignment.rs`, `src/flex/intrinsic.rs` and `src/flex/mod.rs` |
| L0175 | `third_party/blink/renderer/core/layout/column_layout_algorithm.cc` | 147.0.7727.50 | The Chromium Authors | `src/multicol/mod.rs` |
| L0323 | `third_party/blink/renderer/core/layout/inline/inline_node.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/inline/items_builder.rs`, `src/inline/text_combine.rs` and `src/intrinsic_sizing.rs` |
| L0324 | `third_party/blink/renderer/core/layout/block_node.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/intrinsic_sizing.rs` |
| L0325 | `third_party/blink/renderer/core/layout/grid/grid_placement.cc` | 147.0.7727.50 | Copyright 2020 The Chromium Authors | `src/grid.rs` |
| L0326 | `third_party/blink/renderer/core/layout/physical_box_fragment.h` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/fragment.rs` |
| L0327 | `third_party/blink/renderer/core/layout/physical_box_fragment.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/fragment.rs` |
| L0328 | `third_party/blink/renderer/core/layout/scrollable_overflow_calculator.cc` | 147.0.7727.50 | Copyright 2020 The Chromium Authors | `src/scroll_area.rs` |
| L0348 | `third_party/blink/renderer/core/page/scrolling/sticky_position_scrolling_constraints.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/sticky.rs` |
| L0394 | `third_party/blink/renderer/core/layout/box_fragment_builder.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/block.rs` |
| L0395 | `third_party/blink/renderer/core/layout/geometry/layout_unit_diffuser.h` | 147.0.7727.50 | Copyright 2025 The Chromium Authors | `src/multicol/mod.rs` |
| L0398 | `third_party/blink/renderer/core/layout/logical_box_fragment.h` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/block.rs` and `src/flex/algorithm.rs` |
| L0399 | `third_party/blink/renderer/core/layout/scrollable_overflow_calculator.h` | 147.0.7727.50 | Copyright 2020 The Chromium Authors | `src/scroll_area.rs` |
| L0430 | `third_party/blink/renderer/core/layout/forms/layout_fieldset.cc` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/fieldset.rs` |
| L0435 | `cc/base/math_util.cc` | 147.0.7727.50 | Copyright 2012 The Chromium Authors | `src/transform.rs` |
| L0437 | `third_party/blink/renderer/core/layout/exclusions/layout_opportunity.h` | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/exclusions/exclusion_space.rs` |
| L0438 | `third_party/blink/renderer/core/layout/forms/fieldset_layout_algorithm.cc` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/fieldset.rs` |
| L0439 | `third_party/blink/renderer/core/layout/fragmentation_utils.cc` | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/fragmentation/mod.rs` |
| L0441 | `third_party/blink/renderer/core/layout/logical_box_fragment.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/inline/algorithm.rs` |
| L0442 | `third_party/blink/renderer/core/layout/svg/layout_svg_foreign_object.cc` | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/block.rs` |
| L0443 | `third_party/blink/renderer/core/layout/table/table_layout_algorithm.cc` | 147.0.7727.50 | Copyright 2020 The Chromium Authors | `src/table.rs` |
| L0444 | `third_party/blink/renderer/core/layout/table/table_layout_utils.cc` | 147.0.7727.50 | Copyright 2020 The Chromium Authors | `src/table.rs` |
| L0479 | `third_party/blink/renderer/core/layout/inline/line_truncator.cc` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/inline/algorithm.rs` |
| L0480 | `third_party/blink/renderer/core/layout/inline/logical_line_builder.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/inline/algorithm.rs` |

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

### `third_party/blink/renderer/platform/fonts/shaping/shape_result.h` (L0131)

Revision 147.0.7727.50. Ported to `src/intrinsic_sizing.rs`.

```text
Copyright (C) 2012 Google Inc. All rights reserved.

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

### `third_party/blink/renderer/platform/geometry/layout_unit.h` (L0137)

Revision 147.0.7727.50. Ported to `src/intrinsic_sizing.rs` and `src/scroll_area.rs`.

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

### `css/css-sizing/abspos-auto-sizing-fit-content-percentage-005.html` and `css/css-sizing/abspos-auto-sizing-fit-content-percentage-007.html` and `css/css-sizing/abspos-auto-sizing-fit-content-percentage-008.html` (L0254, L0255, L0256)

Revision 09d377d9438dc95267369f74a073acd81bdde38f. Ported to `tests/abspos_keyword_height_percent_tests.rs`.

web-platform-tests' LICENSE.md.

```text
# The 3-Clause BSD License

Copyright © web-platform-tests contributors

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### `UnicodeData.txt` (L0315)

Revision 16.0.0. Ported to `src/inline/first_letter.rs`.

The Unicode License V3, as https://www.unicode.org/license.txt read on 26 December 2026 (1995 bytes, sha256 e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96). Covers the Unicode Character Database files Div's tables are generated from; those files carry the line "© 2024 Unicode®, Inc.".

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2026 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```
