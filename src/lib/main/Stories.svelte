<script lang="ts">
  // "My stories": the bank shared by all interviews. List on the left, the story on the right.
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { getInterviews, getReadiness, getStories, newStory, onInterviews, onReadiness, onStories, type Interview, type Story } from '../ipc'
  import Icon from '../Icon.svelte'
  import StoryForm from './StoryForm.svelte'

  let {
    openId = null,
    onError,
    onKeys,
  }: { /** Story to open first. */ openId?: string | null; onError: (msg: string) => void; onKeys: () => void } = $props()

  let stories = $state<Story[] | null>(null)
  let cards = $state<Interview[]>([])
  let hasKey = $state(true)
  let chosen = $state<string | null>(null)
  const selected = $derived(
    stories?.find((s) => s.id === chosen) ?? stories?.find((s) => s.id === openId) ?? stories?.[0] ?? null,
  )

  /** "Acme (2), Globex (1)": where prepared answers rely on the story. */
  const usedIn = $derived(
    cards
      .map((c) => ({ name: c.company.trim() || t('interview.untitled'), n: c.prep.filter((q) => q.story_id === selected?.id).length }))
      .filter((c) => c.n > 0)
      .map((c) => `${c.name} (${c.n})`)
      .join(', '),
  )

  async function create() {
    try {
      const story = await newStory()
      stories = await getStories()
      chosen = story.id
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    Promise.all([getStories(), getInterviews(), getReadiness()])
      .then(([s, i, r]) => {
        stories = s
        cards = i.interviews
        hasKey = r.anthropic_key
      })
      .catch((e) => onError(String(e)))
    const unlisten = [
      onStories((s) => (stories = s)),
      onInterviews((i) => (cards = i.interviews)),
      onReadiness((r) => (hasKey = r.anthropic_key)),
    ]
    return () => unlisten.forEach((p) => p.then((f) => f()))
  })
</script>

{#if stories && stories.length === 0}
  <div class="empty">
    <h1>{t('story.empty_title')}</h1>
    <p>{t('story.empty_text')}</p>
    <button class="primary" onclick={create}><Icon name="plus" size={15} />{t('story.new')}</button>
  </div>
{:else if stories}
  <div class="split">
    <div class="list">
      <div class="top">
        <h2>{t('settings.stories')}</h2>
        <button class="small" onclick={create}><Icon name="plus" size={13} />{t('interview.add')}</button>
      </div>
      <div class="scroll">
        {#each stories as s (s.id)}
          <button class="item" class:on={s.id === selected?.id} aria-current={s.id === selected?.id} onclick={() => (chosen = s.id)}>
            <b>{s.title.trim() || t('interview.untitled')}</b>
            <span>{s.tags.join(', ') || t('story.no_tags')}</span>
          </button>
        {/each}
      </div>
    </div>
    <div class="detail">
      {#if selected}
        {#key selected.id}
          <StoryForm story={selected} {usedIn} {hasKey} {onError} {onKeys} />
        {/key}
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
  }
  h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    padding: 6px 0 12px;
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
    gap: 14px;
    min-width: 0;
    overflow-y: auto;
    padding: 22px 26px 26px;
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
    max-width: 440px;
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
</style>
