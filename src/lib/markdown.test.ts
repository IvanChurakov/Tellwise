// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { codeOf, renderBlock, splitBlocks } from './markdown'

describe('splitBlocks', () => {
  it('splits paragraphs and keeps fenced code whole, including blank lines inside', () => {
    const md = 'Перший абзац.\n\nДругий\nрядок.\n\n```rust\nfn main() {\n\n    println!("hi");\n}\n```\nПісля.'
    const blocks = splitBlocks(md)
    expect(blocks.map((b) => b.open)).toEqual([false, false, false, false])
    expect(blocks[2].text).toBe('```rust\nfn main() {\n\n    println!("hi");\n}\n```')
    expect(blocks[3].text).toBe('Після.')
  })

  it('marks an unclosed fence as open while streaming', () => {
    const blocks = splitBlocks('Код:\n\n```js\nconst a = 1')
    expect(blocks.at(-1)).toEqual({ text: '```js\nconst a = 1', open: true })
  })

  it('earlier blocks are unchanged as text grows (no re-render while streaming)', () => {
    const a = splitBlocks('Абзац один.\n\nАбзац дв')
    const b = splitBlocks('Абзац один.\n\nАбзац два, ще текст')
    expect(b[0]).toEqual(a[0])
  })
})

describe('renderBlock', () => {
  it('renders markdown', () => {
    const html = renderBlock({ text: '**жирний** і `код`', open: false })
    expect(html).toContain('<strong>жирний</strong>')
    expect(html).toContain('<code>код</code>')
  })

  it('highlights closed code blocks with a language label', () => {
    const html = renderBlock({ text: '```python\nprint("x")\n```', open: false })
    expect(html).toContain('code-lang')
    expect(html).toContain('hljs-')
  })

  it('shows open code blocks as escaped plain text', () => {
    const html = renderBlock({ text: '```html\n<b>tag', open: true })
    expect(html).toContain('&lt;b&gt;tag')
    expect(html).not.toContain('<b>')
  })

  it('never lets HTML or scripts from the model through', () => {
    const evil = [
      '<script>window.pwned = 1</script>',
      '<img src=x onerror="window.pwned=1">',
      '<a href="javascript:alert(1)">click</a>',
      '[link](javascript:alert(1))',
      '<iframe src="https://example.com"></iframe>',
      '<div onclick="alert(1)">x</div>',
    ].join('\n\n')
    for (const block of splitBlocks(evil)) {
      const html = renderBlock(block)
      expect(html).not.toMatch(/<script|onerror|onclick|javascript:|<iframe|<img/i)
    }
  })

  it('keeps link text but removes the navigable href', () => {
    const html = renderBlock({ text: '[docs](https://example.com)', open: false })
    expect(html).toContain('docs')
    expect(html).not.toContain('href=')
    expect(html).toContain('title="https://example.com"')
  })
})

describe('codeOf', () => {
  it('gives the code of a finished block only', () => {
    const [text, code] = splitBlocks('Спершу так:\n\n```rust\nfn a() {\n\n}\n```')
    expect(codeOf(text)).toBeNull()
    expect(codeOf(code)).toBe('fn a() {\n\n}')
    expect(codeOf(splitBlocks('```rust\nfn a() {')[0])).toBeNull()
  })
})
