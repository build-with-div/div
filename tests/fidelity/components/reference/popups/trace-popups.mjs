// Temporary: run the behavior traces of tests/fidelity/components/popup-traces.json
// on the shadcn/ui popups in the runner's Chrome, and write only the
// snapshots (no page, no script) to OUTPUT_DIR/traces-chromium.json. The
// snapshot, settle and ready scripts are read from reference_harness.py, so
// both sides record the same state; the Div side runs locally
// (reference_harness.py trace --traces ... --chromium-snapshots ...).
//
// Usage (after build-popups.mjs, whose popups.css it uses):
//   node popups/trace-popups.mjs OUTPUT_DIR

import { execFileSync, spawn } from "node:child_process"
import crypto from "node:crypto"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"

import * as esbuild from "esbuild"

const HERE = path.dirname(fileURLToPath(import.meta.url))
const ROOT = path.dirname(HERE)
const COMPONENTS = path.dirname(ROOT)
const HARNESS = path.join(COMPONENTS, "harness/reference_harness.py")
const TRACES = path.join(COMPONENTS, "popup-traces.json")
const CHROME = process.env.CHROME ?? "google-chrome"

const sha256 = (data) => crypto.createHash("sha256").update(data).digest("hex")

// The harness's page scripts, verbatim.
function harnessScript(name) {
  const source = fs.readFileSync(HARNESS, "utf8")
  const match = source.match(new RegExp(`^${name} = r"""\\n([\\s\\S]*?)"""`, "m"))
  if (!match) throw new Error(`no ${name} in reference_harness.py`)
  return match[1].trim()
}

// CDP key events, as the harness's CDP_KEYS: [key, code, virtual key, text].
const KEYS = {
  Tab: ["Tab", "Tab", 9, null],
  Enter: ["Enter", "Enter", 13, "\r"],
  Escape: ["Escape", "Escape", 27, null],
  " ": [" ", "Space", 32, " "],
}

const registry = {
  name: "registry",
  setup(build) {
    build.onResolve({ filter: /^@\/registry\/new-york-v4\/ui\// }, (args) => ({
      path: path.join(ROOT, "shadcn/ui", args.path.split("/").pop() + ".tsx"),
    }))
  },
}

async function bundle() {
  const result = await esbuild.build({
    entryPoints: [path.join(HERE, "trace-entry.tsx")],
    bundle: true,
    write: false,
    format: "iife",
    platform: "browser",
    target: "chrome120",
    jsx: "automatic",
    plugins: [registry],
    define: { "process.env.NODE_ENV": '"production"' },
    nodePaths: [path.join(ROOT, "node_modules")],
  })
  return result.outputFiles[0].text
}

class Cdp {
  constructor(url) {
    this.socket = new WebSocket(url)
    this.next = 1
    this.pending = new Map()
    this.socket.onmessage = (event) => {
      const message = JSON.parse(event.data)
      const waiter = this.pending.get(message.id)
      if (!waiter) return
      this.pending.delete(message.id)
      if (message.error) waiter.reject(new Error(JSON.stringify(message.error)))
      else waiter.resolve(message.result)
    }
  }
  open() {
    return new Promise((resolve, reject) => {
      this.socket.onopen = resolve
      this.socket.onerror = reject
    })
  }
  command(method, params = {}) {
    const id = this.next++
    this.socket.send(JSON.stringify({ id, method, params }))
    return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }))
  }
  async evaluate(expression) {
    const result = await this.command("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    })
    if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails))
    return result.result.value
  }
}

async function launch(profile) {
  const chrome = spawn(
    CHROME,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      "--no-first-run",
      "--no-default-browser-check",
      "--remote-debugging-port=0",
      `--user-data-dir=${profile}`,
      "about:blank",
    ],
    { stdio: "ignore" }
  )
  const portFile = path.join(profile, "DevToolsActivePort")
  for (let waited = 0; !fs.existsSync(portFile); waited += 50) {
    if (waited > 20000) throw new Error("Chrome never opened its debugging port")
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  await new Promise((resolve) => setTimeout(resolve, 100))
  const port = fs.readFileSync(portFile, "utf8").split("\n")[0].trim()
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
  const page = targets.find((target) => target.type === "page")
  const client = new Cdp(page.webSocketDebuggerUrl)
  await client.open()
  return { chrome, client }
}

