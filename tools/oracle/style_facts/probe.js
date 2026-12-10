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
    // What `prop: initial` sets: the property itself for a longhand, its
    // longhands for a shorthand, one other name for an alias or a shorthand
    // with one longhand (the two can't be told apart here), nothing if unknown.
    // `all` is a shorthand that element.style lists as itself, so it's named.
    entry.sets = Array.from(initial.style).sort();
    if (entry.sets.length === 0) {
      entry.kind = "unknown";
    } else if (prop === "all" || entry.sets.length > 1) {
      entry.kind = "shorthand";
    } else if (entry.sets[0] === prop) {
      entry.kind = "longhand";
    } else {
      entry.kind = "sets_one_other";
    }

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
    // A shorthand gets no label of its own: its longhands can differ.
    entry.inherited = entry.kind === "shorthand" ? "shorthand" : "undetermined";
    entry.inherited_by = null;
    const probes = [...candidates.slice().sort(), ...samples.slice().sort()];
    const accepted = (word) => (word in keywords ? keywords[word] : sampleFacts[word]).supports;
    for (const word of entry.kind === "shorthand" ? [] : probes) {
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
