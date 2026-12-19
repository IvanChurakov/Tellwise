<script lang="ts">
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import SaveButton from '../SaveButton.svelte'
  import { onDestroy } from 'svelte'
  import PresetFiles from './PresetFiles.svelte'
  import { untrack } from 'svelte'
  import {
    deletePreset,
    duplicatePreset,
    newPresetId,
    resetPresets,
    savePreset,
    type Preset,
    type PresetsSnapshot,
  } from '../ipc'

  let {
    snapshot,
    onClose,
    onError,
    page = false,
  }: { snapshot: PresetsSnapshot; onClose: () => void; onError: (msg: string) => void; page?: boolean } = $props()

  // The editor starts from the active preset once; later snapshot updates must not overwrite
  // what the user is typing.
  const initial = untrack(() => snapshot.presets.find((p) => p.id === snapshot.active_id) ?? snapshot.presets[0])
  let selectedId = $state(initial.id)
  let draft = $state<Preset>(structuredClone($state.snapshot(initial)))
  let dirty = $state(false)
  let confirming = $state<'delete' | 'reset' | null>(null)

  function open(id: string) {
    const p = snapshot.presets.find((x) => x.id === id)
    if (!p) return
    confirming = null
    selectedId = id
    draft = structuredClone($state.snapshot(p))
    dirty = false
  }

  function edit<K extends keyof Preset>(key: K, value: Preset[K]) {
    draft[key] = value
    dirty = true
  }

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
      return true
    } catch (e) {
      onError(String(e))
      return false
    }
  }

  /** True when there is nothing unsaved any more. */
  async function save(): Promise<boolean> {
    if (!dirty) return true
    const ok = await run(() => savePreset($state.snapshot(draft)))
    if (ok) dirty = false
    return ok
  }

  /** Switching saves what was changed: nothing is lost by a click. */
  async function select(id: string) {
    if (await save()) open(id)
  }

  async function close() {
    if (await save()) onClose()
  }

  // A preset is used for answers as it is saved, so it is not saved at every keystroke,
  // but leaving the section does not lose the changes either.
  onDestroy(save)

  async function create() {
    if (!(await save())) return
    const id = await newPresetId()
    draft = {
      id,
      name: t('presets.new'),
      prompt: t('presets.new_prompt'),
      model: '',
      max_tokens: 1024,
      effort: null,
      length: 'concise',
      language: 'auto',
      use_profile: true,
    }
    selectedId = id
    confirming = null
  }

  async function duplicate() {
    if (!(await save())) return
    await run(async () => {
      const copy = await duplicatePreset(selectedId)
      selectedId = copy.id
      draft = copy
      dirty = false
    })
  }

  async function remove() {
    confirming = null
    if (await run(() => deletePreset(selectedId))) {
      dirty = false
      const next = snapshot.presets.find((p) => p.id !== selectedId)
      if (next) open(next.id)
    }
  }

  async function reset() {
    confirming = null
    if (await run(resetPresets)) {
      dirty = false
      open(snapshot.presets[0]?.id ?? '')
    }
  }

  const isSaved = $derived(snapshot.presets.some((p) => p.id === selectedId))
</script>

