# Files, addresses and servers an app does not control (26 December 2026)

Branch `fix/hard-files`, on `next`. Eight findings of a review: images, HTTP, files and web fonts.

- **Large pictures** (`div-paint`): a picture may have at most 536,870,911 pixels, the 2 GB one raster image can
  hold. Above that its load ends with `error`. Animation frames, scaled copies and the pixels read for a patch are in
  memory the system may refuse; before, a GIF of a few bytes that claimed 65535 by 65535 pixels ended the app. The
  colour conversion of canvas pictures (`div-canvas`) does the same.
- **WOFF 1.0 fonts** (`div-text`): the table directory is added up first, and more than 128 MB is `InputTooLarge`, the
  limit the WOFF 2 decoder has. An uncompressed table counts with its length in the file.
- **NUL in a family name or language** (`div-text`): such a family is not installed and such a language is `und`.
- **File dialogs** (`div-platform`, `divui`): "All files" is `*` and no longer `*.*`, which hid a `Makefile` on Linux.
  Linux patterns find capital and small letters (`*.[jJ][pP][gG]`). A save dialog on Windows adds no extension `*`.
- **`max_body(n)`** (`divui`): a body of exactly `n` bytes is read; one byte more is `BodyTooLarge(n)`.
- **Images from a silent server** (`divui`): the load fails after 60 seconds without a byte, and after ten minutes in
  any case. A request that already runs still cannot be cancelled when its element goes.
- **Paths on a share** (`divui`): `\\?\UNC\server\share` gets the URL `file://server/share`, and a host is percent-decoded,
  so `\\wsl$\` works too.
- **Markdown example**: an address that names another computer (`//host/...`, `file://host/...`, also written with
  backslashes or `%2F`) is not read. The library still reads `file://host/...`, since a path on a share is written that
  way; the documentation of paths in `src` says to check addresses in text from others.

## Left

- A path on a volume without a drive letter (`\\?\Volume{...}`) has no `file:` URL that Div reads back.
- The memory limit of a font collection counts the bytes of the files, not what they decode to.
- No dialog was opened on Linux; the patterns are checked by tests of the functions that build them.

## Verification

TESTS
