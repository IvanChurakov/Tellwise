<script lang="ts">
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
  let saved = $state(false)

  function select(id: string) {
    const p = snapshot.presets.find((x) => x.id === id)
    if (!p) return
    selectedId = id
    draft = structuredClone($state.snapshot(p))
    dirty = false
  }

  function edit<K extends keyof Preset>(key: K, value: Preset[K]) {
    draft[key] = value
    dirty = true
    saved = false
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

  async function save() {
    if (await run(() => savePreset($state.snapshot(draft)))) {
      selectedId = draft.id
      dirty = false
      saved = true
    }
  }

  async function create() {
    const id = await newPresetId()
    draft = {
      id,
      name: 'Новий пресет',
      prompt: 'Опишіть, як Claude має допомагати під час розмови.',
      model: snapshot.models[0]?.id ?? 'claude-sonnet-5-5',
      max_tokens: 1024,
      effort: 'low',
      length: 'concise',
      language: 'auto',
    }
    selectedId = id
    dirty = true
  }

  async function duplicate() {
    await run(async () => {
      const copy = await duplicatePreset(selectedId)
      selectedId = copy.id
      draft = copy
      dirty = false
    })
  }

  async function remove() {
    if (!confirm(`Видалити пресет «${draft.name}»?`)) return
    if (await run(() => deletePreset(selectedId))) {
      const next = snapshot.presets.find((p) => p.id !== selectedId)
      if (next) select(next.id)
    }
  }

  async function reset() {
    if (!confirm('Повернути стандартні пресети? Ваші зміни в пресетах буде втрачено.')) return
    if (await run(resetPresets)) select(snapshot.presets[0]?.id ?? '')
  }

  const isSaved = $derived(snapshot.presets.some((p) => p.id === selectedId))
</script>

<div class="editor" class:page role="dialog" aria-label="Пресети">
  <div class="head">
    <h3>Пресети</h3>
    {#if !page}<button class="icon" title="Закрити" onclick={onClose}>✕</button>{/if}
  </div>

  <div class="row">
    <select value={selectedId} onchange={(e) => select(e.currentTarget.value)} disabled={dirty && !isSaved}>
      {#each snapshot.presets as p (p.id)}
        <option value={p.id}>{p.name}</option>
      {/each}
      {#if !isSaved}<option value={selectedId}>{draft.name} (не збережено)</option>{/if}
    </select>
    <button onclick={create} title="Новий пресет">＋</button>
    <button onclick={duplicate} disabled={!isSaved} title="Дублювати">⧉</button>
    <button onclick={remove} disabled={!isSaved || snapshot.presets.length < 2} title="Видалити">🗑</button>
  </div>

  <label class="field">
    <span>Назва</span>
    <input value={draft.name} oninput={(e) => edit('name', e.currentTarget.value)} />
  </label>
  <label class="field grow">
    <span>Системний промпт</span>
    <textarea value={draft.prompt} oninput={(e) => edit('prompt', e.currentTarget.value)}></textarea>
  </label>
  <div class="grid">
    <label class="field">
      <span>Модель</span>
      <select value={draft.model} onchange={(e) => edit('model', e.currentTarget.value)}>
        {#each snapshot.models as m (m.id)}<option value={m.id}>{m.label}</option>{/each}
      </select>
    </label>
    <label class="field">
      <span>Макс. токенів</span>
      <input
        type="number"
        min="64"
        max="16000"
        step="64"
        value={draft.max_tokens}
        oninput={(e) => edit('max_tokens', Number(e.currentTarget.value))} />
    </label>
    <label class="field">
      <span>Довжина</span>
      <select value={draft.length} onchange={(e) => edit('length', e.currentTarget.value as Preset['length'])}>
        <option value="concise">Стисло</option>
        <option value="detailed">Детально</option>
      </select>
    </label>
    <label class="field">
      <span>Мова відповіді</span>
      <select value={draft.language} onchange={(e) => edit('language', e.currentTarget.value as Preset['language'])}>
        <option value="auto">Як у питанні</option>
        <option value="uk">Українська</option>
        <option value="en">English</option>
      </select>
    </label>
    <label class="field" title="Більша глибина — точніше, але повільніший початок відповіді">
      <span>Глибина</span>
      <select value={draft.effort} onchange={(e) => edit('effort', e.currentTarget.value as Preset['effort'])}>
        <option value="low">Швидко</option>
        <option value="medium">Середньо</option>
        <option value="high">Ретельно</option>
      </select>
    </label>
  </div>

  <div class="foot">
    <button class="link" onclick={reset}>Стандартні пресети</button>
    <span class="spacer"></span>
    {#if saved && !dirty}<span class="ok">збережено ✓</span>{/if}
    <button class="primary" onclick={save} disabled={!dirty}>Зберегти</button>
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
    background: var(--panel-solid);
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
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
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
    border-radius: 5px;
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
    border-radius: 5px;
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
  .primary {
    border-color: rgba(110, 168, 254, 0.5);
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
  .ok {
    color: var(--them);
  }
</style>
