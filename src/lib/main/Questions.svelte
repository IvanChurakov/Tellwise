<script lang="ts" module>
  // Generation outlives the tab: coming back to it must not offer a second run.
  const running = $state<Record<string, boolean>>({})
</script>

<script lang="ts">
  // "Questions" tab: the likely questions with draft answers.
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { addQuestion, generateQuestions, getReadiness, onReadiness, saveQuestion, type Interview, type PrepQuestion, type Story, type Topic } from '../ipc'
  import Icon from '../Icon.svelte'
  import QuestionEditor from './QuestionEditor.svelte'

  let {
    interview,
    stories,
    onError,
    onKeys,
    onAddStory,
  }: {
    interview: Interview
    stories: Story[]
    onError: (msg: string) => void
    onKeys: () => void
    onAddStory: () => void
  } = $props()

  const TOPICS: Topic[] = ['technical', 'experience', 'company', 'own']
  let hasKey = $state(true)
  let openId = $state<string | null>(null)
  let note = $state('')

  const busy = $derived(running[interview.id] ?? false)
  const pinned = $derived(interview.prep.filter((q) => q.pinned).length)
  const groups = $derived(
    TOPICS.map((topic) => ({ topic, items: interview.prep.filter((q) => q.topic === topic) })).filter((g) => g.items.length),
  )

  async function generate() {
    const id = interview.id
    running[id] = true
    note = ''
    try {
      const { added, usd } = await generateQuestions(id)
      if (id === interview.id) note = t('prep.generated', { n: added, usd: usd.toFixed(2) })
    } catch (e) {
      onError(String(e))
    }
    running[id] = false
  }

  async function add() {
    try {
      openId = (await addQuestion(interview.id)).id
    } catch (e) {
      onError(String(e))
    }
  }

  async function pin(q: PrepQuestion) {
    try {
      await saveQuestion(interview.id, { ...$state.snapshot(q), pinned: !q.pinned })
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    getReadiness()
      .then((r) => (hasKey = r.anthropic_key))
      .catch(() => {})
    const unlisten = onReadiness((r) => (hasKey = r.anthropic_key))
    return () => {
      unlisten.then((f) => f())
    }
  })
</script>

{#if !interview.prep.length}
  <div class="empty">
    <h2>{t('prep.empty_title')}</h2>
    <p>{t('prep.empty_text')}</p>
    {#if hasKey}
      <button class="primary" disabled={busy} onclick={generate}><Icon name="spark" size={16} />{busy ? t('prep.generating') : t('prep.generate')}</button>
      <span class="meta">{busy ? t('prep.generating_hint') : t('prep.generate_hint')}</span>
    {:else}
      <button class="btn" onclick={onKeys}>{t('preflight.fix_key')}</button>
      <span class="meta">{t('prep.no_key')}</span>
    {/if}
    <button class="btn" onclick={add}><Icon name="plus" size={13} />{t('prep.own')}</button>
  </div>
{:else}
  <div class="bar">
    <span class="meta" role="status">{busy ? t('prep.generating') : note || t('prep.count', { n: interview.prep.length, pinned })}</span>
    <button class="btn" onclick={add}><Icon name="plus" size={13} />{t('prep.own')}</button>
    <button class="btn" disabled={busy || !hasKey} title={hasKey ? undefined : t('prep.no_key')} onclick={generate}><Icon name="spark" size={13} />{t('prep.more')}</button>
  </div>
  <div class="groups">
    {#each groups as g (g.topic)}
      <div class="group">{t(`prep.topic_${g.topic}`)}</div>
      {#each g.items as q (q.id)}
        <div class="q" class:open={openId === q.id}>
          <button class="head" aria-expanded={openId === q.id} onclick={() => (openId = openId === q.id ? null : q.id)}>
            <span class="turn"><Icon name="chevron" size={14} /></span>
            <span class="text">{q.question.trim() || t('prep.new_question')}</span>
            {#if q.needs_story && !q.answer.trim()}<span class="need">{t('prep.needs_story')}</span>{/if}
          </button>
          <button
            class="pin"
            class:on={q.pinned}
            aria-pressed={q.pinned}
            title={q.pinned ? t('prep.unpin') : t('prep.pin')}
            aria-label={q.pinned ? t('prep.unpin') : t('prep.pin')}
            onclick={() => pin(q)}><Icon name="pin" size={15} fill={q.pinned} /></button>
          {#if openId === q.id}
            <div class="body">
              <QuestionEditor interviewId={interview.id} question={q} {stories} {hasKey} {onError} {onAddStory} />
            </div>
          {/if}
        </div>
      {/each}
    {/each}
  </div>
{/if}

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    max-width: 430px;
    padding: 18px 0;
  }
  h2 {
    margin: 0;
    font-size: 19px;
    font-weight: 600;
  }
  p {
    margin: 0;
    color: var(--muted);
  }
  .meta {
    color: var(--muted);
    font-size: 12px;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .bar .meta {
    flex: 1;
    min-width: 130px;
  }
  .groups {
    display: flex;
    flex-direction: column;
  }
  .group {
    padding: 12px 0 6px;
    border-bottom: 1px solid var(--divider);
    color: var(--faint);
    font-size: 11px;
  }
  .group:first-child {
    padding-top: 0;
  }
  .q {
    display: grid;
    grid-template-columns: 1fr 30px;
    border-bottom: 1px solid var(--divider);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 9px 0;
    border: none;
    background: none;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }
  .head:hover .text {
    color: var(--accent);
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .open .text {
    font-weight: 600;
  }
  .turn {
    color: var(--faint);
    transform: rotate(-90deg);
  }
  .open .turn {
    transform: none;
  }
  .need {
    flex: none;
    color: var(--warn);
    font-size: 12px;
  }
  .pin {
    display: grid;
    place-items: center;
    height: 38px;
    padding: 0;
    border: none;
    background: none;
    color: var(--faint);
    cursor: pointer;
  }
  .pin:hover {
    color: var(--text);
  }
  .pin.on {
    color: var(--accent);
  }
  .body {
    grid-column: 1 / -1;
    padding: 0 0 12px 22px;
  }
  .btn,
  .primary {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    cursor: pointer;
  }
  .btn {
    padding: 5px 11px;
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
  }
  .btn:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .primary {
    padding: 10px 20px;
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 14px;
    font-weight: 600;
  }
  .primary:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  :disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
