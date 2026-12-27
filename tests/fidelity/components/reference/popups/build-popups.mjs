// Build static pages of the popup fixtures (temporary; runs on a GitHub
// runner after `npm ci` from the committed lockfile).
//
//   node popups/build-popups.mjs OUTPUT_DIR
//
// 1. Bundle popups/entry.tsx (React, Radix and the vendored shadcn/ui files)
//    into a scratch directory. The bundle never reaches OUTPUT_DIR.
// 2. Write one page per fixture and theme, load it in Chrome with
//    `--dump-dom` and keep the DOM the scripts left: twice, the second time
//    with the CSS compiled from the first dump, so layout-dependent values
//    (Radix's size variables) come from styled pages.
// 3. Drop every script, move each Floating UI wrapper to its fixture's
//    fixed anchor, and stop animations and transitions (a static page shows
//    the end state).
// 4. Compile Tailwind over the dumped pages into OUTPUT_DIR/popups.css,
//    exactly as build.mjs does for reference.css, and write the pages and
//    provenance.json (versions and SHA-256 of every input and output).
//
// CHROME names the browser (default `google-chrome`). FONT_PREFIX is the
// path from the pages to tests/fidelity/components/assets/ (default: pages
// extracted to <checkout>/out/component-popups/pages/).

import { execFileSync, spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"

import * as esbuild from "esbuild"

const HERE = path.dirname(fileURLToPath(import.meta.url))
const ROOT = path.dirname(HERE)
const THEMES = ["light", "dark"]
const CHROME = process.env.CHROME || "google-chrome"
const FONT_PREFIX = process.env.FONT_PREFIX || "../../../tests/fidelity/components/assets/"

const GLOBALS_IMPORTS = [
  '@import "tailwindcss";',
  '@import "tw-animate-css";',
  '@import "shadcn/tailwind.css";',
]
const ENTRY_IMPORTS = [
  '@import "tailwindcss" source(none);',
  '@source "./pages/*.html";',
  '@source "./pages/classes.txt";',
  '@import "tw-animate-css";',
  '@import "./shadcn/tailwind.css";',
]
const FONT_FACES = [
  ["Geist", "fonts/geist/Geist-Variable.woff2"],
  ["Geist Mono", "fonts/geist/GeistMono-Variable.woff2"],
  ["Inter", "fonts/inter/InterVariable.woff2"],
]
const STATIC_STYLE =
  "<style data-popup-static>*,*::before,*::after{animation:none!important;transition:none!important}</style>"

const sha256 = (data) => createHash("sha256").update(data).digest("hex")

function fontCss() {
  const faces = FONT_FACES.map(
    ([family, file]) =>
      "@font-face {\n" +
      `  font-family: "${family}";\n` +
      "  font-style: normal;\n" +
      "  font-weight: 100 900;\n" +
      "  font-display: block;\n" +
      `  src: url("${FONT_PREFIX}${file}") format("woff2");\n` +
      "}\n"
  )
  return (
    "\n" +
    faces.join("") +
    '@theme {\n  --font-sans: "Geist";\n  --font-mono: "Geist Mono";\n  --font-inter: "Inter";\n}\n'
  )
}

function compileCss(scratch, pages) {
  const globals = fs.readFileSync(path.join(ROOT, "shadcn/globals.css"), "utf8")
  const lines = globals.split("\n")
  for (const [index, expected] of GLOBALS_IMPORTS.entries()) {
    if (lines[index] !== expected) throw new Error(`globals.css line ${index + 1} is not ${expected}`)
  }
  const dir = fs.mkdtempSync(path.join(scratch, "css-"))
  fs.mkdirSync(path.join(dir, "shadcn"))
  fs.copyFileSync(path.join(ROOT, "shadcn/tailwind.css"), path.join(dir, "shadcn/tailwind.css"))
  fs.mkdirSync(path.join(dir, "pages"))
  for (const [name, text] of pages) fs.writeFileSync(path.join(dir, "pages", name), text)
  // The dumped markup escapes `&` in class names (`[&amp;_svg]:size-4`),
  // which Tailwind's scanner can't read: give it the class lists unescaped.
  const classes = new Set()
  for (const [, text] of pages) {
    for (const match of text.matchAll(/ class="([^"]*)"/g)) {
      classes.add(match[1].replaceAll("&quot;", '"').replaceAll("&#39;", "'").replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&"))
    }
  }
  fs.writeFileSync(path.join(dir, "pages", "classes.txt"), [...classes].join("\n") + "\n")
  const input = path.join(dir, "popups.input.css")
  const output = path.join(dir, "popups.css")
  fs.writeFileSync(
    input,
    [...ENTRY_IMPORTS, ...lines.slice(GLOBALS_IMPORTS.length)].join("\n") + fontCss()
  )
  const cli = path.join(ROOT, "node_modules/@tailwindcss/cli/dist/index.mjs")
  const result = spawnSync(process.execPath, [cli, "-i", input, "-o", output], {
    cwd: dir,
    encoding: "utf8",
  })
  if (result.status !== 0) throw new Error(`tailwindcss failed:\n${result.stderr}`)
  return fs.readFileSync(output, "utf8")
}

// The registry's own imports (`@/registry/new-york-v4/ui/button`) resolve
// to the vendored copies.
const registry = {
  name: "registry",
  setup(build) {
    build.onResolve({ filter: /^@\/registry\/new-york-v4\/ui\// }, (args) => ({
      path: path.join(ROOT, "shadcn/ui", args.path.split("/").pop() + ".tsx"),
    }))
  },
}

