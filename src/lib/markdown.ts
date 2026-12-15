// Incremental, sanitised markdown for streamed answers.
//
// The answer is split into top-level blocks (paragraphs, lists, fenced code). While text
// streams, only the last block changes, so earlier blocks keep their DOM untouched (no
// flicker). A fenced code block is highlighted only once its closing fence arrives.
import DOMPurify from 'dompurify'
import { Marked } from 'marked'
import hljs from 'highlight.js/lib/core'
import bash from 'highlight.js/lib/languages/bash'
import cpp from 'highlight.js/lib/languages/cpp'
import csharp from 'highlight.js/lib/languages/csharp'
import css from 'highlight.js/lib/languages/css'
import go from 'highlight.js/lib/languages/go'
import java from 'highlight.js/lib/languages/java'
import javascript from 'highlight.js/lib/languages/javascript'
import json from 'highlight.js/lib/languages/json'
import kotlin from 'highlight.js/lib/languages/kotlin'
import lua from 'highlight.js/lib/languages/lua'
import php from 'highlight.js/lib/languages/php'
import python from 'highlight.js/lib/languages/python'
import ruby from 'highlight.js/lib/languages/ruby'
import rust from 'highlight.js/lib/languages/rust'
import sql from 'highlight.js/lib/languages/sql'
import swift from 'highlight.js/lib/languages/swift'
import typescript from 'highlight.js/lib/languages/typescript'
import xml from 'highlight.js/lib/languages/xml'
import yaml from 'highlight.js/lib/languages/yaml'

const languages = {
  bash, cpp, csharp, css, go, java, javascript, json, kotlin,
  lua, php, python, ruby, rust, sql,
  swift, typescript, xml, yaml,
}
for (const [name, lang] of Object.entries(languages)) hljs.registerLanguage(name, lang)
hljs.registerAliases(['sh', 'shell', 'powershell', 'ps1'], { languageName: 'bash' })
hljs.registerAliases(['js', 'jsx'], { languageName: 'javascript' })
hljs.registerAliases(['ts', 'tsx'], { languageName: 'typescript' })
hljs.registerAliases(['py'], { languageName: 'python' })
hljs.registerAliases(['rs'], { languageName: 'rust' })
hljs.registerAliases(['cs', 'c#'], { languageName: 'csharp' })
hljs.registerAliases(['c', 'c++', 'h'], { languageName: 'cpp' })
hljs.registerAliases(['html', 'svelte', 'vue'], { languageName: 'xml' })
hljs.registerAliases(['yml'], { languageName: 'yaml' })

export function escapeHtml(text: string): string {
  return text
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}

const md = new Marked({
  gfm: true,
  breaks: true,
  async: false,
  renderer: {
    code({ text, lang }) {
      const language = (lang ?? '').trim().split(/\s+/)[0]?.toLowerCase() ?? ''
      const body = language && hljs.getLanguage(language)
        ? hljs.highlight(text, { language, ignoreIllegals: true }).value
        : escapeHtml(text)
      const label = language ? `<span class="code-lang">${escapeHtml(language)}</span>` : ''
      return `<pre class="code">${label}<code class="hljs">${body}</code></pre>`
    },
  },
})

// Links would navigate the overlay itself; keep their text, show the URL as a tooltip.
DOMPurify.addHook('afterSanitizeAttributes', (node) => {
  if (node.tagName === 'A') {
    const href = node.getAttribute('href')
    node.removeAttribute('href')
    node.removeAttribute('target')
    if (href) node.setAttribute('title', href)
    node.setAttribute('class', 'md-link')
  }
})

export function sanitize(html: string): string {
  return DOMPurify.sanitize(html, {
    USE_PROFILES: { html: true },
    FORBID_TAGS: ['style', 'form', 'input', 'button', 'textarea', 'select', 'iframe', 'img'],
  })
}

export interface Block {
  text: string
  /** A fenced code block whose closing fence has not arrived yet. */
  open: boolean
}

const FENCE = /^\s{0,3}(`{3,}|~{3,})/

/** Splits markdown into top-level blocks: fenced code, or runs of non-blank lines. */
export function splitBlocks(markdown: string): Block[] {
  const blocks: Block[] = []
  let current: string[] = []
  let fence: string | null = null
  const flush = (open = false) => {
    if (current.length && current.some((l) => l.trim())) blocks.push({ text: current.join('\n'), open })
    current = []
  }
  for (const line of markdown.split('\n')) {
    const m = FENCE.exec(line)
    if (fence) {
      current.push(line)
      if (m && m[1][0] === fence[0] && m[1].length >= fence.length && line.trim() === m[1]) {
        fence = null
        flush()
      }
    } else if (m) {
      flush()
      fence = m[1]
      current.push(line)
    } else if (!line.trim()) {
      flush()
    } else {
      current.push(line)
    }
  }
  flush(fence !== null)
  return blocks
}

/** The code of a finished fenced block, for copying; null for any other block. */
export function codeOf(block: Block): string | null {
  if (block.open || !FENCE.test(block.text)) return null
  return block.text.split('\n').slice(1, -1).join('\n')
}

const cache = new Map<string, string>()

/** Sanitised HTML for one block; completed blocks are memoised. */
export function renderBlock(block: Block): string {
  if (block.open) {
    // Unclosed fence: plain monospace until it completes, then highlighted once.
    const lines = block.text.split('\n')
    const body = lines.slice(1).join('\n')
    return `<pre class="code"><code class="hljs">${escapeHtml(body)}</code></pre>`
  }
  const hit = cache.get(block.text)
  if (hit !== undefined) return hit
  const html = sanitize(md.parse(block.text) as string)
  if (cache.size > 500) cache.clear()
  cache.set(block.text, html)
  return html
}
