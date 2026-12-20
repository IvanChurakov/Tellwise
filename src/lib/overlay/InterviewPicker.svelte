<script lang="ts">
  // The overlay title: which interview is on, and a menu to switch it (also mid-call).
  import { onMount } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import { withKey } from '../hotkeyStore.svelte'
  import { getInterviews, onInterviews, openMain, setActiveInterview, type Interview, type Interviews } from '../ipc'
  import Icon from '../Icon.svelte'
  import { formatWhen, groupInterviews } from '../main/interviews'

  let { onError }: { onError: (msg: string) => void } = $props()

  let data = $state<Interviews>({ interviews: [], active_id: null })
  let open = $state(false)
  let root: HTMLElement | undefined = $state()

  const active = $derived(data.interviews.find((i) => i.id === data.active_id))
  const name = (i: Interview) => i.company.trim() || t('interview.untitled')
  const title = $derived(active ? `${name(active)}, ${t(`stage.${active.stage}`)}` : 'Tellwise')
  // Past ones are not for switching to mid-call (the active one always stays visible).
  const choices = $derived(
    open
      ? groupInterviews(data.interviews, new Date()).flatMap((g) =>
          g.group === 'past' ? g.items.filter((i) => i.id === data.active_id) : g.items,
        )
      : [],
  )

  function detail(i: Interview) {
    const when = formatWhen(i.at, new Date(), currentLang(), { yesterday: t('interview.yesterday'), today: t('interview.today'), tomorrow: t('interview.tomorrow') })
    return [t(`stage.${i.stage}`), when].filter(Boolean).join(', ')
  }

  /** The window also blurs for a moment while focus moves into it; only a lasting loss closes. */
  function leave() {
    setTimeout(() => {
      if (!document.hasFocus()) open = false
    }, 250)
  }

  async function act(action: () => Promise<unknown>) {
    open = false
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    getInterviews()
      .then((s) => (data = s))
      .catch((e) => onError(String(e)))
    const unlisten = onInterviews((s) => (data = s))
    return () => {
      unlisten.then((f) => f())
    }
  })
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && root && !root.contains(e.target as Node)) open = false
  }}
  onkeydown={(e) => {
    if (open && e.key === 'Escape') open = false
  }}
  onblur={leave} />

<div class="picker" bind:this={root}>
  <button class="title" class:open aria-haspopup="menu" aria-expanded={open} title={title} onclick={() => (open = !open)}>
    <span>{title}</span>
    <Icon name="chevron" size={13} />
  </button>
  {#if open}
    <div class="drop" role="menu">
      {#if choices.length}
        <div class="items">
          {#each choices as i (i.id)}
            <button role="menuitemradio" aria-checked={i.id === data.active_id} class="item" class:on={i.id === data.active_id} onclick={() => act(() => setActiveInterview(i.id))}>
              <b>{name(i)}</b><span>{detail(i)}</span>
            </button>
          {/each}
        </div>
        <button role="menuitemradio" aria-checked={!active} class="item" class:on={!active} onclick={() => act(() => setActiveInterview(null))}>{t('interview.no_card')}</button>
        <hr />
      {/if}
      <button role="menuitem" class="item" onclick={() => act(() => openMain())}>{withKey(t('action.open_main'), 'open_main')}</button>
    </div>
  {/if}
</div>

<style>
  .picker {
    position: relative;
    display: flex;
    flex: 0 1 auto;
    min-width: 26px;
  }
  .title {
    display: inline-flex;
    min-width: 0;
    align-items: center;
    gap: 5px;
    height: 28px;
    margin-left: -4px;
    padding: 0 6px;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font-weight: 600;
    cursor: pointer;
  }
  .title:hover,
  .title.open {
    background: var(--hover);
  }
  .title span {
    /* A few letters of the name survive a crowded bar; the full name is in the tooltip. */
    min-width: min(4.5em, 100%);
    max-width: 150px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* One letter of a name says nothing. */
  @media (max-width: 350px) {
    .title span {
      display: none;
    }
  }
  .drop {
    position: absolute;
    top: 34px;
    left: -10px;
    z-index: 12;
    width: min(290px, calc(100vw - 12px));
    padding: 6px 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.35);
    cursor: default;
  }
  .items {
    max-height: min(280px, 50vh);
    overflow-y: auto;
  }
  .item {
    display: block;
    width: 100%;
    padding: 7px 14px 7px 12px;
    border: none;
    border-left: 2px solid transparent;
    background: none;
    color: var(--text);
    line-height: 1.4;
    text-align: left;
    cursor: pointer;
  }
  .item:hover {
    background: var(--hover);
  }
  .item.on {
    border-left-color: var(--accent);
    background: var(--accent-soft);
  }
  .item b,
  .item span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item b {
    font-weight: 600;
  }
  .item span {
    color: var(--muted);
    font-size: 12px;
  }
  hr {
    height: 1px;
    margin: 6px 0;
    border: none;
    background: var(--divider);
  }
</style>
