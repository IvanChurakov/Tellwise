<script lang="ts">
  import { hk, withKey } from '../hotkeyStore.svelte'
  import { t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import { onMount } from 'svelte'
  import { duration } from './pace'
  import { getSessionCost, onSessionCost, type ChannelStatus, type PresetsSnapshot, type SessionCost, type SessionState } from '../ipc'

  let {
    micLevel = 0,
    systemLevel = 0,
    session,
    presets,
    answerModel = null,
    clickThrough = false,
    pace = null,
  }: {
    micLevel?: number
    systemLevel?: number
    session: SessionState
    presets: PresetsSnapshot | null
    /** The model that answers now when the preset leaves it to the order. */
    answerModel?: string | null
    clickThrough?: boolean
    /** The user has been talking for long: how long, and their most frequent filler word. */
    pace?: { ms: number; filler: { word: string; count: number } | null } | null
  } = $props()

  const SEGMENTS = 10
  const active = $derived(presets?.presets.find((p) => p.id === presets?.active_id))
  const modelLabel = $derived(
    presets?.models.find((m) => m.id === active?.model)?.label ?? answerModel ?? '—',
  )

  const channelText = (s: ChannelStatus) => t(`channel.${s}`)

  const status = $derived.by(() => {
    if (!session.listening) return t('statusbar.paused')
    if (session.me === session.them) return channelText(session.me)
    return t('statusbar.split', { me: channelText(session.me), them: channelText(session.them) })
  })
  const problem = $derived(
    session.listening && [session.me, session.them].some((s) => s === 'error' || s === 'reconnecting'),
  )

  let cost = $state<SessionCost | null>(null)
  onMount(() => {
    getSessionCost()
      .then((c) => (cost = c))
      .catch(() => {})
    const unlisten = onSessionCost((c) => (cost = c))
    return () => {
      unlisten.then((f) => f())
    }
  })
  const costText = $derived(
    !cost || cost.requests === 0 ? '' : t('cost.label', { usd: cost.usd < 0.01 ? cost.usd.toFixed(3) : cost.usd.toFixed(2) }),
  )
  const costTip = $derived.by(() => {
    if (!cost) return ''
    const input = cost.input_tokens + cost.cache_read_tokens + cost.cache_write_tokens
    return t('cost.tip', {
      requests: cost.requests,
      input: input.toLocaleString(),
      cached: input ? Math.round((cost.cache_read_tokens / input) * 100) : 0,
      output: cost.output_tokens.toLocaleString(),
    })
  })

  const lit = (level: number) => Math.round(Math.min(1, Math.max(0, level)) * SEGMENTS)
</script>

<footer class="status">
  <span class="meter me" title={t('statusbar.mic_tip', { status: channelText(session.me) })}>
    <Icon name="mic" size={13} />
    <span class="segs">
      {#each { length: SEGMENTS } as _, i (i)}<i class:on={i < lit(micLevel)}></i>{/each}
    </span>
  </span>
  <span class="meter them" title={t('statusbar.call_tip', { status: channelText(session.them) })}>
    <Icon name="speaker" size={13} />
    <span class="segs">
      {#each { length: SEGMENTS } as _, i (i)}<i class:on={i < lit(systemLevel)}></i>{/each}
    </span>
  </span>
  <span class="spacer"></span>
  {#if clickThrough}
    <span class="badge" title={t('statusbar.click_through_tip', { key: hk('toggle_click_through') || '—' })}>click-through</span>
  {/if}
  {#if pace && !problem}
    <span class="item pace" title={t('reading.talking', { time: duration(pace.ms) })}><Icon name="warn" size={12} />{duration(pace.ms)}</span>
    {#if pace.filler && pace.filler.count > 1}<span class="item pace" title={t('reading.filler_tip', { word: pace.filler.word, n: pace.filler.count })}>{pace.filler.word}×{pace.filler.count}</span>{/if}
  {:else}
    <span class="item" class:warn={problem || !session.listening}>{status}</span>
  {/if}
  {#if costText}<span class="item cost" title={costTip}>{costText}</span>{/if}
  <span class="item model" title={t('statusbar.model_tip')}>{modelLabel}</span>
</footer>

<style>
  .status {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 14px;
    border-top: 1px solid var(--divider);
    font-family: var(--font-mono);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    color: var(--faint);
  }
  .meter {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }
  .segs {
    display: inline-flex;
    gap: 2px;
  }
  .segs i {
    width: 3px;
    height: 10px;
    border-radius: 1px;
    background: var(--faint);
    opacity: 0.3;
    transition: opacity 60ms linear;
  }
  .me .segs i.on {
    background: var(--me);
    opacity: 1;
  }
  .them .segs i.on {
    background: var(--them);
    opacity: 1;
  }
  .spacer {
    flex: 1;
  }
  .item {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* Short facts keep their room; the model's name gives way. */
  .cost,
  .pace {
    flex: none;
  }
  .model {
    min-width: 0;
    color: var(--muted);
  }
  .warn {
    color: var(--warn);
  }
  @media (max-width: 430px) {
    .model {
      display: none;
    }
  }
  @media (max-width: 340px) {
    .segs i:nth-child(n + 7) {
      display: none;
    }
  }
  .badge {
    padding: 1px 6px;
    border-radius: var(--radius);
    background: var(--warn-bg);
    color: var(--warn);
  }
  .pace {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--warn);
  }
</style>
