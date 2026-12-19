<script lang="ts">
  // The heart of the main window: the interview list on the left, the selected card on the
  // right with "Start" (pre-start check) and "About the interview" (the form).
  import { onMount, untrack } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import {
    getInterviews,
    getStories,
    newInterview,
    newStory,
    onInterviews,
    onStories,
    type Interview,
    type Interviews,
    type OverlayState,
    type PresetsSnapshot,
    type Story,
  } from '../ipc'
  import Icon from '../Icon.svelte'
  import InterviewForm from './InterviewForm.svelte'
  import Preflight from './Preflight.svelte'
  import Questions from './Questions.svelte'
  import SheetEditor from './SheetEditor.svelte'
  import CardSessions from './CardSessions.svelte'
  import PracticeSetup, { type PracticePlan } from './PracticeSetup.svelte'
  import { formatTime, formatWhen, groupInterviews, pickInitial, type Group } from './interviews'

  let {
    overlay,
    presets,
    visible,
    openCard = null,
    onError,
    onSection,
    onStory,
    onSession,
    onPractice,
  }: {
    overlay: OverlayState | null
    presets: PresetsSnapshot | null
    /** False while the window is hidden: the microphone check must not run then. */
    visible: boolean
    /** Card to open, and on which tab. */
    openCard?: { id: string; tab: 'questions' | 'practice' } | null
    onError: (msg: string) => void
    onSection: (section: 'models' | 'audio' | 'profile') => void
    /** Opens this story in "My stories". */
    onStory: (id: string) => void
    /** Opens this conversation in "History". */
    onSession: (id: string) => void
    onPractice: (plan: PracticePlan) => void
  } = $props()

  let data = $state<Interviews | null>(null)
  let selectedId = $state<string | null>(untrack(() => openCard?.id ?? null))
  const TABS = ['start', 'form', 'questions', 'sheet', 'sessions', 'practice'] as const
  let tab = $state<(typeof TABS)[number]>(untrack(() => openCard?.tab ?? 'start'))
  let stories = $state<Story[]>([])
  /** Starting without a card, chosen on the empty screen. */
  let bare = $state(false)
  let now = $state(new Date())

  const groups = $derived(data ? groupInterviews(data.interviews, now) : [])
  const selected = $derived(data?.interviews.find((i) => i.id === selectedId) ?? null)
  const words = $derived({ yesterday: t('interview.yesterday'), today: t('interview.today'), tomorrow: t('interview.tomorrow') })
  const when = (i: Interview) => formatWhen(i.at, now, currentLang(), words)
  const name = (i: Interview) => i.company.trim() || t('interview.untitled')

  /** The group title already says "today", so the row needs only the time. */
  function rowWhen(i: Interview, group: Group) {
    if (group === 'today') return formatTime(i.at, currentLang())
    return when(i)
  }

  /** Selects a card that was just made; the list may not have heard of it yet. */
  async function openNew(id: string) {
    try {
      data = await getInterviews()
      selectedId = id
      tab = 'form'
      bare = false
    } catch (e) {
      onError(String(e))
    }
  }

  async function create() {
    try {
      await openNew((await newInterview()).id)
    } catch (e) {
      onError(String(e))
    }
  }

  async function addStory() {
    try {
      onStory((await newStory()).id)
    } catch (e) {
      onError(String(e))
    }
  }

  function select(id: string) {
    selectedId = id
    bare = false
  }

  onMount(() => {
    const accept = (next: Interviews) => {
      data = next
      if (!next.interviews.some((i) => i.id === selectedId)) {
        selectedId = pickInitial(next.interviews, next.active_id, now)
        tab = 'start'
      }
    }
    getInterviews()
      .then(accept)
      .catch((e) => onError(String(e)))
    getStories()
      .then((s) => (stories = s))
      .catch((e) => onError(String(e)))
    const unlisten = [onInterviews(accept), onStories((s) => (stories = s))]
    const clock = setInterval(() => (now = new Date()), 30_000)
    return () => {
      clearInterval(clock)
      unlisten.forEach((p) => p.then((f) => f()))
    }
  })
</script>

