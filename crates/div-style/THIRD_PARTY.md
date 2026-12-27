# Third-party notices for div-style

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

`div-style` contains code ported from the upstream files below, at the revisions
shown. Their notices follow, as their licences require. Each row's ledger id is
its entry in `licensing/ledger.toml`.

## Files under the Chromium licence

These files say they are governed by a BSD-style licence found in Chromium's
`LICENSE` file, which follows the table.

| Ledger id | File | Revision | Copyright | Ported to |
| --- | --- | --- | --- | --- |
| L0009 | `skia/ext/skcms_ext.cc` | 147.0.7727.50 | The Chromium Authors | `src/color_function.rs` |
| L0012 | `third_party/blink/renderer/core/animation/timing_calculations.cc` | 147.0.7727.50 | The Chromium Authors | `src/animation.rs` |
| L0016 | `third_party/blink/renderer/core/css/css_math_function_value.cc` | 147.0.7727.50 | The Chromium Authors | `src/math.rs` |
| L0021 | `third_party/blink/renderer/core/css/parser/conditional_parser.cc` | 147.0.7727.50 | The Chromium Authors | `src/media_query.rs` |
| L0022 | `third_party/blink/renderer/core/css/parser/media_query_parser.cc` | 147.0.7727.50 | The Chromium Authors | `src/media_query.rs` |
| L0135 | `third_party/blink/renderer/platform/geometry/calculation_value.cc` | 147.0.7727.50 | The Chromium Authors | `src/math.rs`, `src/property.rs` and `src/transform_composition.rs` |
| L0167 | `ui/gfx/color_conversions.cc` | 147.0.7727.50 | The Chromium Authors | `src/animation_value.rs` and `src/color_function.rs` |
| L0177 | `third_party/blink/renderer/core/css/css_color_mix_value.cc` | 147.0.7727.50 | The Chromium Authors | `src/color_function.rs` |
| L0216 | `third_party/blink/renderer/core/css/resolver/style_cascade.cc` (The revert/revert-layer rollback in crates/div-engine/src/rule_cascade.rs also draws on this file. That file is not listed, so that its other, unrelated port claims stay in the provenance baseline.) | 147.0.7727.50 | Copyright 2019 The Chromium Authors | `src/custom_property.rs` |
| L0217 | `third_party/blink/renderer/core/css/resolver/style_cascade.h` | 147.0.7727.50 | Copyright 2019 The Chromium Authors | `src/custom_property.rs` |
| L0218 | `third_party/blink/renderer/core/css/css_variable_data.h` | 147.0.7727.50 | Copyright 2015 The Chromium Authors | `src/custom_property.rs` |
| L0219 | `third_party/blink/renderer/core/style/style_variables.h` | 147.0.7727.50 | Copyright 2019 The Chromium Authors | `src/custom_property.rs` |
| L0301 | `ui/gfx/geometry/matrix44.cc` (defines Matrix44::Flatten, Matrix44::Decompose and Matrix44::Zoom) | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/transform_composition.rs` |
| L0302 | `ui/gfx/geometry/transform.cc` (defines Transform::Scale3d, Decompose, Compose, Blend and Accumulate; the zero-box matrix decomposition that the Div file names for a mismatched suffix is not placed in the files read) | 147.0.7727.50 | Copyright 2012 The Chromium Authors | `src/transform_composition.rs` |
| L0303 | `ui/gfx/geometry/quaternion.cc` (defines Quaternion::Slerp and Quaternion::Lerp) | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/transform_composition.rs` |
| L0304 | `ui/gfx/geometry/transform_util.cc` (defines BlendDecomposedTransforms, which Transform::Blend calls) | 147.0.7727.50 | Copyright 2012 The Chromium Authors | `src/transform_composition.rs` |
| L0305 | `ui/gfx/geometry/decomposed_transform.h` (defines the DecomposedTransform components) | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/transform_composition.rs` |
| L0332 | `third_party/blink/renderer/core/css/media_values.cc` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/media_query.rs` |
| L0333 | `third_party/blink/renderer/platform/geometry/blend.h` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/color_function.rs` |
| L0334 | `ui/gfx/animation/keyframe/timing_function.cc` | 147.0.7727.50 | Copyright 2012 The Chromium Authors | `src/animation.rs` |
| L0335 | `ui/gfx/geometry/cubic_bezier.cc` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/animation.rs` |
| L0337 | `third_party/blink/renderer/core/animation/css_transform_interpolation_type.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/animation.rs` |
| L0338 | `third_party/blink/renderer/core/animation/interpolable_value.cc` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/animation_value.rs` |
| L0339 | `third_party/blink/renderer/core/animation/interpolable_color.cc` | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/animation_value.rs` |
| L0340 | `third_party/blink/renderer/core/animation/css_color_interpolation_type.cc` | 147.0.7727.50 | Copyright 2015 The Chromium Authors | `src/animation_value.rs` |
| L0341 | `third_party/blink/renderer/core/css/parser/css_parser_token_stream.h` | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/css_tokens.rs` |
| L0343 | `third_party/blink/renderer/core/css/parser/css_tokenizer.cc` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/css_tokens.rs` |
| L0379 | `base/numerics/angle_conversions.h` | 147.0.7727.50 | Copyright 2024 The Chromium Authors | `src/color_function.rs` |
| L0387 | `third_party/blink/renderer/core/animation/number_property_functions.cc` | 147.0.7727.50 | Copyright 2015 The Chromium Authors | `src/animation_value.rs` |
| L0388 | `third_party/blink/renderer/core/css/conditional_exp_node.cc` | 147.0.7727.50 | Copyright 2025 The Chromium Authors | `src/media_query.rs` |
| L0389 | `third_party/blink/renderer/core/css/css_length_resolver.cc` | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/math.rs` and `src/media_query.rs` |
| L0392 | `third_party/blink/renderer/core/css/css_value_clamping_utils.cc` | 147.0.7727.50 | Copyright 2021 The Chromium Authors | `src/math.rs` |
| L0417 | `third_party/blink/renderer/core/css/parser/css_parser_fast_paths.cc` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/property.rs` |
| L0421 | `third_party/blink/renderer/core/css/properties/css_color_function_parser.cc` | 147.0.7727.50 | Copyright 2023 The Chromium Authors | `src/color_function.rs` |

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

