---
title: Roadmap
description: What is in the first alpha and what comes next.
---

Div is in its first alpha. Dates are not promised, and the plan can
change. The [features page](/features/) lists everything with its state today.

## alpha.1: Windows and Linux

**Ready to try**

- The `div` CLI: `new`, `dev` (rebuild and restart on save) and `build`.
- HTML elements with their behavior: forms, labels, links, dialogs, popovers
  and native controls, and a browser preset for their look.
- Stylesheets with the cascade, layers, custom properties, media queries, and
  states such as `:hover` and `:focus-visible`; transitions and animations.
- Inline SVG and a 2D canvas.
- Windows, a menu bar, context menus, file dialogs, clipboard, desktop
  notifications, async tasks and an HTTP client.
- Headless UI tests with pixel snapshots.
- A [component library](/components/) based on shadcn/ui designs, with dialogs,
  menus, select, tooltip and toast.

**Before the release**

- New measurements of how close the elements and components are to Chrome, at
  each display scale.
- A tested install on a clean machine.
- Larger sample apps.

## Later

- macOS.
- Reloading markup and styles without a restart.
- A tray icon.
- A guide to making installers with existing Rust tools.
- Video frames from your own player in a `video` element. Div will not include
  a decoder or a player.

Not promised in alpha: a stable API, signed installers or auto-update.

The detailed plan is
[`docs/alpha/plan.md`](https://github.com/build-with-div/div/blob/main/docs/alpha/plan.md)
in the repository.
