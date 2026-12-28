# Third-party notices for div-engine

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

`div-engine` contains code ported from the upstream files below, at the revisions
shown. Their notices follow, as their licences require. Each row's ledger id is
its entry in `licensing/ledger.toml`.

## Files under the Chromium licence

These files say they are governed by a BSD-style licence found in Chromium's
`LICENSE` file, which follows the table.

| Ledger id | File | Revision | Copyright | Ported to |
| --- | --- | --- | --- | --- |
| L0002 | `cc/input/input_handler.cc` | 147.0.7727.50 | The Chromium Authors | `src/lib.rs` |
| L0003 | `cc/input/scroll_snap_data.cc` | 147.0.7727.50 | The Chromium Authors | `src/scroll_button.rs` |
| L0004 | `cc/input/scroll_utils.cc` | 147.0.7727.50 | The Chromium Authors | `src/lib.rs` and `src/scroll_button.rs` |
| L0012 | `third_party/blink/renderer/core/animation/timing_calculations.cc` | 147.0.7727.50 | The Chromium Authors | `src/animation.rs` |
| L0024 | `third_party/blink/renderer/core/dom/scroll_button_pseudo_element.cc` | 147.0.7727.50 | The Chromium Authors | `src/scroll_button.rs` |
| L0034 | `third_party/blink/renderer/core/input/pointer_event_manager.cc` | 147.0.7727.50 | The Chromium Authors | `src/interaction.rs` and `src/lib.rs` |
| L0059 | `third_party/blink/renderer/core/layout/geometry/physical_rect.h` | 147.0.7727.50 | The Chromium Authors | `src/hit_geometry.rs` and `src/lib.rs` |
| L0099 | `third_party/blink/renderer/core/resize_observer/resize_observer_utilities.cc` | 147.0.7727.50 | The Chromium Authors | `src/resize_observation.rs` |
| L0171 | `ui/gfx/geometry/clamp_float_geometry.h` | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/hit_geometry.rs` |
| L0206 | `third_party/blink/renderer/core/html/canvas/canvas_rendering_context_host.cc` | 147.0.7727.50 | Copyright The Chromium Authors | `src/canvas_element.rs` |
| L0216 | `third_party/blink/renderer/core/css/resolver/style_cascade.cc` (The revert/revert-layer rollback in crates/div-engine/src/rule_cascade.rs also draws on this file. That file is not listed, so that its other, unrelated port claims stay in the provenance baseline.) | 147.0.7727.50 | Copyright 2019 The Chromium Authors | `src/authored_source.rs` and `src/custom_properties.rs` |
| L0217 | `third_party/blink/renderer/core/css/resolver/style_cascade.h` | 147.0.7727.50 | Copyright 2019 The Chromium Authors | `src/custom_properties.rs` |
| L0301 | `ui/gfx/geometry/matrix44.cc` (defines Matrix44::Flatten, Matrix44::Decompose and Matrix44::Zoom) | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/hit_geometry.rs` |
| L0302 | `ui/gfx/geometry/transform.cc` (defines Transform::Scale3d, Decompose, Compose, Blend and Accumulate; the zero-box matrix decomposition that the Div file names for a mismatched suffix is not placed in the files read) | 147.0.7727.50 | Copyright 2012 The Chromium Authors | `src/hit_geometry.rs` |
| L0320 | `third_party/blink/renderer/core/events/pointer_event_factory.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/interaction.rs` |
| L0367 | `third_party/blink/renderer/core/resize_observer/resize_observation.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/resize_observation.rs` |
| L0381 | `cc/input/scroll_utils.h` | 147.0.7727.50 | Copyright 2020 The Chromium Authors | `src/keyboard_scroll.rs`, `src/lib.rs` and `src/scroll_button.rs` |
| L0386 | `third_party/blink/renderer/core/animation/animation_time_delta.h` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/animation_timeline.rs` |
| L0426 | `third_party/blink/renderer/core/animation/scroll_snapshot_timeline.cc` | 147.0.7727.50 | Copyright 2023 The Chromium Authors | `src/animation.rs` |
| L0427 | `third_party/blink/renderer/core/animation/scroll_snapshot_timeline.h` | 147.0.7727.50 | Copyright 2023 The Chromium Authors | `src/animation_timeline.rs` |
| L0428 | `third_party/blink/renderer/core/animation/scroll_timeline.cc` | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/animation_timeline.rs` |
| L0429 | `third_party/blink/renderer/core/animation/timeline_range.cc` | 147.0.7727.50 | Copyright 2023 The Chromium Authors | `src/animation_timeline.rs` |
| L0430 | `third_party/blink/renderer/core/layout/forms/layout_fieldset.cc` | 147.0.7727.50 | Copyright 2018 The Chromium Authors | `src/element_dimensions.rs` |
| L0433 | `third_party/blink/renderer/core/scroll/scroll_into_view_util.cc` | 147.0.7727.50 | Copyright 2022 The Chromium Authors | `src/scroll_into_view.rs` |
| L0482 | `ui/gfx/geometry/axis_transform2d.h` | 147.0.7727.50 | Copyright 2017 The Chromium Authors | `src/hit_geometry.rs` |
| L0485 | `third_party/blink/renderer/core/input/mouse_event_manager.cc` (a second record of the file of L0033, which is retired) | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/keyboard_scroll.rs` and `src/lib.rs` |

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

### `third_party/blink/renderer/core/animation/animation.cc` (L0010)

Revision 147.0.7727.50. Ported to `src/animation.rs`.

The header of `third_party/blink/renderer/core/animation/animation.cc` at 147.0.7727.50.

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

### `third_party/blink/renderer/platform/geometry/layout_unit.h` (L0137)

Revision 147.0.7727.50. Ported to `src/lib.rs`, `src/resize_observation.rs` and `src/scroll_button.rs`.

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

### `rendering.html` (L0178)

Revision 2026-12-09. Ported to `src/dialog.rs`.

The WHATWG licenses the HTML Standard's text under CC BY 4.0 and the portions of it incorporated into source code under the BSD 3-Clause License, whose notice follows.

```text
Copyright (c) WHATWG (Apple, Google, Mozilla, Microsoft)

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from this
   software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.
