// Writes THIRD-PARTY-NOTICES.txt: every library that ends up inside Tellwise, with its license
// text. Rust crates come from `cargo metadata` (the exact tree of the Windows build, without
// build-only and test-only crates); web packages are the ones the interface bundles. Run it
// whenever dependencies change: `npm run notices`. No network access, no extra tools.
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const OUT = join(root, 'THIRD-PARTY-NOTICES.txt')
const LICENSE_FILE = /^(licen[cs]e|copying|notice|unlicense|copyright)/i

const norm = (s) => s.replace(/\r\n?/g, '\n').replace(/[ \t]+$/gm, '').trim()

function licenseFiles(dir) {
  return readdirSync(dir)
    .filter((f) => LICENSE_FILE.test(f) && !f.endsWith('.rs'))
    .sort()
    .map((f) => norm(readFileSync(join(dir, f), 'utf8')))
}

// Standard texts for the few crates that publish no license file of their own.
const MIT = (holder) => `MIT License

Copyright (c) ${holder}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`

const BSD3 = (holder) => `BSD 3-Clause License

Copyright (c) ${holder}

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice,
   this list of conditions and the following disclaimer in the documentation
   and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its
   contributors may be used to endorse or promote products derived from
   this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.`

/** Full texts that other crates in the tree ship verbatim (Apache-2.0, MPL-2.0, Unlicense). */
function collectStandard(dirs) {
  const found = {}
  const marks = {
    'Apache-2.0': 'Apache License\nVersion 2.0, January 2004',
    'MPL-2.0': 'Mozilla Public License Version 2.0',
    Unlicense: 'This is free and unencumbered software released into the public domain.',
  }
  for (const dir of dirs) {
    for (const text of licenseFiles(dir)) {
      for (const [id, mark] of Object.entries(marks)) {
        const t = text.replace(/^\s+/gm, '')
        if (!found[id] && t.startsWith(mark.replace(/^\s+/gm, ''))) found[id] = text
      }
    }
  }
  return found
}

function fallback(pkg, standard) {
  const holder = (pkg.authors ?? []).map((a) => a.replace(/\s*<[^>]*>/, '')).join(', ') || `the ${pkg.name} authors`
  // The first license of an "A OR B" expression is the one we take.
  const first = (pkg.license ?? '').split(/\s+OR\s+|\//)[0].replace(/[()]/g, '').trim()
  if (first === 'MIT') return MIT(holder)
  if (first === 'BSD-3-Clause') return BSD3(holder)
  if (standard[first]) return standard[first]
  throw new Error(`no license text for ${pkg.name} ${pkg.version} (${pkg.license})`)
}

// ---- Rust crates --------------------------------------------------------------------------

const meta = JSON.parse(
  execFileSync(
    'cargo',
    ['metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc', '--manifest-path', join(root, 'src-tauri', 'Cargo.toml')],
    { encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 },
  ),
)
const packages = new Map(meta.packages.map((p) => [p.id, p]))
const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]))
const reached = new Set()
const stack = [meta.resolve.root]
while (stack.length) {
  const id = stack.pop()
  if (reached.has(id)) continue
  reached.add(id)
  for (const dep of nodes.get(id).deps) {
    if (dep.dep_kinds.some((k) => k.kind === null || k.kind === 'normal')) stack.push(dep.pkg)
  }
}
reached.delete(meta.resolve.root)
const crates = [...reached].map((id) => packages.get(id)).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version))
const standard = collectStandard(crates.map((p) => dirname(p.manifest_path)))

const entries = [] // { name, license, texts[] }
for (const pkg of crates) {
  const dir = dirname(pkg.manifest_path)
  // Some crates add a file holding only the license expression next to the full texts.
  let texts = licenseFiles(dir).filter((t) => t !== pkg.license)
  if (!texts.length) texts = [fallback(pkg, standard)]
  entries.push({ name: `${pkg.name} ${pkg.version}`, license: pkg.license ?? '', texts })
  // C++ code compiled into the app from inside a crate.
  const vendored = join(dir, 'whisper.cpp', 'LICENSE')
  if (pkg.name === 'whisper-rs-sys' && existsSync(vendored)) {
    entries.push({ name: 'whisper.cpp and ggml (built from whisper-rs-sys)', license: 'MIT', texts: [norm(readFileSync(vendored, 'utf8'))] })
  }
}

// ---- web packages bundled into the interface ------------------------------------------------

const pj = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'))
// Svelte compiles into the bundle together with the two small packages its runtime imports.
const web = [...Object.keys(pj.dependencies ?? {}), 'svelte', 'clsx', 'esm-env']
for (const name of [...new Set(web)].sort()) {
  const dir = join(root, 'node_modules', name)
  const p = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'))
  const texts = licenseFiles(dir)
  if (!texts.length) throw new Error(`no license file in node_modules/${name}`)
  entries.push({ name: `${name} ${p.version} (npm)`, license: typeof p.license === 'string' ? p.license : '', texts })
}

// ---- not packages: the Windows loader and the models downloaded on request -----------------

entries.push({
  name: 'Microsoft Edge WebView2 loader (linked through webview2-com-sys)',
  license: 'Microsoft WebView2 SDK license (BSD-3-Clause style)',
  texts: [
    'Copyright (C) Microsoft Corporation. All rights reserved.\n\nDistributed under the license of the Microsoft.Web.WebView2 package:\nhttps://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.4402.50/License',
  ],
})
entries.push({
  name: 'Whisper speech models (downloaded only when you choose Whisper; ggml files from huggingface.co/ggerganov/whisper.cpp)',
  license: 'MIT',
  texts: [MIT('2022 OpenAI')],
})
entries.push({
  name: 'Silero VAD voice detector (downloaded together with a Whisper model; ggml file from huggingface.co/ggml-org/whisper-vad)',
  license: 'MIT',
  texts: [MIT('2020-present Silero Team')],
})

// ---- write: one block per distinct license text, naming every component that uses it ---

// A crate under "MIT OR Apache-2.0" ships both texts; each distinct text is printed once.
const groups = new Map()
for (const e of entries) {
  for (const text of new Set(e.texts)) {
    // Texts that differ only in line wrapping and indentation count as one.
    const key = text.replace(/\s+/g, ' ')
    if (!groups.has(key)) groups.set(key, { text, list: [] })
    groups.get(key).list.push(e)
  }
}
const rule = '='.repeat(78)
let out = `Tellwise: third-party notices

Tellwise is distributed under the MIT License (see LICENSE). It includes the
components listed below, each under its own license. Components with the same
license text are listed together above that text; a component offered under
several licenses (for example "MIT OR Apache-2.0") appears above each of them.

Generated by scripts/notices.mjs from the dependency tree of this build:
${crates.length} Rust crates, ${web.length} web packages and ${entries.length - crates.length - web.length} other components.
Source code of every Rust crate, including the MPL-2.0 ones, is published on
crates.io under the name and version shown.
`
for (const { text, list } of groups.values()) {
  out += `\n${rule}\n${list.map((e) => `${e.name}${e.license ? `  [${e.license}]` : ''}`).join('\n')}\n${rule}\n\n${text}\n`
}
writeFileSync(OUT, out.replace(/\n/g, '\r\n'))
console.log(`THIRD-PARTY-NOTICES.txt: ${entries.length} components, ${groups.size} license texts, ${Math.round(out.length / 1024)} KB`)
