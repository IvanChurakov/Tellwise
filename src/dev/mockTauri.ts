// Dev-only: lets the UI run in a plain browser (http://localhost:1420/?mock&theme=light) with
// sample data, for design work without the native app. Never bundled into release builds:
// main.ts imports it only under import.meta.env.DEV and when Tauri is absent.

type Handler = (msg: { event: string; id: number; payload: unknown }) => void

const params = new URLSearchParams(window.location.search)
const now = Date.now()
const callbacks = new Map<number, Handler>()
const listeners = new Map<string, number[]>()
let nextId = 1

function emit(event: string, payload: unknown) {
  for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload })
}

const presets = {
  active_id: 'tech',
  presets: [
    { id: 'tech', name: 'Технічна співбесіда', model: '', use_profile: true },
    { id: 'star', name: 'Behavioral (STAR)', model: '', use_profile: true },
  ],
  models: [
    { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5' },
    { id: 'gemini-4-hydrogen', label: 'Gemini 4 Hydrogen' },
  ],
}

// ?limit: Gemini has used up its quota.
const orderCard = (id: string, label: string, usd_per_hour: number, free_tier = false) => ({
  id, label, usd_per_hour, free_tier,
  state: params.has('limit') && (id === 'gemini-4-hydrogen' || id === 'gemini') ? 'limit' : !params.has('key') && id !== 'whisper' ? 'no_key' : 'ok',
  until_ms: new Date().setHours(34, 0, 0, 0),
  effort: (usd_per_hour && !['gemini', 'deepgram'].includes(id) ? 'low' : null) as string | null,
  efforts: ['low', 'medium', 'high', ...(/claude|hydrogen/.test(id) ? ['xhigh'] : [])],
})
const sonnet = orderCard('claude-sonnet-5-5', 'Claude Sonnet 5.5', 0.51)
const opus = orderCard('claude-opus-5-5', 'Claude Opus 5.5', 1.02)
const haiku = orderCard('claude-haiku-5-5', 'Claude Haiku 5.5', 0.03)
const hydrogen = orderCard('gemini-4-hydrogen', 'Gemini 4 Hydrogen', 0.38, true)
const carbon = orderCard('gemini-4-carbon', 'Gemini 4 Carbon', 1.02)
const flash = orderCard('gemini-3.8-flash', 'Gemini 3.8 Flash', 0.19, true)
const lite = orderCard('gemini-3.5-flash-lite', 'Gemini 3.5 Flash-Lite', 0.09, true)
let order = [
  { id: 'live', on: [hydrogen, sonnet, haiku], off: [opus, carbon, flash, lite] },
  { id: 'prep', on: [sonnet, hydrogen], off: [opus, haiku, carbon, flash, lite] },
  { id: 'voice', on: [orderCard('gemini', 'Gemini Transcribe', 0.61, true), orderCard('deepgram', 'Deepgram', 0.58), orderCard('whisper', 'Whisper', 0)], off: [] as ReturnType<typeof orderCard>[] },
]

const localAt = (days: number, time: string) => {
  const d = new Date(now + days * 86_400_000)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}T${time}`
}
type Question = { id: string; topic: string; question: string; answer: string; story_id: string | null; needs_story: boolean; pinned: boolean }
const q = (id: string, topic: string, question: string, answer: string, extra = {}): Question => ({
  id, topic, question, answer, story_id: null, needs_story: false, pinned: false, ...extra,
})
const sampleQuestions = [
  q('q1', 'technical', 'Як гарантувати, що платіж не спишеться двічі?', 'Ключ ідемпотентності від клієнта й унікальний індекс у PostgreSQL. У моєму білінгу було 12 млн транзакцій на місяць і жодного подвійного списання.', { pinned: true, story_id: 's1' }),
  q('q2', 'technical', 'Коли Arc<Mutex<T>> стає вузьким місцем?', 'Коли під замком довга робота або багато читачів. Далі RwLock, шардування або канал.'),
  q('q3', 'experience', 'Чи був випадок, коли ви не погодилися з рішенням команди?', '', { needs_story: true }),
  q('q4', 'company', 'Чому Acme?', 'Вакансія про власність сервісу й API платежів: саме це робив останні три роки.'),
]
const story = (id: string, title: string, tags: string[], short: string) => ({
  id, title, tags, short,
  situation: 'Старий білінг падав на піках.', task: 'Перенести без зупинки продажів.',
  action: 'Подвійний запис через outbox-таблицю, звірка щогодини.', result: 'Нуль втрачених транзакцій.',
})
// ?stories=none shows the empty bank.
let stories = params.get('stories') === 'none' ? [] : [
  story('s1', 'Міграція білінгу', ['лідерство', 'складна задача'], '12 млн транзакцій на місяць, подвійний запис, відкат за 1 хв.'),
  story('s2', 'Невдалий реліз кешу', ['провал'], 'Кеш для всіх одразу, відкат за 10 хв, тепер лише поступово.'),
  story('s3', 'Онбординг двох джунів', ['команда'], ''),
]
const card = (id: string, company: string, role: string, stage: string, at: string | null, extra = {}) => ({
  id, kind: 'interview' as 'interview' | 'meeting', no_reminder: false, company, role, stage, at, preset_id: 'tech', language_them: 'en', job: '', notes: '', questions: '',
  prep: [] as Question[], sheet: { facts: '', stories: [] as string[] }, ...extra,
})
// ?interviews=none shows the first-launch screen.
const interviews = {
  active_id: params.get('interviews') === 'none' ? null : ('a' as string | null),
  interviews:
    params.get('interviews') === 'none'
      ? []
      : [
          card('a', 'Acme', 'Senior Rust Engineer', 'technical', localAt(0, '23:30'), {
            job: 'Rust, PostgreSQL, 5+ років. Високонавантажений API платежів.',
            notes: 'Говорити про міграцію білінгу.',
            prep: params.get('prep') === 'none' ? [] : sampleQuestions,
            sheet: { facts: '12 млн транзакцій на місяць\nвідкат за 1 хв, втрат 0', stories: ['s1', 's2'] },
            questions: 'Як у вас влаштовані чергування?\nЩо вважатимете успіхом за перші 3 місяці?',
          }),
          card('b', 'Globex', 'Backend Lead', 'hr', localAt(1, '11:30'), { preset_id: 'star', language_them: 'uk' }),
          card('c', 'Initech', 'Platform Engineer', 'system_design', localAt(3, '16:00')),
          card('d', 'Umbrella', 'Go Developer', 'technical', null),
          card('e', 'Hooli', 'Rust Developer', 'final', localAt(-5, '12:00')),
          card('m', 'Sync: міграція білінгу', 'Оля, Марко, я', 'other', localAt(0, '23:50'), { kind: 'meeting' as const, notes: '1. Статус перемикання\n2. Дублікати' }),
        ],
}
type Card = (typeof interviews.interviews)[number]
const later = (ms: number) => new Promise((done) => setTimeout(done, ms))
const editCard = (id: unknown, f: (c: Card) => Partial<Card>) => {
  interviews.interviews = interviews.interviews.map((i) => (i.id === id ? { ...i, ...f(i) } : i))
}
const interviewCommands: Record<string, (args: Record<string, unknown>) => unknown> = {
  generate_questions: async ({ interviewId }) => {
    await later(1500)
    const fresh = sampleQuestions.map((x) => ({ ...x, id: `g${Math.random()}`, pinned: false }))
    editCard(interviewId, (c) => ({ prep: [...c.prep, ...fresh] }))
    return { added: fresh.length, usd: 0.043 }
  },
  redraft_question: async ({ interviewId, questionId }) => {
    await later(800)
    editCard(interviewId, (c) => ({ prep: c.prep.map((x) => (x.id === questionId ? { ...x, answer: 'Інша чернетка.' } : x)) }))
    return interviews.interviews.find((i) => i.id === interviewId)!.prep.find((x) => x.id === questionId)
  },
  add_question: ({ interviewId }) => {
    const fresh = q(`o${Date.now()}`, 'own', '', '')
    editCard(interviewId, (c) => ({ prep: [...c.prep, fresh] }))
    return fresh
  },
  save_question: ({ interviewId, question }) =>
    editCard(interviewId, (c) => ({ prep: c.prep.map((x) => (x.id === (question as Question).id ? (question as Question) : x)) })),
  delete_question: ({ interviewId, questionId }) => editCard(interviewId, (c) => ({ prep: c.prep.filter((x) => x.id !== questionId) })),
  save_sheet: ({ interviewId, sheet }) => editCard(interviewId, () => ({ sheet: sheet as Card['sheet'] })),
  new_interview: ({ kind }) => {
    const fresh = { ...card(`n${Date.now()}`, '', '', 'technical', null), kind: (kind ?? 'interview') as 'interview' | 'meeting' } as Card
    interviews.interviews = [...interviews.interviews, fresh]
    return fresh
  },
  save_interview: ({ interview }) => {
    interviews.interviews = interviews.interviews.map((i) => (i.id === (interview as Card).id ? (interview as Card) : i))
    return null
  },
  delete_interview: ({ id }) => {
    interviews.interviews = interviews.interviews.filter((i) => i.id !== id)
    return null
  },
  duplicate_interview: ({ id }) => {
    const copy = { ...interviews.interviews.find((i) => i.id === id)!, id: `n${Date.now()}`, at: null }
    interviews.interviews = [...interviews.interviews, copy]
    return copy
  },
  set_active_interview: ({ id }) => {
    interviews.active_id = id as string | null
    return null
  },
}

const sessionCard = (id: string, company: string, stage: string, kind = 'interview') => ({ id, kind, company, role: 'Senior Rust Engineer', stage })
const talk = (startedMs: number) =>
  (
    [
      [0, 'them', 'Tell me about a service you owned end to end.'],
      [17, 'me', 'Sure, the billing migration at my last job. Twelve million transactions a month, double writes, zero losses.'],
      [1026, 'them', 'How would you track down a slow query?'],
      [1044, 'me', 'Well, I would look at the logs, and then, probably, the indexes.'],
      [1811, 'them', 'Was there a time you disagreed with your team?'],
      [1829, 'me', 'Not really, everything was fine with us.'],
      [2509, 'them', 'Great. Next is a system design round, we will write by Thursday.'],
    ] as const
  ).map(([s, speaker, text]) => ({ speaker, text, at_ms: startedMs + s * 1000 }))
const debrief = () => ({
  summary: 'Технічна частина сильна, особливо про білінг. Двічі відповідь вийшла надто загальною. Далі system design, напишуть до четверга.',
  weak: [
    { topic: 'technical', question: 'How would you track down a slow query?', line: 2, quote: 'Well, I would look at the logs, and then, probably, the indexes.', issue: 'Немає порядку дій і прикладу', advice: 'Почніть із pg_stat_statements, далі EXPLAIN (ANALYZE, BUFFERS) і аж тоді індекси.', answer: 'I start with pg_stat_statements.', story: '', added: false },
    { topic: 'experience', question: 'Was there a time you disagreed with your team?', line: 4, quote: 'Not really, everything was fine with us.', issue: 'Це питання ставлять майже завжди', advice: 'Підійде «Невдалий реліз кешу».', answer: '', story: 'Невдалий реліз кешу', added: false },
  ],
  strong: ['Міграція білінгу: цифри, ризики й результат за хвилину.'],
  agreed: ['Наступний етап: system design.', 'Відповідь від них до четверга.'],
  lines: 7,
})
const saved = (id: string, startedMs: number, cardInfo: ReturnType<typeof sessionCard> | null, done: boolean) => ({
  id, card: cardInfo, lines: talk(startedMs), answers: [] as unknown[], debrief: done ? debrief() : null as ReturnType<typeof debrief> | null, letter: '',
  meeting: cardInfo?.kind === 'meeting' && done ? { decisions: ['Перемикаємо по 10 % на день з понеділка.', 'Стару чергу тримаємо ще два тижні.'], tasks: [{ who: 'Марко', what: 'дедуплікація за ID повідомлення', due: 'до 23 груд.' }, { who: 'я', what: 'дашборд затримок', due: '' }], open: ['Що робити з подіями під час відкату?'], lines: 6 } : null,
  started_ms: startedMs, ended_ms: startedMs + 2509_000, stats: { my_share: 58, questions: 3, longest_answer_ms: 190_000 }, practice: id === '0',
})
// ?sessions=none shows the empty screen, &history=off the one that explains it.
let sessions = params.get('sessions') === 'none' ? [] : [
  saved('0', now - 3600_000, sessionCard('a', 'Acme', 'technical'), true),
  saved('3', now - 3 * 3600_000, sessionCard('a', 'Acme', 'technical'), !params.has('fresh')),
  saved('2', now - 26 * 3600_000, null, false),
  saved('m1', now - 5 * 3600_000, sessionCard('m', 'Sync: міграція білінгу', 'other', 'meeting'), true),
  saved('1', now - 12 * 86_400_000, sessionCard('gone', 'Globex', 'hr'), true),
]
const summaries = () => sessions.map((s) => ({ id: s.id, started_ms: s.started_ms, ended_ms: s.ended_ms, card: s.card, conclusion: s.debrief?.summary ?? null, practice: s.practice }))
const sessionCommands: Record<string, (args: Record<string, unknown>) => unknown> = {
  debrief_session: async ({ id }) => {
    await later(1200)
    sessions = sessions.map((s) => (s.id === id ? { ...s, debrief: debrief() } : s))
    return 0.07
  },
  delete_session: ({ id }) => void (sessions = sessions.filter((s) => s.id !== id)),
  add_weak_question: ({ id, index }) => {
    sessions = sessions.map((s) => (s.id === id && s.debrief ? { ...s, debrief: { ...s.debrief, weak: s.debrief.weak.map((w, i) => (i === index ? { ...w, added: true } : w)) } } : s))
    return null
  },
}

// A practice answer: the words arrive one by one after "listen".
const spoken = 'Well, first I would check pg_stat_statements to find which query is actually slow. Then, like, EXPLAIN with ANALYZE and BUFFERS on it, and, like, look at the row estimates. In our billing service that showed a missing index on the invoices table.'
let speaking: ReturnType<typeof setInterval> | undefined
let answered = 0
const mark = (ok: boolean, note: string) => ({ ok, note })
const practiceItem = (question: string, topic: string, question_id: string | null = null) => ({ question_id, topic, question })
const practiceCommands: Record<string, (args: Record<string, unknown>) => unknown> = {
  practice_sources: () =>
    params.get('prep') === 'none' ? { weak: [], undrafted: [] } : {
      weak: [practiceItem('How would you track down a slow database query?', 'technical')],
      undrafted: [practiceItem('Чи був випадок, коли ви не погодилися з рішенням команди?', 'experience', 'q3')],
    },
  practice_questions: async () => {
    await later(900)
    return [practiceItem('Tell me about a service you owned end to end.', 'experience'), practiceItem('Why Acme?', 'company')]
  },
  practice_open: () => later(300),
  practice_listen: () => {
    const words = spoken.split(' ')
    const started_ms = Date.now() + 600
    let n = 0
    clearInterval(speaking)
    if (params.has('silent')) return null
    speaking = setInterval(() => {
      if (n++ < words.length && Date.now() > started_ms) emit('practice://heard', { text: words.slice(0, n).join(' '), started_ms, error: null })
    }, 120)
    return null
  },
  practice_cancel: () => clearInterval(speaking),
  practice_close: () => clearInterval(speaking),
  practice_finish: async () => {
    clearInterval(speaking)
    await later(300)
    return { text: spoken, duration_ms: 48_000, length: 'ok', fillers: [{ word: 'like', count: 2 }], many_fillers: true }
  },
  practice_review: async () => {
    await later(1200)
    if (params.has('noreview')) throw 'Немає зв’язку з Anthropic.'
    const strong = answered++ % 2 === 0
    return {
      point: mark(strong, strong ? 'Одразу назвали інструмент.' : 'Суть прозвучала аж наприкінці.'),
      structure: mark(true, 'Три кроки, легко стежити.'),
      specifics: mark(false, 'Немає результату: було стільки-то, стало стільки-то.'),
      strong,
      gist: strong ? 'Порядок дій і справжній випадок' : 'Почали здалеку, суть наприкінці',
      lead: strong ? 'Сильна відповідь: є порядок дій і справжній випадок. Скажіть, наскільки запит пришвидшився.' : 'Почніть із висновку, а тоді розкажіть, як до нього дійшли.',
      better: 'I start with pg_stat_statements to find the worst query, then run EXPLAIN (ANALYZE, BUFFERS) on it. In our billing service that showed a missing index on invoices, and [на скільки пришвидшилося?].',
      usd: 0.012,
    }
  },
  practice_summary: async () => {
    await later(900)
    return 'Технічні відповіді чіткі й короткі. Найбільше допоможуть цифри результату: їх бракувало двічі.'
  },
}

// ?shots=3: screenshots waiting to be sent.
const shot = (id: number) => {
  const c = document.createElement('canvas')
  c.width = 320
  c.height = 200
  const g = c.getContext('2d')!
  g.fillStyle = id % 3 === 0 ? '#16191d' : '#ffffff'
  g.fillRect(0, 0, 320, 200)
  for (let i = 0; i < 9; i++) {
    g.fillStyle = id % 3 === 0 ? ['#7fb7ff', '#9be2b0', '#c9ced6'][i % 3] : '#9aa39c'
    g.fillRect(20, 18 + i * 20, 80 + ((i * 67 + id * 31) % 190), 8)
  }
  return { id, thumbnail: c.toDataURL('image/jpeg'), width: 1568, height: 882 }
}
let nextShot = 1
let shots = Array.from({ length: Number(params.get('shots') ?? 0) }, () => shot(nextShot++))

type MockStory = ReturnType<typeof story>
const storyCommands: Record<string, (args: Record<string, unknown>) => unknown> = {
  new_story: () => {
    const fresh = { id: `s${Date.now()}`, title: '', tags: [], short: '', situation: '', task: '', action: '', result: '' }
    stories = [...stories, fresh]
    return fresh
  },
  save_story: ({ story: s }) => void (stories = stories.map((x) => (x.id === (s as MockStory).id ? (s as MockStory) : x))),
  delete_story: ({ id }) => void (stories = stories.filter((x) => x.id !== id)),
}

const responses: Record<string, unknown> = {
  get_overlay_state: {
    opacity: 1,
    click_through: false,
    capture_protection: params.get('protect') !== 'off',
    text_scale: Number(params.get('scale') ?? 1),
    answer_scale: Number(params.get('ascale') ?? 1),
    layout: { transcript_share: Number(params.get('share') ?? 0.28), answer_only: params.has('folded') },
    camera_line: params.has('camera'),
  },
  get_session_state: params.has('paused')
    ? { listening: false, listened_ms: 754_000, since_ms: null, me: 'off', them: 'off' }
    : { listening: true, listened_ms: 0, since_ms: now - 754_000, me: 'live', them: 'live' },
  get_transcript: params.has('pace') ? [
    { id: 1, speaker: 'them', final_text: 'Розкажіть про випадок, коли ви не погодились із рішенням команди.', interim_text: '', closed: true, at_ms: now - 150000 },
    { id: 2, speaker: 'me', final_text: 'Ну отже, торік ми переводили платежі на Kafka, ну і там була історія.', interim_text: '', closed: true, at_ms: now - 140000 },
    { id: 6, speaker: 'me', final_text: 'Ну і ми зробили прототип, ну, за два дні.', interim_text: 'І потім', closed: false, at_ms: now - 500 },
  ] : [
    { id: 1, speaker: 'them', final_text: 'Добре, наступне питання. Як би ви спроєктували rate limiter для публічного API?', interim_text: '', closed: true, at_ms: now - 21000 },
    { id: 2, speaker: 'me', final_text: 'Почав би з вимог: скільки запитів на клієнта і чи потрібні сплески.', interim_text: '', closed: true, at_ms: now - 9000 },
    { id: 3, speaker: 'them', final_text: '', interim_text: 'А якщо інстансів сервісу кілька…', closed: false, at_ms: now },
  ],
  get_presets: presets,
  get_interviews: interviews,
  take_pending_warnings: [],
  get_screenshot_code: params.has('code'),
  get_theme: params.get('theme') ?? 'system',
  get_language: {
    choice: params.get('lang') ?? 'system',
    resolved: params.get('lang') ?? 'uk',
    available: [
      { code: 'uk', name: 'Українська' },
      { code: 'en', name: 'English' },
      { code: 'no', name: 'Norsk (bokmål)' },
      { code: 'it', name: 'Italiano' },
    ],
  },
  api_key_status: { deepgram: true, anthropic: params.has('key'), google: false },
  'plugin:app|version': '0.1.0',
  get_profile: {
    about: '6 років бекенду: Rust, Go, PostgreSQL. Вів команду з 4 людей.',
    job: '',
    company: '',
    notes: '',
    files: [{ name: 'cv.pdf', kind: 'pdf', content: '' }],
  },
  get_answer_settings: { auto: true, sensitivity: 'questions', manual_window_secs: 60, session_budget_usd: 0, hold_reading: true, key_banner: params.get('keybanner') !== 'off', follow_voice: true, theses: true, pace_hint: true, pace_after_secs: 120, opener: true, ahead: params.has('ahead') },
  get_screenshot_mode: 'monitor',
  get_readiness: {
    provider: 'deepgram',
    deepgram_key: params.get('ready') !== 'no',
    google_key: false,
    anthropic_key: params.has('key'),
    answer_model: params.has('key') ? 'Claude Sonnet 5.5' : null,
    answer_key: params.has('key') ? 'anthropic' : null,
    prep_ready: params.has('key'),
    whisper_model_ready: false,
    listen_ready: params.get('ready') !== 'no',
  },
  get_audio_config: {
    mic_device: null,
    output_device: null,
    drop_echo: true,
    provider: 'deepgram',
    whisper_model: 'large-v3-turbo-q5_0',
    language_me: 'uk',
    language_them: 'auto',
    auto_languages: ['uk', 'en', 'it'],
  },
  list_audio_devices: {
    inputs: [{ id: 'mic1', name: 'Microphone (USB Audio)', is_default: true }],
    outputs: [{ id: 'out1', name: 'Speakers (High Definition Audio)', is_default: true }],
  },
  list_whisper_models: [
    { id: 'large-v3-turbo-q5_0', label: 'Large v3 Turbo', size_bytes: 574041195, downloaded: false },
  ],
  get_hotkeys: {
    toggle_visibility: 'Ctrl+Alt+H', open_main: 'Ctrl+Alt+J', toggle_sheet: 'Ctrl+Alt+Shift+G', text_bigger: '', text_smaller: '', move_left: '', move_right: '', move_up: '', move_down: '', snap_corner: '', scroll_down: 'Ctrl+Alt+PageDown', scroll_up: 'Ctrl+Alt+PageUp', answer_now: 'Ctrl+Alt+Enter', screenshot: 'Ctrl+Alt+Shift+F',
    screenshot_region: 'Ctrl+Alt+Shift+R', stop_generation: 'Ctrl+Alt+Backspace', toggle_click_through: 'Ctrl+Alt+Shift+K',
    opacity_up: params.has('altgr') ? 'Ctrl+Alt+=' : 'Ctrl+Alt+Shift+0', opacity_down: 'Ctrl+Alt+Shift+9', next_preset: 'Ctrl+Alt+Shift+M', prev_preset: '',
    camera_line: 'Ctrl+Alt+Shift+H', toggle_pause: 'Ctrl+Alt+Shift+V', clear_session: 'Ctrl+Alt+Shift+Backspace', prev_answer: 'Ctrl+Alt+Shift+PageUp', next_answer: 'Ctrl+Alt+Shift+PageDown',
  },
  get_app_flags: { show_tray: false, save_history: params.get('history') !== 'off', history_dir: '%APPDATA%\\InterviewHelper\\sessions', autostart: false, open_main_on_start: true, remind_mins: 10 },
  get_session_cost: { usd: 0.0123, requests: 4, input_tokens: 2100, output_tokens: 820, cache_read_tokens: 15400, cache_write_tokens: 3900 },
  check_api_key: { status: params.get('key') === 'bad' ? 'invalid' : 'ok' },
}

const readAloud =
  '>> Kafka замість старої черги | ризик втратити події | прототип за 2 дні | знайшли дублікати | по 10 % на день | −40 % затримки\n\n' +
  'Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу. Ризик був простий: якщо нова схема дасть збій, ми втратимо події, а повернутися буде нікуди.\n\n' +
  'Я запропонував два дні на прототип, щоб обидві черги працювали паралельно на частині трафіку. На прототипі знайшлися дублікати повідомлень, яких ніхто не чекав.\n\n' +
  'Команда погодилась перемикати поступово, по десять відсотків на день. У результаті перейшли без жодної втраченої події, а затримка впала на сорок відсотків.'

const answer =
  '**Token bucket у Redis**, ключ — ID клієнта. Так ліміт спільний для всіх інстансів.\n\n' +
  '- Лічильник і час оновлення в одному ключі; списання атомарне через `Lua`.\n' +
  '- TTL прибирає неактивних клієнтів.\n\n' +
  "```lua\nlocal t = tonumber(redis.call('HGET', KEYS[1], 't'))\nif t < 1 then return 0 end\n" +
  "redis.call('HINCRBYFLOAT', KEYS[1], 't', -1)\n```\n\n" +
  'Для сплесків задайте ємність bucket більшою за швидкість поповнення'

;(window as unknown as Record<string, unknown>).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
  unregisterListener(event: string, id: number) {
    listeners.set(event, (listeners.get(event) ?? []).filter((x) => x !== id))
  },
}
;(window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: 'overlay' }, currentWebview: { windowLabel: 'overlay', label: 'overlay' } },
  transformCallback(cb: Handler) {
    const id = nextId++
    callbacks.set(id, cb)
    return id
  },
  unregisterCallback(id: number) {
    callbacks.delete(id)
  },
  async invoke(cmd: string, args: Record<string, unknown> = {}) {
    if (cmd === 'plugin:event|listen') {
      const event = args.event as string
      listeners.set(event, [...(listeners.get(event) ?? []), args.handler as number])
      return args.handler
    }
    if (cmd === 'plugin:event|unlisten') return null
    if (cmd === 'set_language') {
      const choice = args.choice as string
      const resolved = choice === 'system' ? 'uk' : choice
      emit('language://changed', resolved)
      return { ...(responses.get_language as object), choice, resolved }
    }
    if (cmd in interviewCommands) {
      const out = await interviewCommands[cmd](args)
      emit('interviews://changed', { ...interviews })
      return out
    }
    if (cmd === 'hotkey_clashes') {
      // ?altgr: one binding types a character on an installed layout.
      const map = args.hotkeys as Record<string, string>
      return Object.entries(map)
        .filter(([, accel]) => accel === 'Ctrl+Alt+=')
        .map(([action]) => ({ action, layout: 'Italiano (Italia)', typed: ']', instead: 'Ctrl+Alt+Shift+B' }))
    }
    // ?update=found|latest|error: what "Check for updates" finds.
    if (cmd === 'check_update') {
      await later(700)
      if (params.get('update') === 'error') throw 'Не вдалося перевірити: немає з’єднання з github.com.'
      return params.get('update') === 'found' ? { version: '0.2.0', current: '0.1.0', date_ms: Date.now() - 86_400_000, notes: '- Читання під час розмови: суфлер, тези, лінія камери, темп\n- Банк питань і нагадування\n- Виправлено: падіння на деяких файлах календаря' } : null
    }
    if (cmd === 'install_update') {
      let got = 0
      const total = 9_850_000
      const tick = setInterval(() => {
        got = Math.min(total, got + 900_000)
        emit('update://progress', { downloaded: got, total })
        if (got >= total) clearInterval(tick)
      }, 300)
      return null
    }
    if (cmd === 'read_invite')
      return { summary: 'Interview: Acme — Senior Backend Engineer', company: 'Acme', role: 'Senior Backend Engineer', stage: 'technical', at: '2026-12-22T15:00', minutes: 60, link: 'https://meet.google.com/abc-defg-hij', notes: 'Технічна співбесіда з Олею (Team Lead) і Марком. Будьте готові до live coding.' }
    if (cmd === 'get_bank') return bank
    if (cmd === 'mark_known') {
      bank = bank.map((b) => (b.key === args.key ? { ...b, state: 'known', due: false, level: 4, due_ms: Date.now() + 30 * 86_400_000 } : b))
      emit('bank://changed', null)
      return null
    }
    if (cmd === 'read_backup') return { cards: 5, cards_here: 2, questions: 86, stories: 7, profile: true, styles: 4, settings: true, sessions: 0, parts: { cards: true, me: true, styles: true, history: false } }
    if (cmd === 'export_backup') return 'C:\\Users\\you\\Documents\\Interview Helper\\interview-helper-2026-12-19.ihbackup'
    if (cmd === 'summarise_meeting' || cmd === 'meeting_markdown_of') return cmd === 'summarise_meeting' ? 0.01 : '# Sync'
    if (cmd === 'save_meeting_summary') return 'C:\\Users\\you\\Documents\\meeting.md'
    if (cmd === 'answer_prepared') {
      const items = [['А що, якщо Redis упаде?', 'Тоді пропускаю запити з м’яким лімітом у пам’яті кожного інстансу й піднімаю тривогу.']]
      const [q, a] = items[0]
      emit('answer://start', { id: 9, trigger: 'ask', preset: 'Технічна співбесіда', model: 'заготовка · Claude Haiku 5.5', question: q, prepared: true })
      emit('answer://delta', { id: 9, text: a })
      emit('answer://done', { id: 9, stop_reason: null, stopped: false, usage: {} })
      return null
    }
    if (cmd === 'toggle_camera_line') {
      const o = responses.get_overlay_state as { camera_line: boolean }
      o.camera_line = !o.camera_line
      emit('overlay://state', { ...o })
      return null
    }
    if (cmd === 'count_fillers') return [{ word: 'ну', count: (String(args.text).match(/(^|\s)ну[,\s]/giu) ?? []).length }]
    if (cmd === 'get_pending_screenshots') return shots
    if (cmd === 'take_screenshot') shots = [...shots, shot(nextShot++)]
    if (cmd === 'discard_screenshot') shots = args.id === null ? [] : shots.filter((s) => s.id !== args.id)
    if (cmd === 'send_screenshot') shots = []
    if (['take_screenshot', 'discard_screenshot', 'send_screenshot'].includes(cmd)) {
      emit('screenshot://pending', shots)
      return null
    }
    if (cmd === 'read_presets') {
      if (!String(args.text).includes('presets')) throw 'У цьому файлі немає пресетів Interview Helper.'
      return [
        { name: 'System design, Globex', status: 'new' },
        { name: 'Технічна співбесіда', status: 'same' },
        { name: 'Behavioral (STAR)', status: 'differs' },
      ]
    }
    if (cmd === 'import_presets') return (args.chosen as number[]).length
    if (cmd === 'export_presets') return 'C:\\Users\\me\\Documents\\Interview Helper\\presets-2026-12-15_21-30-00.json'
    if (cmd === 'get_order') return order
    if (cmd === 'set_order') {
      const ids = args.ids as string[]
      order = order.map((g) => {
        if (g.id !== args.group) return g
        const all = [...g.on, ...g.off]
        return { ...g, on: ids.map((id) => all.find((c) => c.id === id)!), off: all.filter((c) => !ids.includes(c.id)) }
      })
      emit('order://changed', order)
      return null
    }
    if (cmd === 'set_effort') {
      const set = (c: ReturnType<typeof orderCard>) => (c.id === args.id ? { ...c, effort: args.effort as string } : c)
      order = order.map((g) => (g.id === args.group ? { ...g, on: g.on.map(set), off: g.off.map(set) } : g))
      emit('order://changed', order)
      return null
    }
    if (cmd === 'get_stories') return stories
    if (cmd === 'list_sessions') return summaries()
    if (cmd === 'get_session') return structuredClone(sessions.find((s) => s.id === args.id))
    if (cmd === 'search_sessions') {
      const q = String(args.query).toLowerCase()
      return sessions.flatMap((s) => {
        const found = s.lines.filter((l) => l.text.toLowerCase().includes(q))
        return found.length ? [{ id: s.id, count: found.length, snippet: found[0].text }] : []
      })
    }
    if (cmd === 'write_letter') {
      await later(900)
      return 'Hi,\n\nThank you for the conversation today.\n\nBest regards,'
    }
    if (cmd === 'next_stage_card') return interviewCommands.duplicate_interview({ id: args.interviewId })
    if (cmd in sessionCommands) {
      const out = await sessionCommands[cmd](args)
      emit('sessions://changed', null)
      return out
    }
    if (cmd in practiceCommands) return practiceCommands[cmd](args)
    if (cmd in storyCommands) {
      const out = storyCommands[cmd](args)
      emit('stories://changed', stories)
      return out
    }
    if (cmd === 'complete_story') {
      await later(1000)
      const { id: _, tags: __, ...text } = args.story as MockStory
      return { ...text, short: text.short || 'Одне речення про історію.', missing: ['Скільки часу це зайняло?'] }
    }
    if (cmd === 'quit_app') return args.how ? null : { listening: !params.has('paused'), unsaved: true }
    if (cmd === 'clear_transcript') {
      emit('transcript://cleared', true)
      return null
    }
    if (cmd === 'restore_conversation') {
      emit('transcript://restored', responses.get_transcript)
      return null
    }
    if (cmd === 'set_theme') {
      emit('theme://changed', args.mode)
      return null
    }
    return cmd in responses ? responses[cmd] : null
  },
}

