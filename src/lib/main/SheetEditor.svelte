<script lang="ts">
  // "Cheat sheet" tab: what to show on the left, how it will look in the overlay on the right.
  import { onDestroy, untrack } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import { saveQuestion, saveSheet, type Interview, type PrepQuestion, type Story } from '../ipc'
  import CheatSheet from '../CheatSheet.svelte'
  import Icon from '../Icon.svelte'

  let { interview, stories, onError }: { interview: Interview; stories: Story[]; onError: (msg: string) => void } = $props()

  let facts = $state(untrack(() => interview.sheet.facts))
  let chosen = $state<string[]>(untrack(() => [...interview.sheet.stories]))
  let timer: ReturnType<typeof setTimeout> | undefined

  const pinned = $derived(interview.prep.filter((q) => q.pinned))
  /** The card as it will be once the edits here are saved. */
  const preview = $derived<Interview>({ ...interview, sheet: { facts, stories: chosen } })

  async function flush() {
    if (timer === undefined) return
    clearTimeout(timer)
    timer = undefined
    try {
      await saveSheet(interview.id, { facts, stories: $state.snapshot(chosen) })
    } catch (e) {
      onError(String(e))
    }
  }

  function changed() {
    clearTimeout(timer)
    timer = setTimeout(flush, 500)
  }

  function toggle(id: string, on: boolean) {
    chosen = on ? [...chosen, id] : chosen.filter((x) => x !== id)
    changed()
  }

  async function unpin(q: PrepQuestion) {
    try {
      await saveQuestion(interview.id, { ...$state.snapshot(q), pinned: false })
    } catch (e) {
      onError(String(e))
    }
  }

  onDestroy(flush)
</script>

<div class="two">
  <div class="edit">
    <label class="field">
      {t('cheat.facts_label')}
      <textarea rows="4" placeholder={t('cheat.facts_ph')} bind:value={facts} oninput={changed} onfocusout={flush}></textarea>
    </label>

    <div>
      <span class="label">{t('settings.stories')}</span>
      {#each stories as s (s.id)}
        <label class="check" class:off={!s.short.trim()}>
          <input
            type="checkbox"
            checked={chosen.includes(s.id) && !!s.short.trim()}
            disabled={!s.short.trim()}
            onchange={(e) => toggle(s.id, e.currentTarget.checked)} />
          <span>{s.title.trim() || t('interview.untitled')}{#if !s.short.trim()}<small>{t('cheat.needs_short')}</small>{/if}</span>
        </label>
      {:else}
        <p class="hint">{t('cheat.no_stories')}</p>
      {/each}
    </div>

    <div>
      <span class="label">{t('cheat.questions')}</span>
      {#each pinned as q (q.id)}
        <div class="pinned">
          <span>{q.question.trim() || t('prep.new_question')}</span>
          <button title={t('prep.unpin')} aria-label={t('prep.unpin')} onclick={() => unpin(q)}><Icon name="close" size={12} /></button>
        </div>
      {:else}
        <p class="hint">{t('cheat.no_pinned')}</p>
      {/each}
    </div>
    <p class="hint">{t('cheat.ask_hint')}</p>
  </div>

  <div class="view">
    <span class="label">{t('cheat.preview')}</span>
    <div class="paper"><CheatSheet card={preview} {stories} empty={t('cheat.empty')} /></div>
  </div>
</div>

<style>
  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 20px 24px;
  }
  .edit {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .field,
  .view {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  .field,
  .label {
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
  ::placeholder {
    color: var(--faint);
  }
  .check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 5px 0;
    cursor: pointer;
  }
  .check.off {
    color: var(--muted);
    cursor: default;
  }
  .check input {
    margin-top: 4px;
  }
  small {
    display: block;
    color: var(--faint);
    font-size: 12px;
  }
  .pinned {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 0;
    border-bottom: 1px solid var(--divider);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .pinned button {
    display: grid;
    flex: none;
    place-items: center;
    width: 22px;
    height: 20px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .pinned button:hover {
    background: var(--hover);
    color: var(--text);
  }
  .hint {
    margin: 4px 0 0;
    color: var(--muted);
    font-size: 12px;
  }
  .paper {
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
  }
</style>
