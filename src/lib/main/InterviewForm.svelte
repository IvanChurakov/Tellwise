<script lang="ts">
  // The card's form. Edits live in a local draft (so list updates never disturb typing) and
  // are saved shortly after the last change, and at once when the form closes.
  import { onDestroy, onMount, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { Saver } from '../saver.svelte'
  import SaveButton from '../SaveButton.svelte'
  import {
    deleteInterview,
    duplicateInterview,
    saveInterview,
    STAGES,
    type Interview,
    type PresetsSnapshot,
    STT_LANGUAGES,
    getAudioConfig,
    getAppFlags,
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

  /** The languages "Auto" picks among, for its label. */
  let autoNames = $state('uk/en/no')
  let remindMins = $state(10)
  getAppFlags()
    .then((f) => (remindMins = f.remind_mins))
    .catch(() => {})
  getAudioConfig()
    .then((c) => (autoNames = c.auto_languages.join('/')))
    .catch(() => {})

  let draft = $state<Interview>(untrack(() => ({ ...interview })))
  const meeting = $derived(draft.kind === 'meeting')
  let confirming = $state(false)
  let company: HTMLInputElement | undefined = $state()

  const saver = new Saver(() => saveInterview($state.snapshot(draft)), (e) => onError(e))

  async function duplicate() {
    await saver.flush()
    try {
      onDuplicated((await duplicateInterview(draft.id)).id)
    } catch (e) {
      onError(String(e))
    }
  }

  async function remove() {
    saver.drop()
    try {
      await deleteInterview(draft.id)
    } catch (e) {
      onError(String(e))
    }
  }

  onMount(() => {
    if (!draft.company) company?.focus()
  })
  onDestroy(saver.flush)
</script>

<!-- Leaving a field saves at once, so closing the window loses nothing. -->
<form oninput={saver.changed} onfocusout={saver.flush} onsubmit={(e) => e.preventDefault()}>
  <label>
    {meeting ? t('meeting.title') : t('interview.company')}
    <input bind:this={company} bind:value={draft.company} />
  </label>
  <label>
    {meeting ? t('meeting.people') : t('interview.role')}
    <input bind:value={draft.role} placeholder={meeting ? t('meeting.people_ph') : ''} />
  </label>
  {#if !meeting}
    <label>
      {t('interview.stage')}
      <select bind:value={draft.stage}>
        {#each STAGES as s (s)}<option value={s}>{t(`stage.${s}`)}</option>{/each}
      </select>
    </label>
  {/if}
  <label>
    {t('interview.at')}
    <input type="datetime-local" bind:value={() => draft.at ?? '', (v) => (draft.at = v || null)} />
  </label>
  {#if draft.at}
    <label class="check">
      <input type="checkbox" bind:checked={() => !draft.no_reminder, (v) => (draft.no_reminder = !v)} />
      <span>{remindMins ? t('interview.remind', { n: remindMins }) : t('interview.remind_off')}</span>
    </label>
  {/if}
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
      {#each STT_LANGUAGES as l (l)}<option value={l}>{l === 'auto' ? t('interview.lang_auto', { langs: autoNames }) : t(`interview.lang_${l}`)}</option>{/each}
    </select>
  </label>
  {#if meeting}
    <label class="wide">
      {t('meeting.agenda')}
      <textarea rows="5" placeholder={t('meeting.agenda_ph')} bind:value={draft.notes}></textarea>
    </label>
    <p class="wide hint">{t('meeting.hint')}</p>
  {:else}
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
  {/if}
</form>

<div class="foot">
  {#if confirming}
    <span class="ask">{t('interview.delete_confirm')}</span>
    <button type="button" class="danger" onclick={remove}>{t('interview.delete_now')}</button>
    <button type="button" onclick={() => (confirming = false)}>{t('common.cancel')}</button>
  {:else}
    <span class="state"></span>
    <SaveButton saved={saver.saved} onSave={saver.flush} />
    {#if !meeting}<button type="button" onclick={duplicate}>{t('interview.duplicate')}</button>{/if}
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
  .state {
    min-width: 0;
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
  label.check input {
    flex: none;
    width: auto;
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    align-self: end;
    min-height: 30px;
    color: var(--text);
  }
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
</style>
