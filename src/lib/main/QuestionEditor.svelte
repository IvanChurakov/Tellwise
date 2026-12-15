<script lang="ts">
  // An open question: its draft answer (and the question itself, if the user added it).
  import { onDestroy, onMount, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { deleteQuestion, redraftQuestion, saveQuestion, type PrepQuestion, type Story } from '../ipc'

  let {
    interviewId,
    question,
    stories,
    hasKey,
    onError,
    onAddStory,
  }: {
    interviewId: string
    question: PrepQuestion
    stories: Story[]
    hasKey: boolean
    onError: (msg: string) => void
    onAddStory: () => void
  } = $props()

  let text = $state(untrack(() => question.question))
  let answer = $state(untrack(() => question.answer))
  let drafting = $state(false)
  let field: HTMLInputElement | undefined = $state()
  let timer: ReturnType<typeof setTimeout> | undefined

  const own = $derived(question.topic === 'own')
  const source = $derived(stories.find((s) => s.id === question.story_id)?.title.trim())

  async function flush() {
    if (timer === undefined) return
    clearTimeout(timer)
    timer = undefined
    try {
      // Only the texts are ours; the pin may have changed meanwhile.
      await saveQuestion(interviewId, { ...$state.snapshot(question), question: text, answer })
    } catch (e) {
      onError(String(e))
    }
  }

  function changed() {
    clearTimeout(timer)
    timer = setTimeout(flush, 500)
  }

  async function redraft() {
    await flush()
    drafting = true
    try {
      answer = (await redraftQuestion(interviewId, question.id)).answer
    } catch (e) {
      onError(String(e))
    }
    drafting = false
  }

  async function remove() {
    clearTimeout(timer)
    timer = undefined
    try {
      await deleteQuestion(interviewId, question.id)
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    if (own && !text) field?.focus()
  })
  onDestroy(flush)
</script>

<div class="editor" oninput={changed} onfocusout={flush}>
  {#if own}
    <input bind:this={field} bind:value={text} placeholder={t('prep.question_ph')} aria-label={t('prep.question_ph')} />
  {/if}
  {#if question.needs_story && !answer.trim()}
    <p class="warn">{t('prep.needs_story_text')}</p>
  {/if}
  <textarea rows="4" bind:value={answer} disabled={drafting} placeholder={t('prep.answer_ph')} aria-label={t('prep.answer_ph')}></textarea>
</div>
<div class="foot">
  <span class="meta">{drafting ? t('prep.drafting') : source && answer.trim() ? t('prep.from_story', { title: source }) : ''}</span>
  {#if question.needs_story && !answer.trim()}
    <button onclick={onAddStory}>{t('prep.add_story')}</button>
  {/if}
  <button class="quiet" disabled={!hasKey || drafting || !text.trim()} title={hasKey ? undefined : t('prep.no_key')} onclick={redraft}>
    {answer.trim() ? t('prep.redraft') : t('prep.draft')}
  </button>
  <button class="quiet" onclick={remove}>{t('interview.delete')}</button>
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  input,
  textarea {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--text);
    font-size: 13px;
  }
  textarea {
    line-height: 1.5;
    resize: vertical;
  }
  input:focus,
  textarea:focus {
    border-color: var(--accent);
    outline: none;
  }
  textarea:disabled {
    opacity: 0.6;
  }
  ::placeholder {
    color: var(--faint);
  }
  .warn {
    margin: 0;
    color: var(--warn);
    font-size: 12.5px;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-top: 6px;
  }
  .meta {
    flex: 1;
    min-width: 100px;
    color: var(--muted);
    font-size: 12px;
  }
  button {
    padding: 5px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--accent);
  }
  button.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  button.quiet:hover:not(:disabled) {
    color: var(--text);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