```

### `third_party/blink/renderer/core/html/canvas/html_canvas_element.h` (L0204)

Revision 147.0.7727.50. Ported to `src/canvas_element.rs`.

```text
Copyright (C) 2004, 2006, 2009, 2010 Apple Inc. All rights reserved.
Copyright (C) 2007 Alp Toker <alp@atoker.com>
Copyright (C) 2010 Torch Mobile (Beijing) Co. Ltd. All rights reserved.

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

### `third_party/blink/renderer/core/html/canvas/html_canvas_element.cc` (L0205)

Revision 147.0.7727.50. Ported to `src/canvas_element.rs`.

```text
Copyright (C) 2004, 2006, 2007 Apple Inc. All rights reserved.
Copyright (C) 2007 Alp Toker <alp@atoker.com>
Copyright (C) 2010 Torch Mobile (Beijing) Co. Ltd. All rights reserved.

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

### `third_party/blink/renderer/core/html/forms/text_field_input_type.cc` (L0321)

Revision 147.0.7727.50. Ported to `src/interaction.rs`.

The header of `third_party/blink/renderer/core/html/forms/text_field_input_type.cc` at 147.0.7727.50.

```text
Copyright (C) 2010 Google Inc. All rights reserved.
Copyright (C) 2011 Apple Inc. All rights reserved.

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

### `third_party/blink/renderer/core/scroll/scrollable_area.cc` (L0368)

Revision 147.0.7727.50. Ported to `src/keyboard_scroll.rs`.

The header of `third_party/blink/renderer/core/scroll/scrollable_area.cc` at 147.0.7727.50.

```text
Copyright (c) 2010, Google Inc. All rights reserved.
Copyright (C) 2008, 2011 Apple Inc. All Rights Reserved.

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

### `third_party/blink/renderer/core/animation/animation.h` (L0425)

Revision 147.0.7727.50. Ported to `src/animation.rs`.

The header of `third_party/blink/renderer/core/animation/animation.h` at 147.0.7727.50.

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

### `third_party/blink/renderer/core/layout/geometry/transform_state.cc` (L0431)

Revision 147.0.7727.50. Ported to `src/scroll_into_view.rs`.

The header of `third_party/blink/renderer/core/layout/geometry/transform_state.cc` at 147.0.7727.50.

```text
Copyright (C) 2011 Apple Inc.  All rights reserved.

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

### `third_party/blink/renderer/core/style/basic_shapes.cc` (L0434)

Revision 147.0.7727.50. Ported to `src/lib.rs`.

The header of `third_party/blink/renderer/core/style/basic_shapes.cc` at 147.0.7727.50.

```text
Copyright (C) 2012 Adobe Systems Incorporated. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

1. Redistributions of source code must retain the above
   copyright notice, this list of conditions and the following
   disclaimer.
2. Redistributions in binary form must reproduce the above
   copyright notice, this list of conditions and the following
   disclaimer in the documentation and/or other materials
   provided with the distribution.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDER "AS IS" AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR
PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY,
OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO,
PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR
TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF
THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF
SUCH DAMAGE.
```

### `third_party/blink/renderer/modules/accessibility/ax_object.cc` (L0445)

Revision 147.0.7727.50. Ported to `src/accessibility.rs`.

The header of `third_party/blink/renderer/modules/accessibility/ax_object.cc` at 147.0.7727.50.

```text
Copyright (C) 2008, 2009, 2011 Apple Inc. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

1.  Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.
2.  Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.
3.  Neither the name of Apple Computer, Inc. ("Apple") nor the names of
    its contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY APPLE AND ITS CONTRIBUTORS "AS IS" AND ANY
EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL APPLE OR ITS CONTRIBUTORS BE LIABLE FOR ANY
DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
