#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "divui.h"

typedef struct NativeContext {
  DivUiDocument* document;
  DivUiElement* card;
  DivUiElement* textarea;
  DivUiListener* input_listener;
  DivUiListener* focus_listener;
  DivUiListener* blur_listener;
  uint32_t input_events;
  uint32_t focus_events;
  uint32_t blur_events;
  uint32_t expected_focus_events;
  uint32_t expected_blur_events;
  uint32_t backend;
  uint64_t frames;
  uint64_t first_hash;
  int failed;
  int resized;
  int window_focused;
  int textarea_focused;
  int needs_active_window;
  int started;
} NativeContext;

static DivUiUtf8 text(const char* value) {
  DivUiUtf8 result = {(const uint8_t*)value, strlen(value)};
  return result;
}

static int check(NativeContext* context, DivUiStatus status) {
  if (status != DIVUI_OK) {
    fprintf(stderr, "native C status: %d\n", status);
    context->failed = 1;
    return 0;
  }
  return 1;
}

static void input_event(DivUiEvent* event, void* user_data) {
  NativeContext* context = (NativeContext*)user_data;
  uint8_t value[6];
  size_t length = 0;
  ++context->input_events;
  const char* values[] = {"one\n", "one\n!", "one\n", "one\n!", "one\n"};
  if (context->input_events > 5) {
    context->failed = 1;
    return;
  }
  const char* expected = values[context->input_events - 1];
  if (event->event_type != DIVUI_EVENT_INPUT || event->target != context->textarea ||
      event->current_target != context->textarea ||
      !check(context,
             divui_element_copy_control_value(context->textarea, value, sizeof(value), &length)) ||
      length != strlen(expected) || memcmp(value, expected, length) != 0)
    context->failed = 1;
  check(context, divui_element_set_attribute(context->card, text("data-input"), text("seen")));
}

static void focus_event(DivUiEvent* event, void* user_data) {
  NativeContext* context = (NativeContext*)user_data;
  if (event->target != context->textarea || event->current_target != context->textarea)
    context->failed = 1;
  if (event->event_type == DIVUI_EVENT_FOCUS)
    ++context->focus_events;
  else if (event->event_type == DIVUI_EVENT_BLUR)
    ++context->blur_events;
  else
    context->failed = 1;
  check(context, divui_element_set_attribute(context->card, text("data-focus"), text("seen")));
}

/* As in Chrome, moving the focus fires focus and blur only while the window has
 * the system's focus. Without it the focused element still changes, and gets
 * its focus event when the window gets the focus. */
static void expect_focus_events(NativeContext* context, uint32_t focus, uint32_t blur) {
  if (context->window_focused) {
    context->expected_focus_events += focus;
    context->expected_blur_events += blur;
  }
  if (context->focus_events != context->expected_focus_events ||
      context->blur_events != context->expected_blur_events)
    context->failed = 1;
}

static void window_focus(NativeContext* context, int focused) {
  if (focused != context->window_focused && context->textarea_focused) {
    context->expected_focus_events += focused ? 1 : 0;
    context->expected_blur_events += focused ? 0 : 1;
  }
  context->window_focused = focused;
  expect_focus_events(context, 0, 0);
}

