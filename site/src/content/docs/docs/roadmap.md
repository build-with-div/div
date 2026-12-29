---
title: Roadmap
description: What is in the first alpha and what comes next.
---

Div is in its first alpha. Dates are not promised, and the plan can
change. The [features page](/features/) lists everything with its state today.

## 0.1.0-alpha.1: Windows and Linux

- The `div` CLI: `new`, `dev` (rebuild and restart on save; changed CSS files
  without a restart) and `build`.
- Elements with HTML's names and behavior: forms, labels, links, dialogs, popovers
  and native controls, and a browser preset for their look.
- Stylesheets with the cascade, layers, custom properties, media queries, and
  states such as `:hover` and `:focus-visible`; transitions, animations and
  scroll timelines; anchor positioning.
- Inline SVG, a 2D canvas, and `<video>` for frames that your app decodes.
- Printing to a PDF file or pictures.
- Windows, a menu bar, context menus, file dialogs, clipboard, desktop
  notifications, a tray icon, async tasks, an HTTP client and WebSockets.
- Contrast themes, and roles, names and states for screen readers.
- Headless UI tests with pixel snapshots.
- A [component library](/components/) based on shadcn/ui designs, with dialogs,
  menus, select, tooltip and toast.

[The release](https://github.com/build-with-div/div/releases/tag/v0.1.0-alpha.1)
has eleven demo programs to try without building anything.

## Next

- **macOS.** The code is written and compiles; the next step is running it on Macs.
- **ARM**, on Windows, Linux and Apple silicon.
- Reloading markup and styles without a restart.

## Later

- Video frames in YUV and in graphics memory. Div will not include a decoder or
  a player.

Not promised in alpha: a stable API, signed installers or auto-update.

The detailed plan is
[`docs/alpha/plan.md`](https://github.com/build-with-div/div/blob/main/docs/alpha/plan.md)
in the repository.
