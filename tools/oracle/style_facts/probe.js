// style-facts-v1 probe. Runs in the page; takes the candidates object and
// returns plain data. It records what the browser reports and decides nothing
// beyond the fixed comparisons documented in README.md.
"use strict";

function styleFactsProbe(input) {
  const root = document.getElementById("root");
  const parentClass = "facts-parent";

  function computed(element, prop) {
    return getComputedStyle(element).getPropertyValue(prop);
  }

  function fresh(parent) {
    const element = document.createElement("div");
    parent.append(element);
    return element;
  }

  function fixedParent() {
    const parent = fresh(root);
    parent.className = parentClass;
    return parent;
  }

  const enumerated = Array.from(getComputedStyle(fresh(root)));
  root.replaceChildren();
  const enumeratedSet = new Set(enumerated);
  const names = new Set([...enumerated, ...Object.keys(input.properties)]);
  const sorted = Array.from(names).sort();
  const cssWide = input.css_wide;
  const controls = input.controls;
  const result = {};

  for (const prop of sorted) {
    const candidates = input.properties[prop] ? input.properties[prop].keywords : [];
    const entry = {
      enumerated: enumeratedSet.has(prop),
      supports_initial: CSS.supports(prop, "initial"),
      from_spec: Boolean(input.properties[prop]),
    };

    const parent = fixedParent();
    const plain = fresh(parent);
    const initial = fresh(parent);
    initial.style.setProperty(prop, "initial");
    entry.plain_computed = computed(plain, prop);
    entry.initial_computed = computed(initial, prop);
    entry.initial_specified = initial.style.getPropertyValue(prop);

    const words = Array.from(new Set([...candidates, ...cssWide, ...controls])).sort();
    const keywords = {};
    for (const word of words) {
      const element = fresh(parent);
      element.style.setProperty(prop, word);
      keywords[word] = {
        supports: CSS.supports(prop, word),
        specified: element.style.getPropertyValue(prop),
        computed: computed(element, prop),
      };
    }
    entry.keywords = keywords;
    root.replaceChildren();

    // Inheritance: the first accepted spec keyword, in sorted order, whose
    // computed value differs from the initial one decides it.
    entry.inherited = "undetermined";
    entry.inherited_by = null;
    for (const word of candidates.slice().sort()) {
      const fact = keywords[word];
      if (!fact.supports || fact.computed === entry.initial_computed) {
        continue;
      }
      const outer = fixedParent();
      outer.style.setProperty(prop, word);
      const child = fresh(outer);
      const parentValue = computed(outer, prop);
      const childValue = computed(child, prop);
      root.replaceChildren();
      if (parentValue === entry.initial_computed) {
        continue;
      }
      if (childValue === parentValue) {
        entry.inherited = true;
      } else if (childValue === entry.initial_computed) {
        entry.inherited = false;
      } else {
        continue;
      }
      entry.inherited_by = word;
      break;
    }
    result[prop] = entry;
  }

  return {
    user_agent: navigator.userAgent,
    device_pixel_ratio: window.devicePixelRatio,
    enumerated_count: enumerated.length,
    properties: result,
  };
}
