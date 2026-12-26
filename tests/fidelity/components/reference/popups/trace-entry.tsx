// Browser entry of the popup trace pages (temporary): render the trace
// fixture interactively, closed, and tell the trace driver it is ready.

import { flushSync } from "react-dom"
import { createRoot } from "react-dom/client"

import { traceFixtures } from "./fixtures"

const main = document.querySelector("main[data-trace-fixture]")
if (!main) throw new Error("the trace page has no <main data-trace-fixture>")
const id = main.getAttribute("data-trace-fixture")!
const fixture = traceFixtures.find((candidate) => candidate.id === id)
if (!fixture) throw new Error(`no trace fixture ${id}`)

const root = createRoot(main)
flushSync(() => root.render(fixture.render()))
;(window as unknown as { __divTraceReady: boolean }).__divTraceReady = true
