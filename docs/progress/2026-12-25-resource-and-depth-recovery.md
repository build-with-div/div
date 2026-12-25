# Assets and deep authored trees — 25 December 2026

- Resource providers run without a provider-registry borrow. Under `PanicPolicy::Report`, a provider panic reports an error and its image follows the normal broken-image path without skipping other pending loads. Broken fonts keep using normal font matching fallback.
- Mount and component-listener traversal use heap-backed work lists for view fragments. Engine removal/move discovery walks DOM descendants and generated controls in the old preorder without recursion.
- Evidence: HTML §4.8.4.3.5 (broken images), CSS Fonts §4.3 and §5.2 (`broken_only` in the existing Chrome font fixture), DOM §4.4 (text content in tree order).
- Named gap: arbitrary-depth layout, paint and accessibility construction have not been qualified; the regression tests cover view mounting and DOM removal, not rendering a 4,096-element chain.

## Sources

Original work.

Windows: `div.py cargo resilience test -p divui --features async,windows,menu --test resource_and_depth`: 3 passed, headless (~29 s test time on the shared host).
