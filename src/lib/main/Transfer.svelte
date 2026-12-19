<script lang="ts">
  // Moving to another computer: what to take, the file, and what an incoming file holds.
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { exportBackup, importBackup, readBackup, type BackupContents, type BackupParts } from '../ipc'
  import { pushInfo } from '../Toasts.svelte'

  let { onError }: { onError: (msg: string) => void } = $props()

  let parts = $state<BackupParts>({ cards: true, me: true, styles: true, history: false })
  let input = $state<HTMLInputElement>()
  let file = $state<{ name: string; text: string; contents: BackupContents } | null>(null)
  let mode = $state<'merge' | 'replace'>('merge')
  let busy = $state(false)
  let restarting = $state(false)
  const nothing = $derived(!parts.cards && !parts.me && !parts.styles && !parts.history)

  async function run(action: () => Promise<unknown>) {
    busy = true
    try {
      await action()
    } catch (e) {
      onError(String(e))
    } finally {
      busy = false
    }
  }

  async function read() {
    const picked = input?.files?.[0]
    if (input) input.value = ''
    if (!picked) return
    await run(async () => {
      const text = picked.size > 200_000_000 ? '' : await picked.text()
      file = { name: picked.name, text, contents: await readBackup(text) }
      mode = 'merge'
    })
  }

  function rows(c: BackupContents): [string, string][] {
    const no = t('backup.not_in_file')
    return [
      [t('backup.row_cards'), c.parts.cards || c.cards ? (c.cards_here ? t('backup.cards_here', { n: c.cards, here: c.cards_here }) : String(c.cards)) : no],
      [t('backup.row_bank'), c.parts.cards ? String(c.questions) : no],
      [t('backup.row_stories'), c.parts.me ? String(c.stories) : no],
      [t('backup.row_profile'), c.profile ? t('backup.yes') : no],
      [t('backup.row_styles'), c.parts.styles ? String(c.styles) : no],
      [t('backup.row_settings'), c.settings ? t('backup.yes') : no],
      [t('backup.row_sessions'), c.parts.history ? String(c.sessions) : no],
    ]
  }

  function take() {
    const { text } = file!
    run(async () => {
      await importBackup(text, mode)
      restarting = true
    })
  }
</script>

<section class="transfer">
  <h3>{t('backup.title')}</h3>
  <p class="hint">{t('backup.lede')}</p>
  <label class="row"><input type="checkbox" bind:checked={parts.cards} /><span>{t('backup.part_cards')}</span></label>
  <label class="row"><input type="checkbox" bind:checked={parts.me} /><span>{t('backup.part_me')}</span></label>
  <label class="row"><input type="checkbox" bind:checked={parts.styles} /><span>{t('backup.part_styles')}</span></label>
  <label class="row top">
    <input type="checkbox" bind:checked={parts.history} />
    <span>{t('backup.part_history')}<small>{t('backup.part_history_hint')}</small></span>
  </label>
  <p class="warn"><Icon name="warn" size={12} />{t('backup.no_keys')}</p>
  <div class="row">
    <button class="primary" disabled={busy || nothing} onclick={() => run(async () => pushInfo(t('backup.saved', { path: await exportBackup($state.snapshot(parts)) })))}>
      {t('backup.export')}
    </button>
    <button disabled={busy} onclick={() => input?.click()}>{t('backup.import')}</button>
    <input bind:this={input} type="file" accept=".twbackup,.ihbackup,.json" aria-label={t('backup.import')} onchange={read} />
  </div>
</section>

{#if file}
  <div class="dim"></div>
  <div class="dialog" role="dialog" aria-modal="true" aria-label={t('backup.from', { name: file.name })}>
    <h3 class="dh">{t('backup.from', { name: file.name })}</h3>
    {#if restarting}
      <p>{t('backup.restarting')}</p>
    {:else}
      <div class="table">
        {#each rows(file.contents) as [label, value] (label)}<div><span>{label}</span><span>{value}</span></div>{/each}
      </div>
      <label class="row top"><input type="radio" bind:group={mode} value="merge" /><span>{t('backup.merge')}<small>{t('backup.merge_hint')}</small></span></label>
      <label class="row top"><input type="radio" bind:group={mode} value="replace" /><span>{t('backup.replace')}<small>{t('backup.replace_hint')}</small></span></label>
      <div class="row end">
        <button class="quiet" disabled={busy} onclick={() => (file = null)}>{t('common.cancel')}</button>
        <button class="primary" disabled={busy} onclick={take}>{t('backup.do_import')}</button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .transfer {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  .dh {
    text-transform: none;
    letter-spacing: 0;
    font-size: 14px;
    color: var(--text);
  }
  .hint,
  small {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  small {
    display: block;
    margin-top: 2px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .row.top {
    align-items: flex-start;
  }
  .row.top input {
    margin-top: 2px;
  }
  .row.end {
    justify-content: flex-end;
  }
  .warn {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--warn);
    font-size: 12.5px;
  }
  button {
    padding: 5px 12px;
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
    cursor: default;
  }
  input[type='file'] {
    display: none;
  }
  .dim {
    position: fixed;
    inset: 0;
    z-index: 20;
    background: rgba(0, 0, 0, 0.45);
  }
  .dialog {
    position: fixed;
    top: 80px;
    left: 50%;
    z-index: 21;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(520px, calc(100vw - 40px));
    padding: 18px 20px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-solid);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.45);
    transform: translateX(-50%);
  }
  .table {
    display: flex;
    flex-direction: column;
  }
  .table div {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 0;
    border-bottom: 1px solid var(--divider);
    font-size: 12.5px;
  }
  .table span:last-child {
    color: var(--muted);
    text-align: right;
  }
</style>
