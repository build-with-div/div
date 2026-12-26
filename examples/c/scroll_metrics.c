/* Keep consumer checks active when the SDK is built with NDEBUG. */
#ifdef NDEBUG
#undef NDEBUG
#endif
#include <assert.h>
#include <stdio.h>
#include <string.h>

#include "device_pixels.h"
#include "divui.h"

static DivUiUtf8 utf8(const char* value) {
  DivUiUtf8 result = {(const uint8_t*)value, strlen(value)};
  return result;
}

static void property(DivUiElement* element, DivUiStyleProperty id, const char* literal) {
  DivUiStyleValue value;
  DivUiStatus status = divui_style_value_parse(id, utf8(literal), &value);
  if (status != DIVUI_OK)
    fprintf(stderr, "scroll property %d literal '%s': %d\n", id, literal, status);
  assert(status == DIVUI_OK);
  assert(divui_element_set_property(element, id, &value) == DIVUI_OK);
  if (value.tag == DIVUI_STYLE_VALUE_COMPOUND)
    assert(divui_style_compound_destroy((DivUiStyleCompound*)value.data.compound) == DIVUI_OK);
}

static DivUiScrollMetricsV1 metrics(DivUiElement* element) {
  DivUiScrollMetricsV1 value = {sizeof(value), DIVUI_ABI_VERSION, 0.0, 0.0, 0.0, 0.0};
  uint8_t found = 0;
  assert(divui_element_get_scroll_metrics_v1(element, &value, &found) == DIVUI_OK);
  assert(found == 1);
  return value;
}

static DivUiStyleValue overflow_value(int value) {
  DivUiStyleValue result;
  memset(&result, 0, sizeof(result));
  result.tag = DIVUI_STYLE_VALUE_ENUM;
  result.data.enum_value = value;
  return result;
}

typedef struct NestedScrollCallback {
  DivUiElement* viewport;
  unsigned calls;
} NestedScrollCallback;

static void nested_clicked(DivUiEvent* event, void* data) {
  NestedScrollCallback* state = (NestedScrollCallback*)data;
  assert(event->event_type == DIVUI_EVENT_CLICK);
  assert(divui_element_scroll_to(state->viewport, 1000.0, 1000.0) == DIVUI_OK);
  ++state->calls;
}

