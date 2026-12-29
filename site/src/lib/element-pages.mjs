// The page of the Elements reference that documents each tag.
const pages = {
  div: ['div', 'main', 'nav', 'header', 'footer', 'section', 'article', 'aside', 'p', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'hr', 'hgroup', 'blockquote', 'pre', 'figure', 'figcaption', 'address', 'search', 'center'],
  span: ['span', 'a', 'label', 'strong', 'em', 'small', 'b', 'i', 'u', 's', 'strike', 'tt', 'code', 'kbd', 'samp', 'var', 'sub', 'sup', 'q', 'del', 'ins', 'mark', 'abbr', 'cite', 'dfn', 'time', 'data', 'bdi', 'bdo', 'basefont', 'noembed', 'noframes', 'param'],
  lists: ['ul', 'ol', 'li', 'menu', 'dl', 'dt', 'dd'],
  br: ['br', 'wbr'],
  ruby: ['ruby', 'rt', 'rp'],
  table: ['table', 'caption', 'colgroup', 'col', 'thead', 'tbody', 'tfoot', 'tr', 'td', 'th'],
  img: ['img', 'picture', 'source'],
  button: ['button'],
  input: ['input', 'datalist'],
  textarea: ['textarea'],
  select: ['select', 'option', 'optgroup'],
  'meter-progress': ['meter', 'progress'],
  details: ['details', 'summary'],
  dialog: ['dialog'],
  fieldset: ['fieldset', 'legend'],
  form: ['form', 'output'],
  embedded: ['canvas', 'svg', 'iframe', 'object', 'audio', 'video', 'embed'],
};

/** @type {Record<string, string>} */
export const pageOf = Object.fromEntries(
  Object.entries(pages).flatMap(([page, tags]) => tags.map((tag) => [tag, page])),
);
