<script lang="ts">
  // Home: where the app opens. A quick start, today's and upcoming cards, recent
  // conversations, and what to do with a call that has just ended or is about to start.
  import { onMount } from 'svelte'
  import { currentLang, t } from '../i18n/index.svelte'
  import Icon from '../Icon.svelte'
  import PageHead from './PageHead.svelte'
  import { hk } from '../hotkeyStore.svelte'
  import { duration } from '../overlay/pace'
  import {
    discardLastCall,
    dismissLastCall,
    exportCurrentSession,
    finishCall,
    getCall,
    getSessionState,
    onSessionState,
    returnToCall,
    type SessionState,
    getInterviews,
    getLastCall,
    getReadiness,
    getTranscript,
    keepSession,
    listAudioDevices,
    listSessions,
    onCallEnded,
    onInterviews,
    onReadiness,
    onReminder,
    onSessions,
    openCallLink,
    startInterview,
    takeReminder,
    type CallSummary,
    type Interview,
    type Readiness,
    type ReminderDue,
    type SessionSummary,
  } from '../ipc'
  import { formatWhen, groupInterviews } from './interviews'
  import { localStamp } from './history'
  import { span, title } from './sessionText'
  import { badgeFor, blocks, leadOf, needsOf, type Need } from './home'

  let {
    onCard,
    onSession,
    onSection,
    onError,
    onInfo,
  }: {
    /** Opens a card to prepare. */
    onCard: (id: string) => void
    /** Opens a saved conversation. */
    onSession: (id: string) => void
    onSection: (section: 'models' | 'audio' | 'interviews' | 'history') => void
    onError: (msg: string) => void
    onInfo: (msg: string) => void
  } = $props()

  let readiness = $state<Readiness | null>(null)
  let devices = $state<{ mic: boolean; call: boolean } | null>(null)
  let cards = $state<Interview[]>([])
  let sessions = $state<SessionSummary[]>([])
  let last = $state<CallSummary | null>(null)
  let reminder = $state<ReminderDue | null>(null)
  let busy = $state(false)
  /** A call runs: this window was opened mid-call (it closes when one starts). */
  let call = $state(false)
  let session = $state<SessionState | null>(null)
  let activeId = $state<string | null>(null)
  /** "Don't save" asks first: what it wipes cannot be brought back. */
  let confirmDiscard = $state(false)

  let now = $state(new Date())
  // Every second during a call (its timer), otherwise twice a minute (the row badges).
  $effect(() => {
    const id = setInterval(() => (now = new Date()), call ? 1000 : 30_000)
    return () => clearInterval(id)
  })
  /** What is missing; only recognition stops a call from starting. */
  const needs = $derived(readiness ? needsOf(readiness, devices) : [])
  const blocked = $derived(needs.some(blocks))
  /** Only the answer key is missing: a quiet line, the transcript works without it. */
  const onlyAnswers = $derived(needs.length === 1 && needs[0] === 'answers')
  const lead = $derived(leadOf({ call, setup: blocked, reminder: !!reminder, ended: !!last }))

  const needText: Record<Need, { title: string; why: string; action: string; section: 'models' | 'audio' }> = $derived({
    stt_deepgram: { title: t('home.need_deepgram'), why: t('home.need_stt_why'), action: t('home.add_key'), section: 'models' },
    stt_google: { title: t('home.need_google'), why: t('home.need_stt_why'), action: t('home.add_key'), section: 'models' },
    stt_whisper: { title: t('home.need_whisper'), why: t('home.need_stt_why'), action: t('home.download_model'), section: 'audio' },
    mic: { title: t('home.need_mic'), why: t('home.need_mic_why'), action: t('home.check_audio'), section: 'audio' },
    call_audio: { title: t('home.need_call'), why: t('home.need_call_why'), action: t('home.check_audio'), section: 'audio' },
    answers: { title: t('home.need_answers'), why: t('home.need_answers_why'), action: t('home.add_key'), section: 'models' },
  })
  const liveCard = $derived(cards.find((c) => c.id === activeId) ?? null)
  const listened = $derived(
    session ? duration(session.listened_ms + (session.since_ms ? Math.max(0, now.getTime() - session.since_ms) : 0)) : '',
  )
  const words = $derived({ yesterday: t('interview.yesterday'), today: t('interview.today'), tomorrow: t('interview.tomorrow') })
  const soon = $derived(
    groupInterviews(cards, now)
      .filter((g) => g.group === 'today' || g.group === 'upcoming')
      .flatMap((g) => g.items.map((i) => ({ card: i, today: g.group === 'today' })))
      .slice(0, 5),
  )
  const recent = $derived(sessions.slice(0, 3))
  const engine = $derived(
    readiness ? (readiness.provider === 'whisper' ? 'Whisper' : readiness.provider === 'gemini' ? 'Gemini Transcribe' : 'Deepgram') : '',
  )
  const dateLine = $derived(now.toLocaleDateString(currentLang(), { weekday: 'long', day: 'numeric', month: 'long' }))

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

  /** Starts a call (the backend hides this window and shows the overlay). */
  const start = (id: string | null) => run(() => startInterview(id, true))

  function cardName(i: Interview): string {
    return i.kind === 'meeting' ? i.company : [i.company, t(`stage.${i.stage}`)].filter(Boolean).join(', ')
  }

  function cardLine(i: Interview): string {
    return i.kind === 'meeting' ? [t('home.meeting'), i.role].filter(Boolean).join(' · ') : i.role
  }

  async function copyTranscript() {
    const lines = (await getTranscript())
      .map((s) => ({ s, text: `${s.final_text} ${s.interim_text}`.trim() }))
      .filter((x) => x.text)
      .map(({ s, text }) => {
        const time = new Date(s.at_ms).toLocaleTimeString([], { hour12: false })
        return `[${time}] ${s.speaker === 'me' ? t('speaker.me') : t('speaker.them')}: ${text}`
      })
    await navigator.clipboard.writeText(lines.join('\n'))
    onInfo(t('after.copied'))
  }

  async function refreshSessions() {
    sessions = await listSessions()
  }

  onMount(() => {
    Promise.all([getReadiness(), getInterviews(), listSessions(), getLastCall(), takeReminder(), listAudioDevices(), getCall(), getSessionState()])
      .then(([r, i, s, l, due, d, c, st]) => {
        readiness = r
        cards = i.interviews
        activeId = i.active_id
        call = c
        session = st
        sessions = s
        last = l
        reminder = due
        devices = { mic: d.inputs.length > 0, call: d.outputs.length > 0 }
      })
      .catch((e) => onError(String(e)))
    const off = [
      onReadiness((r) => (readiness = r)),
      onInterviews((i) => {
        cards = i.interviews
        activeId = i.active_id
      }),
      onSessions(() => refreshSessions().catch(() => {})),
      onCallEnded((s) => {
        last = s
        call = false
        confirmDiscard = false
      }),
      onSessionState((s) => (session = s)),
      onReminder((d) => (reminder = d)),
    ]
    return () => off.forEach((p) => p.then((f) => f()))
  })
