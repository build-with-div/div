// Browser entry of the popup pages (temporary): render the page's fixture
// with React, open it, and mark the page ready for the DOM dump.

import { flushSync } from "react-dom"
import { createRoot } from "react-dom/client"

import { popupFixtures } from "./fixtures"

const main = document.querySelector("main[data-fixture]")
if (!main) throw new Error("the popup page has no <main data-fixture>")
const id = main.getAttribute("data-fixture")!.replace(/-(light|dark)$/, "")
const fixture = popupFixtures.find((candidate) => candidate.id === id)
if (!fixture) throw new Error(`no popup fixture ${id}`)

const root = createRoot(main)
flushSync(() => root.render(fixture.render(id.endsWith("-open"))))
if (fixture.contextMenuAt) {
  const [x, y] = fixture.contextMenuAt
  // On the trigger itself: the first dump has no CSS, so the point may miss it.
  const target = document.querySelector('[data-slot="context-menu-trigger"]')!
  target.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 2 })
  )
}
// A plain timer: headless Chrome's virtual time can hold animation frames.
setTimeout(() => document.body.setAttribute("data-popup-ready", ""), 200)
