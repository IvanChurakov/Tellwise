<script lang="ts">
  // The card's form. Edits live in a local draft (so list updates never disturb typing) and
  // are saved shortly after the last change, and at once when the form closes.
  import { onDestroy, onMount, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import {
    deleteInterview,
    duplicateInterview,
    saveInterview,
    STAGES,
    type Interview,
    type PresetsSnapshot,
    type SttLanguage,
  } from '../ipc'

  let {
    interview,
    presets,
    onError,
    onDuplicated,
  }: {
    interview: Interview
    presets: PresetsSnapshot | null
    onError: (msg: string) => void
    onDuplicated: (id: string) => void
  } = $props()

  let draft = $state<Interview>(untrack(() => ({ ...interview })))
  let status = $state<'idle' | 'saving' | 'saved'>('idle')
  let confirming = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined
  let company: HTMLInputElement | undefined = $state()

  async function flush() {
    if (timer === undefined) return
    clearTimeout(timer)
    timer = undefined
    try {
      await saveInterview($state.snapshot(draft))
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

  async function duplicate() {
    await flush()
    try {
      onDuplicated((await duplicateInterview(draft.id)).id)
    } catch (e) {
      onError(String(e))
    }
  }

  async function remove() {
    clearTimeout(timer)
    timer = undefined
    try {
      await deleteInterview(draft.id)
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    if (!draft.company) company?.focus()
  })
  onDestroy(flush)
</script>

<!-- Leaving a field saves at once, so closing the window loses nothing. -->
<form oninput={changed} onfocusout={flush} onsubmit={(e) => e.preventDefault()}>
  <label>
    {t('interview.company')}
    <input bind:this={company} bind:value={draft.company} />
  </label>
  <label>
    {t('interview.role')}
    <input bind:value={draft.role} />
  </label>
  <label>
    {t('interview.stage')}
    <select bind:value={draft.stage}>
      {#each STAGES as s (s)}<option value={s}>{t(`stage.${s}`)}</option>{/each}
    </select>
  </label>
  <label>
    {t('interview.at')}
    <input type="datetime-local" bind:value={() => draft.at ?? '', (v) => (draft.at = v || null)} />
  </label>
  <label>
    {t('interview.preset')}
    <select bind:value={draft.preset_id}>
      {#if !presets?.presets.some((p) => p.id === draft.preset_id)}
        <option value={draft.preset_id}>{t('interview.preset_current')}</option>
      {/if}
      {#each presets?.presets ?? [] as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
    </select>
  </label>
  <label>
    {t('interview.language')}
    <select bind:value={draft.language_them}>
      {#each ['auto', 'uk', 'en'] as SttLanguage[] as l (l)}<option value={l}>{t(`interview.lang_${l}`)}</option>{/each}
    </select>
  </label>
  <label class="wide">
    {t('interview.job')}
    <textarea rows="5" placeholder={t('interview.job_ph')} bind:value={draft.job}></textarea>
  </label>
  <label>
    {t('interview.notes')}
    <textarea rows="4" placeholder={t('interview.notes_ph')} bind:value={draft.notes}></textarea>
  </label>
  <label>
    {t('interview.questions')}
    <textarea rows="4" placeholder={t('interview.questions_ph')} bind:value={draft.questions}></textarea>
  </label>
</form>

<div class="foot">
  {#if confirming}
    <span class="ask">{t('interview.delete_confirm')}</span>
    <button type="button" class="danger" onclick={remove}>{t('interview.delete_now')}</button>
    <button type="button" onclick={() => (confirming = false)}>{t('common.cancel')}</button>
  {:else}
    <span class="state" role="status">
      {status === 'saved' ? t('common.saved') : status === 'saving' ? t('interview.saving') : t('interview.autosave')}
    </span>
    <button type="button" onclick={duplicate}>{t('interview.duplicate')}</button>
    <button type="button" class="quiet" onclick={() => (confirming = true)}>{t('interview.delete')}</button>
  {/if}
</div>

<style>
  form {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 10px 16px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .wide {
    grid-column: 1 / -1;
  }
  input,
  select,
  textarea {
    width: 100%;
    padding: 6px 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    color: var(--text);
    font-size: 13px;
  }
  input,
  select {
    height: 33px;
  }
  option {
    background: var(--panel-solid);
    color: var(--text);
  }
  textarea {
    resize: vertical;
    line-height: 1.5;
  }
  input:focus,
  select:focus,
  textarea:focus {
    border-color: var(--accent);
    outline: none;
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
  .foot button {
    padding: 5px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    cursor: pointer;
  }
  .foot button:hover {
    border-color: var(--accent);
  }
  .foot .quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  .foot .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
  }
</style>