static void platform_event(DivUiApp* app, const DivUiPlatformEvent* event, void* user_data) {
  NativeContext* context = (NativeContext*)user_data;
  if (event->struct_size < sizeof(*event) || event->abi_version != DIVUI_ABI_VERSION) {
    context->failed = 1;
  }
  if (event->event_type == DIVUI_PLATFORM_BACKEND_CHANGED) {
    if (event->backend != context->backend)
      context->failed = 1;
    DivUiAppRunConfig nested = {sizeof(nested), DIVUI_ABI_VERSION, 0, 0, NULL, NULL};
    if (divui_app_run(app, &nested) != DIVUI_ERROR_REENTRANT ||
        divui_app_destroy(app) != DIVUI_ERROR_INVALID_STATE)
      context->failed = 1;
  }
  if (event->event_type == DIVUI_PLATFORM_RESIZED) {
    DivUiViewportMetrics viewport;
    if (check(context, divui_document_get_viewport(context->document, &viewport)) &&
        viewport.physical_width == event->viewport.physical_width &&
        viewport.physical_height == event->viewport.physical_height &&
        viewport.device_scale_factor == event->viewport.device_scale_factor)
      context->resized = 1;
  }
  if (event->event_type == DIVUI_PLATFORM_FOCUSED)
    window_focus(context, (event->flags & DIVUI_PLATFORM_FLAG_FOCUSED) != 0);
  if (event->event_type == DIVUI_PLATFORM_PRESENTED) {
    context->frames = event->frame_number;
    const int start =
        !context->started && (context->window_focused || !context->needs_active_window);
    /* The system activates a window after it appears, so often after its first
     * frame. Getting the focus draws another one. */
    if (!start && !context->started && event->frame_number == 1) {
      printf("native C: waiting for the system's focus\n");
      fflush(stdout);
    }
    DivUiBitmap bitmap = {sizeof(bitmap), DIVUI_ABI_VERSION, 0, 0, 0, NULL};
    if (check(context, divui_document_render_rgba(context->document, &bitmap))) {
      uint64_t hash = UINT64_C(14695981039346656037);
      const uint8_t* bytes = divui_buffer_data(bitmap.pixels);
      for (size_t index = 0; index < divui_buffer_length(bitmap.pixels); ++index)
        hash = (hash ^ bytes[index]) * UINT64_C(1099511628211);
      check(context, divui_buffer_destroy(bitmap.pixels));
      if (start) {
        context->started = 1;
        context->first_hash = hash;
        check(context, divui_element_focus(context->textarea));
        check(context, divui_element_focus(context->textarea));
        check(context, divui_element_blur(context->textarea));
        check(context, divui_element_blur(context->textarea));
        check(context, divui_element_focus(context->textarea));
        expect_focus_events(context, 2, 1);
        check(context, divui_element_set_attribute(context->card, text("tabindex"), text("-1")));
        check(context, divui_element_focus(context->card));
        DivUiElement* focused = NULL;
        check(context, divui_document_advance_focus(context->document, 1, &focused));
        if (focused != context->textarea)
          context->failed = 1;
        check(context, divui_document_set_modal_root(context->document, context->card));
        check(context, divui_document_set_modal_root(context->document, NULL));
        expect_focus_events(context, 2, 2);
        context->textarea_focused = 1;
        DivUiEvent key = {.struct_size = sizeof(key),
                          .abi_version = DIVUI_ABI_VERSION,
                          .event_type = DIVUI_EVENT_KEY_DOWN,
                          .key_code = 13,
                          .text = text("Enter")};
        check(context, divui_document_dispatch_key_input_v1(context->document, &key, text("\r")));
        key.event_type = DIVUI_EVENT_KEY_UP;
        check(context, divui_document_dispatch_key_input_v1(context->document, &key, text("\r")));
        check(context, divui_document_dispatch_text_input_v1(context->document, text("!")));
        if (context->input_events != 2)
          context->failed = 1;
        DivUiEditCommandV1 edit = {sizeof(edit),
                                   DIVUI_ABI_VERSION,
                                   DIVUI_EDIT_DELETE,
                                   DIVUI_TEXT_BACKWARD,
                                   DIVUI_TEXT_GRAPHEME,
                                   0,
                                   {0, 0}};
        check(context, divui_element_edit_text_v1(context->textarea, &edit));
        edit.command = DIVUI_EDIT_UNDO;
        check(context, divui_element_edit_text_v1(context->textarea, &edit));
        edit.command = DIVUI_EDIT_REDO;
        check(context, divui_element_edit_text_v1(context->textarea, &edit));
        edit.command = DIVUI_EDIT_SELECT_ALL;
        check(context, divui_element_edit_text_v1(context->textarea, &edit));
        if (context->input_events != 5)
          context->failed = 1;
        DivUiStyleValue color = {0};
        color.tag = DIVUI_STYLE_VALUE_COLOR;
        color.data.color = (DivUiColor){0, 0, 255, 255};
        check(context, divui_element_set_property(context->card,
                                                  DIVUI_STYLE_PROPERTY_BACKGROUND_COLOR, &color));
      } else if (context->started) {
        if (hash == context->first_hash)
          context->failed = 1;
        check(context, divui_app_request_exit(app));
      }
    }
  }
  if (context->failed)
    divui_app_request_exit(app);
}