async function run(client, traces, script, pageUrl, snapshotFn) {
  await client.command("Emulation.setDeviceMetricsOverride", {
    width: 800,
    height: 600,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await client.command("Page.navigate", { url: pageUrl })
  await client.evaluate(harnessScript("TRACE_READY_SCRIPT"))
  const scope = traces.scope ?? "main"
  const snapshot = `(${snapshotFn})(${JSON.stringify(traces.attributes)}, ${JSON.stringify(
    traces.id_references
  )}, ${JSON.stringify(scope)})`
  const settle = harnessScript("TRACE_SETTLE_SCRIPT")
  const snapshots = [await client.evaluate(snapshot)]
  for (const step of script.steps) {
    if ("press" in step) {
      const [key, code, virtual, text] = KEYS[step.press]
      const common = {
        key,
        code,
        windowsVirtualKeyCode: virtual,
        nativeVirtualKeyCode: virtual,
        modifiers: step.shift ? 8 : 0,
      }
      await client.command(
        "Input.dispatchKeyEvent",
        text ? { ...common, type: "keyDown", text } : { ...common, type: "rawKeyDown" }
      )
      await client.command("Input.dispatchKeyEvent", { ...common, type: "keyUp" })
    } else if ("click" in step) {
      const [x, y] = await client.evaluate(
        `(() => { const s = ${snapshot}; const name = ${JSON.stringify(step.click)};` +
          ` const all = [...document.querySelector(${JSON.stringify(scope)}).querySelectorAll('[data-slot]')];` +
          " const element = all[s.elements.findIndex(e => e.name === name)];" +
          " const r = element.getBoundingClientRect();" +
          " return [r.x + r.width / 2, r.y + r.height / 2]; })()"
      )
      await client.command("Input.dispatchMouseEvent", { type: "mouseMoved", x, y })
      for (const type of ["mousePressed", "mouseReleased"]) {
        await client.command("Input.dispatchMouseEvent", {
          type,
          x,
          y,
          button: "left",
          buttons: 1,
          clickCount: 1,
        })
      }
    } else {
      throw new Error(`unknown step ${JSON.stringify(step)}`)
    }
    await client.evaluate(settle)
    snapshots.push(await client.evaluate(snapshot))
  }
  return snapshots
}

async function main() {
  const out = process.argv[2]
  if (!out) throw new Error("usage: node popups/trace-popups.mjs OUTPUT_DIR")
  const traces = JSON.parse(fs.readFileSync(TRACES, "utf8"))
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "div-popup-traces-"))
  const css = fs.readFileSync(path.join(out, "pages/popups.css"), "utf8")
  fs.writeFileSync(path.join(scratch, "popups.css"), css)
  fs.writeFileSync(path.join(scratch, "trace.js"), await bundle())
  const snapshotFn = harnessScript("TRACE_SNAPSHOT_SCRIPT")
  const { chrome, client } = await launch(path.join(scratch, "profile"))
  const rows = []
  try {
    for (const script of traces.traces) {
      const page = path.join(scratch, `trace-${script.fixture}.html`)
      // Light theme, as the Div side; animations and transitions off, so
      // each step's state is the settled one.
      fs.writeFileSync(
        page,
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n" +
          '<link rel="stylesheet" href="popups.css">\n' +
          "<style>*,*::before,*::after{animation:none!important;transition:none!important}</style>\n" +
          `</head><body><main data-trace-fixture="${script.fixture}" class="p-4"></main>\n` +
          '<script src="trace.js"></script></body></html>\n'
      )
      try {
        const snapshots = await run(client, traces, script, "file://" + page, snapshotFn)
        rows.push({ trace: script.id, fixture: script.fixture, snapshots })
      } catch (error) {
        rows.push({ trace: script.id, fixture: script.fixture, error: String(error) })
      }
    }
  } finally {
    client.socket.close()
    chrome.kill()
  }
  const inputs = {}
  for (const file of [
    "tests/fidelity/components/popup-traces.json",
    "tests/fidelity/components/harness/reference_harness.py",
    "tests/fidelity/components/reference/package-lock.json",
    "tests/fidelity/components/reference/popups/fixtures.tsx",
    "tests/fidelity/components/reference/popups/trace-entry.tsx",
    "tests/fidelity/components/reference/popups/trace-popups.mjs",
  ]) {
    inputs[file] = sha256(fs.readFileSync(path.join(COMPONENTS, "../../..", file)))
  }
  const result = {
    schema: "div-components-popup-traces-chromium-v1",
    chrome: execFileSync(CHROME, ["--version"], { encoding: "utf8" }).trim(),
    traces_sha256: sha256(fs.readFileSync(TRACES)),
    provenance: {
      commit: process.env.GITHUB_SHA ?? null,
      run: process.env.GITHUB_RUN_ID ?? null,
      image: process.env.ImageOS ?? null,
      imageVersion: process.env.ImageVersion ?? null,
      node: process.version,
      inputs,
      notes: [
        "The runner's Chrome, not the pinned 147: behavior (attributes, focus), not pixels.",
        "Animations and transitions off; each step settles as the harness's TRACE_SETTLE_SCRIPT.",
      ],
    },
    rows,
  }
  fs.writeFileSync(path.join(out, "traces-chromium.json"), JSON.stringify(result, null, 1) + "\n")
  const failed = rows.filter((row) => row.error)
  console.log(`recorded ${rows.length - failed.length}/${rows.length} traces`)
  for (const row of failed) console.log(`  ${row.trace}: ${row.error}`)
  if (failed.length) process.exit(1)
}

await main()