async function bundle(file, platform) {
  const result = await esbuild.build({
    entryPoints: [file],
    bundle: true,
    write: false,
    format: platform === "browser" ? "iife" : "esm",
    platform,
    target: platform === "browser" ? "chrome120" : "node22",
    jsx: "automatic",
    plugins: [registry],
    define: { "process.env.NODE_ENV": '"production"' },
    nodePaths: [path.join(ROOT, "node_modules")],
    logLevel: "error",
  })
  return result.outputFiles[0].text
}

function shell(id, theme, css) {
  const htmlClass = theme === "dark" ? ' class="dark"' : ""
  return (
    "<!DOCTYPE html>\n" +
    `<html lang="en"${htmlClass}>\n<head>\n<meta charset="utf-8">\n` +
    `<title>popup-${id}-${theme}</title>\n` +
    (css ? '<link rel="stylesheet" href="popups.css">\n' : "") +
    "</head>\n<body>\n" +
    `<main data-fixture="${id}-${theme}" class="p-4"></main>\n` +
    '<script src="popups.js"></script>\n' +
    "</body>\n</html>\n"
  )
}

function dump(file) {
  return execFileSync(
    CHROME,
    [
      "--headless=new",
      "--no-sandbox",
      "--disable-gpu",
      "--hide-scrollbars",
      "--allow-file-access-from-files",
      "--window-size=1280,800",
      "--virtual-time-budget=4000",
      "--dump-dom",
      pathToFileURL(file).href,
    ],
    { encoding: "utf8", maxBuffer: 64 << 20, stdio: ["ignore", "pipe", "ignore"] }
  )
}