static void nested(double scale) {
  DivUiDocumentConfig config = {sizeof(config),
                                DIVUI_ABI_VERSION,
                                {320.0, 240.0, (uint32_t)(320.0 * scale), (uint32_t)(240.0 * scale),
                                 scale, DIVUI_VIEWPORT_LOGICAL, 0}};
  DivUiDocument* document = NULL;
  DivUiElement* root = NULL;
  DivUiElement* viewport = NULL;
  DivUiElement* child = NULL;
  assert(divui_document_create(&config, &document) == DIVUI_OK);
  assert(divui_document_root(document, &root) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_DIV, &viewport) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_DIV, &child) == DIVUI_OK);
  assert(divui_element_append_child(root, viewport) == DIVUI_OK);
  assert(divui_element_append_child(viewport, child) == DIVUI_OK);
  property(viewport, DIVUI_STYLE_PROPERTY_POSITION, "absolute");
  property(viewport, DIVUI_STYLE_PROPERTY_LEFT, "40px");
  property(viewport, DIVUI_STYLE_PROPERTY_TOP, "40px");
  property(viewport, DIVUI_STYLE_PROPERTY_WIDTH, "80px");
  property(viewport, DIVUI_STYLE_PROPERTY_HEIGHT, "80px");
  property(viewport, DIVUI_STYLE_PROPERTY_PADDING, "10px");
  property(viewport, DIVUI_STYLE_PROPERTY_BORDER, "3px solid orange");
  property(viewport, DIVUI_STYLE_PROPERTY_OVERFLOW, "hidden");
  property(viewport, DIVUI_STYLE_PROPERTY_SCROLLBAR_WIDTH, "none");
  property(child, DIVUI_STYLE_PROPERTY_WIDTH, "130px");
  property(child, DIVUI_STYLE_PROPERTY_HEIGHT, "120px");
  DivUiScrollMetricsV1 original = metrics(viewport);
  assert(original.client_width == 100.0 && original.client_height == 100.0);
  assert(original.scroll_width == 150.0 && original.scroll_height == 140.0);
  NestedScrollCallback state = {viewport, 0};
  DivUiListener* listener = NULL;
  assert(divui_element_add_event_listener(viewport, DIVUI_EVENT_CLICK, 0, nested_clicked, &state,
                                          &listener) == DIVUI_OK);
  DivUiEvent event;
  memset(&event, 0, sizeof(event));
  event.struct_size = sizeof(event);
  event.abi_version = DIVUI_ABI_VERSION;
  event.event_type = DIVUI_EVENT_CLICK;
  assert(divui_document_dispatch_event(document, viewport, &event) == DIVUI_OK);
  assert(state.calls == 1);
  double x = 0.0, y = 0.0;
  /* The border and the offset are whole device pixels. */
  const double border = border_device(3.0, scale);
  const double end_x = rounded_device(150.0, scale) - rounded_device(100.0, scale);
  const double end_y = rounded_device(140.0, scale) - rounded_device(100.0, scale);
  assert(divui_element_get_scroll_offset(viewport, &x, &y) == DIVUI_OK &&
         x == css_offset(end_x, scale) && y == css_offset(end_y, scale));
  DivUiRect bounds;
  assert(divui_element_get_bounds(child, &bounds) == DIVUI_OK &&
         bounds.x == css_pixels(50.0 * scale + border - end_x, scale) &&
         bounds.y == css_pixels(50.0 * scale + border - end_y, scale));
  property(viewport, DIVUI_STYLE_PROPERTY_DIRECTION, "rtl");
  assert(divui_element_scroll_to(viewport, -1000.0, 1000.0) == DIVUI_OK);
  assert(divui_element_get_scroll_offset(viewport, &x, &y) == DIVUI_OK &&
         x == css_offset(-(double)(int64_t)(50.0 * scale), scale) && y == css_offset(end_y, scale));
  property(child, DIVUI_STYLE_PROPERTY_WIDTH, "30px");
  property(child, DIVUI_STYLE_PROPERTY_HEIGHT, "20px");
  assert(divui_element_get_scroll_offset(viewport, &x, &y) == DIVUI_OK && x == 0.0 && y == 0.0);
  DivUiScrollMetricsV1 small = metrics(viewport);
  assert(small.scroll_width == 100.0 && small.scroll_height == 100.0);
  property(viewport, DIVUI_STYLE_PROPERTY_WIDTH, "140px");
  property(viewport, DIVUI_STYLE_PROPERTY_HEIGHT, "140px");
  DivUiScrollMetricsV1 resized = metrics(viewport);
  assert(resized.client_width == 160.0 && resized.client_height == 160.0);
  assert(resized.scroll_width == 160.0 && resized.scroll_height == 160.0);
  assert(original.scroll_width == 150.0 && original.scroll_height == 140.0);
  assert(divui_listener_destroy(listener) == DIVUI_OK);
  assert(divui_element_destroy(child) == DIVUI_OK);
  assert(divui_element_destroy(viewport) == DIVUI_OK);
  assert(divui_element_destroy(root) == DIVUI_OK);
  assert(divui_document_destroy(document) == DIVUI_OK);
  printf("native C nested scroll metrics: scale=%g passed\n", scale);
}

