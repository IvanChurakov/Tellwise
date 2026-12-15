<script lang="ts">
  // One story. Edits live in a local draft and save shortly after the last change. "Complete
  // with Claude" only rearranges what is written here and can be undone.
  import { onDestroy, onMount, untrack } from 'svelte'
  import { t, type MsgKey } from '../i18n/index.svelte'
  import { completeStory, deleteStory, saveStory, type Story } from '../ipc'
  import Icon from '../Icon.svelte'

  let {
    story,
    usedIn,
    hasKey,
    onError,
    onKeys,
  }: { story: Story; usedIn: string; hasKey: boolean; onError: (msg: string) => void; onKeys: () => void } = $props()

  type Field = 'situation' | 'task' | 'action' | 'result' | 'short'
  const fields: { key: Field; ph: MsgKey }[] = [
    { key: 'situation', ph: 'story.situation_ph' },
    { key: 'task', ph: 'story.task_ph' },
    { key: 'action', ph: 'story.action_ph' },
    { key: 'result', ph: 'story.result_ph' },
    { key: 'short', ph: 'story.short_ph' },
  ]

  let draft = $state<Story>(untrack(() => ({ ...story, tags: [...story.tags] })))
  let status = $state<'idle' | 'saving' | 'saved'>('idle')
  let confirming = $state(false)
  let completing = $state(false)
  let missing = $state<string[]>([])
  let before = $state<Story | null>(null)
  let newTag = $state('')
  let title: HTMLInputElement | undefined = $state()
  let timer: ReturnType<typeof setTimeout> | undefined

  const written = $derived(fields.some((f) => draft[f.key].trim()))

  async function flush() {
    if (timer === undefined) return
    clearTimeout(timer)
    timer = undefined
    try {
      await saveStory($state.snapshot(draft))
      if (timer === undefined) status = 'saved'
    } catch (e) {
      status = 'idle'
      onError(String(e))
    }
  }

  function changed() {
    status = 'saving'
    clearTimeout(timer)
    timer = setTimeout(flush, 500)
  }

  function addTag() {
    const tag = newTag.trim().replace(/,$/, '').toLowerCase()
    newTag = ''
    if (!tag || draft.tags.includes(tag)) return
    draft.tags.push(tag)
    changed()
  }

  function removeTag(tag: string) {
    draft.tags = draft.tags.filter((x) => x !== tag)
    changed()
  }

  async function complete() {
    completing = true
    missing = []
    const original = $state.snapshot(draft)
    try {
      const { missing: asked, ...text } = await completeStory(original)
      before = original
      draft = { ...draft, ...text }
      missing = asked
      changed()
    } catch (e) {
      onError(String(e))
    }
    completing = false
  }

  function undo() {
    if (!before) return
    draft = before
    before = null
    missing = []
    changed()
  }

  async function remove() {
    clearTimeout(timer)
    timer = undefined
    try {
      await deleteStory(draft.id)
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    if (!draft.title) title?.focus()
  })
  onDestroy(flush)
</script>

<header>
  <div class="name">
    <input
      bind:this={title}
      class="title"
      aria-label={t('story.title')}
      placeholder={t('story.title_ph')}
      bind:value={draft.title}
      oninput={changed}
      onfocusout={flush} />
    <span class="used">{usedIn ? t('story.used_in', { where: usedIn }) : t('story.unused')}</span>
  </div>
  {#if hasKey}
    <button class="btn" disabled={!written || completing} title={t('story.complete_tip')} onclick={complete}>
      <Icon name="spark" size={13} />{completing ? t('story.completing') : t('story.complete')}
    </button>
  {:else}
    <button class="btn" title={t('prep.no_key')} onclick={onKeys}>{t('preflight.fix_key')}</button>
  {/if}
</header>

<div class="tags">
  {#each draft.tags as tag (tag)}
    <span class="tag">{tag}<button title={t('story.remove_tag', { tag })} aria-label={t('story.remove_tag', { tag })} onclick={() => removeTag(tag)}><Icon name="close" size={10} /></button></span>
  {/each}
  <input
    class="tag add"
    placeholder={t('story.add_tag')}
    aria-label={t('story.add_tag')}
    bind:value={newTag}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ',') {
        e.preventDefault()
        addTag()
      }
    }}
    onblur={addTag} />
</div>

{#if before || missing.length}
  <div class="result" role="status">
    {#if missing.length}
      <strong>{t('story.missing')}</strong>
      <ul>{#each missing as m, i (i)}<li>{m}</li>{/each}</ul>
    {:else}
      <span>{t('story.completed')}</span>
    {/if}
    {#if before}<button class="btn" onclick={undo}>{t('story.undo')}</button>{/if}
  </div>
{/if}

<!-- Leaving a field saves at once, so closing the window loses nothing. -->
<div class="fields" oninput={changed} onfocusout={flush}>
  {#each fields as f (f.key)}
    <label>
      {t(`story.${f.key}`)}
      <textarea rows="2" placeholder={t(f.ph)} disabled={completing} bind:value={draft[f.key]}></textarea>
    </label>
  {/each}
</div>

<div class="foot">
  {#if confirming}
    <span class="ask">{t('story.delete_confirm')}</span>
    <button class="btn danger" onclick={remove}>{t('interview.delete_now')}</button>
    <button class="btn" onclick={() => (confirming = false)}>{t('common.cancel')}</button>
  {:else}
    <span class="state" role="status">
      {status === 'saved' ? t('common.saved') : status === 'saving' ? t('interview.saving') : t('interview.autosave')}
    </span>
    <button class="btn quiet" onclick={() => (confirming = true)}>{t('interview.delete')}</button>
  {/if}
</div>

<style>
  header {
    display: flex;
    align-items: flex-start;
    gap: 14px;
  }
  .name {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title {
    width: 100%;
    margin-left: -7px;
    padding: 2px 6px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: none;
    color: var(--text);
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .title:hover {
    border-color: var(--border);
  }
  .title:focus {
    border-color: var(--accent);
    outline: none;
  }
  .used {
    color: var(--muted);
    font-size: 12px;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 5px 0 10px;
    border: 1px solid var(--border);
    border-radius: 99px;
    color: var(--muted);
    font-size: 12px;
  }
  .tag button {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    padding: 0;
    border: none;
    border-radius: 50%;
    background: none;
    color: inherit;
    cursor: pointer;
  }
  .tag button:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tag.add {
    width: 110px;
    padding: 0 10px;
    border-style: dashed;
    background: none;
    color: var(--text);
  }
  .tag.add:focus {
    border-color: var(--accent);
    outline: none;
  }
  .result {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 10px 12px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    font-size: 12.5px;
  }
  .result ul {
    margin: 0;
    padding-left: 16px;
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--muted);
    font-size: 12px;
  }
  textarea {
    padding: 6px 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--text);
    font-size: 13px;
    line-height: 1.5;
    resize: vertical;
  }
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
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 12px;
  }
  .state,
  .ask {
    flex: 1;
    min-width: 120px;
    color: var(--muted);
  }
  .ask {
    color: var(--danger-text);
  }
  .btn {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn:hover:not(:disabled) {
    border-color: var(--accent);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .btn.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  .btn.danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
  }
</style>
