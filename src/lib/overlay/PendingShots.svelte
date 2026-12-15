<script lang="ts">
  // Screenshots waiting to be sent with one question, and how Claude should answer them.
  import { hk } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { onMount } from 'svelte'
  import {
    discardScreenshot,
    getScreenshotCode,
    MAX_SHOTS,
    sendScreenshot,
    setScreenshotCode,
    takeScreenshot,
    type PendingShot,
  } from '../ipc'

  let { shots, onError }: { shots: PendingShot[]; onError: (msg: string) => void } = $props()

  let note = $state('')
  let sending = $state(false)
  let code = $state(false)

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function send() {
    if (sending) return
    sending = true
    // Once sent, the shots and this whole block disappear; if not, the comment stays.
    await run(() => sendScreenshot(note.trim() || null))
    sending = false
  }

  function setCode(next: boolean) {
    code = next
    run(() => setScreenshotCode(next))
  }

  onMount(() => {
    run(async () => (code = await getScreenshotCode()))
  })
</script>

<div class="shots">
  <div class="thumbs">
    {#each shots as shot, i (shot.id)}
      <div class="thumb">
        <img src={shot.thumbnail} alt={t('shot.alt', { n: i + 1, w: shot.width, h: shot.height })} title="{shot.width}×{shot.height}" />
        <span aria-hidden="true">{i + 1}</span>
        <button title={t('shot.discard', { n: i + 1 })} aria-label={t('shot.discard', { n: i + 1 })} onclick={() => run(() => discardScreenshot(shot.id))}><Icon name="close" size={11} /></button>
      </div>
    {/each}
    {#if shots.length < MAX_SHOTS}
      <button class="more" title={t('shot.more')} aria-label={t('shot.more')} onclick={() => run(() => takeScreenshot())}>
        <Icon name="plus" size={15} />{#if hk('screenshot')}<small>{hk('screenshot')}</small>{/if}
      </button>
    {/if}
  </div>
  <input type="text" placeholder={t('shot.note_placeholder')} aria-label={t('shot.note_placeholder')} bind:value={note} onkeydown={(e) => e.key === 'Enter' && send()} />
  <div class="line">
    <div class="format" role="radiogroup" aria-label={t('shot.format')}>
      <button role="radio" aria-checked={!code} class:on={!code} onclick={() => setCode(false)}>{t('shot.format_answer')}</button>
      <button role="radio" aria-checked={code} class:on={code} title={t('shot.format_code_tip')} onclick={() => setCode(true)}>{t('shot.format_code')}</button>
    </div>
    <span class="grow"></span>
    <button class="btn quiet" onclick={() => run(() => discardScreenshot(null))}>{shots.length > 1 ? t('shot.discard_all') : t('shot.discard_one')}</button>
    <button class="btn primary" title={t('shot.send_tip', { key: hk('answer_now') ? `, ${hk('answer_now')}` : '' })} onclick={send} disabled={sending}>
      <Icon name="send" size={13} />{shots.length > 1 ? t('shot.send_many', { n: shots.length }) : t('shot.send')}
    </button>
  </div>
</div>

<style>
  .shots {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 8px;
    margin: 0 14px 8px;
    padding: 9px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    font-size: 12px;
  }
  .thumbs {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }
  .thumb,
  .more {
    width: 76px;
    height: 48px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .thumb {
    position: relative;
    overflow: hidden;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    object-position: top;
  }
  .thumb span,
  .thumb button {
    position: absolute;
    background: rgba(0, 0, 0, 0.72);
    color: #fff;
  }
  .thumb span {
    bottom: 0;
    left: 0;
    padding: 0 5px;
    font-family: var(--font-mono);
    font-size: 10.5px;
    line-height: 15px;
  }
  .thumb button {
    top: 0;
    right: 0;
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: none;
    cursor: pointer;
  }
  .thumb button:hover {
    background: var(--danger);
  }
  .more {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    padding: 0;
    border-style: dashed;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .more:hover {
    border-color: var(--accent);
    color: var(--accent);
  }
  .more small {
    font-family: var(--font-mono);
    font-size: 9.5px;
  }
  input {
    width: 100%;
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font-size: 12px;
  }
  ::placeholder {
    color: var(--faint);
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .grow {
    flex: 1;
  }
  .format {
    display: inline-flex;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .format button {
    padding: 4px 9px;
    border: none;
    background: none;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }
  .format button + button {
    border-left: 1px solid var(--border);
  }
  .format button:hover {
    color: var(--text);
  }
  .format button.on {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  .format button:focus-visible {
    outline-offset: -2px;
  }
  .btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    font-size: 12px;
    cursor: pointer;
  }
  .btn.quiet {
    background: none;
    color: var(--muted);
  }
  .btn.quiet:hover {
    color: var(--text);
  }
  .btn.primary {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  .btn.primary:hover:not(:disabled) {
    background: var(--accent);
    color: var(--on-accent);
  }
  .btn:disabled {
    opacity: 0.5;
  }
</style>
