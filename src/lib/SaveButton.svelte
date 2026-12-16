<script lang="ts">
  // One save button for every form: "Save" while something is not saved, "Saved ✓" after.
  import { t } from './i18n/index.svelte'

  let { saved, onSave }: { saved: boolean; onSave: () => void } = $props()
  const done = $derived(t('common.saved').replace(/^./, (c) => c.toUpperCase()))
</script>

<svelte:window
  onkeydown={(e) => {
    if (!e.ctrlKey || e.altKey || e.shiftKey || e.code !== 'KeyS') return
    e.preventDefault()
    onSave()
  }} />

<button type="button" class:saved disabled={saved} title={t('common.save_tip')} onclick={onSave}>{saved ? done : t('common.save')}</button>

<style>
  button {
    flex: none;
    min-width: 104px;
    padding: 5px 12px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--accent);
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    background: var(--accent);
    color: var(--on-accent);
  }
  button.saved {
    border-color: transparent;
    background: none;
    cursor: default;
  }
</style>
