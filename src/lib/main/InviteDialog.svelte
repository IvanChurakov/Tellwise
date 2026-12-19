<script lang="ts">
  // A card from a calendar invitation: what was read, to fix before the card is made.
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { newInterview, saveInterview, STAGES, type Invite } from '../ipc'

  let {
    invite,
    file,
    remindMins,
    onDone,
    onCancel,
    onError,
  }: {
    invite: Invite
    file: string
    remindMins: number
    onDone: (id: string) => void
    onCancel: () => void
    onError: (msg: string) => void
  } = $props()

  // Edited here; the invitation itself stays as it was read.
  // svelte-ignore state_referenced_locally
  let form = $state({ ...invite, remind: true })
  let busy = $state(false)

  async function create() {
    busy = true
    try {
      const card = await newInterview('interview')
      const notes = [form.link ? t('invite.call', { link: form.link }) : '', form.notes.trim()].filter(Boolean).join('\n\n')
      await saveInterview({ ...card, company: form.company.trim(), role: form.role.trim(), stage: form.stage, at: form.at, notes, no_reminder: !form.remind })
      onDone(card.id)
    } catch (e) {
      onError(String(e))
    } finally {
      busy = false
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') onCancel()
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="dim"></div>
<div class="dialog" role="dialog" aria-modal="true" aria-labelledby="invite-title">
  <h2 id="invite-title"><Icon name="cal" size={15} />{t('invite.title')}</h2>
  <p class="meta">{invite.summary ? `${invite.summary} · ` : ''}{t('invite.from_file', { name: file })}</p>
  <div class="form">
    <label>{t('interview.company')}<input bind:value={form.company} /></label>
    <label>{t('interview.role')}<input bind:value={form.role} /></label>
    <label>
      {t('interview.stage')}
      <select bind:value={form.stage}>
        {#each STAGES as s (s)}<option value={s}>{t(`stage.${s}`)}</option>{/each}
      </select>
    </label>
    <label>{t('interview.at')}<input type="datetime-local" bind:value={() => form.at ?? '', (v) => (form.at = v || null)} /></label>
    <label class="wide">{t('invite.link')}<input bind:value={() => form.link ?? '', (v) => (form.link = v || null)} /></label>
    <label class="wide">{t('invite.notes')}<textarea rows="3" bind:value={form.notes}></textarea></label>
  </div>
  {#if remindMins > 0}
    <label class="row"><input type="checkbox" bind:checked={form.remind} /><span>{t('invite.remind', { n: remindMins })}</span></label>
  {/if}
  <p class="meta">{t('invite.local')}</p>
  <div class="foot">
    <button class="quiet" disabled={busy} onclick={onCancel}>{t('common.cancel')}</button>
    <button class="primary" disabled={busy} onclick={create}>{t('invite.create')}</button>
  </div>
</div>

<style>
  .dim {
    position: fixed;
    inset: 0;
    z-index: 20;
    background: rgba(0, 0, 0, 0.45);
  }
  .dialog {
    position: fixed;
    top: 60px;
    left: 50%;
    z-index: 21;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(540px, calc(100vw - 40px));
    max-height: calc(100vh - 90px);
    overflow-y: auto;
    padding: 18px 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-solid);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.45);
    transform: translateX(-50%);
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: 15px;
  }
  .meta {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  .form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px 14px;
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
    font: inherit;
    font-size: 13px;
  }
  textarea {
    resize: vertical;
  }
  label.row {
    flex-direction: row;
    align-items: center;
    gap: 8px;
    color: var(--text);
    font-size: 13px;
  }
  label.row input {
    width: auto;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  button {
    padding: 6px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  button.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  button:disabled {
    opacity: 0.5;
  }
</style>
