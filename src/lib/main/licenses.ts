// Reads THIRD-PARTY-NOTICES.txt (written by scripts/notices.mjs) into one entry per component.
// The file lists components with the same license text together above that text, so a component
// offered under several licenses appears above each of them.

export type Component = { name: string; license: string; texts: string[] }

const RULE = '='.repeat(78)

export function parseNotices(file: string): Component[] {
  const blocks = file.replace(/\r\n?/g, '\n').split(`\n${RULE}\n`)
  const byName = new Map<string, Component>()
  // blocks: [header, names, text, names, text, …]
  for (let i = 1; i + 1 < blocks.length; i += 2) {
    const text = blocks[i + 1].trim()
    for (const line of blocks[i].split('\n')) {
      if (!line.trim()) continue
      const m = /^(.*?)(?: {2}\[(.*)\])?$/.exec(line.trim())!
      const name = m[1]
      const c = byName.get(name) ?? { name, license: m[2] ?? '', texts: [] }
      c.texts.push(text)
      byName.set(name, c)
    }
  }
  return [...byName.values()].sort((a, b) => sortKey(a.name).localeCompare(sortKey(b.name), 'en', { sensitivity: 'base' }))
}

const sortKey = (name: string) => name.replace(/^@/, '')

export function filterComponents(list: Component[], query: string): Component[] {
  const q = query.trim().toLowerCase()
  return q ? list.filter((c) => c.name.toLowerCase().includes(q)) : list
}