const DAY = 86_400_000
let bank = [
  { key: 'k1', question: 'Розкажіть про конфлікт у команді', topic: 'experience', card_id: 'a', card: 'Acme', best: 'Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу…', best_is_mine: true, attempts: [{ at_ms: now - 4 * DAY, strong: false, gist: 'бракує результату в цифрах', source: 'call' }, { at_ms: now - DAY, strong: true, gist: 'STAR повний', source: 'practice' }], level: 0, due_ms: now - 1000, state: 'learning', due: true },
  { key: 'k2', question: 'Чим Kafka відрізняється від RabbitMQ?', topic: 'technical', card_id: 'a', card: 'Acme', best: 'Kafka — журнал подій, RabbitMQ — черга повідомлень…', best_is_mine: false, attempts: [{ at_ms: now - 2 * DAY, strong: false, gist: 'плутав гарантії доставки', source: 'practice' }], level: 0, due_ms: now - 1000, state: 'weak', due: true },
  { key: 'k3', question: 'Ваша найбільша помилка', topic: 'experience', card_id: 'b', card: 'Globex', best: 'Колись я викотив міграцію без плану відкату…', best_is_mine: true, attempts: [{ at_ms: now - 10 * DAY, strong: true, gist: 'чесно й з висновком', source: 'practice' }], level: 4, due_ms: now + 9 * DAY, state: 'known', due: false },
  { key: 'k4', question: 'Чому ви йдете з поточної роботи?', topic: 'company', card_id: 'b', card: 'Globex', best: 'Чернетка: шукаю більше відповідальності за архітектуру.', best_is_mine: false, attempts: [], level: 0, due_ms: null, state: 'new', due: false },
]

