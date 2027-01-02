// The features on the page /features/ that are listed by hand: what an app
// can use, by area and group, and how far each one is. Every square in the
// mosaic is one entry. How to change it: README.md, "The feature list".
//
// An entry is a name, or [name, note]. The key it stands under is its state:
//
//   works      in the code, and an app can use it
//   partly     usable, and the note says what is missing
//   building   being worked on now; the note says what is left
//   notYet     Chrome or other desktop apps have it, and Div does not
//
// Elements, CSS properties, components and ARIA attributes are not typed
// here. They come from elements.json, properties.json and tree.json, which are
// generated from the source; this file only puts them into groups and names
// the exceptions.
//
// `npm test` compares with the source: elements, CSS properties, components,
// SVG elements, pseudo-classes, pseudo-elements and ARIA attributes. It fails
// when one of them is missing here or is listed as working without being in
// the source. A component function belongs to the entry that its name starts
// with, so DialogTitle is a part of Dialog; a new component whose name starts
// like another one (TableOfContents) needs an entry that nobody asks for.
// Every other list (events, values, canvas calls, layout, windows and so on)
// is kept by hand: only duplicates, unknown states and missing notes are
// found. A name in the source does not say that it has an effect either, so
// look for the code that uses it before an entry works.
//
// `find` has other words for an entry that people search for: for a whole
// group a text, for single entries of an area an object from name to words.
// Counts are made when the site is built.

/** Names without spaces, separated by white space. */
const words = (text) => text[0].trim().split(/\s+/);