<div class="editor" class:page role="dialog" aria-label={t('presets.title')}>
  <div class="head">
    <h3>{t('presets.title')}</h3>
    {#if !page}<button class="icon" title={t('common.close')} aria-label={t('common.close')} onclick={close}><Icon name="close" size={14} /></button>{/if}
  </div>
  {#if page}<PresetFiles {onError} />{/if}

  <div class="row">
    <select value={selectedId} onchange={(e) => select(e.currentTarget.value)}>
      {#each snapshot.presets as p (p.id)}
        <option value={p.id}>{p.name}</option>
      {/each}
      {#if !isSaved}<option value={selectedId}>{t('presets.unsaved', { name: draft.name })}</option>{/if}
    </select>
    <button onclick={create} title={t('presets.new')} aria-label={t('presets.new')}><Icon name="plus" size={13} /></button>
    <button onclick={duplicate} disabled={!isSaved} title={t('presets.duplicate')} aria-label={t('presets.duplicate')}><Icon name="copy" size={13} /></button>
    <button onclick={() => (confirming = 'delete')} disabled={!isSaved || snapshot.presets.length < 2} title={t('common.delete')} aria-label={t('common.delete')}><Icon name="trash" size={13} /></button>
  </div>

  <label class="field">
    <span>{t('presets.name')}</span>
    <input value={draft.name} oninput={(e) => edit('name', e.currentTarget.value)} />
  </label>
  <label class="field grow">
    <span>{t('presets.prompt')}</span>
    <textarea value={draft.prompt} oninput={(e) => edit('prompt', e.currentTarget.value)}></textarea>
  </label>
  <div class="grid">
    <label class="field" title={t('presets.model_tip')}>
      <span>{t('presets.model')}</span>
      <select value={draft.model} onchange={(e) => edit('model', e.currentTarget.value)}>
        <option value="">{t('presets.by_order')}</option>
        {#each snapshot.models as m (m.id)}<option value={m.id}>{m.label}</option>{/each}
      </select>
    </label>
    <label class="field" title={t('presets.max_tokens_tip')}>
      <span>{t('presets.max_tokens')}</span>
      <input
        type="number"
        min="64"
        max="16000"
        step="64"
        value={draft.max_tokens}
        oninput={(e) => edit('max_tokens', Number(e.currentTarget.value))} />
    </label>
    <label class="field">
      <span>{t('presets.length')}</span>
      <select value={draft.length} onchange={(e) => edit('length', e.currentTarget.value as Preset['length'])}>
        <option value="concise">{t('presets.length_concise')}</option>
        <option value="detailed">{t('presets.length_detailed')}</option>
      </select>
    </label>
    <label class="field">
      <span>{t('presets.language')}</span>
      <select value={draft.language} onchange={(e) => edit('language', e.currentTarget.value as Preset['language'])}>
        <option value="auto">{t('presets.lang_auto')}</option>
        <option value="uk">{t('presets.lang_uk')}</option>
        <option value="en">{t('presets.lang_en')}</option>
        <option value="no">{t('presets.lang_no')}</option>
        <option value="it">{t('presets.lang_it')}</option>
      </select>
    </label>
    <label class="field" title={t('presets.effort_tip')}>
      <span>{t('presets.effort')}</span>
      <select value={draft.effort ?? ''} onchange={(e) => edit('effort', (e.currentTarget.value || null) as Preset['effort'])}>
        <option value="">{t('presets.effort_board')}</option>
        <option value="low">{t('presets.effort_low')}</option>
        <option value="medium">{t('presets.effort_medium')}</option>
        <option value="high">{t('presets.effort_high')}</option>
        <option value="xhigh">{t('presets.effort_xhigh')}</option>
      </select>
    </label>
  </div>
  <label class="check">
    <input type="checkbox" checked={draft.use_profile} onchange={(e) => edit('use_profile', e.currentTarget.checked)} />
    <span>{t('presets.use_profile')}</span>
  </label>

  <div class="foot">
    {#if confirming}
      <span class="sure">{confirming === 'delete' ? t('presets.confirm_delete', { name: draft.name }) : t('presets.confirm_reset')}</span>
      <button class="danger" onclick={confirming === 'delete' ? remove : reset}>{confirming === 'delete' ? t('common.delete') : t('presets.reset_now')}</button>
      <button onclick={() => (confirming = null)}>{t('common.cancel')}</button>
    {:else}
      <button class="link" onclick={() => (confirming = 'reset')}>{t('presets.reset')}</button>
      <span class="spacer"></span>
      {#if dirty && isSaved}<button class="link" onclick={() => open(selectedId)}>{t('presets.revert')}</button>{/if}
      <SaveButton
        saved={!dirty && isSaved}
        onSave={() => {
          if (!isSaved) dirty = true
          save()
        }} />
    {/if}
  </div>
</div>

<style>
  .editor {
    position: absolute;
    inset: 32px 0 24px 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    background: var(--raised);
    font-size: 12px;
    overflow-y: auto;
  }
  .editor.page {
    position: static;
    padding: 0;
    background: none;
    overflow: visible;
  }
  .editor.page .field.grow {
    min-height: 200px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 14px 8px;
    font-size: 12px;
  }
  .check input {
    flex: none;
    width: auto;
  }
  .row {
    display: flex;
    gap: 4px;
  }
  .row select {
    flex: 1;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    color: var(--muted);
    min-width: 0;
  }
  .field.grow {
    flex: 1;
    min-height: 120px;
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  input,
  select,
  textarea {
    width: 100%;
    min-width: 0;
    padding: 4px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
  }
  textarea {
    flex: 1;
    resize: none;
    line-height: 1.4;
  }
  button {
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .icon {
    border: none;
    background: none;
    color: var(--muted);
  }
  .link {
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
    padding: 0;
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .sure {
    flex: 1;
    color: var(--danger-text);
  }
  .foot .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
  }
</style>
