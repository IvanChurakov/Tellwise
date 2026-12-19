<script lang="ts">
  // Updates, only on request: what the releases repository says, and installing a newer version.
  import { onMount } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { checkUpdate, getSessionState, installUpdate, onSessionState, onUpdateProgress, type UpdateInfo } from '../ipc'

  let { version, onError }: { version: string; onError: (msg: string) => void } = $props()

  type Phase = 'idle' | 'checking' | 'latest' | 'found' | 'installing' | 'error'
  let phase = $state<Phase>('idle')
  let found = $state<UpdateInfo | null>(null)
  let problem = $state('')
  let listening = $state(false)
  let progress = $state<{ downloaded: number; total: number | null }>({ downloaded: 0, total: null })

  const mb = (bytes: number) => new Intl.NumberFormat(currentLang(), { maximumFractionDigits: 1 }).format(bytes / 1_048_576)
  const percent = $derived(progress.total ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100)) : null)
  const notes = $derived(
    (found?.notes ?? '')
      .split('\n')
      .map((l) => l.replace(/^\s*[-*•]\s*/, '').trim())
      .filter(Boolean),
  )

  async function check() {
    phase = 'checking'
    problem = ''
    try {
      found = await checkUpdate()
      phase = found ? 'found' : 'latest'
    } catch (e) {
      problem = String(e)
      phase = 'error'
    }
  }

  async function install() {
    phase = 'installing'
    progress = { downloaded: 0, total: null }
    try {
      await installUpdate()
    } catch (e) {
      problem = String(e)
      phase = 'error'
      onError(problem)
    }
  }

  onMount(() => {
    getSessionState()
      .then((s) => (listening = s.listening))
      .catch(() => {})
    const off = [onSessionState((s) => (listening = s.listening)), onUpdateProgress((p) => (progress = p))]
    return () => off.forEach((p) => p.then((f) => f()))
  })
</script>

<section class="updates" aria-live="polite">
  <h3>{t('update.title')}</h3>
  {#if phase === 'idle' || phase === 'checking'}
    <div class="row">
      <span class="muted">{t('update.current', { version })}</span>
      <span class="grow"></span>
      <button disabled={phase === 'checking'} onclick={check}><Icon name="again" size={12} />{phase === 'checking' ? t('update.checking') : t('update.check')}</button>
    </div>
  {:else if phase === 'latest'}
    <div class="row">
      <span class="ok"><Icon name="check" size={13} />{t('update.latest', { version })}</span>
      <span class="grow"></span>
      <button class="quiet" onclick={check}>{t('update.again')}</button>
    </div>
  {:else if phase === 'found' && found}
    <div class="row">
      <b>{t('update.found', { version: found.version })}</b>
      {#if found.date_ms}<span class="muted">{new Date(found.date_ms).toLocaleDateString(currentLang(), { day: 'numeric', month: 'short' })}</span>{/if}
      <span class="grow"></span>
      <button class="primary" disabled={listening} onclick={install}><Icon name="down" size={12} />{t('update.install')}</button>
    </div>
    {#if notes.length}
      <span class="label">{t('update.notes')}</span>
      <ul>{#each notes as n, i (i)}<li>{n}</li>{/each}</ul>
    {/if}
    {#if listening}
      <p class="warn"><Icon name="warn" size={12} />{t('update.err_listening')}</p>
    {:else}
      <p class="muted small">{t('update.restart_hint')}</p>
    {/if}
  {:else if phase === 'installing'}
    <div class="row">
      <b>{t('update.installing', { version: found?.version ?? '' })}</b>
      <span class="grow"></span>
      {#if percent !== null && progress.total}<span class="muted">{t('update.progress', { percent, got: mb(progress.downloaded), total: mb(progress.total) })}</span>{/if}
    </div>
    <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}><i style:width="{percent ?? 5}%"></i></div>
    <p class="muted small">{t('update.verify_hint')}</p>
  {:else}
    <div class="row">
      <span class="warn"><Icon name="warn" size={13} />{problem}</span>
      <span class="grow"></span>
      <button onclick={check}>{t('update.retry')}</button>
    </div>
  {/if}
  <p class="muted small privacy"><Icon name="shield" size={12} />{t('update.privacy')}</p>
</section>

<style>
  .updates {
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
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 10px;
    min-height: 30px;
  }
  .grow {
    flex: 1;
  }
  .muted,
  .label {
    color: var(--muted);
  }
  .label {
    font-size: 12px;
  }
  .small {
    margin: 0;
    font-size: 12px;
  }
  .ok,
  .warn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .ok {
    color: var(--them);
  }
  .warn {
    margin: 0;
    color: var(--warn);
    font-size: 12.5px;
  }
  .privacy {
    display: flex;
    align-items: flex-start;
    gap: 6px;
  }
  .privacy :global(svg) {
    margin-top: 2px;
  }
  ul {
    margin: 0;
    padding-left: 18px;
    line-height: 1.55;
  }
  .bar {
    height: 6px;
    overflow: hidden;
    border-radius: 3px;
    background: var(--hover);
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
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
</style>
