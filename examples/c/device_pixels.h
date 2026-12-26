/* Sizes at a fractional scale factor, as Chromium 147 gives them. Pages are
 * laid out in device pixels: a scrollbar is a whole number of them (rounded),
 * a border too (rounded down, but at least one), and a scroll offset ends on
 * one. The recorded values are in
 * tests/fidelity/fixtures/c-example-geometry-v1, and
 * crates/divui/tests/c_example_geometry.rs compares Div with each of them. */
#ifndef DIV_EXAMPLES_DEVICE_PIXELS_H_
#define DIV_EXAMPLES_DEVICE_PIXELS_H_

#include <stdint.h>

/* A bound in CSS pixels: a 32-bit float times 1/scale. */
static inline float css_pixels(double device, double scale) {
  return (float)device * (1.0f / (float)scale);
}

/* A scroll offset in CSS pixels: a 32-bit float of the quotient. */
static inline float css_offset(double device, double scale) {
  return (float)(device / scale);
}

/* `clientWidth` and its relatives are whole CSS pixels. */
static inline int32_t whole_pixels(double device, double scale) {
  return (int32_t)(device / scale + 0.5);
}

/* Device pixels of a scrollbar or a scroll offset of so many CSS pixels. */
static inline double rounded_device(double css, double scale) {
  return (double)(int64_t)(css * scale + 0.5);
}

/* Device pixels of a border that is so many CSS pixels wide. */
static inline double border_device(double css, double scale) {
  double device = (double)(int64_t)(css * scale);
  return css > 0.0 && device < 1.0 ? 1.0 : device;
}

#endif
