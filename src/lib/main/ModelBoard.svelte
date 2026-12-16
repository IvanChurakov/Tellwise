<script lang="ts">
  // "Models & voice": three orders side by side. The top card works; the next ones take over.
  // Dragging uses pointer events, not the system's drag and drop: its picture of the card would
  // be a separate window that screen sharing can see.
  import { onMount, tick } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import { getOrder, onOrder, setEffort, setOrder, type Effort, type OrderCard, type OrderGroup } from '../ipc'
  import Icon from '../Icon.svelte'
  import { dropIndex, moved, stepped, working, type Place, type Zone } from './board'

  let { onError, onKeys }: { onError: (msg: string) => void; onKeys: () => void } = $props()

  let groups = $state.raw<OrderGroup[]>([])
  /** The card being dragged, how far it is, and where it would land. */
  let drag = $state<{ group: string; id: string; dy: number; to: Place | null } | null>(null)
  let said = $state('')
  let board: HTMLElement | undefined = $state()
  let press: { group: string; id: string; y: number; scroll: number; pointer: number } | null = null

  const needsKey = $derived(groups.some((g) => g.on.some((c) => c.state === 'no_key' || c.state === 'bad_key')))
  const clock = (ms: number | null) => (ms === null ? '' : new Date(ms).toLocaleTimeString(currentLang(), { hour: '2-digit', minute: '2-digit' }))

  function detail(c: OrderCard, on: boolean): string {
    if (on && c.state === 'limit') return t('order.limit', { time: clock(c.until_ms) })
    if (on && c.state === 'busy') return t('order.busy', { time: clock(c.until_ms) })
    if (c.state === 'no_key' || c.state === 'bad_key' || c.state === 'no_model') return t(`order.${c.state}`)
    if (!c.usd_per_hour) return t('order.local')
    return t(c.free_tier ? 'order.price_free' : 'order.price', { usd: c.usd_per_hour.toFixed(2) })
  }

  async function apply(next: OrderGroup | null, id: string) {
    if (!next) return
    const before = groups
    groups = groups.map((g) => (g.id === next.id ? next : g))
    const place = next.on.findIndex((c) => c.id === id)
    const name = [...next.on, ...next.off].find((c) => c.id === id)!.label
    said = place < 0 ? t('order.turned_off', { name }) : t('order.moved', { name, n: place + 1 })
    try {
      await setOrder(next.id, next.on.map((c) => c.id))
    } catch (e) {
      groups = before
      onError(String(e))
    }
  }

  async function deepen(group: OrderGroup, id: string, effort: Effort) {
    const before = groups
    const set = (c: OrderCard) => (c.id === id ? { ...c, effort } : c)
    groups = groups.map((g) => (g.id === group.id ? { ...g, on: g.on.map(set), off: g.off.map(set) } : g))
    try {
      await setEffort(group.id, id, effort)
    } catch (e) {
      groups = before
      onError(String(e))
    }
  }

  const scroller = () => board?.closest('main') ?? null
  const cardOf = (group: string, id: string) => board?.querySelector<HTMLElement>(`[data-group="${group}"] [data-id="${CSS.escape(id)}"]`)

  function placeAt(group: string, id: string, y: number): Place | null {
    const column = board?.querySelector(`[data-group="${group}"]`)
    if (!column) return null
    const off = column.querySelector<HTMLElement>('[data-zone="off"]')!
    const zone: Zone = y < off.getBoundingClientRect().top ? 'on' : 'off'
    const middles = [...column.querySelectorAll<HTMLElement>(`[data-zone="${zone}"] [data-id]`)]
      .filter((e) => e.dataset.id !== id)
      .map((e) => {
        const r = e.getBoundingClientRect()
        return r.top + r.height / 2
      })
    return { zone, index: dropIndex(middles, y) }
  }

  function down(e: PointerEvent, group: string, id: string) {
    if (e.button !== 0 || !e.isPrimary) return
    press = { group, id, y: e.clientY, scroll: scroller()?.scrollTop ?? 0, pointer: e.pointerId }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
  }

  function move(e: PointerEvent) {
    if (!press || e.pointerId !== press.pointer) return
    const { group, id } = press
    // A click with a trembling hand is not a drag.
    if (!drag && Math.abs(e.clientY - press.y) < 5) return
    const area = scroller()
    if (area) {
      const r = area.getBoundingClientRect()
      if (e.clientY < r.top + 36) area.scrollTop -= 10
      else if (e.clientY > r.bottom - 36) area.scrollTop += 10
    }
    const scrolled = (area?.scrollTop ?? 0) - press.scroll
    drag = { group, id, dy: e.clientY - press.y + scrolled, to: placeAt(group, id, e.clientY) }
  }

  function up() {
    const done = drag
    press = null
    drag = null
    if (!done?.to) return
    const group = groups.find((g) => g.id === done.group)
    if (group) apply(moved(group, done.id, done.to), done.id)
  }

  function cancel() {
    press = null
    drag = null
  }

  async function key(e: KeyboardEvent, group: OrderGroup, id: string) {
    if (e.key === 'Escape' && drag) return cancel()
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return
    e.preventDefault()
    await apply(stepped(group, id, e.key === 'ArrowUp' ? -1 : 1), id)
    await tick()
    cardOf(group.id, id)?.focus()
  }

  /** Whether the line that shows the landing place goes before this card (`index` in its zone). */
  function lineBefore(group: OrderGroup, zone: Zone, index: number): boolean {
    if (drag?.group !== group.id || drag.to?.zone !== zone) return false
    const rest = group[zone].filter((c) => c.id !== drag!.id)
    return rest[drag.to.index]?.id === group[zone][index].id
  }
  function lineAtEnd(group: OrderGroup, zone: Zone): boolean {
    if (drag?.group !== group.id || drag.to?.zone !== zone) return false
    return drag.to.index >= group[zone].filter((c) => c.id !== drag!.id).length
  }

  onMount(() => {
    const load = () =>
      getOrder()
        .then((g) => (groups = g))
        .catch((e) => onError(String(e)))
    load()
    const unlisten = onOrder((g) => {
      // Do not pull the cards from under the pointer.
      if (!drag) groups = g
    })
    // Limits end on their own.
    const clock = setInterval(() => !drag && load(), 30_000)
    return () => {
      clearInterval(clock)
      unlisten.then((f) => f())
    }
  })
