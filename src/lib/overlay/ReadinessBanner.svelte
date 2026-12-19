<script lang="ts">
  // Says up front what is missing (instead of failing when ▶ or an answer is triggered).
  import { onMount } from 'svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { getAnswerSettings, onAnswerSettings, openMain, setAnswerSettings, type AnswerSettings, type Readiness } from '../ipc'

  let { readiness, onError }: { readiness: Readiness | null; onError: (msg: string) => void } = $props()

  /** × on "no key for answers" means transcript only: the line stays away until a key comes. */
  let answer = $state<AnswerSettings | null>(null)
  onMount(() => {
    getAnswerSettings()
      .then((a) => (answer = a))
      .catch(() => {})
    const off = onAnswerSettings((a) => (answer = a))
    return () => off.then((f) => f())
  })
  const noKey = $derived(!!readiness && !readiness.answer_model && answer?.key_banner !== false)
  /** Only the missing answer key can be dismissed; listening problems always show. */
  const onlyKey = $derived(!!readiness && readiness.listen_ready && noKey)

  function transcriptOnly() {
    if (!answer) return
    const next = { ...answer, key_banner: false }
    answer = next
    setAnswerSettings(next).catch((e) => onError(String(e)))
  }

  const noModel = $derived(!!readiness && !readiness.listen_ready && readiness.provider === 'whisper')
  const problems = $derived.by(() => {
    if (!readiness) return []
    const out: string[] = []
    if (noModel) out.push(t('ready.no_whisper_model'))
    else if (!readiness.listen_ready) out.push(t('ready.no_deepgram', { service: readiness.provider === 'gemini' ? 'Google' : 'Deepgram' }))
    if (noKey) out.push(t('ready.no_anthropic'))
    return out
  })
</script>

{#if problems.length}
  <div class="banner" role="status">
    <ul>
      {#each problems as p (p)}<li>{p}</li>{/each}
    </ul>
    <button class="fix" onclick={() => openMain(noModel ? 'audio' : 'models').catch((e) => onError(String(e)))}>{t(noModel ? 'ready.get_model' : 'ready.add_key')}</button>
    {#if onlyKey}
      <button class="x" title={t('ready.transcript_only')} aria-label={t('ready.transcript_only')} onclick={transcriptOnly}><Icon name="close" size={12} /></button>
    {/if}
  </div>
{/if}

<style>
  .banner {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 8px 10px 0;
    padding: 7px 8px 7px 10px;
    border: 1px solid var(--warn-bg);
    border-radius: var(--radius);
    background: var(--warn-bg);
    color: var(--warn);
    font-size: 12px;
  }
  ul {
    flex: 1;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .fix {
    flex: none;
    padding: 4px 10px;
    border: none;
    border-radius: var(--radius);
    background: var(--warn);
    color: var(--panel);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
  }
  .x {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    margin-left: -4px;
    padding: 0;
    border: none;
    border-radius: var(--radius);
    background: none;
    color: var(--warn);
    cursor: pointer;
  }
  .x:hover {
    background: color-mix(in srgb, var(--warn) 18%, transparent);
  }
</style>
