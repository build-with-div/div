# Third-party notices for div-compositor

<!-- Generated from licensing/ledger.toml by tools/licensing/generate_notices.py. Do not edit by hand. -->

| Material | Version | License | Where | How it is used |
| --- | --- | --- | --- | --- |
| ash | 0.38.0+1.3.281 | MIT OR Apache-2.0 | Cargo package ash, checksum in Cargo.lock. The MIT text is copied from LICENSE-MIT. | Runtime Vulkan loading and Vulkan API bindings. App and demo packaging collect both licences from the package. |
| Vulkan Memory Allocator | a6bfc237255a6bac1513f7c1ebde6d8aed6b5191 | MIT | Skia 2b5c647f2843dae179b02e10e267403e6e80ce29 DEPS, vulkanmemoryallocator | Ganesh Vulkan allocation, compiled into Skia. Packaged in LICENSE-vulkan. |
| Vulkan headers in Skia | VK_HEADER_VERSION 313 | Apache-2.0 AND BSD-3-Clause | Skia 2b5c647f2843dae179b02e10e267403e6e80ce29 include/third_party/vulkan | Declarations for Ganesh. Packaged in LICENSE-vulkan with the directory licence and the Apache-2.0 header notices. |
| Vulkan headers in Skia | VK_HEADER_VERSION 347 | Apache-2.0 AND BSD-3-Clause | Registry skia-bindings 0.97.2, Skia 3f465e408337f13a543849ec70c767b2c5e6eeb3, include/third_party/vulkan, last changed at bf15cfab3bc0242fa854483cf8a36571c3331858 | Declarations for the registry build of Ganesh. Packaged with the allocator in LICENSE-vulkan-0.97.2. |