static void viewport(double scale) {
  DivUiDocumentConfig config = {sizeof(config),
                                DIVUI_ABI_VERSION,
                                {320.0, 240.0, (uint32_t)(320.0 * scale), (uint32_t)(240.0 * scale),
                                 scale, DIVUI_VIEWPORT_LOGICAL, 0}};
  DivUiDocument* document = NULL;
  DivUiElement* root = NULL;
  DivUiElement* page = NULL;
  DivUiElement* content = NULL;
  assert(divui_document_create(&config, &document) == DIVUI_OK);
  assert(divui_document_root(document, &root) == DIVUI_OK);
  /* The document element is the scrolling element: the page's overflow,
   * scroll position and client and scroll sizes are its. */
  assert(divui_document_element(document, &page) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_DIV, &content) == DIVUI_OK);
  assert(divui_element_append_child(root, content) == DIVUI_OK);
  property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_X, "auto");
  property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_Y, "auto");
  property(content, DIVUI_STYLE_PROPERTY_POSITION, "absolute");
  property(content, DIVUI_STYLE_PROPERTY_LEFT, "27px");
  property(content, DIVUI_STYLE_PROPERTY_TOP, "22px");
  property(content, DIVUI_STYLE_PROPERTY_WIDTH, "300px");
  property(content, DIVUI_STYLE_PROPERTY_HEIGHT, "224px");

  /* Pinned Chromium 147 at real zoom (--force-device-scale-factor) has paired
   * 15px gutters. Gutters and scroll offsets are whole device pixels (15.2 and
   * 22.4 at 1.25x). crates/divui/tests/scroll_metrics_oracle.rs compares every
   * value with tests/fidelity/fixtures/scroll-metrics-v1.
   * No explicit document update is needed for the query. */
  DivUiScrollMetricsV1 original = metrics(page);
  const double bar = rounded_device(15.0, scale);
  const double client_width = 320.0 * scale - bar, client_height = 240.0 * scale - bar;
  const double width = client_width / scale, height = client_height / scale;
  assert(original.client_width == width && original.client_height == height);
  assert(original.scroll_width == 327.0 && original.scroll_height == 246.0);
  assert(divui_element_scroll_to(page, 1000.0, 1000.0) == DIVUI_OK);
  double x = -1.0;
  double y = -1.0;
  assert(divui_element_get_scroll_offset(page, &x, &y) == DIVUI_OK &&
         x == css_offset(rounded_device(327.0, scale) - rounded_device(width, scale), scale) &&
         y == css_offset(rounded_device(246.0, scale) - rounded_device(height, scale), scale));

  property(content, DIVUI_STYLE_PROPERTY_WIDTH, "80px");
  property(content, DIVUI_STYLE_PROPERTY_HEIGHT, "40px");
  assert(divui_element_get_scroll_offset(page, &x, &y) == DIVUI_OK && x == 0.0 && y == 0.0);
  DivUiScrollMetricsV1 small = metrics(page);
  assert(small.client_width == 320.0 && small.client_height == 240.0);
  assert(small.scroll_width == 320.0 && small.scroll_height == 240.0);
  assert(original.client_width == width && original.scroll_width == 327.0);

  /* Direct typed values change one axis without changing the other. */
  DivUiStyleValue horizontal = overflow_value(DIVUI_OVERFLOW_SCROLL);
  DivUiStyleValue vertical = overflow_value(DIVUI_OVERFLOW_HIDDEN);
  assert(divui_element_set_property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_X, &horizontal) ==
         DIVUI_OK);
  assert(divui_element_set_property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_Y, &vertical) == DIVUI_OK);
  DivUiScrollMetricsV1 asymmetric = metrics(page);
  assert(asymmetric.client_width == 320.0 && asymmetric.client_height == height);
  assert(asymmetric.scroll_width == 320.0 && asymmetric.scroll_height == height);
  DivUiStyleValue invalid = overflow_value(99);
  assert(divui_element_set_property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_X, &invalid) ==
         DIVUI_ERROR_INVALID_ARGUMENT);
  asymmetric = metrics(page);
  assert(asymmetric.client_width == 320.0 && asymmetric.client_height == height);

  property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_Y, "scroll");
  DivUiScrollMetricsV1 forced = metrics(page);
  assert(forced.client_width == width && forced.client_height == height);
  assert(forced.scroll_width == width && forced.scroll_height == height);

  property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_X, "hidden");
  property(page, DIVUI_STYLE_PROPERTY_OVERFLOW_Y, "hidden");
  property(content, DIVUI_STYLE_PROPERTY_WIDTH, "300px");
  property(content, DIVUI_STYLE_PROPERTY_HEIGHT, "224px");
  DivUiScrollMetricsV1 hidden = metrics(page);
  assert(hidden.client_width == 320.0 && hidden.client_height == 240.0);
  assert(hidden.scroll_width == 327.0 && hidden.scroll_height == 246.0);
  assert(divui_element_scroll_to(page, 1000.0, 1000.0) == DIVUI_OK);
  assert(divui_element_get_scroll_offset(page, &x, &y) == DIVUI_OK &&
         x == css_offset(rounded_device(327.0, scale) - rounded_device(320.0, scale), scale) &&
         y == css_offset(rounded_device(246.0, scale) - rounded_device(240.0, scale), scale));

  config.viewport.logical_width = 360.0;
  config.viewport.logical_height = 260.0;
  config.viewport.physical_width = (uint32_t)(360.0 * scale);
  config.viewport.physical_height = (uint32_t)(260.0 * scale);
  assert(divui_document_set_viewport(document, &config) == DIVUI_OK);
  assert(divui_element_get_scroll_offset(page, &x, &y) == DIVUI_OK && x == 0.0 && y == 0.0);
  DivUiScrollMetricsV1 resized = metrics(page);
  assert(resized.client_width == 360.0 && resized.client_height == 260.0);
  assert(resized.scroll_width == 360.0 && resized.scroll_height == 260.0);

  assert(divui_element_detach(content) == DIVUI_OK);
  uint8_t found = 1;
  assert(divui_element_get_scroll_metrics_v1(content, &resized, &found) == DIVUI_OK);
  assert(found == 0 && resized.client_width == 0.0 && resized.client_height == 0.0);
  assert(resized.scroll_width == 0.0 && resized.scroll_height == 0.0);
  assert(divui_element_append_child(root, content) == DIVUI_OK);
  property(content, DIVUI_STYLE_PROPERTY_DISPLAY, "none");
  found = 1;
  assert(divui_element_get_scroll_metrics_v1(content, &resized, &found) == DIVUI_OK && found == 0);

  assert(divui_element_destroy(content) == DIVUI_OK);
  assert(divui_element_destroy(page) == DIVUI_OK);
  assert(divui_element_destroy(root) == DIVUI_OK);
  assert(divui_document_destroy(document) == DIVUI_OK);
  assert(original.client_width == width && original.scroll_height == 246.0);
  printf("native C scroll metrics: scale=%g passed\n", scale);
}

