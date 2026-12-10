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

  // A custom element has no user-agent style, so nothing but inheritance and
  // the probe's own declarations reaches it.
  function fresh(parent) {
    const element = document.createElement("x-facts");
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
    const spec = input.properties[prop];
    const candidates = spec ? spec.keywords : [];
    const samples = spec ? spec.samples : [];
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
    const sampleFacts = {};
    for (const value of samples) {
      const element = fresh(parent);
      element.style.setProperty(prop, value);
      sampleFacts[value] = {
        supports: CSS.supports(prop, value),
        specified: element.style.getPropertyValue(prop),
        computed: computed(element, prop),
      };
    }
    entry.samples = sampleFacts;
    root.replaceChildren();

    // Inheritance: the first accepted spec keyword, then sample, in sorted order, that
    // separates an unstyled child from a sibling set to `initial` decides it.
    // Both children sit under a parent set to that keyword, so values resolved
    // against the parent's box affect both alike.
    entry.inherited = "undetermined";
    entry.inherited_by = null;
    const probes = [...candidates.slice().sort(), ...samples.slice().sort()];
    const accepted = (word) => (word in keywords ? keywords[word] : sampleFacts[word]).supports;
    for (const word of probes) {
      if (!accepted(word)) {
        continue;
      }
      const outer = fixedParent();
      outer.style.setProperty(prop, word);
      const child = fresh(outer);
      const reset = fresh(outer);
      reset.style.setProperty(prop, "initial");
      const parentValue = computed(outer, prop);
      const childValue = computed(child, prop);
      const resetValue = computed(reset, prop);
      root.replaceChildren();
      if (parentValue === resetValue) {
        continue;
      }
      if (childValue === parentValue) {
        entry.inherited = true;
      } else if (childValue === resetValue) {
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