// For trying events by hand from the console: __emit('answer://start', {...}).
;(window as unknown as Record<string, unknown>).__emit = emit

// Stream a sample answer once the UI has subscribed.
setTimeout(() => {
  emit('answer://start', { id: 1, trigger: 'auto', preset: 'Технічна співбесіда', model: 'Claude Sonnet 5.5', question: null, prepared: false })
  // ?opener: a fast model's first sentence came before the answer.
  if (params.has('opener')) emit('answer://opener', { id: 1, model: 'Claude Haiku 5.5', text: 'Я б почав із token bucket у Redis, бо він дає і рівний ліміт, і запас на сплески.' })
  if (params.has('source')) emit('answer://source', { id: 1, title: 'Міграція білінгу' })
  emit('answer://delta', { id: 1, text: params.has("reading") ? readAloud : answer })
  // ?reading: the user has read out the start of it.
  if (params.has('reading'))
    setTimeout(
      () =>
        emit('transcript://update', {
          id: 7,
          speaker: 'me',
          final_text: 'Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу. Ризик був простий: якщо нова схема дасть збій, ми втратимо події, а',
          interim_text: 'повернутися буде нікуди. Я запропонував',
          closed: false,
          at_ms: Date.now(),
        }),
      50,
    )
  if (!params.has('answers')) emit('answer://done', { id: 1, stop_reason: 'end_turn', stopped: false, usage: {} })
  // ?ahead: answers to likely follow-ups are ready.
  if (params.has('ahead'))
    emit('answer://ahead', {
      id: 1,
      items: [
        { question: 'А що, якщо Redis упаде?', answer: 'Тоді пропускаю запити з м’яким лімітом у пам’яті кожного інстансу й піднімаю тривогу.' },
        { question: 'Як рахувати ліміти для різних тарифів?', answer: 'Ємність і швидкість bucket беру з тарифу клієнта, кешую на хвилину.' },
        { question: 'Чому не sliding window?', answer: 'Він точніший на межах вікон, але дорожчий у пам’яті.' },
      ],
    })
  // ?switched: another model rewrote the answer.
  if (params.has('switched')) {
    emit('answer://start', { id: 3, trigger: 'auto', preset: 'Технічна співбесіда', model: 'Gemini 4 Hydrogen', question: null })
    emit('answer://delta', { id: 3, text: 'Спершу я б' })
    emit('answer://switched', { id: 3, model: 'Claude Sonnet 5.5', note: 'Переписано іншою моделлю: Claude Sonnet 5.5. Gemini 4 Hydrogen: скінчився ліміт.' })
    emit('answer://delta', { id: 3, text: '**Спершу статистика.** Беру `pg_stat_statements` і дивлюся найдорожчі запити.' })
    emit('answer://done', { id: 3, stop_reason: 'end_turn', stopped: false, usage: {} })
  }
  // ?held: a new auto answer while the first is being read.
  if (params.has('held')) {
    emit('answer://start', { id: 4, trigger: 'auto', preset: 'Технічна співбесіда', model: 'Claude Sonnet 5.5', question: 'А якщо інстансів сервісу кілька?' })
    emit('answer://delta', { id: 4, text: '**Один лічильник на всіх.** Тримаю його в Redis.' })
    emit('answer://done', { id: 4, stop_reason: 'end_turn', stopped: false, usage: {} })
  }
  // ?reminder: a card's time is near.
  if (params.has('reminder')) emit('reminder://due', { id: 'a', title: 'Acme, Технічна', time: '15:00', link: 'https://meet.google.com/abc-defg-hij', minutes: 10 })
  if (params.has('pending')) emit('answer://pending', { question: 'А якщо інстансів сервісу кілька?' })
  if (params.has('warn')) {
    emit('overlay://warning', { message: 'Немає ключа Anthropic. Додайте його в меню ⚙ → Ключі API.', action: 'setup' })
    emit('overlay://warning', { message: 'Немає ключа Anthropic. Додайте його в меню ⚙ → Ключі API.', action: 'setup' })
  }
  if (params.has('answers')) {
    emit('answer://done', { id: 1, stop_reason: 'end_turn', stopped: false, usage: {} })
    emit('answer://start', { id: 2, trigger: 'manual', preset: 'Технічна співбесіда', model: 'Claude Sonnet 5.5', question: null })
    emit('answer://delta', { id: 2, text: '**Друга відповідь.** Шардування за ключем клієнта: один Redis на шард.' })
  }
  setInterval(() => {
    emit('audio://level', { speaker: 'me', level: 0.2 + Math.random() * 0.2 })
    emit('audio://level', { speaker: 'them', level: 0.5 + Math.random() * 0.3 })
  }, 300)
}, 400)
