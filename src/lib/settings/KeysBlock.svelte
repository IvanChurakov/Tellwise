<script lang="ts">
  // API keys, one row per company: a field to paste into, or "works / check / replace".
  // Keys live in Windows Credential Manager; only whether one is set comes back here.
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import {
    apiKeyStatus,
    checkApiKey,
    deleteApiKey,
    openKeyConsole,
    setApiKey,
    type KeyCheck,
    type KeyStatus,
    type SecretName,
  } from '../ipc'

  let { onError }: { onError: (msg: string) => void } = $props()

  const COMPANIES: [SecretName, string][] = [
    ['anthropic', 'Anthropic'],
    ['google', 'Google'],
    ['deepgram', 'Deepgram'],
  ]

  let keys = $state<KeyStatus>({ anthropic: false, deepgram: false, google: false })
  let draft = $state<Record<SecretName, string>>({ anthropic: '', deepgram: '', google: '' })
  /** Rows showing the field again to paste a new key over the saved one. */
  let replacing = $state<Partial<Record<SecretName, boolean>>>({})
  let checks = $state<Partial<Record<SecretName, KeyCheck | 'checking'>>>({})

  async function run(action: () => Promise<unknown>) {
    try {
      await action()
    } catch (e) {
      onError(String(e))
    }
  }

  async function check(name: SecretName) {
    checks[name] = 'checking'
    try {
      checks[name] = await checkApiKey(name)
    } catch (e) {
      checks[name] = { status: 'error', message: String(e) }
    }
  }

  async function save(name: SecretName) {
    const value = draft[name].trim()
    if (!value) return
    await run(async () => {
      await setApiKey(name, value)
      draft[name] = ''
      replacing[name] = false
      keys = await apiKeyStatus()
    })
    // A fresh key is checked straight away.
    if (keys[name]) check(name)
  }

  async function remove(name: SecretName) {
    await run(async () => {
      await deleteApiKey(name)
      keys = await apiKeyStatus()
      checks[name] = undefined
      replacing[name] = false
    })
  }

  function verdict(r: KeyCheck): string {
    if (r.status === 'ok') return t('keys.ok')
    if (r.status === 'invalid') return t('keys.invalid')
    if (r.status === 'missing') return t('keys.missing')
    return r.message
  }

  onMount(() => {
    run(async () => (keys = await apiKeyStatus()))
  })
</script>

<section class="keys" aria-labelledby="keys-title">
  <h2 id="keys-title"><Icon name="key" size={14} />{t('menu.keys')}</h2>
  {#each COMPANIES as [name, label] (name)}
    {@const result = checks[name]}
    <div class="row">
      <b>{label}</b>
      {#if keys[name] && !replacing[name]}
        {#if result && result !== 'checking' && result.status === 'ok'}
          <span class="ok"><Icon name="check" size={13} />{t('keys.ok')}</span>
        {:else}
          <span class="saved">{t('common.saved')}</span>
        {/if}
        <span class="grow"></span>
        <button onclick={() => check(name)} disabled={result === 'checking'}>{result === 'checking' ? t('keys.checking') : t('keys.check')}</button>
        <button onclick={() => (replacing[name] = true)}>{t('keys.replace')}</button>
        <button class="link" onclick={() => remove(name)}>{t('menu.key_delete')}</button>
      {:else}
        <input
          type="password"
          autocomplete="off"
          spellcheck="false"
          placeholder={t('menu.key_placeholder')}
          aria-label={label}
          bind:value={draft[name]}
          onkeydown={(e) => {
            if (e.key === 'Enter') save(name)
            if (e.key === 'Escape' && replacing[name]) replacing[name] = false
          }} />
        <button class="primary" onclick={() => save(name)} disabled={!draft[name].trim()}>{t('common.save')}</button>
        {#if replacing[name]}<button class="link" onclick={() => (replacing[name] = false)}>{t('common.cancel')}</button>{/if}
        <button class="link" onclick={() => run(() => openKeyConsole(name))}>{t('keys.where')}</button>
      {/if}
    </div>
    {#if result && result !== 'checking' && result.status !== 'ok'}<p class="bad">{verdict(result)}</p>{/if}
    {#if name === 'google'}<p class="hint">{t('keys.google_free')} {t('keys.google_region')}</p>{/if}
  {/each}
  <p class="hint">{t('menu.keys_hint')}</p>
</section>

<style>
  .keys {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    font-size: 12.5px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0 0 2px;
    font-size: 13px;
    font-weight: 600;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    min-height: 28px;
  }
  .row b {
    width: 84px;
    font-weight: 600;
  }
  input {
    flex: 1 1 180px;
    min-width: 0;
    padding: 4px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
  }
  button {
    padding: 4px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--hover);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }
  button.primary:not(:disabled) {
    border-color: var(--accent);
    color: var(--accent);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .link {
    padding: 4px 2px;
    border: none;
    background: none;
    color: var(--muted);
    text-decoration: underline;
  }
  .ok {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--them);
  }
  .saved {
    color: var(--muted);
  }
  .grow {
    flex: 1;
  }
  .hint,
  .bad {
    margin: -2px 0 2px 92px;
    color: var(--muted);
    font-size: 12px;
  }
  .bad {
    color: var(--danger-text);
  }
  @media (max-width: 560px) {
    .hint,
    .bad {
      margin-left: 0;
    }
  }
</style>