// The wrapper Floating UI positions, moved to `anchor`.
const WRAPPER = /(<div data-radix-popper-content-wrapper=""[^>]*? style=")([^"]*)(")/g

function staticPage(fixture, theme, dom) {
  if (!dom.includes("data-popup-ready")) throw new Error(`${fixture.id}-${theme}: never ready`)
  let html = dom.replace(/<script\b[^>]*>[\s\S]*?<\/script>/g, "")
  let wrappers = 0
  html = html.replace(WRAPPER, (_, open, style, close) => {
    wrappers += 1
    if (!fixture.anchor) throw new Error(`${fixture.id}: a popper wrapper without an anchor`)
    const [left, top] = fixture.anchor
    const kept = style
      .split(";")
      .map((part) => part.trim())
      .filter((part) => part && !/^(transform|left|top)\s*:/.test(part))
    return `${open}${[...kept, `left: ${left}px`, `top: ${top}px`].join("; ")};${close}`
  })
  const open = fixture.id.endsWith("-open")
  if (open && fixture.anchor && wrappers !== 1) {
    const at = dom.indexOf("data-radix-popper")
    throw new Error(
      `${fixture.id}-${theme}: ${wrappers} popper wrappers near ${dom.slice(Math.max(0, at - 80), at + 200)}`
    )
  }
  html = html.replace("</head>", `${STATIC_STYLE}\n</head>`)
  return "<!DOCTYPE html>\n" + html.replace(/^<!DOCTYPE html>\s*/i, "") + "\n"
}

async function main() {
  const out = process.argv[2]
  if (!out) throw new Error("usage: node popups/build-popups.mjs OUTPUT_DIR")
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "div-popups-"))
  const fixturesModule = path.join(scratch, "fixtures.mjs")
  fs.writeFileSync(fixturesModule, await bundle(path.join(HERE, "fixtures.tsx"), "node"))
  fs.symlinkSync(path.join(ROOT, "node_modules"), path.join(scratch, "node_modules"), "junction")
  const { popupFixtures } = await import(pathToFileURL(fixturesModule).href)
  const stage = path.join(scratch, "stage")
  fs.mkdirSync(stage)
  fs.writeFileSync(path.join(stage, "popups.js"), await bundle(path.join(HERE, "entry.tsx"), "browser"))

  let css = ""
  let pages = new Map()
  for (const pass of [1, 2]) {
    if (pass === 2) fs.writeFileSync(path.join(stage, "popups.css"), css)
    pages = new Map()
    for (const fixture of popupFixtures) {
      for (const theme of THEMES) {
        const name = `popup-${fixture.id}-${theme}.html`
        const file = path.join(stage, name)
        fs.writeFileSync(file, shell(fixture.id, theme, pass === 2))
        let dom = dump(file)
        for (let attempt = 1; attempt < 3 && !dom.includes("data-popup-ready"); attempt++) {
          dom = dump(file)
        }
        pages.set(name, staticPage(fixture, theme, dom))
      }
    }
    css = compileCss(scratch, pages)
  }

  const pagesDir = path.join(out, "pages")
  fs.mkdirSync(pagesDir, { recursive: true })
  const outputs = {}
  for (const [name, text] of [...pages, ["popups.css", css]]) {
    fs.writeFileSync(path.join(pagesDir, name), text)
    outputs[`pages/${name}`] = sha256(text)
  }
  const manifest = popupFixtures.map(({ id, component, description, anchor, contextMenuAt }) => ({
    id,
    component,
    description,
    anchor: anchor ?? null,
    contextMenuAt: contextMenuAt ?? null,
  }))
  fs.writeFileSync(path.join(pagesDir, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n")
  outputs["pages/manifest.json"] = sha256(JSON.stringify(manifest, null, 2) + "\n")
  const inputs = {}
  for (const file of [
    "package-lock.json",
    "shadcn/globals.css",
    "shadcn/tailwind.css",
    "popups/fixtures.tsx",
    "popups/entry.tsx",
    "popups/build-popups.mjs",
  ]) {
    inputs[file] = sha256(fs.readFileSync(path.join(ROOT, file)))
  }
  const version = (name) =>
    JSON.parse(fs.readFileSync(path.join(ROOT, "node_modules", name, "package.json"), "utf8")).version
  const provenance = {
    schema: "div-components-popup-pages-v1",
    commit: process.env.GITHUB_SHA ?? null,
    run: process.env.GITHUB_RUN_ID ?? null,
    runner: {
      os: process.env.RUNNER_OS ?? os.platform(),
      image: process.env.ImageOS ?? null,
      imageVersion: process.env.ImageVersion ?? null,
    },
    node: process.version,
    chrome: execFileSync(CHROME, ["--version"], { encoding: "utf8" }).trim(),
    packages: Object.fromEntries(
      ["react", "react-dom", "radix-ui", "tailwindcss", "@tailwindcss/cli", "tw-animate-css", "esbuild"].map(
        (name) => [name, version(name)]
      )
    ),
    fontPrefix: FONT_PREFIX,
    notes: [
      "Chrome here only runs React and Radix to produce markup; captures use the pinned Chrome 147 locally.",
      "Scripts removed; Floating UI wrappers moved to each fixture's anchor; animations and transitions off.",
      "Command and Combobox are absent: cmdk is not in the lockfile.",
    ],
    inputs,
    outputs,
  }
  fs.writeFileSync(path.join(out, "provenance.json"), JSON.stringify(provenance, null, 2) + "\n")
  console.log(`wrote ${pages.size} pages to ${pagesDir}`)
}

await main()