</script>

<header>
  <h1>{t('settings.models')}</h1>
  <p>{t('order.hint')} {t('order.depth_hint')} {t('order.keys_tip')}</p>
  {#if needsKey}<button class="link" onclick={onKeys}>{t('order.keys')}</button>{/if}
</header>

{#snippet zone(g: OrderGroup, z: Zone)}
  <ul data-zone={z} class={z} class:target={drag?.group === g.id && drag.to?.zone === z}>
    {#each g[z] as c, i (c.id)}
      {@const rests = z === 'on' && c.state !== 'ok'}
      {@const held = drag?.group === g.id && drag.id === c.id}
      {@const deep = z === 'on' && c.effort !== null}
      <li class:line={lineBefore(g, z, i)} class:held class:deep style:transform={held ? `translateY(${drag!.dy}px)` : undefined}>
        <button
          data-id={c.id}
          class:now={z === 'on' && working(g) === c.id}
          class:rests
          class:held
          aria-label={z === 'on' ? t('order.card_on', { name: c.label, n: i + 1, total: g.on.length, detail: detail(c, true) }) : t('order.card_off', { name: c.label, detail: detail(c, false) })}
          aria-keyshortcuts="Alt+ArrowUp Alt+ArrowDown"
          onpointerdown={(e) => down(e, g.id, c.id)}
          onpointermove={move}
          onpointerup={up}
          onpointercancel={cancel}
          onkeydown={(e) => key(e, g, c.id)}>
          {#if z === 'on'}<span class="n">{i + 1}</span>{/if}
          <span class="name"><b>{c.label}</b><small>{detail(c, z === 'on')}</small></span>
          <span class="grip"><Icon name="grip" size={14} /></span>
        </button>
        {#if deep}
          <!-- Beside the button, not in it: a control inside another cannot be reached by keyboard. -->
          <select
            value={c.effort}
            title={t('presets.effort_tip')}
            aria-label={t('order.depth', { name: c.label })}
            onchange={(e) => deepen(g, c.id, e.currentTarget.value as Effort)}>
            {#each c.efforts as e (e)}<option value={e}>{t(`presets.effort_${e}`)}</option>{/each}
          </select>
        {/if}
      </li>
    {/each}
    {#if !g[z].length}<li class="none">{t('order.drop_off')}</li>{:else if lineAtEnd(g, z)}<li class="line end"></li>{/if}
  </ul>
{/snippet}

<div class="board" bind:this={board}>
  {#each groups as g (g.id)}
    <section data-group={g.id}>
      <h2>{t(`order.${g.id}`)}</h2>
      <p>{t(`order.${g.id}_hint`)}</p>
      {@render zone(g, 'on')}
      <h3>{t('order.off')}</h3>
      {@render zone(g, 'off')}
    </section>
  {/each}
</div>
<p class="sr" role="status">{said}</p>

<style>
  header {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.01em;
  }
  p {
    margin: 0;
    color: var(--muted);
  }
  .link {
    padding: 0;
    border: none;
    background: none;
    color: var(--accent);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .board {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    align-items: start;
    gap: 18px;
    user-select: none;
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  section > p {
    margin-bottom: 8px;
    font-size: 12px;
  }
  h3 {
    margin: 14px 0 6px;
    padding-top: 10px;
    border-top: 1px solid var(--divider);
    color: var(--faint);
    font-size: 11px;
    font-weight: 500;
  }
  ul {
    min-height: 46px;
    margin: 0;
    padding: 0;
    border-radius: var(--radius);
    list-style: none;
  }
  ul.target {
    background: var(--hover);
    outline: 4px solid var(--hover);
  }
  li {
    position: relative;
    margin-bottom: 6px;
  }
  li.held {
    z-index: 3;
  }
  li:last-child {
    margin-bottom: 0;
  }
  li.line::before {
    content: '';
    position: absolute;
    z-index: 2;
    top: -4px;
    right: 0;
    left: 0;
    height: 2px;
    background: var(--accent);
  }
  li.end {
    height: 0;
  }
  li.end::before {
    top: -1px;
  }
  li button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    min-height: 46px;
    padding: 6px 8px 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--text);
    text-align: left;
    cursor: grab;
    touch-action: none;
  }
  li button:hover {
    border-color: var(--accent);
  }
  /* The depth sits in the empty bottom row of the card. */
  li.deep button {
    padding-bottom: 28px;
  }
  li select {
    position: absolute;
    bottom: 5px;
    left: 27px;
    width: auto;
    max-width: calc(100% - 60px);
    padding: 1px 2px;
    border: 1px solid transparent;
    background: none;
    color: var(--accent);
    font-size: 12px;
    cursor: pointer;
  }
  li select:hover,
  li select:focus-visible {
    border-color: var(--accent);
  }
  li select option {
    background: var(--panel-solid);
    color: var(--text);
  }
  li button.held {
    border-color: var(--accent);
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.35);
    cursor: grabbing;
  }
  .off button:not(.held) {
    background: none;
  }
  .off b {
    color: var(--muted);
  }
  .n {
    flex: none;
    width: 12px;
    color: var(--faint);
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .now {
    border-color: var(--accent);
  }
  .now .n {
    color: var(--accent);
  }
  .name {
    flex: 1;
    min-width: 0;
  }
  b {
    display: block;
    font-weight: 500;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .now b {
    font-weight: 600;
  }
  small {
    display: block;
    color: var(--muted);
    font-size: 11.5px;
    line-height: 1.35;
  }
  .rests b {
    color: var(--muted);
  }
  .rests small {
    color: var(--warn);
  }
  .grip {
    flex: none;
    color: var(--faint);
  }
  .none {
    padding: 12px 10px;
    border: 1px dashed var(--border);
    border-radius: var(--radius);
    color: var(--faint);
    font-size: 12px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
