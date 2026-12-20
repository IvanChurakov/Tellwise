<script lang="ts">
  // "About" → licenses: the block on the page and, behind its button, every bundled component
  // with its license text. The notices file is read only when the About page is shown.
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import PageHead from './PageHead.svelte'
  import { filterComponents, parseNotices, type Component } from './licenses'

  let { version, open = $bindable(false) }: { version: string; /** The list is shown. */ open?: boolean } = $props()

  let parts = $state<Component[]>([])
  let own = $state<Component | null>(null)
  let query = $state('')
  let expanded = $state<string | null>(null)

  onMount(() => {
    Promise.all([import('../../../THIRD-PARTY-NOTICES.txt?raw'), import('../../../LICENSE?raw')])
      .then(([notices, license]) => {
        parts = parseNotices(notices.default)
        own = { name: `Tellwise ${version}`, license: 'MIT', texts: [license.default.replace(/\r\n?/g, '\n').trim()] }
      })
      .catch((e) => console.error('notices failed to load', e))
  })

  const all = $derived(own ? [own, ...parts] : parts)
  const shown = $derived(filterComponents(all, query))

  function show() {
    query = ''
    expanded = null
    open = true
  }
</script>

{#if !open}
  <section class="block">
    <h3>{t('about.license_title')}</h3>
    <p class="text">{t('about.license_body')}</p>
    {#if parts.length}<p class="muted">{t('about.license_parts', { count: parts.length })}</p>{/if}
    <div><button onclick={show}><Icon name="scale" size={13} />{t('about.license_open')}</button></div>
  </section>
{:else}
  <div class="list-page">
    <button class="back" onclick={() => (open = false)}><Icon name="chevronLeft" size={13} />{t('settings.about')}</button>
    <PageHead title={t('licenses.title')} lede={t('licenses.meta', { count: parts.length })} />
    <label class="search">
      <Icon name="search" size={14} />
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={query} placeholder={t('licenses.search')} aria-label={t('licenses.search')} autofocus />
      {#if query.trim()}<span class="muted">{t('licenses.found', { n: shown.length, total: all.length })}</span>{/if}
    </label>
    <div class="list">
      {#each shown as c (c.name)}
        {@const isOpen = expanded === c.name}
        <div class="item" class:open={isOpen}>
          <button class="head" aria-expanded={isOpen} onclick={() => (expanded = isOpen ? null : c.name)}>
            <span class="chev"><Icon name="chevron" size={12} /></span>
            <span class="name">{c.name}</span>
            <span class="grow"></span>
            <span class="tag" class:own={c === own}>{c.license}</span>
          </button>
          {#if isOpen}
            <pre class="text-block">{c.texts.join('\n\n- - -\n\n')}</pre>
            <p class="muted note">{t('licenses.scroll')}</p>
          {/if}
        </div>
      {:else}
        <p class="muted empty">{t('licenses.none')}</p>
      {/each}
    </div>
    <p class="muted">{t('licenses.source')}</p>
  </div>
{/if}

<style>
  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 12px;
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  p {
    margin: 0;
    font-size: 12px;
    line-height: 1.6;
  }
  .text {
    color: var(--text);
  }
  .muted {
    color: var(--muted);
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .list-page {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .back {
    align-self: flex-start;
    gap: 4px;
    padding: 3px 6px 3px 2px;
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  .back:hover {
    color: var(--text);
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--muted);
    font-size: 12px;
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 13px;
    outline: none;
  }
  .list {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .item + .item {
    border-top: 1px solid var(--divider);
  }
  .head {
    display: flex;
    width: 100%;
    gap: 8px;
    padding: 7px 12px;
    border: 0;
    border-radius: 0;
    background: none;
    text-align: left;
  }
  .head:hover {
    background: var(--hover);
  }
  .chev {
    display: flex;
    color: var(--muted);
    transform: rotate(-90deg);
    transition: transform 0.12s;
  }
  .open .chev {
    transform: none;
  }
  .name {
    font-family: 'IBM Plex Mono', monospace;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .grow {
    flex: 1;
  }
  .tag {
    flex: none;
    color: var(--muted);
    font-size: 11.5px;
    white-space: nowrap;
  }
  .tag.own {
    color: var(--accent);
    font-weight: 500;
  }
  .text-block {
    margin: 0 12px 6px 32px;
    padding: 10px 12px;
    max-height: 240px;
    overflow: auto;
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--text);
    font-family: 'IBM Plex Mono', monospace;
    font-size: 11.5px;
    line-height: 1.5;
    white-space: pre-wrap;
  }
  .note {
    margin: 0 12px 10px 32px;
  }
  .empty {
    padding: 10px 12px;
  }
</style>