### `third_party/blink/renderer/core/css/css_math_expression_node.cc` (L0015)

Revision 147.0.7727.50. Ported to `src/math.rs`.

```text
Copyright (C) 2011, 2012 Google Inc. All rights reserved.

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

### `third_party/blink/renderer/core/css/media_query_evaluator.cc` (L0019)

Revision 147.0.7727.50. Ported to `src/media_query.rs`.

The header of `third_party/blink/renderer/core/css/media_query_evaluator.cc` at 147.0.7727.50.

```text
CSS Media Query Evaluator

Copyright (C) 2006 Kimmo Kinnunen <kimmo.t.kinnunen@nokia.com>.
Copyright (C) 2013 Apple Inc. All rights reserved.
Copyright (C) 2013 Intel Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL APPLE COMPUTER, INC. OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### `third_party/blink/renderer/core/css/media_query_exp.cc` (L0020)

Revision 147.0.7727.50. Ported to `src/media_query.rs`.

```text
CSS Media Query

Copyright (C) 2006 Kimmo Kinnunen <kimmo.t.kinnunen@nokia.com>.
Copyright (C) 2010 Nokia Corporation and/or its subsidiary(-ies).
Copyright (C) 2013 Apple Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL APPLE COMPUTER, INC. OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### `third_party/blink/renderer/platform/graphics/color.cc` (L0143)

Revision 147.0.7727.50. Ported to `src/animation_value.rs` and `src/color_function.rs`.

```text
Copyright (C) 2003, 2004, 2005, 2006, 2008 Apple Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY APPLE COMPUTER, INC. ``AS IS'' AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL APPLE COMPUTER, INC. OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### `third_party/blink/renderer/platform/graphics/color.h` (L0144)

Revision 147.0.7727.50. Ported to `src/animation_value.rs` and `src/color.rs`.

```text
Copyright (C) 2003, 2004, 2005, 2006, 2010 Apple Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY APPLE COMPUTER, INC. ``AS IS'' AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL APPLE COMPUTER, INC. OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

### `css/css-color/parsing/color-computed-hsl.html` and `css/css-color/parsing/color-valid-hsl.html` and `css/css-color/parsing/color-invalid-hsl.html` and `html/canvas/tools/yaml/fill-and-stroke-styles.yaml` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-1.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-2.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-3.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-4.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-5.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-6.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-7.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-8.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.css-color-4-hsl-9.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-1.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-2.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-3.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-4.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-5.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-6.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsl-clamp-negative-saturation.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsla-clamp-negative-saturation.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsla-1.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsla-2.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsla-clamp-alpha-1.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.hsla-clamp-alpha-2.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgb-eof.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgba-eof.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgba-solid-3.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgba-solid-4.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgba-num-1.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgb-clamp-3.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgb-clamp-4.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.parse.rgb-clamp-5.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.colormix.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.colormix.currentcolor.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.relativecolor.html` and `html/canvas/element/fill-and-stroke-styles/2d.fillStyle.relativecolor.currentcolor.html` (L0251, L0252, L0253, L0261, L0265, L0266, L0267, L0268, L0269, L0270, L0271, L0272, L0273, L0274, L0275, L0276, L0277, L0278, L0279, L0280, L0281, L0282, L0283, L0284, L0285, L0286, L0287, L0288, L0289, L0290, L0291, L0292, L0293, L0294, L0295, L0296, L0297)

