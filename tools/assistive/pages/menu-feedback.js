// Announce an action even when it repeats the preceding choice. A shortcut,
// if present, lives in its own span after the action name.
for (const item of document.querySelectorAll('[role="menuitem"]:not([aria-haspopup]):not([aria-disabled="true"])')) {
  item.addEventListener("click", () => document.ariaNotify(item.firstChild.textContent.trim() + " chosen"));
}
