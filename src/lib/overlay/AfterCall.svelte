<script lang="ts">
  // Offered once the session is paused with something in the transcript: a debrief
  // (saves this conversation and opens it in the main window), a Markdown export and copying
  // the transcript. Works with history off.
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { exportSession, keepSession, type ExportAnswer, type Segment } from '../ipc'

  let {
    segments,
    answers,
    onError,
    onInfo,
    onDismiss,
  }: {
    segments: Segment[]
    answers: () => ExportAnswer[]
    onError: (msg: string) => void
    onInfo: (msg: string) => void
    onDismiss: () => void
  } = $props()

  let busy = $state(false)

  async function run(action: () => Promise<unknown>) {
    if (busy) return
    busy = true
    try {
      await action()
    } catch (e) {
      onError(String(e))
    } finally {
      busy = false
    }
  }

  function transcriptText(): string {
    return segments
      .map((s) => ({ s, text: `${s.final_text} ${s.interim_text}`.trim() }))
      .filter((x) => x.text)
      .map(({ s, text }) => {
        const time = new Date(s.at_ms).toLocaleTimeString([], { hour12: false })
        return `[${time}] ${s.speaker === 'me' ? t('speaker.me') : t('speaker.them')}: ${text}`
      })
      .join('\n')
  }
</script>

<div class="after" role="group" aria-label={t('after.title')}>
  <span class="title">{t('after.title')}</span>
  <span class="spacer"></span>
  <button class="main" title={t('after.debrief_tip')} disabled={busy} onclick={() => run(keepSession)}>
    <Icon name="spark" size={12} />{t('after.debrief')}
  </button>
  <button
    title={t('after.export_tip')}
    disabled={busy}
    onclick={() =>
      run(async () => {
        const path = await exportSession(answers())
        onInfo(t('export.saved', { path }))
      })}>{t('after.export')}</button>
  <button
    title={t('after.copy_tip')}
    aria-label={t('after.copy_tip')}
    disabled={busy}
    onclick={() =>
      run(async () => {
        await navigator.clipboard.writeText(transcriptText())
        onInfo(t('after.copied'))
      })}><Icon name="copy" size={13} /></button>
  <button class="icon" title={t('after.dismiss')} aria-label={t('after.dismiss')} onclick={onDismiss}>
    <Icon name="close" size={12} />
  </button>
</div>

<style>
  .after {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 6px 10px 0 14px;
    padding: 6px 4px 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--field);
    font-size: 12px;
    flex: none;
  }
  .title {
    margin-right: 4px;
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 12px;
    text-transform: uppercase;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: transparent;
    color: var(--text);
    font-size: 12px;
    cursor: pointer;
  }
  button:hover:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .main {
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  .spacer {
    flex: 1;
  }
  .icon {
    width: 22px;
    height: 22px;
    justify-content: center;
    padding: 0;
    border: none;
    color: var(--muted);
  }
  @media (max-width: 400px) {
    .title {
      display: none;
    }
  }
</style>
