"use strict";

for (const trigger of document.querySelectorAll("[data-tip]")) {
  const tip = document.getElementById(trigger.getAttribute("aria-describedby"));
  const show = () => { tip.hidden = false; };
  const hide = () => { tip.hidden = true; };
  trigger.addEventListener("focus", show);
  trigger.addEventListener("blur", hide);
  trigger.addEventListener("mouseenter", show);
  trigger.addEventListener("mouseleave", hide);
  trigger.addEventListener("keydown", (event) => {
    if (event.key === "Escape") hide();
  });
}