export const areas = [
  {
    id: 'elements',
    name: 'HTML elements',
    intro: 'The building blocks of a page. Labels, form checks, dialogs and tables behave as in a browser; the browser’s look is a preset that an app can turn on.',
    more: { label: 'Elements reference', href: '/elements/' },
    code: true,
    from: 'elements',
    groups: [
      { name: 'Page and sections', names: words`main nav header footer section article aside div search address hgroup h1 h2 h3 h4 h5 h6 p hr blockquote pre figure figcaption center` },
      {
        name: 'Text',
        names: words`span a strong em small b i u s strike tt code kbd samp var sub sup q del ins mark abbr cite dfn time data bdi bdo br wbr ruby rt rp`,
        // Div has no kind of its own for these: like every unknown name they
        // make an inline element, and the browser look has a rule for them.
        works: [
          ['<acronym>', 'With the browser look a title gives it a dotted underline'],
          ['<big>', 'With the browser look it makes text larger'],
          ['<nobr>', 'With the browser look its text does not wrap'],
        ],
      },
      { name: 'Lists', names: words`ul ol menu li dl dt dd` },
      { name: 'Tables', names: words`table caption colgroup col thead tbody tfoot tr td th` },
      { name: 'Forms', names: words`form label input button select option optgroup textarea fieldset legend datalist output meter progress` },
      { name: 'Interactive', names: words`details summary dialog` },
      { name: 'Pictures and media', names: words`img canvas svg picture source video audio iframe object embed` },
      { name: 'Old tags, hidden by default', names: words`basefont noembed noframes param` },
      {
        name: 'Input types',
        works: words`type=text type=password type=email type=search type=tel type=url type=number type=checkbox type=radio type=file type=submit type=reset type=button type=hidden`,
        partly: [
          ['type=range', 'Drag and keys work; vertical sliders and tick marks are missing'],
          ['type=color', 'Works; the open picker has a look of its own'],
          ['type=date', 'Works; the open picker has a look of its own'],
          ['type=time', 'With the browser look, else a text field; the open picker has a look of its own'],
          ['type=month', 'With the browser look, else a text field; the open picker has a look of its own'],
          ['type=week', 'With the browser look, else a text field; the open picker has a look of its own'],
          ['type=datetime-local', 'With the browser look, else a text field; the open picker has a look of its own'],
          ['type=image', 'Submits its form, but its picture is not drawn'],
        ],
      },
      {
        name: 'In Chrome, not in Div',
        absent: words`map area template slot track selectedcontent geolocation font marquee dir`,
      },
    ],
    notes: {
      a: 'Takes focus and clicks; your code opens the address',
      option: 'In a <select> with the browser look, and in a <datalist>',
      optgroup: 'In a <select> with the browser look',
      output: 'Its value is its text; a form reset gives the first text back',
      picture: 'Chooses by media, type, size and display scale',
      source: 'In a <picture>',
      summary: 'A press, Enter or Space opens it. The triangle comes with the browser look',
    },
    find: {
      a: 'link anchor href hyperlink',
      select: 'dropdown drop-down combobox',
      details: 'disclosure accordion collapse exclusive name',
      output: 'result live region',
      picture: 'srcset responsive image art direction',
      dialog: 'modal',
      img: 'image picture photo',
      input: 'text field',
    },
    partly: {
      center: 'Centers text with the browser look; a table or a block inside it stays at the start',
      q: 'With the browser look it adds quotation marks, always English ones unless you set quotes',
      ruby: 'One base with one annotation; several pairs in one element run together, and it does not break across lines',
      rt: 'One for each <ruby>; several in one run together',
      datalist: 'With the browser look, for text, url, tel and email fields; other fields ignore it',
      video: 'Shows the frames that your app decodes. There is no player: no play, pause, seeking or sound',
      select: 'Complete with the browser look; without it the options are drawn inside the box',
    },
    notYet: {
      audio: 'An empty box. Playing sound is left to your app',
      iframe: 'An empty box. Opening web pages is left out on purpose',
      object: 'An empty box',
      embed: 'An empty box',
    },
  },

  {
    id: 'properties',
    name: 'CSS properties',
    intro: 'How things look and where they go. The names are the ones that Div’s own style parser reads.',
    more: { label: 'Properties reference', href: '/reference/properties/' },
    code: true,
    from: 'properties',
    // `from` names groups of properties.json. A shorthand joins its first
    // longhand. `also` takes a property out of its group there.
    groups: [
      { name: 'Layout and box model', from: ['Layout and box model'], also: words`inline-size block-size zoom field-sizing` },
      { name: 'Flexbox', from: ['Flexbox'] },
      { name: 'Alignment', from: ['Box alignment (flex and grid)'] },
      { name: 'Grid', from: ['Grid'] },
      { name: 'Positioning', from: ['Positioning'], also: words`inset-block-start inset-block-end inset-inline-start inset-inline-end` },
      { name: 'Tables', from: ['Tables'] },
      { name: 'Columns and page breaks', from: ['Multi-column and fragmentation'] },
      { name: 'Typography', from: ['Typography'], also: words`-webkit-line-clamp -webkit-box-orient` },
      { name: 'Color and background', from: ['Color and background'], also: words`color-scheme` },
      { name: 'Borders and outline', from: ['Borders, outline and radius'], also: words`border-start-start-radius border-start-end-radius border-end-start-radius border-end-end-radius` },
      { name: 'Effects and transforms', from: ['Effects (opacity, shadow, filter, transform, clip)'], also: words`backdrop-filter translate rotate scale mix-blend-mode isolation perspective perspective-origin backface-visibility will-change clip` },
      { name: 'Overflow and scrolling', from: ['Overflow and scrolling'], also: words`scroll-snap-type scrollbar-color overscroll-behavior-x overscroll-behavior-y overscroll-behavior-inline overscroll-behavior-block` },
      { name: 'Lists and generated content', from: ['Lists and generated content'], also: words`list-style-type` },
      { name: 'Shapes', from: ['Shapes'] },
      { name: 'SVG', also: words`fill fill-opacity fill-rule stroke stroke-opacity stroke-width stroke-linecap stroke-linejoin stroke-miterlimit stroke-dasharray stroke-dashoffset clip-rule paint-order vector-effect x y cx cy r rx ry stop-color stop-opacity dominant-baseline marker-start marker-mid marker-end` },
      { name: 'Motion', also: words`transition-property transition-duration transition-timing-function transition-delay transition-behavior animation-name animation-duration animation-timing-function animation-delay animation-iteration-count animation-direction animation-fill-mode animation-play-state animation-composition animation-timeline animation-range animation-range-start animation-range-end scroll-timeline scroll-timeline-name scroll-timeline-axis view-timeline view-timeline-name view-timeline-axis view-timeline-inset timeline-scope` },
      { name: 'Interaction and system look', from: ['Interaction'], also: words`user-select touch-action appearance image-rendering caret-color accent-color print-color-adjust forced-color-adjust -webkit-tap-highlight-color all` },
      {
        // Every name without a -webkit- prefix that Chrome 147 lists and
        // Div's parser does not know, then the prefixed ones with a use of
        // their own.
        name: 'In Chrome, not in Div',
        absent: words`
          alignment-baseline
          animation-trigger app-region baseline-shift baseline-source border-image-outset border-image-repeat
          border-image-slice border-image-source border-image-width border-shape buffered-rendering caret-animation
          caret-shape color-interpolation color-interpolation-filters color-rendering
          corner-shape corner-top-shape corner-right-shape corner-bottom-shape
          corner-left-shape corner-block-start-shape corner-block-end-shape corner-inline-start-shape
          corner-inline-end-shape corner-top-left-shape corner-top-right-shape corner-bottom-right-shape
          corner-bottom-left-shape corner-start-start-shape corner-start-end-shape corner-end-start-shape
          corner-end-end-shape d dynamic-range-limit flood-color flood-opacity image-orientation
          interactivity interest-delay interest-delay-start interest-delay-end interpolate-size lighting-color
          list-style-image mask-mode math-depth math-shift math-style object-view-box offset offset-anchor
          offset-distance offset-path offset-position offset-rotate overflow-anchor
          overlay page-orientation reading-flow reading-order
          scroll-initial-target size speak
          timeline-trigger timeline-trigger-activation-range timeline-trigger-activation-range-start
          timeline-trigger-activation-range-end timeline-trigger-active-range timeline-trigger-active-range-start
          timeline-trigger-active-range-end timeline-trigger-name timeline-trigger-source trigger-scope
          view-transition-class view-transition-group
          view-transition-name view-transition-scope
          -webkit-box-reflect -webkit-mask-box-image -webkit-text-security -webkit-user-drag -webkit-user-modify`,
      },
    ],
    notes: {
      hyphens: 'English is built in; other languages need a dictionary from your app',
      '-webkit-font-smoothing': 'No effect, as in Chrome on Windows',
      'text-size-adjust': 'No effect, as in Chrome on Windows',
    },
    find: {
      display: 'grid flex block',
      'color-scheme': 'dark mode',
      direction: 'rtl right-to-left',
      'box-shadow': 'drop shadow',
      'border-radius': 'rounded corners',
    },
    // Rows of the schema that are not CSS names of their own.
    hidden: words`background-layers background-linear-gradient mask-layers border-radius-percent clip-path-inset overflow-clip-box text-emphasis-mark text-emphasis-fill locale word-wrap webkit-box-orient`,
    partly: {
      clear: 'left, right and both; inline-start and inline-end are missing',
      float: 'left and right; inline-start and inline-end are missing',
      container: 'Names, size and inline-size; scroll-state is missing',
      'container-type': 'size and inline-size; scroll-state is missing',
      contain: 'Size, layout and paint; style has no effect, so counters are not kept inside the box',
      'contain-intrinsic-width': 'Lengths work; auto does not remember the last size',
      'contain-intrinsic-height': 'Lengths work; auto does not remember the last size',
      'contain-intrinsic-inline-size': 'Lengths work; auto does not remember the last size',
      'contain-intrinsic-block-size': 'Lengths work; auto does not remember the last size',
      'contain-intrinsic-size': 'Lengths work; auto does not remember the last size',
      zoom: 'Scales boxes and text; pictures and canvases without a set size, and SVG without a viewBox, keep their size',
      mask: 'Pictures, gradients and boxes; luminance masks are missing',
      'mask-clip': 'All boxes; no-clip is missing',
      opacity: 'Fades; but a fixed box in a see-through box is drawn at full strength, and so is an absolutely positioned one in see-through inline text; a see-through box that clips also cuts off a box placed outside it',
      clip: 'Cuts the element, but no fixed box inside; it also makes a stacking context, so z-index inside it no longer reaches outside',
      'clip-path': 'Shapes are always measured from the border box, and a fixed box inside is not cut; shape() is missing',
      'transform-box': 'On HTML boxes; SVG shapes always use the view box',
      'will-change': 'For transforms and filters; opacity and other names do not make a stacking context',
      'scroll-snap-type': 'Works for touch, buttons and scrolling from code; the wheel and the arrow keys snap at every step and can stay on one item',
      'scroll-snap-align': 'Works for touch, buttons and scrolling from code; the wheel and the arrow keys snap at every step and can stay on one item',
      'scroll-snap-stop': 'For scroll buttons and scrolling by an amount from code; a swipe, the wheel and the keys do not stop',
      'white-space': 'The six classic keywords; the newer ones, such as collapse and preserve nowrap, are missing',
      'word-break': 'auto-phrase breaks lines like normal',
      'line-clamp': 'Div shortens the text; Chrome 147 only knows -webkit-line-clamp',
      'text-spacing-trim': 'Only trim-start; full-width punctuation side by side is not closed up',
      'text-emphasis': 'Named shapes and a single character; longer strings are missing, and filled or open alone is always a dot',
      'text-emphasis-style': 'Named shapes and a single character; longer strings are missing, and filled or open alone is always a dot',
      'text-rendering': 'optimizeSpeed works; geometricPrecision has no effect on the text of a page',
      'text-box': 'Needs both parts, as in trim-both cap alphabetic; text in a block inside is not trimmed',
      'text-box-trim': 'On the block that holds the text; text in a block inside it is not trimmed',
      'text-box-edge': 'Two-part values such as cap alphabetic; one word alone counts for both edges, and the ideographic edges act like text',
      'tab-size': 'Right for plain text in a fixed-width font; in other fonts or after an inline element, tab stops are not exact',
      'font-variant': 'All keywords; stylistic(), styleset() and the other functions are missing',
      'font-variant-alternates': 'Only historical-forms; stylistic(), styleset() and the other functions are missing',
      'font-size-adjust': 'A number and from-font; pairs such as cap-height from-font are missing',
      'ruby-align': 'center and space-around only, and only with a set line-height or with line-clamp',
      quotes: 'none and marks that you write; auto always gives English marks',
      'list-style': 'Position and type; no pictures as bullets',
      'text-underline-position': 'auto, under, left and right; from-font has no effect, and two keywords together are missing',
      'paint-order': 'In SVG; on HTML text the outline is always drawn over the fill',
      transition: 'Sizes, spacing, colors, transforms, filters, shadows, clip-path shapes, positions and grid tracks move; path() shapes and pictures jump',
      animation: 'Sizes, spacing, colors, transforms, filters, shadows, clip-path shapes, positions and grid tracks move; path() shapes and pictures jump',
      cursor: 'Named shapes; a picture from url() is not shown, and on Windows some shapes show the arrow',
      'pointer-events': 'auto and none; the values for SVG shapes, such as all, fill and stroke, are missing',
      'content-visibility': 'hidden keeps the box from growing, but its contents are still drawn',
      'position-anchor': 'A name; auto finds no anchor yet, not even the button that opened a popover',
      'margin-trim': 'From Rust code only; a style sheet cannot set it yet',
      'scroll-marker-group': 'From Rust code only, and the markers cannot be styled',
      appearance: 'base-select is missing',
      'backface-visibility': 'Not in every nested 3D case',
      'transform-style': 'preserve-3d is not complete',
      content: 'Text, counters, quotes and attr() in ::before, ::after and ::marker; no pictures',
    },
    notYet: {
      'empty-cells': 'Read, but has no effect',
      'initial-letter': 'Read, but the letter does not grow',
      resize: 'The grip is drawn, but dragging it does nothing',
      'text-combine-upright': 'Read, but has no effect',
      'shape-outside': 'Read, but text does not follow the shape',
      'shape-margin': 'Read, but has no effect',
      'shape-image-threshold': 'Read, but has no effect',
      'scroll-target-group': 'Read, but has no effect',
      'print-color-adjust': 'Read, but has no effect: backgrounds are always printed',
      '-webkit-tap-highlight-color': 'Read, but has no effect',
    },
  },

  {
    id: 'selectors',
    name: 'CSS selectors and rules',
    intro: 'How style sheets pick elements and react to state, window size and theme.',
    more: { label: 'Selectors and state', href: '/reference/selectors/' },
    code: true,
    find: {
      '@media': 'media queries responsive breakpoints dark mode prefers-color-scheme prefers-contrast forced-colors',
      '@container': 'responsive',
      '@font-face': 'web fonts',
      nesting: 'nested rules',
    },
    groups: [
      {
        name: 'Basic selectors',
        works: ['element name', '.class', '#id', '*', '[attribute]', '[attribute=value]', '[attribute~=value]', '[attribute|=value]', '[attribute^=value]', '[attribute$=value]', '[attribute*=value]', 'descendant', 'A > B', 'A + B', 'A ~ B', 'selector lists', 'nesting', '!important'],
      },
      {
        name: 'States and positions',
        works: words`:active :hover :focus :focus-visible :focus-within :checked :indeterminate :disabled :enabled :required :optional :valid :invalid :user-valid :user-invalid :in-range :out-of-range :default :read-only :read-write :placeholder-shown :open :modal :popover-open :link :any-link :root :scope :empty :first-child :last-child :only-child :nth-child() :nth-last-child() :first-of-type :last-of-type :only-of-type :nth-of-type() :nth-last-of-type() :lang() :dir() :is() :where() :not() :has()`,
        partly: [
          [':visited', 'Accepted, but never matches: Div keeps no history of visited links'],
          [':autofill', 'Accepted, but never matches: Div does not fill in forms'],
        ],
        notYet: words`:active-view-transition :active-view-transition-type() :fullscreen :target :target-before :target-current :target-after`,
      },
      {
        name: 'Parts of an element',
        works: words`::before ::after ::first-line ::first-letter ::placeholder ::backdrop`,
        partly: [
          ['::marker', 'Color, font and content without pictures; animations and transitions have no effect'],
          ['::selection', 'Background and text color; text-shadow and text-decoration have no effect'],
        ],
        notYet: words`::checkmark ::column ::details-content ::file-selector-button ::grammar-error ::highlight() ::picker() ::picker-icon ::scroll-button() ::scroll-marker ::scroll-marker-group ::search-text ::spelling-error ::target-text ::view-transition ::view-transition-group() ::view-transition-image-pair() ::view-transition-new() ::view-transition-old() ::-webkit-scrollbar ::-webkit-slider-thumb`,
      },
      {
        name: 'Rules',
        works: words`@layer @property @keyframes @starting-style @position-try`,
        partly: [
          ['@media', 'Size, resolution, colors, color scheme, reduced motion and transparency, contrast, pointer, forced colors and others; not display-mode and the device sizes'],
          ['@scope', 'With a root, a limit and nesting; one that names no root is an error'],
          ['@supports', 'Properties, selectors and font formats; font-tech() is missing'],
          ['@container', 'Size and style queries work; scroll-state queries do not'],
          ['@counter-style', 'For the markers of lists; counter() and counters() do not take its names'],
          ['@page', 'Names from the page property, :first, :left and :right, size, margins and the sixteen margin boxes, for Document::print. Pages of different widths need a forced break between them, and size does not take var()'],
          ['@font-face', 'From files, data: URLs and your app; not from a web server'],
        ],
        notYet: words`@import @namespace @view-transition @font-feature-values @font-palette-values @function`,
      },
    ],
  },

  {
    id: 'values',
    name: 'CSS values',
    intro: 'Units, colors and functions that a style can use.',
    more: { label: 'Values, units and colors', href: '/reference/values/' },
    code: true,
    find: {
      'custom properties': 'css variables',
      'var()': 'css variables custom properties',
      'light-dark()': 'dark mode theme',
      '%': 'percent',
    },
    groups: [
      {
        name: 'Colors',
        works: ['named colors', '#hex', ...words`rgb() hsl() hwb() lab() lch() oklab() oklch() color() color-mix() contrast-color() light-dark()`, 'relative colors (from)', 'currentColor'],
        partly: [['system colors', 'The values of Chrome on Linux; on Windows some differ, such as ButtonFace']],
      },
      {
        name: 'Math',
        works: words`calc() min() max() clamp() round() mod() rem() abs() sign() sin() cos() tan() asin() acos() atan() atan2() pow() sqrt() hypot() log() exp()`,
        notYet: words`progress()`,
      },
      {
        name: 'Pictures and shapes',
        works: ['linear-gradient()', 'radial-gradient()', 'conic-gradient()', 'repeating gradients', ...words`inset() rect() xywh() circle() ellipse() polygon() path()`],
        partly: [['url()', 'In backgrounds, masks, clip-path, SVG paint and fonts; not in filter, cursor or content']],
        notYet: words`image-set() shape() ray()`,
      },
      {
        name: 'Filters and transforms',
        works: words`blur() brightness() contrast() drop-shadow() grayscale() hue-rotate() invert() opacity() saturate() sepia() translate() scale() rotate() skew() matrix() translate3d() scale3d() rotate3d() matrix3d() perspective()`,
      },
      {
        name: 'Other functions',
        works: ['var()', 'custom properties', ...words`minmax() repeat() fit-content() anchor() anchor-size() cubic-bezier() steps() linear()`],
        partly: [
          ['attr()', 'In generated text'],
          ['counter()', 'Numbers, letters and Roman numerals'],
          ['counters()', 'Numbers, letters and Roman numerals'],
        ],
        notYet: words`env() calc-size() if() sibling-index() sibling-count()`,
      },
      {
        name: 'Units',
        works: words`px cm mm in pt pc Q em rem ex rex ch rch ic ric lh rlh vw vh vmin vmax svw svh lvw lvh dvw dvh cqw cqh cqi cqb cqmin cqmax % fr deg rad grad turn s ms dpi dppx`,
        partly: [
          ['vi', 'Always the width, also in vertical writing'],
          ['vb', 'Always the height, also in vertical writing'],
        ],
        notYet: words`cap rcap`,
      },
    ],
  },

  {
    id: 'layout',
    name: 'Layout',
    intro: 'The systems that decide where every box goes.',
    more: { label: 'Layout', href: '/docs/concepts/layout/' },
    find: {
      flexbox: 'flex',
      'multiple columns': 'multicol multi-column',
      'z-index and stacking': 'layers',
      'layout in real device pixels at any display scale': 'hidpi high dpi retina',
      'right-to-left text': 'rtl bidi arabic hebrew',
      'mixed directions': 'rtl bidi',
      'container size queries': 'responsive',
    },
    groups: [
      {
        name: 'Layout systems',
        find: 'display',
        works: ['block', 'inline text', 'inline-block', 'flexbox', 'CSS grid', 'subgrid', 'tables', 'merged table borders', 'multiple columns', 'floats', 'lists', 'display: contents'],
        notYet: ['shapes around floats', 'display: ruby', 'MathML formulas'],
      },
      {
        name: 'Positioning',
        works: ['relative', 'absolute', 'fixed', 'sticky', 'z-index and stacking', 'top layer for dialogs and popovers'],
        partly: [['anchor positioning', 'With areas, functions and fallback positions; a popover does not find its button by itself, and a box with a grid area of its own is placed in the whole grid']],
      },
      {
        name: 'Sizing and scale',
        works: ['min, max and fit-content', 'aspect-ratio', 'box-sizing', 'container size queries', 'content-sized fields', 'layout in real device pixels at any display scale'],
      },
      {
        name: 'Scrolling',
        works: ['scroll containers', 'smooth scrolling', 'scrollbar gutter and width', 'scroll into view', 'overscroll', ['boxes sized to content with scrollbars', 'In vertical writing the scrollbar is still left out']],
        partly: [
          ['scroll snap', 'Works for touch, buttons and scrolling from code; the wheel and the arrow keys snap at every step and can stay on one item'],
          ['scroll buttons', 'From Rust code only; a style sheet cannot make or style them'],
        ],
      },
      {
        name: 'Direction',
        works: ['right-to-left text', 'vertical writing', 'mixed directions'],
        partly: [['ruby annotations', 'One base with one annotation for each <ruby>; it does not break across lines']],
      },
    ],
  },

  {
    id: 'text',
    name: 'Text, fonts and editing',
    intro: 'Shaping, fonts, selection and typing.',
    more: { label: 'Text and fonts', href: '/docs/concepts/text-and-fonts/' },
    find: {
      'your own font files': 'custom fonts web fonts ttf otf',
      'word wrap': 'line breaking',
      ellipsis: 'truncate',
      'initial letters': 'drop cap',
      'input methods for Chinese, Japanese and Korean': 'ime cjk',
      'editable areas (contenteditable)': 'rich text editor',
      'finding text in a page': 'search ctrl+f',
    },
    groups: [
      {
        name: 'Fonts',
        works: ['system fonts', 'your own font files', 'WOFF2', 'variable fonts', 'font collections', 'color palettes', 'emoji', 'fallback fonts', 'a font chosen for each character', 'ligatures and OpenType features', 'small caps', 'optical size'],
      },
      {
        name: 'Lines',
        works: ['word wrap', ['hyphenation', 'English is built in; other languages need a dictionary from your app'], 'ellipsis', 'line clamp', 'balanced and pretty wrapping', 'text decoration', 'text shadow'],
        partly: [
          ['justified text', 'A line that mixes East Asian and Latin text also spreads the letters of the Latin words'],
          ['emphasis marks', 'Named shapes and a single character; longer strings are missing'],
          ['text box trim', 'For text directly in the element; not for text in blocks inside it'],
          ['tab size', 'Right for plain text in a fixed-width font; in other fonts or after an inline element, tab stops are not exact'],
        ],
        notYet: ['initial letters'],
      },
      {
        name: 'Typing',
        works: ['single-line fields', 'multi-line fields', 'undo and redo', 'cut, copy and paste as text', ['field context menus', 'Right-click, Menu or Shift+F10 in text inputs, text areas and editable elements. Apps can change the labels and add actions.'], 'input methods for Chinese, Japanese and Korean', 'number fields', ['editable areas (contenteditable)', 'Typing, line breaks, paste and undo; no formatting commands'], ['pasting formatted text', 'In editable areas. Scripts, event attributes and everything that would load are taken out; a style sheet in the pasted HTML is not applied'], 'blinking caret'],
        partly: [['date and time fields', 'With the browser look; without it time, month, week and date-and-time fields are text fields']],
        notYet: ['EditContext', 'spell checking'],
      },
      {
        name: 'Selecting',
        works: ['selecting text on a page', 'selecting in fields', 'double and triple click', 'keyboard selection', 'user-select', 'finding text in a page'],
        partly: [['dragging selected text', 'From a page into a text field or an editable area; text selected inside a field cannot be dragged yet, and a drag inside an editable area does not move its text']],
        notYet: ['Range objects'],
      },
    ],
  },

  {
    id: 'images',
    name: 'Images',
    intro: 'Pictures in the page, in backgrounds and in SVG.',
    more: { label: 'Images and icons', href: '/docs/services/images/' },
    find: {
      'decoding on another thread': 'async',
      'lazy loading': 'loading=lazy',
    },
    groups: [
      {
        name: 'Formats',
        works: ['PNG', 'JPEG', 'GIF', 'animated GIF', 'SVG files'],
        notYet: ['WebP', 'AVIF', 'BMP', 'ICO'],
      },
      {
        name: 'Behavior',
        works: ['natural size', 'alternative text for broken pictures', 'load and error events', 'decoding on another thread', 'object-fit', 'pixelated scaling', 'images from memory', 'srcset and sizes', 'lazy loading'],
        partly: [['SVG files without a size', 'With only a viewBox, an image in a line of text also needs a width']],
      },
    ],
  },

  {
    id: 'svg',
    name: 'SVG',
    intro: 'Vector graphics written straight into the page and styled with CSS.',
    more: { label: 'SVG guide', href: '/docs/guides/svg/' },
    code: true,
    tags: 'svgElements',
    groups: [
      {
        name: 'Shapes and structure',
        works: words`<svg> <g> <path> <rect> <circle> <ellipse> <line> <polyline> <polygon> <use> <symbol> <defs>`,
        partly: [
          ['<a>', 'Draws its content, but is not a link'],
          ['<switch>', 'systemLanguage always counts the user as English'],
        ],
        notYet: words`<view>`,
      },
      {
        name: 'Paint',
        works: ['fills and strokes', 'dashes', ...words`<linearGradient> <radialGradient> <stop> <pattern> <marker> <clipPath> <mask>`],
        notYet: [['<filter>', 'The CSS filter functions work'], 'blend modes inside an SVG'],
      },
      {
        name: 'Text and content',
        works: words`<tspan> <textPath> <image> <foreignObject>`,
        partly: [['<text>', 'No vertical or mixed-direction text; small differences from Chrome']],
        notYet: ['selecting SVG text'],
      },
      {
        name: 'Behavior',
        works: ['viewBox', 'CSS on shapes', 'events on shapes', 'scrolling over a shape', 'a <title> as the name for screen readers'],
        notYet: ['a <desc> as the description', ...words`<animate> <animateTransform> <animateMotion> <set> getBBox() getTotalLength() getPointAtLength()`],
      },
    ],
  },

  {
    id: 'canvas',
    name: 'Canvas',
    intro: 'Free drawing for charts, games and whiteboards. In Rust the names are written in snake case.',
    more: { label: 'Canvas guide', href: '/docs/guides/canvas/' },
    code: true,
    groups: [
      {
        name: 'Drawing calls',
        works: words`save() restore() reset() scale() rotate() translate() transform() setTransform() getTransform() resetTransform() beginPath() closePath() moveTo() lineTo() quadraticCurveTo() bezierCurveTo() arc() arcTo() ellipse() rect() roundRect() fill() stroke() clip() fillRect() strokeRect() clearRect() isPointInPath() isPointInStroke() fillText() strokeText() measureText() drawImage() createImageData() getImageData() putImageData() createLinearGradient() createRadialGradient() createConicGradient() createPattern() setLineDash() getLineDash() drawFocusIfNeeded()`,
      },
      {
        name: 'Settings',
        works: words`fillStyle strokeStyle globalAlpha globalCompositeOperation lineWidth lineCap lineJoin miterLimit lineDashOffset font textAlign textBaseline direction letterSpacing wordSpacing fontKerning fontStretch fontVariantCaps textRendering lang shadowBlur shadowColor shadowOffsetX shadowOffsetY filter imageSmoothingEnabled imageSmoothingQuality`,
      },
      {
        name: 'Around it',
        works: ['Path2D', 'OffscreenCanvas', 'ImageBitmap', 'toBlob() and toDataURL() as PNG or JPEG', 'content for screen readers'],
        notYet: [['WebP export', 'Gives a PNG instead']],
      },
      { name: '3D and GPU', notYet: words`WebGL WebGL2 WebGPU` },
    ],
  },

  {
    id: 'motion',
    name: 'Animation',
    intro: 'Movement from style sheets or from code.',
    find: {
      'keyframe animations': '@keyframes',
      'reduced motion setting': 'prefers-reduced-motion',
      'animating one element': 'element.animate()',
      'animations tied to visibility': 'view timeline',
      'animations tied to scrolling': 'scroll timeline parallax',
    },
    groups: [
      {
        name: 'From CSS',
        works: ['reversing half-way', 'transitions on display', 'fading in from a first style', 'fading out in the top layer', 'scroll-driven animations', 'animation events', 'reduced motion setting'],
        partly: [
          ['transitions', 'Sizes, spacing, colors, transforms, filters, shadows, clip-path shapes, positions and grid tracks move; path() shapes and pictures jump'],
          ['keyframe animations', 'Sizes, spacing, colors, transforms, filters, shadows, clip-path shapes, positions and grid tracks move; path() shapes and pictures jump'],
        ],
        notYet: ['view transitions'],
      },
      {
        name: 'From code',
        works: ['animating one element', 'play, pause and seek', 'playback rate', 'easing curves', 'animations tied to scrolling', 'animations tied to visibility', 'animation frames (requestAnimationFrame)', 'exit animations before removal'],
        notYet: ['full Web Animations objects', ['animating while the app is busy', 'Animations run on the same thread as the app']],
      },
    ],
  },

  {
    id: 'events',
    name: 'Events',
    intro: 'What an app can react to.',
    more: { label: 'Events and state', href: '/docs/concepts/events-and-state/' },
    find: {
      contextmenu: 'right click',
      dblclick: 'double click',
      wheel: 'scrolling',
      keydown: 'key press',
    },
    code: true,
    groups: [
      { name: 'Mouse', works: words`click dblclick auxclick contextmenu mousedown mouseup mousemove mouseover mouseout mouseenter mouseleave wheel` },
      { name: 'Pointer and touch', works: words`pointerdown pointermove pointerup pointercancel pointerover pointerout pointerenter pointerleave gotpointercapture lostpointercapture` },
      { name: 'Keyboard and text', works: words`keydown keypress keyup beforeinput input compositionstart compositionupdate compositionend select selectstart selectionchange search` },
      {
        name: 'Clipboard and drag',
        works: words`copy cut paste dragstart drag dragenter dragover dragleave drop dragend`,
      },
      { name: 'Forms', works: words`change submit reset invalid` },
      { name: 'Focus', works: words`focus blur focusin focusout` },
      { name: 'Dialogs and popovers', works: words`beforetoggle cancel close`, partly: [['toggle', 'For popovers and dialogs; on <details> only after a press, not after a change from code']] },
      { name: 'Motion', works: words`transitionrun transitionstart transitionend transitioncancel animationstart animationiteration animationend animationcancel` },
      { name: 'Page and pictures', works: [...words`scroll scrollend resize visibilitychange error`, ['load', 'For pictures']] },
      { name: 'In Chrome, not in Div', notYet: words`scrollsnapchange scrollsnapchanging touchstart touchmove touchend touchcancel fullscreenchange formdata beforematch command contentvisibilityautostatechange` },
    ],
  },

  {
    id: 'input',
    name: 'Input devices',
    intro: 'How people work an app.',
    find: {
      'pen pressure and tilt': 'stylus tablet',
      'the CSS cursor shapes': 'mouse pointer',
      text: 'copy cut paste',
      'Tab order': 'tabindex focus',
    },
    groups: [
      {
        name: 'Mouse and pen',
        works: ['hover and press states', 'pointer capture', 'wheel and Shift+wheel'],
        partly: [
          ['the CSS cursor shapes', 'On Windows copy, alias, cell and zoom show the arrow, and grab shows the move cursor'],
          ['the system’s double-click speed', 'On Windows; on Linux it is a fixed half second'],
        ],
        notYet: ['pen pressure and tilt'],
      },
      {
        name: 'Touch',
        works: ['tap', 'pan and fling', 'touch-action'],
        partly: [['where a fling ends', 'Can stop a little elsewhere than in Chrome']],
        notYet: ['pinch zoom', 'long-press menu'],
      },
      {
        name: 'Keyboard',
        works: ['Tab order', 'default keys of the built-in controls', 'physical key codes', 'left and right modifier keys', 'menu shortcuts'],
        partly: [
          ['keyboard scrolling', 'The right box by the right distance; it jumps at once where Chrome glides'],
        ],
      },
      {
        name: 'Drag and drop',
        works: ['inside the app', 'files dropped from the system', 'drop effects'],
        notYet: ['dragging out to another app', 'custom drag picture'],
      },
      { name: 'Clipboard', works: ['text', 'formatted text', ['data of your own', 'Read by apps made with Div']], notYet: ['pictures', 'files'] },
    ],
  },

  {
    id: 'api',
    name: 'Browser APIs in Rust',
    intro: 'What web developers know from JavaScript, as Rust methods.',
    find: {
      'create, insert, move and remove': 'createElement appendChild insertBefore dom',
      'attributes and classes': 'setAttribute getAttribute classList',
      'finding by id or class': 'getElementById getElementsByClassName',
      'finding by tag name': 'getElementsByTagName',
      'text nodes': 'textContent',
      'CSS selector search': 'querySelector querySelectorAll matches closest',
      'events with your own data': 'CustomEvent detail dispatchEvent',
      IntersectionObserver: 'lazy loading infinite scroll visible',
      'computed style': 'getComputedStyle',
      'custom properties from code': 'css variables setProperty',
      'bounding box': 'getBoundingClientRect',
      'hit testing': 'elementFromPoint',
      'media query listeners': 'matchMedia',
      'display scale': 'devicePixelRatio',
      'form data': 'FormData',
      'show, showModal and close': 'modal',
    },
    groups: [
      {
        name: 'Document and nodes',
        works: ['create, insert, move and remove', 'attributes and classes', 'text nodes', 'cloning', 'parent and sibling access', 'finding by id or class', 'contains', 'CSS selector search', ['finding by tag name', 'With a selector: query_selector_all("p")'], 'computed style', 'custom properties from code', 'events with your own data', 'SVG and MathML element names'],
        notYet: ['reading HTML text (innerHTML)'],
      },
      { name: 'Measuring and scrolling', works: ['bounding box', 'client, offset and scroll sizes', 'line boxes', 'scroll to and by', 'scroll into view', 'hit testing', 'caret position from a point'] },
      {
        name: 'Watching',
        works: ['ResizeObserver', 'IntersectionObserver', 'media query listeners', 'page visibility', 'display scale'],
        notYet: ['MutationObserver', 'requestIdleCallback'],
      },
      { name: 'Forms', works: ['form data', 'validity and messages', 'custom validity', 'submit and reset'] },
      { name: 'Dialogs and popovers', works: ['show, showModal and close', 'return value', 'popover attribute', 'inert'], partly: [['light dismiss', 'A press outside closes a popover; for a dialog (closedby) it is missing']] },
    ],
  },

  {
    id: 'components',
    name: 'Ready-made components',
    intro: 'shadcn/ui designs with the keyboard behavior of Radix, light and dark.',
    more: { label: 'Components', href: '/components/' },
    // The names are checked against the component functions in the source.
    from: 'components',
    groups: [
      { name: 'Forms', names: ['Button', 'Checkbox', 'Combobox', 'Field', 'Form', 'Input', 'Label', 'Radio Group', 'Select', 'Slider', 'Switch', 'Textarea', 'Toggle', 'Toggle Group'] },
      { name: 'Over the page', names: ['Alert Dialog', 'Command', 'Context Menu', 'Dialog', 'Dropdown Menu', 'Hover Card', 'Menubar', 'Popover', 'Sheet', 'Toast', 'Tooltip'] },
      { name: 'Navigation', names: ['Breadcrumb', 'Navigation Menu', 'Pagination', 'Sidebar', 'Tabs'] },
      { name: 'Display', names: ['Accordion', 'Alert', 'Aspect Ratio', 'Avatar', 'Badge', 'Card', 'Collapsible', 'Kbd', 'Lucide Icon', 'Progress', 'Resizable', 'Scroll Area', 'Separator', 'Skeleton', 'Spinner', 'Table'] },
      { name: 'Theme', find: 'theming', works: ['light and dark', 'Geist and Inter fonts', 'color and radius tokens', 'your own theme', 'switching the theme while running'] },
      { name: 'In shadcn/ui, not in Div', absent: ['Button Group', 'Calendar', 'Carousel', 'Chart', 'Data Table', 'Date Picker', 'Drawer', 'Empty', 'Input Group', 'Input OTP', 'Item', 'Native Select'] },
    ],
    notes: {
      'Lucide Icon': 'The icons that the components use',
    },
    find: {
      'light and dark': 'dark mode',
      Select: 'dropdown',
      Toast: 'notification snackbar sonner',
      Dialog: 'modal',
      Sheet: 'drawer side panel',
      Tooltip: 'hint',
      Skeleton: 'loading placeholder',
      Spinner: 'loading',
      Combobox: 'autocomplete',
      Command: 'command palette',
      'Context Menu': 'right click',
      Switch: 'toggle',
    },
    partly: {
      'Field': 'A field with its label, description and error; no field sets, legends, groups, titles or separators',
      'Resizable': 'Two panels in a group; nest groups for more',
      'Navigation Menu': 'No indicator, and its panel does not move',
      Sidebar: 'One variant; does not remember its state',
      Toast: 'Messages do not stack or swipe',
    },
  },

  {
    id: 'framework',
    name: 'App framework',
    intro: 'How an app is written in Rust.',
    more: { label: 'Views and view!', href: '/docs/concepts/views/' },
    find: {
      signals: 'reactive reactivity state management',
      'your own components': 'custom components',
      'view! markup': 'jsx rsx html macro',
      'style sheets checked when you build': 'css stylesheet',
      'style sheets read while running': 'css stylesheet',
      'browser look or plain look': 'preset reset normalize',
      'timers and intervals': 'setTimeout setInterval',
      'async tasks': 'await futures tokio',
      'GET, POST, PUT, PATCH and DELETE': 'fetch http https request ajax xmlhttprequest rest',
      'download progress': 'fetch streaming',
    },
    groups: [
      { name: 'Views', works: ['view! markup', 'your own components', 'children and props', 'lists with keys', 'long lists with elements only for the rows in sight', 'conditions', 'fragments without wrapper elements', 'element references', 'values shared with child components (context)'] },
      { name: 'State', works: ['signals', 'derived values (memo)', 'effects', 'batched updates', 'cleanup', 'signals from other threads', 'loading data (resource)'] },
      { name: 'Styling', works: ['style sheets checked when you build', 'style sheets read while running', 'typed Rust styles', 'scoped styles', 'browser look or plain look'] },
      { name: 'Safety', works: ['error boundaries', 'a panic does not close the app', 'errors reported to the app'] },
      { name: 'Work in the background', works: ['async tasks', 'timers and intervals', 'blocking work on threads', 'canceling'] },
      { name: 'Network', works: ['GET, POST, PUT, PATCH and DELETE', 'headers and JSON', 'timeouts', 'redirect limits', 'size limits', 'WebSocket'], notYet: ['download progress'] },
    ],
  },

  {
    id: 'desktop',
    name: 'Windows and system',
    intro: 'What makes it a desktop app.',
    more: { label: 'Apps and windows', href: '/docs/concepts/windows/' },
    find: {
      'several windows': 'multiple windows multi-window',
      'without a system frame': 'frameless borderless custom title bar titlebar',
      'a drag area in your own title bar': 'custom titlebar frameless',
      'transparent windows': 'mica acrylic vibrancy',
      'full screen': 'fullscreen',
      'light and dark setting': 'dark mode theme prefers-color-scheme',
      'reduced motion setting': 'prefers-reduced-motion',
      'contrast themes': 'high contrast forced-colors prefers-contrast',
      'transparency effects setting': 'prefers-reduced-transparency',
      'opening a file': 'file picker file dialog open',
      'saving a file': 'file picker save as file dialog',
      'choosing a folder': 'folder picker directory file dialog',
      'context menus': 'right click',
      'opening links in the browser': 'open url',
      'tray icon': 'system tray notification area status bar',
      'global shortcuts': 'hotkeys',
    },
    groups: [
      {
        name: 'Windows',
        works: ['several windows', 'title and icon', 'size and limits', 'maximize, minimize and restore', 'full screen', 'without a system frame', 'asking before closing', 'bringing to the front', 'one window per key'],
        notYet: ['remembering the position', 'a drag area in your own title bar', 'transparent windows'],
      },
      { name: 'Menus and dialogs', works: ['menu bar', 'context menus', 'checked items and submenus', 'shortcuts', 'opening a file', 'opening several files', 'saving a file', 'choosing a folder'] },
      {
        name: 'System',
        works: ['opening links in the browser', 'showing a file in its folder', 'data, config and cache folders', 'time zone', 'light and dark setting', 'reduced motion setting', 'contrast themes', 'transparency effects setting', 'app identity for the taskbar', 'printing to a PDF file or pictures'],
        partly: [
          ['notifications', 'Title, text, icon, tag, sound, click and close; no buttons or pictures, and a click after the app has ended does not start it'],
          ['accent color', 'On macOS followed while the app runs; on Windows read when it starts; on Linux the controls keep the default blue'],
          ['opening files with the app', 'On macOS the running app gets files and links from the Finder; on Windows and Linux they are arguments of a new start'],
          ['tray icon', 'With a tooltip, a menu and clicks; on Linux only in panels that show status notifier items. Tested against stand-ins, not yet tried on real desktops'],
        ],
        notYet: ['global shortcuts', 'print dialog', 'camera, microphone and location'],
      },
    ],
  },

  {
    id: 'access',
    name: 'Accessibility',
    intro: 'For screen readers and keyboard users. Compared with Chrome’s accessibility tree, and tried with NVDA on Windows and Orca on Linux.',
    ariaGroup: 'ARIA attributes',
    groups: [
      { name: 'System bridges', works: ['Windows (UI Automation)', 'Linux (AT-SPI)'], partly: [['the words real screen readers say', 'NVDA and Orca read the demo apps; some words differ from Chrome’s, and a switch is announced as a button']] },
      {
        name: 'What is passed on',
        works: ['roles', 'names and descriptions', 'live regions', 'messages from code (ariaNotify)', 'text by line, word and character', 'press, expand and increase', 'the place of focus rings drawn on a canvas'],
        partly: [
          ['states', 'Checked, pressed, selected, disabled and more; invalid is not passed on, nor is expanded on Linux'],
          ['tables and lists', 'Roles, and the place in a list; the numbers, counts and spans of rows and columns are not passed on'],
          ['setting a slider’s value directly', 'For <input type=range>; the Slider component and role=slider only take steps'],
        ],
        notYet: ['the whole page as one text'],
      },
      {
        name: 'The user’s settings',
        works: ['contrast themes (forced-colors)', 'prefers-contrast', 'prefers-reduced-transparency', 'prefers-reduced-motion', 'prefers-color-scheme'],
      },
      { name: 'ARIA attributes', from: 'ariaAttributes' },
    ],
    find: {
      roles: 'a11y aria role',
      'messages from code (ariaNotify)': 'announce aria-live screen reader message',
      'contrast themes (forced-colors)': 'high contrast windows accessibility theme',
    },
    partly: {
      'aria-atomic': 'On Windows; the Linux bridge does not pass it on',
      'aria-braillelabel': 'On Windows; the Linux bridge does not pass it on',
      'aria-brailleroledescription': 'On Windows; the Linux bridge does not pass it on',
      'aria-current': 'On Windows; the Linux bridge does not pass it on',
      'aria-expanded': 'On Windows; the Linux bridge does not pass it on',
      'aria-haspopup': 'On Windows; the Linux bridge does not pass it on',
      'aria-level': 'On Windows; the Linux bridge does not pass it on',
      'aria-sort': 'On Windows; the Linux bridge does not pass it on',
    },
    notYet: {
      'aria-dropeffect': 'Not passed on',
      'aria-autocomplete': 'Not passed on: the system bridge has no place for it',
      'aria-colcount': 'Not passed on: the system bridge has no place for it',
      'aria-colindex': 'Not passed on: the system bridge has no place for it',
      'aria-colspan': 'Not passed on: the system bridge has no place for it',
      'aria-details': 'Not passed on: the system bridge has no place for it',
      'aria-errormessage': 'Not passed on: the system bridge has no place for it',
      'aria-flowto': 'Not passed on: the system bridge has no place for it',
      'aria-invalid': 'Not passed on: the system bridge has no place for it',
      'aria-keyshortcuts': 'Not passed on: the system bridge has no place for it',
      'aria-relevant': 'Not passed on: the system bridge has no place for it',
      'aria-rowcount': 'Not passed on: the system bridge has no place for it',
      'aria-rowindex': 'Not passed on: the system bridge has no place for it',
      'aria-rowspan': 'Not passed on: the system bridge has no place for it',
    },
  },

  {
    id: 'tools',
    name: 'Developer tools',
    intro: 'From the first command to a finished program.',
    more: { label: 'The CLI', href: '/docs/services/cli/' },
    find: {
      'div dev (rebuild and restart on save)': 'hot reload live reload watch',
      'changed CSS files without a restart': 'hot reload live reload hmr css',
      'changing markup without a restart': 'hot reload live reload hmr',
      inspector: 'devtools debugger',
      'crates.io': 'cargo add',
      'div new': 'create scaffold starter',
    },
    groups: [
      { name: 'Command line', works: ['div new', 'div dev (rebuild and restart on save)', 'div build', 'div skia', 'div doctor'] },
      { name: 'Templates', works: ['default: a menu, state and tests', 'minimal: one window', 'shadcn: components, light and dark'] },
      { name: 'Release build', works: ['program icon', 'assets folder', 'third-party notices'] },
      { name: 'While developing', works: ['changed CSS files without a restart'], notYet: ['changing markup without a restart', 'inspector'] },
      {
        name: 'Getting it',
        works: ['install from GitHub', 'ready-made demo programs'],
        notYet: ['crates.io'],
      },
      { name: 'Documentation', works: ['getting started', 'tutorial', 'guide for web developers', 'element and concept pages', 'guides compiled by tests'] },
    ],
  },

  {
    id: 'testing',
    name: 'Testing your app',
    intro: 'UI tests that run without a window.',
    more: { label: 'Testing', href: '/docs/services/testing/' },
    groups: [
      { name: 'Find and use', works: ['finding by role', 'finding by label', 'finding by text', 'click, drag, wheel and touch', 'typing and pressing keys', 'answering file dialogs', 'resizing', 'any display scale'] },
      { name: 'Check', works: ['pixel snapshots', 'waiting for something', 'running async work to the end', 'errors the app reported'] },
    ],
  },

  {
    id: 'platforms',
    name: 'Platforms',
    intro: 'Where it runs.',
    groups: [
      { name: 'Systems', works: ['Windows', 'Linux with X11'], partly: [['macOS on Apple silicon', 'There are no demo programs and no finished Skia to download yet.'], ['Windows and Linux on ARM64', 'The demos and new apps run natively. The rendering tests still use Chrome pictures from x64.'], ['Linux on a Wayland desktop', 'XWayland is required. All eleven demos opened and closed through XWayland on Linux ARM64.']], notYet: ['Wayland windows without XWayland', 'iOS', 'Android', 'the browser'] },
      { name: 'Drawing', works: ['Vulkan drawing on Windows and Linux', 'Metal drawing on macOS', 'automatic software fallback', 'software drawing', 'OpenGL display', 'headless to PNG', 'only the changed part is redrawn'], notYet: ['Direct3D'] },
      { name: 'Other languages', partly: [['C interface', 'C and C++ examples run on Windows, Linux and macOS, including ARM64. The SDK is available to build from source.']] },
    ],
  },

  {
    id: 'demos',
    name: 'Demo apps',
    intro: 'Programs built with Div, in the repository’s examples/rust folder.',
    more: { label: 'How to start them, and their limits', href: 'repo:docs/demos.md' },
    groups: [
      {
        name: 'To start with',
        works: [
          'Components gallery',
          'Chart dashboard',
          ['Markdown', 'An editor with the finished page beside it'],
          ['Canvas board', 'A drawing board'],
          ['Motion', 'Animations that can be interrupted'],
          ['Sign up', 'One form with messages, lists and a switch'],
          ['Notes', 'Text files with search, saved by themselves'],
          ['Settings', 'Tabs, checked forms, theme and accent color'],
          ['Log viewer', '100,000 lines with a filter and a follow mode'],
        ],
      },
      {
        name: 'More demos',
        works: [['Editor', 'Plain text, with find and undo'], ['Canvas game', 'Without sound'], 'Todo', 'Charts'],
      },
      { name: 'One feature each', works: ['Several windows', 'Background tasks', 'Dialogs', 'Menus', 'Clipboard', 'Web request'] },
    ],
  },
];

