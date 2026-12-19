<script lang="ts" module>
  // A summary outlives the view: coming back must not offer a second run.
  const running = $state<Record<string, boolean>>({})
</script>

<script lang="ts">
  // What a work meeting came to: decisions, tasks with owners and dates, open questions.
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { meetingMarkdown, saveMeetingSummary, summariseMeeting, type MeetingSummary } from '../ipc'
  import { pushInfo } from '../Toasts.svelte'

  let {
    id,
    summary,
    lines,
    hasKey,
    onKeys,
    onError,
    onChanged,
  }: {
    id: string
    summary: MeetingSummary | null
    /** Lines of the conversation now: more than the summary covered means it is out of date. */
    lines: number
    hasKey: boolean
    onKeys: () => void
    onError: (msg: string) => void
    onChanged: () => void
  } = $props()

  const busy = $derived(running[id] ?? false)
  const stale = $derived(!!summary && lines > summary.lines)
  let copied = $state(false)

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function make() {
    running[id] = true
    await run(async () => {
      const usd = await summariseMeeting(id)
      pushInfo(t('hist.debrief_cost', { usd: usd.toFixed(2) }))
      onChanged()
    })
    running[id] = false
  }

  function copy() {
    run(async () => {
      await navigator.clipboard.writeText(await meetingMarkdown(id))
      copied = true
      setTimeout(() => (copied = false), 1500)
    })
  }
</script>

{#if !summary}
  <div class="todo">
    <h2 class="big">{t('meeting.summary_title')}</h2>
    <p>{t('meeting.summary_text')}</p>
    {#if hasKey}
      <button class="primary" disabled={busy} onclick={make}><Icon name="spark" size={16} />{busy ? t('meeting.summarising') : t('meeting.summarise')}</button>
    {:else}
      <button class="btn" onclick={onKeys}>{t('preflight.fix_key')}</button>
      <span class="note">{t('prep.no_key')}</span>
    {/if}
  </div>
{:else}
  {#if summary.decisions.length}
    <section>
      <h2>{t('meeting.decisions')}</h2>
      <ul>{#each summary.decisions as d, i (i)}<li>{d}</li>{/each}</ul>
    </section>
  {/if}
  {#if summary.tasks.length}
    <section>
      <h2>{t('meeting.tasks')}</h2>
      <ul class="tasks">
        {#each summary.tasks as task, i (i)}
          <li>{#if task.who.trim()}<b>{task.who.trim()}</b>{' — '}{/if}{task.what}{#if task.due.trim()}{' '}<span class="due">{task.due.trim()}</span>{/if}</li>
        {/each}
      </ul>
    </section>
  {/if}
  {#if summary.open.length}
    <section>
      <h2>{t('meeting.open')}</h2>
      <ul>{#each summary.open as q, i (i)}<li>{q}</li>{/each}</ul>
    </section>
  {/if}
  {#if !summary.decisions.length && !summary.tasks.length && !summary.open.length}<p class="note">{t('meeting.empty')}</p>{/if}
  <div class="again">
    <button class="btn" onclick={copy}><Icon name={copied ? 'check' : 'copy'} size={13} />{copied ? t('answer.copied') : t('meeting.copy')}</button>
    <button class="btn quiet" onclick={() => run(async () => pushInfo(t('backup.saved', { path: await saveMeetingSummary(id) })))}>{t('meeting.save')}</button>
    <span class="note">{stale ? t('hist.stale') : ''}</span>
    <button class="btn" class:quiet={!stale} disabled={busy || !hasKey} onclick={make}>{busy ? t('meeting.summarising') : t('meeting.again')}</button>
  </div>
{/if}

<style>
  .todo {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 18px 0;
  }
  .big {
    margin: 0;
    font-size: 17px;
  }
  .todo p {
    margin: 0;
    max-width: 60ch;
    color: var(--muted);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 14px;
  }
  h2 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  ul {
    margin: 0;
    padding-left: 18px;
    line-height: 1.55;
  }
  .tasks b {
    font-weight: 600;
  }
  .due {
    color: var(--muted);
    font-size: 12px;
  }
  .note {
    color: var(--muted);
    font-size: 12px;
  }
  .again {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 18px;
  }
  .again .note {
    flex: 1 1 140px;
  }
  .again button {
    white-space: nowrap;
  }
  .btn,
  .primary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  .primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  .btn.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
