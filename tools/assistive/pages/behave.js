// The behavior of the reference pages' controls, as the ARIA Authoring
// Practices describe it for each role: https://www.w3.org/WAI/ARIA/apg/patterns/
"use strict";

const all = (selector, root = document) => [...root.querySelectorAll(selector)];
const one = (id) => document.getElementById(id);
const live = (items) => items.filter((item) => item.getAttribute("aria-disabled") !== "true" && !item.disabled);

/** Moves by `step` from the item that has the focus, and stays at the ends. */
function neighbor(items, current, step, wrap) {
  const at = items.indexOf(current);
  if (at < 0) return items[step > 0 ? 0 : items.length - 1];
  const next = at + step;
  if (wrap) return items[(next + items.length) % items.length];
  return items[Math.max(0, Math.min(items.length - 1, next))];
}

function onKeys(element, keys) {
  element.addEventListener("keydown", (event) => {
    const run = keys[event.key];
    if (run && run(event) !== false) {
      event.preventDefault();
      event.stopPropagation();
    }
  });
}

// Check boxes and switches made of buttons.
for (const box of all("[role=checkbox], [role=switch]")) {
  box.addEventListener("click", () => {
    box.setAttribute("aria-checked", String(box.getAttribute("aria-checked") !== "true"));
    box.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

// Toggle buttons.
for (const button of all("button[aria-pressed]")) {
  button.addEventListener("click", () => {
    const group = button.closest("[data-single]");
    if (group) all("[aria-pressed]", group).forEach((other) => other.setAttribute("aria-pressed", "false"));
    button.setAttribute("aria-pressed", String(group ? true : button.getAttribute("aria-pressed") !== "true"));
  });
}

// Radio buttons: the arrow keys move the focus and the choice.
for (const group of all("[role=radiogroup]")) {
  const items = live(all("[role=radio]", group));
  const choose = (item) => {
    for (const other of items) {
      other.setAttribute("aria-checked", String(other === item));
      other.tabIndex = other === item ? 0 : -1;
    }
    item.focus();
    group.dispatchEvent(new CustomEvent("choice", { detail: item.value }));
  };
  const move = (step) => () => choose(neighbor(items, document.activeElement, step, true));
  onKeys(group, { ArrowDown: move(1), ArrowRight: move(1), ArrowUp: move(-1), ArrowLeft: move(-1) });
  items.forEach((item) => item.addEventListener("click", () => choose(item)));
}

// Tabs that open as soon as the focus is on them.
for (const list of all("[role=tablist]")) {
  const tabs = all("[role=tab]", list);
  const choose = (tab) => {
    for (const other of tabs) {
      other.setAttribute("aria-selected", String(other === tab));
      other.tabIndex = other === tab ? 0 : -1;
      one(other.getAttribute("aria-controls")).hidden = other !== tab;
    }
    tab.focus();
    list.dispatchEvent(new Event("choice"));
  };
  const move = (step) => () => choose(neighbor(live(tabs), document.activeElement, step, true));
  onKeys(list, { ArrowRight: move(1), ArrowLeft: move(-1) });
  live(tabs).forEach((tab) => tab.addEventListener("click", () => choose(tab)));
}

// A button with a list to choose from. The focus moves into the list.
for (const trigger of all("button[role=combobox]")) {
  const list = one(trigger.getAttribute("aria-controls"));
  const options = all("[role=option]", list);
  const close = () => {
    list.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    trigger.focus();
  };
  const open = () => {
    list.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    (options.find((option) => option.getAttribute("aria-selected") === "true") ?? options[0]).focus();
  };
  const choose = (option) => {
    options.forEach((other) => other.setAttribute("aria-selected", String(other === option)));
    trigger.firstElementChild.textContent = option.textContent;
    close();
    trigger.dispatchEvent(new CustomEvent("choice", { detail: option.dataset.value }));
  };
  trigger.addEventListener("click", open);
  onKeys(trigger, { ArrowDown: open, ArrowUp: open });
  const move = (step) => () => neighbor(live(options), document.activeElement, step, false).focus();
  const take = () => choose(document.activeElement);
  onKeys(list, { ArrowDown: move(1), ArrowUp: move(-1), Enter: take, " ": take, Escape: close, Tab: () => {} });
  options.forEach((option) => option.addEventListener("click", () => choose(option)));
}

// Menus, with check boxes, radio buttons and menus inside.
function menu(trigger, list, parent) {
  const items = () => live(all("[role^=menuitem]", list).filter((item) => item.closest("[role=menu]") === list));
  const close = (back = true) => {
    list.hidden = true;
    trigger.setAttribute("aria-expanded", "false");
    if (back) trigger.focus();
  };
  const closeAll = () => {
    close(!parent);
    if (parent) parent();
  };
  const open = () => {
    list.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    items()[0].focus();
  };
  const move = (step) => () => neighbor(items(), document.activeElement, step, true).focus();
  const take = () => document.activeElement.click();
  onKeys(list, {
    ArrowDown: move(1), ArrowUp: move(-1), Enter: take, " ": take, Escape: closeAll, Tab: () => {},
    ArrowLeft: () => (parent ? close() : false),
  });
  for (const item of items()) {
    const inner = item.getAttribute("aria-controls");
    if (inner) {
      const openInner = menu(item, one(inner), closeAll);
      item.addEventListener("click", openInner);
      onKeys(item, { ArrowRight: openInner });
      continue;
    }
    item.addEventListener("click", () => {
      const kind = item.getAttribute("role");
      if (kind === "menuitemcheckbox") {
        item.setAttribute("aria-checked", String(item.getAttribute("aria-checked") !== "true"));
      } else if (kind === "menuitemradio") {
        all("[role=menuitemradio]", item.closest("[role=group]"))
          .forEach((other) => other.setAttribute("aria-checked", String(other === item)));
      }
      closeAll();
    });
  }
  return open;
}
for (const trigger of all("button[aria-haspopup=menu]")) {
  const open = menu(trigger, one(trigger.getAttribute("aria-controls")), null);
  trigger.addEventListener("click", open);
  onKeys(trigger, { ArrowDown: open });
}

// Dialogs. The element itself keeps the focus inside and gives it back.
for (const trigger of all("[aria-haspopup=dialog]")) {
  const dialog = one(trigger.getAttribute("aria-controls"));
  trigger.addEventListener("click", () => {
    dialog.showModal();
    trigger.setAttribute("aria-expanded", "true");
  });
  dialog.addEventListener("close", () => trigger.setAttribute("aria-expanded", "false"));
  all("[data-close]", dialog).forEach((button) => button.addEventListener("click", () => dialog.close()));
}

// A search field over a list; the focus stays in the field.
for (const field of all("input[role=combobox]")) {
  const list = one(field.getAttribute("aria-controls"));
  const empty = one(field.dataset.empty);
  const shown = () => live(all("[role=option]", list).filter((option) => !option.hidden));
  const point = (option) => {
    all("[role=option]", list).forEach((other) => other.setAttribute("aria-selected", String(other === option)));
    if (option) field.setAttribute("aria-activedescendant", option.id);
    else field.removeAttribute("aria-activedescendant");
  };
  const current = () => shown().find((option) => option.getAttribute("aria-selected") === "true");
  const move = (step) => () => point(neighbor(shown(), current(), step, false));
  onKeys(field, { ArrowDown: move(1), ArrowUp: move(-1), Enter: () => {} });
  field.addEventListener("input", () => {
    const words = field.value.toLowerCase();
    all("[role=option]", list).forEach((option) => {
      option.hidden = !option.textContent.toLowerCase().includes(words);
    });
    all("[role=group]", list).forEach((group) => {
      group.parentElement.hidden = all("[role=option]", group).every((option) => option.hidden);
    });
    empty.hidden = shown().length > 0;
    point(shown()[0]);
  });
}

// Messages that appear in a corner and are read when they do.
for (const button of all("[data-toast]")) {
  button.addEventListener("click", () => {
    const item = document.createElement("div");
    item.setAttribute("role", "status");
    item.setAttribute("aria-live", "polite");
    item.setAttribute("aria-atomic", "true");
    one("toasts").append(item);
    for (const text of button.dataset.toast.split("|")) {
      item.append(Object.assign(document.createElement("div"), { textContent: text }));
    }
    setTimeout(() => item.remove(), 4000);
  });
}

// Sliders.
for (const slider of all("[role=slider]")) {
  const by = (step) => () => {
    const [value, least, most] = ["now", "min", "max"].map((name) => Number(slider.getAttribute(`aria-value${name}`)));
    slider.setAttribute("aria-valuenow", String(Math.max(least, Math.min(most, value + step))));
  };
  onKeys(slider, { ArrowRight: by(1), ArrowUp: by(1), ArrowLeft: by(-1), ArrowDown: by(-1) });
}

// Parts that open and close.
for (const button of all("[data-opens]")) {
  button.addEventListener("click", () => {
    const part = one(button.getAttribute("aria-controls"));
    part.hidden = !part.hidden;
    button.setAttribute("aria-expanded", String(!part.hidden));
  });
}

// The pages of the gallery: a button in the list shows one.
for (const button of all("[data-shows]")) {
  button.addEventListener("click", () => {
    all("[data-page]").forEach((page) => {
      page.hidden = page.dataset.page !== button.dataset.shows;
    });
    all("[data-shows]").forEach((other) => other.removeAttribute("aria-current"));
    button.setAttribute("aria-current", "true");
    one("page-title").textContent = button.dataset.shows;
  });
}
