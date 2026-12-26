# A check that a window gets the system's focus (26 December 2026)

- **Before:** nothing proved it. The C and C++ window examples accept both states, and `tools/ffi/verify_native_window.py` read only their exit codes.
- **The tool now reads what each example prints** and puts frames, input, focus, blur and window focus into its report. A missing or changed line fails.
- **`--require-active-window`** accepts only an active window: `window_focus=1` with 4 `focus` and 3 `blur` events. A window often appears, and draws, before the system activates it, so with this option the examples wait for the focus before their own steps. If it never comes, the time limit ends them and the check says why.
- **Hardening job:** Xvfb alone gives no window the focus. Those steps stay as they are. A new step first runs the check without a window manager and expects it to fail for that reason. Then `tools/platform/x11_window_manager.sh` starts openbox, waits until it answers as a window manager does (`_NET_SUPPORTING_WM_CHECK`), and the check must pass with software and with Mesa OpenGL.
- **A page too:** `crates/divui/tests/x11_focus.rs` opens a window with `App::run`. xdotool clicks a text field, which must get its `focus` event and draw its `:focus` style, then types a letter, which must arrive in the field. It opens a window only where `DIV_X11_INPUT` is set. Elsewhere the same steps go to a document without a window.
- **Windows:** the job prints the numbers and doesn't require them. One hosted run had the focus (4, 3, 1), which is too little for a required check.
- **Run without an X server:** the tool's 8 unit tests on Windows and Linux; both examples compile without warnings; the page test without a window on Windows, and its X11 part only compiled, on Linux; the window manager script and the tool with stand-in programs.
- **Only a hosted run can show:** openbox activating a real Div window, and xdotool's click and key arriving.
- **Gaps:** the page test reads the frame that the document drew, not the pixels of the X window. It doesn't take the focus away again. XWayland under Weston and other window managers have no such check.