</script>

{#snippet ready()}
  {#if readiness && needs.length && !onlyAnswers}
    <!-- Only what is missing, each with a way straight to it. Recognition first: without it nothing starts. -->
    <section class="setup">
      <h2>{t('home.setup_title')}</h2>
      {#each needs as n, i (n)}
        <div class="need">
          <Icon name={n === 'mic' || n === 'call_audio' ? 'mic' : 'key'} size={14} />
          <div class="grow">
            <b>{needText[n].title}</b>
            <small>{needText[n].why}</small>
          </div>
          <button class:primary={i === 0 && blocked} onclick={() => onSection(needText[n].section)}>{needText[n].action}</button>
        </div>
      {/each}
    </section>
  {:else if readiness && onlyAnswers}
    <div class="soft" role="status">
      <Icon name="warn" size={13} />
      <span class="grow">{t('home.no_answers_row')}</span>
      <button onclick={() => onSection('models')}>{t('home.add_key')}</button>
    </div>
  {:else if readiness}
  <div class="ready">
    <span class:ok={readiness.listen_ready} class:bad={!readiness.listen_ready}>
      <Icon name={readiness.listen_ready ? 'check' : 'warn'} size={12} />{t('home.ready_stt', { engine })}
    </span>
    {#if devices}
      <span class:ok={devices.mic} class:bad={!devices.mic}><Icon name={devices.mic ? 'check' : 'warn'} size={12} />{t('preflight.mic')}</span>
      <span class:ok={devices.call} class:bad={!devices.call}><Icon name={devices.call ? 'check' : 'warn'} size={12} />{t('preflight.call')}</span>
    {/if}
    <span class:ok={!!readiness.answer_model} class:bad={!readiness.answer_model}>
      <Icon name={readiness.answer_model ? 'check' : 'warn'} size={12} />{readiness.answer_model ? t('home.ready_answers', { model: readiness.answer_model }) : t('home.no_answers')}
    </span>
    <span class="grow"></span>
    <button class="link" onclick={() => onSection(readiness?.listen_ready && readiness.answer_model ? 'audio' : 'models')}>{t('home.setup')}</button>
  </div>
  {/if}
{/snippet}

<div class="home">
  <PageHead title={t('settings.home')} lede={dateLine} />

  {#if call}
    <section class="live" role="status">
      <span class="dot" class:paused={session && !session.listening}></span>
      <div class="grow">
        <b>{t('home.live', { title: liveCard ? cardName(liveCard) : t('interview.no_card') })}</b>
        <small>{session && !session.listening ? t('statusbar.paused') : t('home.listening')} · {listened}</small>
      </div>
      <button class="primary" disabled={busy} onclick={() => run(returnToCall)}><Icon name="play" size={12} />{t('home.return')}</button>
      <button class="danger" disabled={busy} onclick={() => run(finishCall)}><Icon name="stop" size={11} />{t('topbar.finish')}</button>
    </section>
  {/if}

  {#if blocked}{@render ready()}{/if}

  {#if reminder}
    <section class="remind" role="status">
      <Icon name="cal" size={15} />
      <div class="grow">
        <b>{reminder.minutes > 0 ? t('reminder.in', { n: reminder.minutes, title: reminder.title }) : t('reminder.now', { title: reminder.title })}</b>
        <small>{reminder.time}{#if reminder.link} · {reminder.link}{/if}</small>
      </div>
      {#if reminder.link}
        <button onclick={() => run(() => openCallLink(reminder!.link!))}><Icon name="link" size={12} />{t('home.open_call')}</button>
      {/if}
      {#if !call}
        <button class:primary={lead === 'reminder'} disabled={busy || blocked} onclick={() => start(reminder!.id)}><Icon name="play" size={12} />{t('home.start_call')}</button>
      {/if}
      <button class="x" title={t('common.close')} aria-label={t('common.close')} onclick={() => (reminder = null)}><Icon name="close" size={12} /></button>
    </section>
  {/if}

  {#if last}
    <section class="done">
      <div class="row">
        <Icon name="check" size={14} />
        <b>{t('home.ended')}</b>
        <span class="muted">
          {[title({ card: last.card, practice: false } as SessionSummary), span(last.ended_ms - last.started_ms), t('home.lines', { n: last.lines }), last.usd > 0 ? `≈ $${last.usd.toFixed(2)}` : '']
            .filter(Boolean)
            .join(' · ')}
        </span>
        <span class="grow"></span>
        <button class="x" title={t('common.close')} aria-label={t('common.close')} onclick={() => run(async () => { await dismissLastCall(); last = null })}><Icon name="close" size={12} /></button>
      </div>
      <p class="muted">{t('home.ended_hint')}</p>
      <div class="acts">
        <button class:primary={lead === 'ended'} disabled={busy} title={t('after.debrief_tip')} onclick={() => run(keepSession)}><Icon name="doc" size={13} />{t('home.debrief')}</button>
        <button disabled={busy} title={t('after.export_tip')} onclick={() => run(async () => onInfo(t('export.saved', { path: await exportCurrentSession() })))}><Icon name="down" size={13} />{t('home.export')}</button>
        <button class="quiet" disabled={busy} onclick={() => run(copyTranscript)}>{t('home.copy')}</button>
        <span class="grow"></span>
        <button class="quiet danger" disabled={busy} aria-expanded={confirmDiscard} onclick={() => (confirmDiscard = !confirmDiscard)}>{t('home.discard')}</button>
      </div>
      {#if confirmDiscard}
        <div class="confirm" role="alert">
          <span class="grow">{t('home.discard_q')}</span>
          <button class="solid-danger" disabled={busy} onclick={() => run(async () => { await discardLastCall(); last = null; confirmDiscard = false })}>{t('home.discard_yes')}</button>
          <button class="quiet" onclick={() => (confirmDiscard = false)}>{t('common.cancel')}</button>
        </div>
      {/if}
    </section>
  {/if}

  {#if !blocked}{@render ready()}{/if}

  {#if !call}
    <!-- Quiet while something more urgent leads: one green button per state. -->
    <section class="quick" class:calm={lead !== 'quick'}>
      <div>
        <h2>{t('home.quick')}</h2>
        <p class="muted">{blocked ? t('home.quick_blocked') : t('home.quick_hint')}</p>
      </div>
      <div class="go">
        <button class="big" class:primary={lead === 'quick'} disabled={busy || readiness?.listen_ready === false} onclick={() => start(null)}><Icon name="play" size={14} />{t('home.start_call')}</button>
        {#if hk('toggle_pause')}<kbd>{hk('toggle_pause')}</kbd>{/if}
      </div>
    </section>
  {/if}

  <section>
    <div class="head">
      <h3>{t('home.soon')}</h3>
      <span class="grow"></span>
      <button class="link" onclick={() => onSection('interviews')}>{t('home.all_interviews')}<Icon name="chevronRight" size={11} /></button>
    </div>
    {#each soon as { card, today } (card.id)}
      {@const badge = badgeFor(card.at, now, call && card.id === activeId)}
      <div class="item">
        {#if card.kind === 'meeting'}<span class="meet"><Icon name="users" size={13} /></span>{/if}
        <button class="what" onclick={() => onCard(card.id)}>
          <b>{cardName(card)}</b>
          {#if cardLine(card)}<small>{cardLine(card)}</small>{/if}
        </button>
        {#if badge?.kind === 'live'}<span class="badge going">{t('home.badge_live')}</span>
        {:else if badge?.kind === 'soon'}<span class="badge">{t('home.badge_soon', { n: badge.mins })}</span>
        {:else if badge?.kind === 'now'}<span class="badge">{t('home.badge_now')}</span>{/if}
        <span class="when">{formatWhen(card.at, now, currentLang(), words)}</span>
        {#if badge?.kind === 'live'}
          <!-- Its call runs: the block above returns to it. -->
        {:else if today && !call}
          <button disabled={busy} onclick={() => start(card.id)}><Icon name="play" size={12} />{t('home.start')}</button>
        {:else}
          <button onclick={() => onCard(card.id)}>{t('home.prepare')}</button>
        {/if}
      </div>
    {:else}
      <div class="empty">
        <p class="muted">{t('home.none_soon')}</p>
        <button onclick={() => onSection('interviews')}>+ {t('interview.new')}</button>
      </div>
    {/each}
  </section>

  {#if recent.length}
    <section>
      <div class="head">
        <h3>{t('home.recent')}</h3>
        <span class="grow"></span>
        <button class="link" onclick={() => onSection('history')}>{t('home.all_sessions')}<Icon name="chevronRight" size={11} /></button>
      </div>
      {#each recent as s (s.id)}
        <button class="item conv" onclick={() => onSession(s.id)}>
          <b>{title(s)}</b>
          <span class="muted">{[formatWhen(localStamp(s.started_ms), now, currentLang(), words), span(s.ended_ms - s.started_ms)].join(' · ')}</span>
          <span class="grow"></span>
          <span class="pill">{s.conclusion ? t('home.debriefed') : t('hist.not_debriefed')}</span>
          <span class="chev"><Icon name="chevronRight" size={12} /></span>
        </button>
      {/each}
    </section>
  {/if}
</div>

<style>
  .home {
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .grow {
    flex: 1;
  }
  .muted {
    color: var(--muted);
  }
  h2 {
    margin: 0 0 4px;
    font-size: 17px;
  }
  h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }
  p {
    margin: 0;
    font-size: 12.5px;
    line-height: 1.5;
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
    font-size: 12.5px;
    cursor: pointer;
    white-space: nowrap;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  button.primary {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
  button.quiet,
  button.link,
  button.x {
    border-color: transparent;
    background: none;
  }
  button.link {
    padding: 2px 4px;
    color: var(--accent);
  }
  button.x {
    padding: 4px;
    color: var(--faint);
  }
  button.danger {
    color: var(--danger-text);
  }
  button.solid-danger {
    border-color: var(--danger);
    background: var(--danger);
    color: #fff;
  }
  button.big {
    padding: 9px 18px;
    font-size: 14px;
  }
  .ready {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    font-size: 12.5px;
    color: var(--muted);
  }
  .ready > span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .ready .ok :global(svg) {
    color: var(--them);
  }
  .ready .bad {
    color: var(--warn);
  }
  .quick {
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 18px 20px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  .quick.calm {
    border-color: var(--border);
    background: var(--raised);
  }
  .quick > div:first-child {
    flex: 1;
  }
  .go {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }
  kbd {
    font: 11px var(--font-mono);
    color: var(--faint);
  }
  .head {
    display: flex;
    align-items: center;
    margin-bottom: 4px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 0;
    border: 0;
    border-bottom: 1px solid var(--divider);
    border-radius: 0;
    background: none;
    text-align: left;
  }
  .item .what {
    flex: 1;
    min-width: 0;
    flex-direction: column;
    align-items: flex-start;
    gap: 1px;
    padding: 0;
    border: 0;
    background: none;
  }
  .item .what small,
  .remind small {
    color: var(--muted);
    font-size: 12px;
  }
  .meet {
    display: flex;
    color: var(--them);
  }
  .when {
    font: 12px var(--font-mono);
    color: var(--muted);
  }
  .conv {
    width: calc(100% + 16px);
    margin: 0 -8px;
    padding-inline: 8px;
    cursor: pointer;
  }
  .conv:hover {
    background: var(--hover);
  }
  .conv:hover b {
    color: var(--accent);
  }
  .chev {
    display: flex;
    color: var(--faint);
  }
  .badge {
    flex: none;
    padding: 1px 7px;
    border-radius: 99px;
    background: var(--warn);
    color: var(--on-warn);
    font-size: 11px;
    font-weight: 600;
  }
  .badge.going {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 500;
  }
  .live {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 16px;
    border: 1px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  .live b {
    display: block;
  }
  .live small {
    color: var(--muted);
    font: 12px var(--font-mono);
  }
  .live .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 4px var(--accent-soft);
  }
  .live .dot.paused {
    background: var(--warn);
    box-shadow: 0 0 0 4px var(--warn-bg);
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--danger) 40%, transparent);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--danger) 12%, transparent);
    font-size: 12.5px;
  }
  .pill {
    padding: 2px 8px;
    border-radius: 99px;
    background: var(--hover);
    color: var(--muted);
    font-size: 11.5px;
  }
  .empty {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
  }
  .done {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--raised);
  }
  .done .row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }
  .done .row > :global(svg) {
    color: var(--them);
  }
  .done .row .muted {
    font-size: 12.5px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .setup {
    display: flex;
    flex-direction: column;
    padding: 14px 16px;
    border: 1px solid var(--warn);
    border-radius: var(--radius);
    background: var(--warn-bg);
  }
  .setup h2 {
    margin: 0 0 6px;
    font-size: 15px;
  }
  .need {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0;
    border-top: 1px solid color-mix(in srgb, var(--warn) 22%, transparent);
  }
  .need:first-of-type {
    border-top: none;
  }
  .need > :global(svg) {
    flex: none;
    color: var(--warn);
  }
  .need b {
    display: block;
  }
  .need small {
    color: var(--muted);
    font-size: 12px;
  }
  .soft {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border: 1px solid color-mix(in srgb, var(--warn) 40%, transparent);
    border-radius: var(--radius);
    font-size: 12.5px;
  }
  .soft > :global(svg) {
    flex: none;
    color: var(--warn);
  }
  .remind {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--warn);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--warn) 12%, transparent);
  }
  .remind > :global(svg) {
    color: var(--warn);
  }
  .remind b {
    display: block;
  }
  /* A long call link stays on one line. */
  .remind .grow {
    min-width: 0;
  }
  .remind small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
