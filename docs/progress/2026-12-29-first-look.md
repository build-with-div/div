# Starting the release demos

## Windows diagnostics

`divui` reports errors from app construction and the window loop. With no
console or redirected standard error, a Windows app shows a system message
box with the reason and a next step. `div::run_main` extends this to earlier
setup in Notes, Settings and Motion. Panics that escape still unwind.
Document error handlers keep precedence for contained panics. Headless PNG
renders open no dialog.

On Windows the two tests for the destination and message failed before the
change. `cargo test --locked -p divui --features windows,async --lib --test app_resilience`
passed 226 unit tests and six integration tests, with one existing ignored
test. The tests use a recording callback. The native dialog was not opened.
`cargo test --locked -p notes -p settings -p motion --features windows`
passed 20 tests, with one existing timing test ignored.

## Sources

Original work. Windows console, standard handle and message box APIs through
the existing `windows-sys` dependency.
