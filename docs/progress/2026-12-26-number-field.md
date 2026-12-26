# Bound number, email, date and time fields keep what is being typed (2026-12-26)

Owning subsystem: divui, `prop:value` in `view!` (`crates/divui/src/attribute.rs`),
and div-engine, the value of a control (`crates/div-engine/src/text_caret.rs`).

## What an app saw

A field bound to a signal that its own `input` event writes, the usual pattern
of `examples/guides/forms.rs`, lost characters while the user typed:

- number: "1.5" became 15, "-5" became 5, and "1.05" with an `f64` signal
  became 105;
- email: a space typed before the address moved the caret to the end, so " c"
  before "a@b" gave "a@bc";
- date: deleting the month emptied the day and the year too, also when only
  another field of the same form was typed in; typing the year 2031 left no
  date;
- time: with a signal that prints seconds ("05:45:00"), "1145" gave 04:05;
- `minlength` never failed, because every keystroke counted as the program's.

## Cause

The binding wrote the value back after every event. The setter compares with
the text the field shows, which can differ from its value: "1." is the value 1,
"-" and a date without its month are the value "". It therefore replaced the
shown text, and in a date field dropped the parts being edited. A direct
`Element::set_control_value` does the same, and for a partly filled date the
recording `date-fields-v1` shows that Chromium does so too; that is unchanged.

## Repair

`prop:value` now uses `Engine::follow_control_value`. A text, date or time
field that already has the value keeps its text, caret, edited parts and the
fact that the user changed it last. The HTML Standard's `value` setter moves the
caret only when the value differs from the old one, and "too short" and "too
long" ask whether a user edit changed the value last. While the user edits, the
same number as Rust prints it ("1" for "1.0") and the same time in another
spelling count as the same value. A different value is written as before.
The value is compared before HTML's value sanitization too: a user can type
"1.e5", which a program cannot set, and a text signal emptied the field there.

## Tests

`crates/divui/tests/controlled_fields.rs`: 12 tests, of which 8 fail with the
old binding, 7 of them with the losses above. The other 4 hold what must not
change: a value that differs is written, a direct set empties a partly filled
date.

Windows, `cargo test -p div-engine -p divui -p div-components` with the features
`divui/async,divui/http,divui/testing`: the library tests of the three packages
and 37 named test files about controls, forms, selection and `view!`, among them
`text_entry_oracle`, `text_control_oracle` and `date_fields_oracle`: 890 passed,
0 failed, 2 ignored. After a later merge of the shared branch, the library tests
and the 14 of these files nearest to the change: 704 passed, 0 failed, 1 ignored.
The other test files and Linux were not run.

## What is left

- No recording shows what Chromium does when a page writes the value back into a
  number or email field while the user types. The rule above follows the HTML
  Standard, "The input element" (`value`) and "Constraints" (too short, too
  long).
- Setting a signal to "" that is already "" does not empty a field that shows
  "-" or a partly filled date. Resetting the form or `set_control_value("")` does.
- An app that turns a text that is no number yet into 0 writes a different value,
  which replaces the "-". The page about `input` says to keep the last number.
- `prop:value` on a `select` works as before; with `multiple` it chooses one
  option.

## Sources

Original work.
