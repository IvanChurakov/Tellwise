<script lang="ts">
  // Import and export of presets. A file is shown before anything is added, and the user's own
  // presets are never changed.
  import { t } from '../i18n/index.svelte'
  import { exportPresets, importPresets, readPresets, type IncomingPreset } from '../ipc'
  import { pushInfo } from '../Toasts.svelte'

  let { onError }: { onError: (msg: string) => void } = $props()

  let input = $state<HTMLInputElement>()
  let file = $state<{ name: string; text: string; presets: IncomingPreset[] } | null>(null)
  let chosen = $state<number[]>([])

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function read() {
    const picked = input?.files?.[0]
    if (!picked) return
    file = null
    await run(async () => {
      // Bigger files are refused anyway; do not load them.
      const text = picked.size > 1_000_000 ? '' : await picked.text()
      const presets = await readPresets(text)
      chosen = presets.flatMap((p, i) => (p.status === 'same' ? [] : [i]))
      file = { name: picked.name, text, presets }
    })
    // The same file can be chosen again.
    if (input) input.value = ''
  }

  async function add() {
    const { text } = file!
    await run(async () => {
      const n = await importPresets(text, $state.snapshot(chosen))
      file = null
      pushInfo(t('presets.added', { n }))
    })
  }
</script>

<div class="head">
  <button onclick={() => input?.click()}>{t('presets.import')}</button>
  <button title={t('presets.export_tip')} onclick={() => run(async () => pushInfo(t('presets.exported', { path: await exportPresets() })))}>{t('presets.export')}</button>
  <input bind:this={input} type="file" accept=".json,application/json" aria-label={t('presets.import')} onchange={read} />
</div>
{#if file}
  <div class="file">
    <b>{t('presets.from_file', { name: file.name })}</b>
    {#each file.presets as p, i (i)}
      <label class:off={p.status === 'same'}>
        <input type="checkbox" value={i} bind:group={chosen} disabled={p.status === 'same'} />
        <span>{p.name}<small>{t(`presets.incoming_${p.status}`)}</small></span>
      </label>
    {/each}
    <div class="line">
      <button class="primary" disabled={!chosen.length} onclick={add}>{t('presets.add_count', { n: chosen.length })}</button>
      <button class="quiet" onclick={() => (file = null)}>{t('common.cancel')}</button>
      <small>{t('presets.yours_stay')}</small>
    </div>
  </div>
{/if}

<style>
  .head,
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .head {
    justify-content: flex-end;
    margin-top: -30px;
  }
  input[type='file'] {
    display: none;
  }
  .file {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
  }
  b {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  label {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    cursor: pointer;
  }
  label.off {
    color: var(--muted);
    cursor: default;
  }
  label input {
    margin-top: 3px;
    accent-color: var(--accent);
  }
  label span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  small {
    color: var(--muted);
    font-size: 11.5px;
  }
  label small {
    display: block;
  }
  button {
    padding: 4px 11px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--accent);
  }
  button.primary {
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  button.quiet {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