typedef DivUiStatus (*DimensionQuery)(DivUiElement*, int32_t*);

static void integer_dimensions(DivUiElement* element,
                               int32_t width,
                               int32_t height,
                               int32_t scroll_width,
                               int32_t scroll_height) {
  const DimensionQuery queries[] = {
      divui_element_get_client_width_v1, divui_element_get_client_height_v1,
      divui_element_get_scroll_width_v1, divui_element_get_scroll_height_v1};
  const int32_t expected[] = {width, height, scroll_width, scroll_height};
  for (size_t i = 0; i < sizeof(queries) / sizeof(queries[0]); ++i) {
    /* A scalar output has no version prefix. Only these four bytes may change. */
    struct Output {
      int32_t value;
      uint8_t tail[12];
    } output;
    output.value = INT32_MIN;
    memset(output.tail, 0x6d, sizeof(output.tail));
    assert(queries[i](element, NULL) == DIVUI_ERROR_INVALID_ARGUMENT);
    assert(queries[i](element, &output.value) == DIVUI_OK);
    assert(output.value == expected[i]);
    for (size_t j = 0; j < sizeof(output.tail); ++j)
      assert(output.tail[j] == 0x6d);
  }
}

static void integer_api(double scale) {
  DivUiDocumentConfig config = {sizeof(config),
                                DIVUI_ABI_VERSION,
                                {320.0, 240.0, (uint32_t)(320.0 * scale), (uint32_t)(240.0 * scale),
                                 scale, DIVUI_VIEWPORT_LOGICAL, 0}};
  DivUiDocument* document = NULL;
  DivUiDocument* other_document = NULL;
  DivUiElement* root = NULL;
  DivUiElement* other_root = NULL;
  DivUiElement* page = NULL;
  DivUiElement* other_page = NULL;
  DivUiElement* scroller = NULL;
  DivUiElement* content = NULL;
  DivUiElement* inline_element = NULL;
  assert(divui_document_create(&config, &document) == DIVUI_OK);
  assert(divui_document_root(document, &root) == DIVUI_OK);
  /* The document element's client and scroll sizes are the viewport's. */
  assert(divui_document_element(document, &page) == DIVUI_OK);
  integer_dimensions(page, 320, 240, 320, 240);
  assert(divui_element_create(document, DIVUI_ELEMENT_DIV, &scroller) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_DIV, &content) == DIVUI_OK);
  assert(divui_element_append_child(root, scroller) == DIVUI_OK);
  assert(divui_element_append_child(scroller, content) == DIVUI_OK);
  property(scroller, DIVUI_STYLE_PROPERTY_WIDTH, "100.5px");
  property(scroller, DIVUI_STYLE_PROPERTY_HEIGHT, "80.5px");
  property(scroller, DIVUI_STYLE_PROPERTY_BORDER, "2px solid black");
  property(scroller, DIVUI_STYLE_PROPERTY_OVERFLOW, "scroll");
  property(scroller, DIVUI_STYLE_PROPERTY_SCROLLBAR_WIDTH, "auto");
  property(content, DIVUI_STYLE_PROPERTY_WIDTH, "200.5px");
  property(content, DIVUI_STYLE_PROPERTY_HEIGHT, "160.5px");
  /* The scrollbar is a whole number of device pixels: 85x65 at 1.25x and 1.5x. */
  const double bar = rounded_device(15.0, scale);
  const double width = 100.5 * scale - bar, height = 80.5 * scale - bar;
  integer_dimensions(scroller, whole_pixels(width, scale), whole_pixels(height, scale), 201, 161);
  DivUiScrollMetricsV1 raw = metrics(scroller);
  assert(raw.client_width == width / scale && raw.client_height == height / scale);
  assert(raw.scroll_width == 200.5 && raw.scroll_height == 160.5);
  property(scroller, DIVUI_STYLE_PROPERTY_TRANSFORM, "scale(2,3)");
  integer_dimensions(scroller, whole_pixels(width, scale), whole_pixels(height, scale), 201, 161);
  DivUiScrollMetricsV1 transformed = metrics(scroller);
  assert(transformed.client_width == raw.client_width);
  assert(transformed.client_height == raw.client_height);
  assert(transformed.scroll_width == raw.scroll_width);
  assert(transformed.scroll_height == raw.scroll_height);
  DivUiRect bounds;
  assert(divui_element_get_bounds(scroller, &bounds) == DIVUI_OK);
  const double borders = 2.0 * border_device(2.0, scale);
  assert(bounds.width == css_pixels(2.0 * (100.5 * scale + borders), scale));
  assert(bounds.height == css_pixels(3.0 * (80.5 * scale + borders), scale));
  property(scroller, DIVUI_STYLE_PROPERTY_OVERFLOW, "hidden");
  integer_dimensions(scroller, 101, 81, 201, 161);
  raw = metrics(scroller);
  assert(raw.client_width == 100.5 && raw.client_height == 80.5);
  assert(raw.scroll_width == 200.5 && raw.scroll_height == 160.5);

  assert(divui_element_create(document, DIVUI_ELEMENT_SPAN, &inline_element) == DIVUI_OK);
  assert(divui_element_append_child(root, inline_element) == DIVUI_OK);
  assert(divui_element_set_text(inline_element, utf8("native inline")) == DIVUI_OK);
  integer_dimensions(inline_element, 0, 0, 0, 0);
  property(inline_element, DIVUI_STYLE_PROPERTY_DISPLAY, "inline-block");
  assert(divui_element_set_text(inline_element, utf8("")) == DIVUI_OK);
  property(inline_element, DIVUI_STYLE_PROPERTY_WIDTH, "40.5px");
  property(inline_element, DIVUI_STYLE_PROPERTY_HEIGHT, "20.5px");
  integer_dimensions(inline_element, 41, 21, 41, 21);
  assert(divui_element_detach(inline_element) == DIVUI_OK);
  integer_dimensions(inline_element, 0, 0, 0, 0);

  config.viewport.logical_width = 96.0;
  config.viewport.logical_height = 48.0;
  config.viewport.physical_width = (uint32_t)(96.0 * scale);
  config.viewport.physical_height = (uint32_t)(48.0 * scale);
  assert(divui_document_create(&config, &other_document) == DIVUI_OK);
  assert(divui_document_root(other_document, &other_root) == DIVUI_OK);
  assert(divui_document_element(other_document, &other_page) == DIVUI_OK);
  integer_dimensions(other_page, 96, 48, 96, 48);
  assert(divui_element_append_child(other_root, inline_element) == DIVUI_ERROR_WRONG_DOCUMENT);
  integer_dimensions(inline_element, 0, 0, 0, 0);
  integer_dimensions(other_page, 96, 48, 96, 48);
  assert(divui_element_append_child(root, inline_element) == DIVUI_OK);
  integer_dimensions(inline_element, 41, 21, 41, 21);
  property(inline_element, DIVUI_STYLE_PROPERTY_DISPLAY, "contents");
  integer_dimensions(inline_element, 0, 0, 0, 0);
  property(inline_element, DIVUI_STYLE_PROPERTY_DISPLAY, "none");
  integer_dimensions(inline_element, 0, 0, 0, 0);
  assert(divui_element_remove(inline_element) == DIVUI_OK);
  const DimensionQuery queries[] = {
      divui_element_get_client_width_v1, divui_element_get_client_height_v1,
      divui_element_get_scroll_width_v1, divui_element_get_scroll_height_v1};
  for (size_t i = 0; i < sizeof(queries) / sizeof(queries[0]); ++i) {
    int32_t unchanged = -113;
    assert(queries[i](inline_element, &unchanged) == DIVUI_ERROR_STALE_HANDLE);
    assert(unchanged == -113);
  }
  assert(divui_element_destroy(inline_element) == DIVUI_OK);
  assert(divui_element_destroy(content) == DIVUI_OK);
  assert(divui_element_destroy(scroller) == DIVUI_OK);
  assert(divui_element_destroy(page) == DIVUI_OK);
  assert(divui_element_destroy(root) == DIVUI_OK);
  assert(divui_document_destroy(document) == DIVUI_OK);
  assert(divui_element_destroy(other_page) == DIVUI_OK);
  assert(divui_element_destroy(other_root) == DIVUI_OK);
  assert(divui_document_destroy(other_document) == DIVUI_OK);
  printf("native C integer dimensions: scale=%g passed\n", scale);
}