/* window [BACKEND [active]]: with "active" the steps wait until the system
 * activates the window, however long that takes. */
int main(int argc, char** argv) {
  NativeContext context = {0};
  context.backend = argc > 1 ? (uint32_t)atoi(argv[1]) : DIVUI_BACKEND_SOFTWARE;
  context.needs_active_window = argc > 2 && strcmp(argv[2], "active") == 0;
  DivUiAppConfig config = {
      sizeof(config), DIVUI_ABI_VERSION, text("Div native C"), 240, 120, context.backend, 0};
  DivUiApp* app = NULL;
  DivUiElement* root = NULL;
  if (!check(&context, divui_app_create(&config, &app)) ||
      !check(&context, divui_app_document(app, &context.document)) ||
      !check(&context, divui_document_root(context.document, &root)) ||
      !check(&context, divui_element_create(context.document, DIVUI_ELEMENT_DIV, &context.card)) ||
      !check(&context, divui_element_append_child(root, context.card)))
    return 1;
  DivUiStyleValue length = {0};
  DivUiStyleValue display = {0};
  display.tag = DIVUI_STYLE_VALUE_ENUM;
  display.data.enum_value = DIVUI_DISPLAY_BLOCK;
  check(&context, divui_element_set_property(context.card, DIVUI_STYLE_PROPERTY_DISPLAY, &display));
  length.tag = DIVUI_STYLE_VALUE_LENGTH;
  length.data.length = (DivUiLength){100.0f, DIVUI_LENGTH_PX};
  check(&context, divui_element_set_property(context.card, DIVUI_STYLE_PROPERTY_WIDTH, &length));
  length.data.length.value = 60.0f;
  check(&context, divui_element_set_property(context.card, DIVUI_STYLE_PROPERTY_HEIGHT, &length));
  DivUiStyleValue color = {0};
  color.tag = DIVUI_STYLE_VALUE_COLOR;
  color.data.color = (DivUiColor){255, 0, 0, 255};
  check(&context,
        divui_element_set_property(context.card, DIVUI_STYLE_PROPERTY_BACKGROUND_COLOR, &color));
  check(&context,
        divui_element_create(context.document, DIVUI_ELEMENT_TEXTAREA, &context.textarea));
  check(&context, divui_element_append_child(root, context.textarea));
  check(&context, divui_element_set_control_value(context.textarea, text("one")));
  check(&context, divui_element_set_selection(context.textarea, 3, 3));
  check(&context, divui_element_add_event_listener(context.textarea, DIVUI_EVENT_INPUT, 0,
                                                   input_event, &context, &context.input_listener));
  check(&context, divui_element_add_event_listener(context.textarea, DIVUI_EVENT_FOCUS, 0,
                                                   focus_event, &context, &context.focus_listener));
  check(&context, divui_element_add_event_listener(context.textarea, DIVUI_EVENT_BLUR, 0,
                                                   focus_event, &context, &context.blur_listener));
  DivUiAppRunConfig run = {sizeof(run), DIVUI_ABI_VERSION, 0, 0, platform_event, &context};
  check(&context, divui_app_run(app, &run));
  if (divui_app_run(app, &run) != DIVUI_ERROR_INVALID_STATE)
    context.failed = 1;
  check(&context, divui_app_destroy(app));
  check(&context, divui_document_update(context.document));
  check(&context, divui_listener_destroy(context.input_listener));
  check(&context, divui_listener_destroy(context.focus_listener));
  check(&context, divui_listener_destroy(context.blur_listener));
  check(&context, divui_element_destroy(context.textarea));
  check(&context, divui_element_destroy(context.card));
  check(&context, divui_element_destroy(root));
  check(&context, divui_document_destroy(context.document));
  printf("native C: backend=%u frames=%llu resized=%d input=%u focus=%u blur=%u window_focus=%d\n",
         context.backend, (unsigned long long)context.frames, context.resized, context.input_events,
         context.focus_events, context.blur_events, context.window_focused);
  return context.failed || context.frames < 2 || !context.resized || context.input_events != 5 ||
         context.focus_events != context.expected_focus_events ||
         context.blur_events != context.expected_blur_events;
}
