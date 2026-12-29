// A desktop window wraps at its ends. Keep the corresponding Tab inside
// the reference window too, including when a modal dialog is on top.
document.addEventListener("keydown", (event) => {
  if (event.key !== "Tab" || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
  const root = document.querySelector("dialog:modal") || document;
  const order = [...root.querySelectorAll("button, input, textarea, a[href], [tabindex]")]
    .filter((item) => item.tabIndex >= 0 && !item.disabled && item.getClientRects().length);
  if (order.length && document.activeElement === (event.shiftKey ? order[0] : order.at(-1))) {
    event.preventDefault();
    (event.shiftKey ? order.at(-1) : order[0]).focus();
  }
});