static void integer_table_api(void) {
  DivUiDocumentConfig config = {
      sizeof(config), DIVUI_ABI_VERSION, {320.0, 240.0, 320, 240, 1.0, DIVUI_VIEWPORT_LOGICAL, 0}};
  DivUiDocument* document = NULL;
  DivUiElement* root = NULL;
  DivUiElement* table = NULL;
  DivUiElement* caption = NULL;
  DivUiElement* group = NULL;
  DivUiElement* row = NULL;
  DivUiElement* cell = NULL;
  assert(divui_document_create(&config, &document) == DIVUI_OK);
  assert(divui_document_root(document, &root) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_TABLE, &table) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_TABLE_CAPTION, &caption) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_TABLE_BODY, &group) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_TABLE_ROW, &row) == DIVUI_OK);
  assert(divui_element_create(document, DIVUI_ELEMENT_TABLE_CELL, &cell) == DIVUI_OK);
  assert(divui_element_append_child(root, table) == DIVUI_OK);
  assert(divui_element_append_child(table, caption) == DIVUI_OK);
  assert(divui_element_append_child(table, group) == DIVUI_OK);
  assert(divui_element_append_child(group, row) == DIVUI_OK);
  assert(divui_element_append_child(row, cell) == DIVUI_OK);
  property(table, DIVUI_STYLE_PROPERTY_WIDTH, "120px");
  property(table, DIVUI_STYLE_PROPERTY_BOX_SIZING, "border-box");
  property(table, DIVUI_STYLE_PROPERTY_BORDER_SPACING, "0px");
  property(table, DIVUI_STYLE_PROPERTY_BORDER, "2px solid black");
  property(caption, DIVUI_STYLE_PROPERTY_HEIGHT, "12px");
  property(cell, DIVUI_STYLE_PROPERTY_HEIGHT, "20px");
  integer_dimensions(table, 120, 36, 118, 32);
  integer_dimensions(caption, 120, 12, 120, 12);
  integer_dimensions(group, 116, 20, 116, 20);
  integer_dimensions(row, 116, 20, 116, 20);
  integer_dimensions(cell, 116, 20, 116, 20);
  property(table, DIVUI_STYLE_PROPERTY_TRANSFORM, "translate(20px,7px)");
  integer_dimensions(table, 120, 36, 118, 32);
  assert(divui_element_remove(caption) == DIVUI_OK);
  integer_dimensions(table, 120, 24, 116, 20);
  property(table, DIVUI_STYLE_PROPERTY_BORDER_COLLAPSE, "collapse");
  int32_t width = 0;
  int32_t height = 0;
  assert(divui_element_get_client_width_v1(table, &width) == DIVUI_OK && width == 120);
  assert(divui_element_get_client_height_v1(cell, &height) == DIVUI_OK && height == 20);
  assert(divui_element_destroy(cell) == DIVUI_OK);
  assert(divui_element_destroy(row) == DIVUI_OK);
  assert(divui_element_destroy(group) == DIVUI_OK);
  assert(divui_element_destroy(caption) == DIVUI_OK);
  assert(divui_element_destroy(table) == DIVUI_OK);
  assert(divui_element_destroy(root) == DIVUI_OK);
  assert(divui_document_destroy(document) == DIVUI_OK);
}

int main(void) {
  const double scales[] = {1.0, 1.25, 1.5, 2.0, 3.0};
  for (size_t i = 0; i < sizeof(scales) / sizeof(scales[0]); ++i) {
    viewport(scales[i]);
    nested(scales[i]);
    integer_api(scales[i]);
  }
  integer_table_api();
  return 0;
}
