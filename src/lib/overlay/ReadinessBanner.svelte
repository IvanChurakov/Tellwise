<script lang="ts">
  // Says up front what is missing (instead of failing when ▶ or an answer is triggered).
  import { t } from '../i18n/index.svelte'
  import { openOnboarding, type Readiness } from '../ipc'

  let { readiness, onError }: { readiness: Readiness | null; onError: (msg: string) => void } = $props()

  const problems = $derived.by(() => {
    if (!readiness) return []
    const out: string[] = []
    if (!readiness.listen_ready) {
      out.push(readiness.provider === 'whisper' ? t('ready.no_whisper_model') : t('ready.no_deepgram', { service: readiness.provider === 'gemini' ? 'Google' : 'Deepgram' }))
    }
    if (!readiness.answer_model) out.push(t('ready.no_anthropic'))
    return out
  })
</script>

{#if problems.length}
  <div class="banner" role="status">
    <ul>
      {#each problems as p (p)}<li>{p}</li>{/each}
    </ul>
    <button onclick={() => openOnboarding().catch((e) => onError(String(e)))}>{t('ready.setup')}</button>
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
  button {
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
</style>