Revision 09d377d9438dc95267369f74a073acd81bdde38f. Ported to `src/color_spaces.rs` and `src/hsl_color.rs`.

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

### `modules/skcms/skcms.cc` (L0307)

Revision 2b5c647f2843dae179b02e10e267403e6e80ce29. Ported to `src/color_function.rs`.

The header of `modules/skcms/skcms.cc` as read at the revision above, then Skia's LICENSE, to which the header points. The revision is the one read; the revision the port was made from is not recorded.

```text
Copyright 2018 Google Inc.

Use of this source code is governed by a BSD-style license that can be
found in the LICENSE file.

Skia's LICENSE file:

Copyright (c) 2011 Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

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

### `third_party/blink/renderer/core/css/style_color.h` (L0330)

Revision 147.0.7727.50. Ported to `src/color.rs`.

The header of `third_party/blink/renderer/core/css/style_color.h` at 147.0.7727.50.

```text
Copyright (C) 2013 Google Inc. All rights reserved.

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

### `src/core/SkSwizzlePriv.h` (L0378)

Revision 2b5c647f2843dae179b02e10e267403e6e80ce29. Ported to `src/color_function_tests.rs`.

The header of `src/core/SkSwizzlePriv.h` as read at the revision above, then Skia's LICENSE, to which the header points. The revision is the one read; the revision the port was made from is not recorded.

```text
Copyright 2016 Google Inc.

Use of this source code is governed by a BSD-style license that can be
found in the LICENSE file.

Skia's LICENSE file:

Copyright (c) 2011 Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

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

### `third_party/blink/renderer/core/css/css_math_expression_node.h` (L0391)

Revision 147.0.7727.50. Ported to `src/math.rs`.

The header of `third_party/blink/renderer/core/css/css_math_expression_node.h` at 147.0.7727.50.

```text
Copyright (C) 2011, 2012 Google Inc. All rights reserved.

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

### `include/core/SkColorSpace.h` (L0408)

Revision 2b5c647f2843dae179b02e10e267403e6e80ce29. Ported to `src/color_function.rs`.

The header of `include/core/SkColorSpace.h` as read at the revision above, then Skia's LICENSE, to which the header points. The revision is the one read; the revision the port was made from is not recorded.

```text
Copyright 2016 Google Inc.

Use of this source code is governed by a BSD-style license that can be
found in the LICENSE file.

Skia's LICENSE file:

Copyright (c) 2011 Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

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

### `include/private/base/SkFixed.h` (L0410)

Revision 2b5c647f2843dae179b02e10e267403e6e80ce29. Ported to `src/color_function.rs`.

The header of `include/private/base/SkFixed.h` as read at the revision above, then Skia's LICENSE, to which the header points. The revision is the one read; the revision the port was made from is not recorded.

```text
Copyright 2006 The Android Open Source Project

Use of this source code is governed by a BSD-style license that can be
found in the LICENSE file.

Skia's LICENSE file:

Copyright (c) 2011 Google Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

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

## Earlier versions

Earlier versions of `div-style` contained code ported from the upstream files below. The ledger
records the commit that replaced each Div file with Div's own code. The notices stay for the
versions that contained the files.

| Ledger id | File | Revision | Ported to | Replaced in |
| --- | --- | --- | --- | --- |
| L0114 | `third_party/blink/renderer/platform/fonts/font_family.h` | 147.0.7727.50 | `src/font_types.rs` | 3ecacde19674 |
| L0116 | `third_party/blink/renderer/platform/fonts/font_orientation.h` | 147.0.7727.50 | `src/enums.rs` | 3ecacde19674 |

Notice for L0114:

```text
Copyright (C) 2003, 2006, 2008 Apple Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY APPLE COMPUTER, INC. ``AS IS'' AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL APPLE COMPUTER, INC. OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

Notice for L0116:

```text
Copyright (C) 2010 Apple Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:
1. Redistributions of source code must retain the above copyright
   notice, this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.

THIS SOFTWARE IS PROVIDED BY APPLE COMPUTER, INC. ``AS IS'' AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED.  IN NO EVENT SHALL APPLE COMPUTER, INC. OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL,
EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY
OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
