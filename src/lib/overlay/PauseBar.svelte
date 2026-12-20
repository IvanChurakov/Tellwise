<script lang="ts">
  // Under the top bar while nothing is heard: says so and how to go on. It cannot be closed;
  // it goes by itself once the overlay listens again.
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import { startListening } from '../ipc'
  import Icon from '../Icon.svelte'

  let { listenReady = true, onError }: { listenReady?: boolean; onError: (msg: string) => void } = $props()

  function resume() {
    startListening().catch((e) => onError(String(e)))
  }
</script>

<div class="pausebar" role="status">
  <Icon name="pause" size={12} />
  <span class="text">{t('pause.text')}</span>
  <button
    class="go"
    disabled={!listenReady}
    title={listenReady ? withKey(t('pause.resume'), 'toggle_pause') : t('topbar.listen_blocked')}
    onclick={resume}><Icon name="play" size={11} />{t('pause.resume')}</button>
  {#if hk('toggle_pause')}<kbd>{hk('toggle_pause')}</kbd>{/if}
</div>

<style>
  .pausebar {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
    padding: 6px 10px 6px 14px;
    border-bottom: 1px solid color-mix(in srgb, var(--warn) 30%, transparent);
    background: var(--warn-bg);
    color: var(--warn);
    font-size: 12px;
  }
  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .go {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    padding: 3px 10px;
    border: none;
    border-radius: var(--radius);
    background: var(--warn);
    color: var(--on-warn);
    font: inherit;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }
  .go:disabled {
    opacity: 0.5;
    cursor: default;
  }
  kbd {
    flex: none;
    color: var(--faint);
    font-family: var(--font-mono);
    font-size: 11px;
  }
  @media (max-width: 460px) {
    kbd {
      display: none;
    }
  }
</style>
