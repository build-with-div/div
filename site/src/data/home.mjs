// What the home page draws and lists. scripts/home.test.mjs compares the
// dimension lines with the source of the scenes, site/showcase/src.

/**
 * Dimension lines around a picture. `from` and `to` are pixels of the view,
 * `label` is the declaration in the source that makes the length.
 */
export const app = {
  width: 1180,
  height: 720,
  dimensions: [
    { side: 'top', from: 0, to: 232, label: 'width: 232px' },
    { side: 'top', from: 232, to: 1180, label: 'flex-grow: 1' },
    { side: 'left', from: 0, to: 720, label: 'height: 720px' },
    { side: 'bottom', from: 256, to: 844, label: 'flex-grow: 1' },
    { side: 'bottom', from: 860, to: 1156, label: 'width: 296px' },
  ],
};
export const example = {
  width: 440,
  height: 220,
  dimensions: [{ side: 'top', from: 40, to: 400, label: 'width: 360px' }],
};

export const features = [
  {
    icon: 'palette',
    title: 'Styled with CSS',
    body: "CSS properties and values, checked when you compile. Flexbox, grid, borders and web fonts follow the browser's rules and are tested against Chromium.",
  },
  {
    icon: 'app-window',
    title: 'Native, no webview',
    body: 'Div lays out and paints your views itself, with Skia. You ship one executable, not a browser.',
  },
  {
    icon: 'package-check',
    title: 'Batteries included',
    body: 'Windows, menus, file dialogs, notifications, clipboard, HTTP and async tasks are part of the framework.',
  },
  {
    icon: 'flask-conical',
    title: 'Testable by default',
    body: 'Mount views headless, click and type like a user, and compare frames with pixel snapshots.',
  },
  {
    icon: 'terminal',
    title: 'One CLI',
    body: 'div new, dev and build: start an app, rebuild on save, and package a release.',
  },
  {
    icon: 'monitor',
    title: 'Windows and Linux',
    body: 'Both are supported by the first alpha. The code for macOS is written, but has never run on a Mac.',
  },
];

// `library` tiles show components from div-components; `example` tiles
// are small apps built from elements plus those components.
export const tiles = [
  { name: 'notifications', kind: 'example', caption: 'Example: elements and Button', alt: 'An example built from elements: a notifications panel with two messages and a Mark all as read button' },
  { name: 'buttons', kind: 'library', caption: 'Library: Button', alt: 'The Button component in the default, secondary, outline, ghost, destructive and link styles' },
  { name: 'team', kind: 'example', caption: 'Example: elements and Button', alt: 'An example built from elements: a team list with initials, names, roles and an Invite people button' },
  { name: 'badges', kind: 'library', caption: 'Library: Badge', alt: 'The Badge component in the default, secondary, outline, destructive, ghost and link styles' },
  { name: 'stat', kind: 'example', caption: 'Example: elements only', alt: 'An example built from elements: a monthly revenue figure with a bar' },
  { name: 'settings', kind: 'library', caption: 'Library: Label and Separator', alt: 'The Label and Separator components: a label and description above horizontal and vertical separators' },
];
