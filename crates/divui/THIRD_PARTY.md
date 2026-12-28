# Third-party notices for divui

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

`divui` contains code ported from the upstream files below, at the revisions
shown. Their notices follow, as their licences require. Each row's ledger id is
its entry in `licensing/ledger.toml`.

## Files under the Chromium licence

These files say they are governed by a BSD-style licence found in Chromium's
`LICENSE` file, which follows the table.

| Ledger id | File | Revision | Copyright | Ported to |
| --- | --- | --- | --- | --- |
| L0034 | `third_party/blink/renderer/core/input/pointer_event_manager.cc` | 147.0.7727.50 | The Chromium Authors | `src/pointer_dispatch.rs` |
| L0164 | `ui/events/event.cc` | 147.0.7727.50 | The Chromium Authors | `src/click_count.rs` |
| L0320 | `third_party/blink/renderer/core/events/pointer_event_factory.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/events.rs` |
| L0369 | `ui/events/gesture_detection/gesture_detector.cc` | 147.0.7727.50 | Copyright 2014 The Chromium Authors | `src/click_count.rs` |
| L0385 | `third_party/blink/common/input/web_mouse_wheel_event.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/document.rs` |
| L0420 | `components/input/mouse_wheel_event_queue.cc` | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/document.rs` |
| L0423 | `ui/events/event_constants.h` | 147.0.7727.50 | Copyright 2012 The Chromium Authors | `src/click_count.rs` |
| L0485 | `third_party/blink/renderer/core/input/mouse_event_manager.cc` (a second record of the file of L0033, which is retired) | 147.0.7727.50 | Copyright 2016 The Chromium Authors | `src/events.rs` and `src/pointer_dispatch.rs` |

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

### `third_party/blink/renderer/core/dom/events/event_target.cc` (L0023)

Revision 147.0.7727.50. Ported to `src/document.rs` and `src/events.rs`.

The header of `third_party/blink/renderer/core/dom/events/event_target.cc` at 147.0.7727.50.

```text
Copyright (C) 1999 Lars Knoll (knoll@kde.org)
          (C) 1999 Antti Koivisto (koivisto@kde.org)
          (C) 2001 Dirk Mueller (mueller@kde.org)
Copyright (C) 2004, 2005, 2006, 2007 Apple Inc. All rights reserved.
Copyright (C) 2006 Alexey Proskuryakov (ap@webkit.org)
          (C) 2007, 2008 Nikolas Zimmermann <zimmermann@kde.org>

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

### `rendering.html` (L0178)

Revision 2026-12-09. Ported to `src/user_agent/html.css`.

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

### `html/semantics/interactive-elements/the-dialog-element/dialog-showModal.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-close.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-close-event.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-cancel-events.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-cancel-preventDefault.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-canceling.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-return-value.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-focusing-steps-disconnected.html` and `html/semantics/interactive-elements/the-dialog-element/dialog-focusing-steps-prevent-autofocus.html` and `html/semantics/interactive-elements/the-dialog-element/focus-after-close.html` and `html/semantics/interactive-elements/the-dialog-element/modal-dialog-ancestor-is-inert.html` and `html/semantics/interactive-elements/the-dialog-element/remove-dialog-should-unblock-document.html` and `html/semantics/interactive-elements/the-dialog-element/closed-dialog-does-not-block-mouse-events.html` and `html/semantics/interactive-elements/the-dialog-element/non-modal-dialog-does-not-block-mouse-events.html` and `html/semantics/interactive-elements/the-dialog-element/inert-node-is-unfocusable.html` and `common/top-layer.js` and `close-watcher/resources/helpers.js` and `html/interaction/focus/the-autofocus-attribute/resources/utils.js` (L0184, L0185, L0186, L0187, L0188, L0189, L0190, L0191, L0193, L0194, L0195, L0196, L0197, L0198, L0199, L0200, L0201, L0202)

Revision 09d377d9438dc95267369f74a073acd81bdde38f. Ported to `tests/dialog_wpt.rs`.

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

### `third_party/blink/renderer/core/input/event_handler.cc` (L0486)

Revision 147.0.7727.50. Ported to `src/pointer_dispatch.rs`.

The header of `third_party/blink/renderer/core/input/event_handler.cc` at 147.0.7727.50.

```text
Copyright (C) 2006, 2007, 2008, 2009, 2010, 2011 Apple Inc. All rights
reserved.
Copyright (C) 2006 Alexey Proskuryakov (ap@webkit.org)
Copyright (C) 2012 Digia Plc. and/or its subsidiary(-ies)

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

## Bundled material

| Material | Version | License | Where | How it is used |
| --- | --- | --- | --- | --- |
| `variabletest_box.ttf` | Chromium WPT | SIL OFL 1.1 | `crates/div-text/tests/data/`, `crates/divui/examples/data/` | Unmodified test and example fixture. |