/** Outside the count: what an app adds itself or does with other tools. A third text has other words for the search. */
export const left = {
  id: 'left',
  name: 'Left to your app or to other tools',
  intro: 'Not counted above. Rust has crates and tools for these.',
  names: [
    ['Installers', 'The guide “Ship your app” shows how, with cargo-packager: setup.exe, msi, deb and AppImage', 'msi setup.exe deb rpm appimage flatpak packaging'],
    ['Code signing', 'With your own certificate; see the guide “Ship your app”'],
    ['Automatic updates', 'The guide “Ship your app” names the choices', 'auto-update updater'],
    ['Video player', 'Your app decodes the video; Div takes the frames', 'mp4 codec media'],
    ['Sound player', 'Your app plays the sound', 'audio mp3 music media'],
  ],
};

/** Decided against, in any version. An entry can be [text, other words for the search]. */
export const leftOut = [
  ['JavaScript: apps are written in Rust', 'js typescript npm node react'],
  ['Opening web pages: no address bar, cookies, web storage or service workers', 'browser navigation localstorage sessionstorage indexeddb webview'],
  'Tags that load or set up a web page, such as <script>, <link> and <frame>',
  ['WebAssembly inside a page, and iframes that load websites', 'wasm webview embed'],
  'A separate browser process for drawing',
];