{#if data && data.interviews.length === 0 && !bare}
  <div class="empty">
    <h1>{t('interview.empty_title')}</h1>
    <p>{t('interview.empty_text')}</p>
    <button class="primary" onclick={create}><Icon name="plus" size={15} />{t('interview.new')}</button>
    <button class="quiet" onclick={() => (bare = true)}>{t('interview.start_bare')}</button>
  </div>
{:else if data}
  <div class="split">
    <div class="list">
      <div class="top">
        <h2>{t('settings.interviews')}</h2>
        <button class="small" onclick={create}><Icon name="plus" size={13} />{t('interview.add')}</button>
      </div>
      <div class="scroll">
        {#each groups as g (g.group)}
          <div class="group">{t(`interview.group_${g.group}`)}</div>
          {#each g.items as i (i.id)}
            <button
              class="item"
              class:on={i.id === selectedId && !bare}
              class:past={g.group === 'past'}
              aria-current={i.id === selectedId && !bare}
              onclick={() => select(i.id)}>
              <b>{name(i)}</b>
              <span>{[t(`stage.${i.stage}`), rowWhen(i, g.group)].filter(Boolean).join(', ')}</span>
            </button>
          {/each}
        {/each}
      </div>
    </div>

    <div class="detail">
      {#if bare}
        <header>
          <h1>{t('interview.bare_title')}</h1>
          <p class="meta">{t('interview.bare_text')}</p>
        </header>
        <Preflight interview={null} {overlay} {presets} {visible} activeId={data.active_id} storyCount={stories.length} {onError} {onSection} />
      {:else if selected}
        <header>
          <h1>{name(selected)}</h1>
          <p class="meta">
            {[t(`stage.${selected.stage}`), selected.role.trim()].filter(Boolean).join(', ')}{#if when(selected)}<span class="when">{when(selected)}</span>{/if}
          </p>
        </header>
        <div class="tabs" role="tablist">
          {#each TABS as id (id)}
            <button role="tab" aria-selected={tab === id} class:on={tab === id} onclick={() => (tab = id)}>{t(`interview.tab_${id}`)}</button>
          {/each}
        </div>
        {#if tab === 'start'}
          <Preflight
            interview={selected}
            {overlay}
            {presets}
            {visible}
            activeId={data.active_id}
            {onError}
            {onSection}
            storyCount={stories.length}
            onEdit={() => (tab = 'form')} />
        {:else if tab === 'questions'}
          {#key selected.id}
            <Questions interview={selected} {stories} {onError} onKeys={() => onSection('models')} onAddStory={addStory} />
          {/key}
        {:else if tab === 'sheet'}
          {#key selected.id}
            <SheetEditor interview={selected} {stories} {onError} />
          {/key}
        {:else if tab === 'practice'}
          {#key selected.id}
            <PracticeSetup interview={selected} {onError} {onSection} {onPractice} />
          {/key}
        {:else if tab === 'sessions'}
          {#key selected.id}
            <CardSessions
              interview={selected}
              {onError}
              {onSession}
              onNext={openNew} />
          {/key}
        {:else}
          {#key selected.id}
            <InterviewForm
              interview={selected}
              {presets}
              {onError}
              onDuplicated={openNew} />
          {/key}
        {/if}
      {/if}
    </div>
  </div>
{/if}

<style>
  .split {
    display: flex;
    flex: 1;
    min-height: 0;
  }
  .list {
    display: flex;
    flex: none;
    flex-direction: column;
    width: 236px;
    min-height: 0;
    border-right: 1px solid var(--divider);
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 12px 8px 16px;
  }
  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding-bottom: 12px;
  }
  .group {
    padding: 12px 16px 4px;
    color: var(--faint);
    font-size: 12px;
  }
  .item {
    display: block;
    width: 100%;
    padding: 8px 16px 8px 14px;
    border: none;
    border-left: 2px solid transparent;
    background: none;
    color: var(--text);
    line-height: 1.4;
    text-align: left;
    cursor: pointer;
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
  .item.past b {
    color: var(--muted);
    font-weight: 400;
  }
  .item:hover {
    background: var(--hover);
  }
  .item.on {
    border-left-color: var(--accent);
    background: var(--accent-soft);
  }
  .item:focus-visible {
    outline-offset: -2px;
  }
  .detail {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 17px;
    min-width: 0;
    overflow-y: auto;
    padding: 22px 26px 26px;
  }
  .meta {
    margin: 4px 0 0;
    color: var(--muted);
  }
  .when {
    margin-left: 10px;
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .tabs {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 0 18px;
    border-bottom: 1px solid var(--divider);
  }
  .tabs button {
    margin-bottom: -1px;
    padding: 6px 0 8px;
    border: none;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .tabs button:hover {
    color: var(--text);
  }
  .tabs button.on {
    border-color: var(--accent);
    color: var(--text);
    font-weight: 500;
  }
  .small,
  .primary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .small {
    padding: 4px 10px;
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
  }
  .small:hover {
    border-color: var(--accent);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    max-width: 420px;
    margin: auto;
    padding: 24px;
  }
  .empty p {
    margin: 0;
    color: var(--muted);
  }
  .primary {
    padding: 11px 20px;
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 14px;
    font-weight: 600;
  }
  .primary:hover {
    filter: brightness(1.08);
  }
  .quiet {
    padding: 4px 0;
    border: none;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .quiet:hover {
    color: var(--text);
  }
</style>
