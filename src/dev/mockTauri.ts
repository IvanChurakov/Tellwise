// Dev-only: lets the UI run in a plain browser (http://localhost:1420/?mock&theme=light) with
// sample data, for design work without the native app. Never bundled into release builds:
// main.ts imports it only under import.meta.env.DEV and when Tauri is absent.

type Handler = (msg: { event: string; id: number; payload: unknown }) => void

const params = new URLSearchParams(window.location.search)
// ?lang=en: English sample data too (for screenshots), not only the interface.
const EN = params.get('lang') === 'en'
const L = (uk: string, en: string) => (EN ? en : uk)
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
    { id: 'tech', name: L('Технічна співбесіда', 'Technical interview'), model: '', use_profile: true },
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
  q('q1', 'technical', L('Як гарантувати, що платіж не спишеться двічі?', 'How do you make sure a payment is never charged twice?'), L('Ключ ідемпотентності від клієнта й унікальний індекс у PostgreSQL. У моєму білінгу було 12 млн транзакцій на місяць і жодного подвійного списання.', 'An idempotency key from the client and a unique index in PostgreSQL. My billing service handled 12M transactions a month without a single double charge.'), { pinned: true, story_id: 's1' }),
  q('q2', 'technical', L('Коли Arc<Mutex<T>> стає вузьким місцем?', 'When does Arc<Mutex<T>> become a bottleneck?'), L('Коли під замком довга робота або багато читачів. Далі RwLock, шардування або канал.', 'When long work happens under the lock or there are many readers. Then RwLock, sharding or a channel.')),
  q('q3', 'experience', L('Чи був випадок, коли ви не погодилися з рішенням команди?', 'Was there a time you disagreed with your team’s decision?'), '', { needs_story: true }),
  q('q4', 'company', L('Чому Acme?', 'Why Acme?'), L('Вакансія про власність сервісу й API платежів: саме це робив останні три роки.', 'The role is about owning a payments API, which is exactly what I have done for the last three years.')),
]
const story = (id: string, title: string, tags: string[], short: string) => ({
  id, title, tags, short,
  situation: L('Старий білінг падав на піках.', 'The old billing system went down at peak load.'), task: L('Перенести без зупинки продажів.', 'Move it without stopping sales.'),
  action: L('Подвійний запис через outbox-таблицю, звірка щогодини.', 'Dual writes through an outbox table, reconciled every hour.'), result: L('Нуль втрачених транзакцій.', 'Zero lost transactions.'),
})
// ?stories=none shows the empty bank.
let stories = params.get('stories') === 'none' ? [] : [
  story('s1', L('Міграція білінгу', 'Billing migration'), [L('лідерство', 'leadership'), L('складна задача', 'hard problem')], L('12 млн транзакцій на місяць, подвійний запис, відкат за 1 хв.', '12M transactions a month, dual writes, rollback in 1 minute.')),
  story('s2', L('Невдалий реліз кешу', 'A cache release that failed'), [L('провал', 'failure')], L('Кеш для всіх одразу, відкат за 10 хв, тепер лише поступово.', 'Cache for everyone at once, rolled back in 10 minutes, now always gradual.')),
  story('s3', L('Онбординг двох джунів', 'Onboarding two juniors'), [L('команда', 'team')], ''),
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
            job: L('Rust, PostgreSQL, 5+ років. Високонавантажений API платежів.', 'Rust, PostgreSQL, 5+ years. High-load payments API.'),
            notes: L('Говорити про міграцію білінгу.', 'Talk about the billing migration.'),
            prep: params.get('prep') === 'none' ? [] : sampleQuestions,
            sheet: { facts: L('12 млн транзакцій на місяць\nвідкат за 1 хв, втрат 0', '12M transactions a month\nrollback in 1 min, zero lost'), stories: ['s1', 's2'] },
            questions: L('Як у вас влаштовані чергування?\nЩо вважатимете успіхом за перші 3 місяці?', 'How does on-call work in your team?\nWhat would success look like after 3 months?'),
          }),
          card('b', 'Globex', 'Backend Lead', 'hr', localAt(1, '11:30'), { preset_id: 'star', language_them: 'uk' }),
          card('c', 'Initech', 'Platform Engineer', 'system_design', localAt(3, '16:00')),
          card('d', 'Umbrella', 'Go Developer', 'technical', null),
          card('e', 'Hooli', 'Rust Developer', 'final', localAt(-5, '12:00')),
          card('m', L('Sync: міграція білінгу', 'Sync: billing migration'), L('Оля, Марко, я', 'Olga, Marco, me'), 'other', localAt(0, '23:50'), { kind: 'meeting' as const, notes: L('1. Статус перемикання\n2. Дублікати', '1. Switch-over status\n2. Duplicates') }),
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
    editCard(interviewId, (c) => ({ prep: c.prep.map((x) => (x.id === questionId ? { ...x, answer: L('Інша чернетка.', 'Another draft.') } : x)) }))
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
  summary: L('Технічна частина сильна, особливо про білінг. Двічі відповідь вийшла надто загальною. Далі system design, напишуть до четверга.', 'Strong technical part, especially on billing. Twice the answer was too general. Next: system design, they will reply by Thursday.'),
  weak: [
    { topic: 'technical', question: 'How would you track down a slow query?', line: 2, quote: 'Well, I would look at the logs, and then, probably, the indexes.', issue: L('Немає порядку дій і прикладу', 'No steps and no example'), advice: L('Почніть із pg_stat_statements, далі EXPLAIN (ANALYZE, BUFFERS) і аж тоді індекси.', 'Start with pg_stat_statements, then EXPLAIN (ANALYZE, BUFFERS), and only then indexes.'), answer: 'I start with pg_stat_statements.', story: '', added: false },
    { topic: 'experience', question: 'Was there a time you disagreed with your team?', line: 4, quote: 'Not really, everything was fine with us.', issue: L('Це питання ставлять майже завжди', 'This question comes up almost every time'), advice: L('Підійде «Невдалий реліз кешу».', '“A cache release that failed” fits.'), answer: '', story: L('Невдалий реліз кешу', 'A cache release that failed'), added: false },
  ],
  strong: [L('Міграція білінгу: цифри, ризики й результат за хвилину.', 'Billing migration: numbers, risks and result in a minute.')],
  agreed: [L('Наступний етап: system design.', 'Next stage: system design.'), L('Відповідь від них до четверга.', 'They reply by Thursday.')],
  lines: 7,
})
const saved = (id: string, startedMs: number, cardInfo: ReturnType<typeof sessionCard> | null, done: boolean) => ({
  id, card: cardInfo, lines: talk(startedMs), answers: [] as unknown[], debrief: done ? debrief() : null as ReturnType<typeof debrief> | null, letter: '',
  meeting: cardInfo?.kind === 'meeting' && done ? { decisions: [L('Перемикаємо по 10 % на день з понеділка.', 'Switch 10% a day from Monday.'), L('Стару чергу тримаємо ще два тижні.', 'Keep the old queue for two more weeks.')], tasks: [{ who: L('Марко', 'Marco'), what: L('дедуплікація за ID повідомлення', 'deduplicate by message ID'), due: L('до 23 груд.', 'by Dec 23') }, { who: L('я', 'me'), what: L('дашборд затримок', 'latency dashboard'), due: '' }], open: [L('Що робити з подіями під час відкату?', 'What happens to events during a rollback?')], lines: 6 } : null,
  started_ms: startedMs, ended_ms: startedMs + 2509_000, stats: { my_share: 58, questions: 3, longest_answer_ms: 190_000 }, practice: id === '0',
})
// ?sessions=none shows the empty screen, &history=off the one that explains it.
let sessions = params.get('sessions') === 'none' ? [] : [
  saved('0', now - 3600_000, sessionCard('a', 'Acme', 'technical'), true),
  saved('3', now - 3 * 3600_000, sessionCard('a', 'Acme', 'technical'), !params.has('fresh')),
  saved('2', now - 26 * 3600_000, null, false),
  saved('m1', now - 5 * 3600_000, sessionCard('m', L('Sync: міграція білінгу', 'Sync: billing migration'), 'other', 'meeting'), true),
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
      undrafted: [practiceItem(L('Чи був випадок, коли ви не погодилися з рішенням команди?', 'Was there a time you disagreed with your team’s decision?'), 'experience', 'q3')],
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
    if (params.has('noreview')) throw L('Немає зв’язку з Anthropic.', 'No connection to Anthropic.')
    const strong = answered++ % 2 === 0
    return {
      point: mark(strong, strong ? L('Одразу назвали інструмент.', 'Named the tool right away.') : L('Суть прозвучала аж наприкінці.', 'The point came only at the end.')),
      structure: mark(true, L('Три кроки, легко стежити.', 'Three steps, easy to follow.')),
      specifics: mark(false, L('Немає результату: було стільки-то, стало стільки-то.', 'No result: it was this, it became that.')),
      strong,
      gist: strong ? L('Порядок дій і справжній випадок', 'Steps and a real case') : L('Почали здалеку, суть наприкінці', 'Started far away, point at the end'),
      lead: strong ? L('Сильна відповідь: є порядок дій і справжній випадок. Скажіть, наскільки запит пришвидшився.', 'Strong answer: clear steps and a real case. Say how much faster the query got.') : L('Почніть із висновку, а тоді розкажіть, як до нього дійшли.', 'Start with the conclusion, then tell how you got there.'),
      better: L('I start with pg_stat_statements to find the worst query, then run EXPLAIN (ANALYZE, BUFFERS) on it. In our billing service that showed a missing index on invoices, and [на скільки пришвидшилося?].', 'I start with pg_stat_statements to find the worst query, then run EXPLAIN (ANALYZE, BUFFERS) on it. In our billing service that showed a missing index on invoices, and [how much faster?].'),
      usd: 0.012,
    }
  },
  practice_summary: async () => {
    await later(900)
    return L('Технічні відповіді чіткі й короткі. Найбільше допоможуть цифри результату: їх бракувало двічі.', 'Technical answers are clear and short. Result numbers would help most: they were missing twice.')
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
    { id: 1, speaker: 'them', final_text: L('Розкажіть про випадок, коли ви не погодились із рішенням команди.', 'Tell me about a time you disagreed with your team’s decision.'), interim_text: '', closed: true, at_ms: now - 150000 },
    { id: 2, speaker: 'me', final_text: L('Ну отже, торік ми переводили платежі на Kafka, ну і там була історія.', 'So, well, last year we were moving payments to Kafka, and, well, there was a story.'), interim_text: '', closed: true, at_ms: now - 140000 },
    { id: 6, speaker: 'me', final_text: L('Ну і ми зробили прототип, ну, за два дні.', 'And we built a prototype in, like, two days.'), interim_text: L('І потім', 'And then'), closed: false, at_ms: now - 500 },
  ] : [
    { id: 1, speaker: 'them', final_text: L('Добре, наступне питання. Як би ви спроєктували rate limiter для публічного API?', 'Okay, next question. How would you design a rate limiter for a public API?'), interim_text: '', closed: true, at_ms: now - 21000 },
    { id: 2, speaker: 'me', final_text: L('Почав би з вимог: скільки запитів на клієнта і чи потрібні сплески.', 'I’d start with the requirements: requests per client and whether bursts are allowed.'), interim_text: '', closed: true, at_ms: now - 9000 },
    // ?demo: the question is still being spoken; the timeline below finishes it.
    { id: 3, speaker: 'them', final_text: '', interim_text: params.has('demo') ? L('А якщо', 'And if') : L('А якщо інстансів сервісу кілька…', 'And if there are several service instances…'), closed: false, at_ms: now },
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
  'plugin:app|version': '0.2.1',
  get_profile: {
    about: L('6 років бекенду: Rust, Go, PostgreSQL. Вів команду з 4 людей.', '6 years of backend: Rust, Go, PostgreSQL. Led a team of 4.'),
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
  get_app_flags: { show_tray: false, save_history: params.get('history') !== 'off', history_dir: '%APPDATA%\\Tellwise\\sessions', autostart: false, open_main_on_start: true, remind_mins: 10 },
  get_session_cost: { usd: 0.0123, requests: 4, input_tokens: 2100, output_tokens: 820, cache_read_tokens: 15400, cache_write_tokens: 3900 },
  check_api_key: { status: params.get('key') === 'bad' ? 'invalid' : 'ok' },
}

const readAloud =
  L('>> Kafka замість старої черги | ризик втратити події | прототип за 2 дні | знайшли дублікати | по 10 % на день | −40 % затримки\n\n', '>> Kafka instead of the old queue | risk of losing events | 2-day prototype | found duplicates | 10% a day | −40% latency\n\n') +
  L('Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу. Ризик був простий: якщо нова схема дасть збій, ми втратимо події, а повернутися буде нікуди.\n\n', 'Last year we moved payments to Kafka, and I disagreed with the plan to switch the old queue off at once. The risk was simple: if the new setup failed, we would lose events with nothing to fall back to.\n\n') +
  L('Я запропонував два дні на прототип, щоб обидві черги працювали паралельно на частині трафіку. На прототипі знайшлися дублікати повідомлень, яких ніхто не чекав.\n\n', 'I proposed two days for a prototype, with both queues running side by side on part of the traffic. The prototype surfaced duplicate messages nobody expected.\n\n') +
  L('Команда погодилась перемикати поступово, по десять відсотків на день. У результаті перейшли без жодної втраченої події, а затримка впала на сорок відсотків.', 'The team agreed to switch gradually, ten percent a day. We moved over without losing a single event, and latency dropped by forty percent.')

const answer =
  L('**Token bucket у Redis**, ключ — ID клієнта. Так ліміт спільний для всіх інстансів.\n\n', '**Token bucket in Redis**, keyed by client ID. That way the limit is shared by all instances.\n\n') +
  L('- Лічильник і час оновлення в одному ключі; списання атомарне через `Lua`.\n', '- Counter and refill time in one key; the spend is atomic through `Lua`.\n') +
  L('- TTL прибирає неактивних клієнтів.\n\n', '- A TTL clears inactive clients.\n\n') +
  "```lua\nlocal t = tonumber(redis.call('HGET', KEYS[1], 't'))\nif t < 1 then return 0 end\n" +
  "redis.call('HINCRBYFLOAT', KEYS[1], 't', -1)\n```\n\n" +
  L('Для сплесків задайте ємність bucket більшою за швидкість поповнення', 'For bursts, set the bucket capacity higher than the refill rate')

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
      if (params.get('update') === 'error') throw L('Не вдалося перевірити: немає з’єднання з github.com.', 'Couldn’t check: no connection to github.com.')
      return params.get('update') === 'found' ? { version: '0.3.0', current: '0.2.0', date_ms: Date.now() - 86_400_000, notes: L('- Читання під час розмови: суфлер, тези, лінія камери, темп\n- Банк питань і нагадування\n- Виправлено: падіння на деяких файлах календаря', '- Reading during calls: prompter, key points, camera line, pace\n- Question bank and reminders\n- Fixed: a crash on some calendar files') } : null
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
      return { summary: 'Interview: Acme — Senior Backend Engineer', company: 'Acme', role: 'Senior Backend Engineer', stage: 'technical', at: '2026-12-22T15:00', minutes: 60, link: 'https://meet.google.com/abc-defg-hij', notes: L('Технічна співбесіда з Олею (Team Lead) і Марком. Будьте готові до live coding.', 'Technical interview with Olga (Team Lead) and Marco. Be ready for live coding.') }
    if (cmd === 'get_bank') return bank
    if (cmd === 'mark_known') {
      bank = bank.map((b) => (b.key === args.key ? { ...b, state: 'known', due: false, level: 4, due_ms: Date.now() + 30 * 86_400_000 } : b))
      emit('bank://changed', null)
      return null
    }
    if (cmd === 'read_backup') return { cards: 5, cards_here: 2, questions: 86, stories: 7, profile: true, styles: 4, settings: true, sessions: 0, parts: { cards: true, me: true, styles: true, history: false } }
    // ?ended: a call has just ended; ?reminder: a card is due (Home).
    if (cmd === 'get_call') return params.has('call')
    if (cmd === 'get_last_call')
      return params.has('ended') ? { card: { id: 'a', kind: 'interview', company: 'Acme', role: 'Senior Rust Engineer', stage: 'technical' }, started_ms: now - 34 * 60_000, ended_ms: now, lines: 52, usd: 0.31 } : null
    if (cmd === 'take_reminder')
      return params.has('reminder') ? { id: 'a', title: L('Acme, Технічна', 'Acme, Technical'), time: '15:00', link: 'https://meet.google.com/abc-defg-hij', minutes: 10 } : null
    if (cmd === 'export_current_session') return 'C:\\Users\\you\\Documents\\Tellwise\\2026-12-20_14-02.md'
    if (['finish_call', 'return_to_call', 'dismiss_last_call', 'discard_last_call', 'open_call_link', 'start_interview'].includes(cmd)) return null
    if (cmd === 'export_backup') return 'C:\\Users\\you\\Documents\\Tellwise\\tellwise-2026-12-19.twbackup'
    if (cmd === 'summarise_meeting' || cmd === 'meeting_markdown_of') return cmd === 'summarise_meeting' ? 0.01 : '# Sync'
    if (cmd === 'save_meeting_summary') return 'C:\\Users\\you\\Documents\\meeting.md'
    if (cmd === 'answer_prepared') {
      const items = [[L('А що, якщо Redis упаде?', 'What if Redis goes down?'), L('Тоді пропускаю запити з м’яким лімітом у пам’яті кожного інстансу й піднімаю тривогу.', 'Then I let requests through with a soft in-memory limit on each instance and raise an alert.')]]
      const [q, a] = items[0]
      emit('answer://start', { id: 9, trigger: 'ask', preset: L('Технічна співбесіда', 'Technical interview'), model: L('заготовка · Claude Haiku 5.5', 'prepared · Claude Haiku 5.5'), question: q, prepared: true })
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
    if (cmd === 'count_fillers') return [{ word: L('ну', 'like'), count: (String(args.text).match(/(^|\s)ну[,\s]/giu) ?? []).length }]
    if (cmd === 'get_pending_screenshots') return shots
    if (cmd === 'take_screenshot') shots = [...shots, shot(nextShot++)]
    if (cmd === 'discard_screenshot') shots = args.id === null ? [] : shots.filter((s) => s.id !== args.id)
    if (cmd === 'send_screenshot') shots = []
    if (['take_screenshot', 'discard_screenshot', 'send_screenshot'].includes(cmd)) {
      emit('screenshot://pending', shots)
      return null
    }
    if (cmd === 'read_presets') {
      if (!String(args.text).includes('presets')) throw L('У цьому файлі немає пресетів Tellwise.', 'This file holds no Tellwise answer styles.')
      return [
        { name: 'System design, Globex', status: 'new' },
        { name: L('Технічна співбесіда', 'Technical interview'), status: 'same' },
        { name: 'Behavioral (STAR)', status: 'differs' },
      ]
    }
    if (cmd === 'import_presets') return (args.chosen as number[]).length
    if (cmd === 'export_presets') return 'C:\\Users\\me\\Documents\\Tellwise\\presets-2026-12-15_21-30-00.json'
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
      return { ...text, short: text.short || L('Одне речення про історію.', 'One sentence about the story.'), missing: [L('Скільки часу це зайняло?', 'How long did it take?')] }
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
  { key: 'k1', question: L('Розкажіть про конфлікт у команді', 'Tell me about a conflict in your team'), topic: 'experience', card_id: 'a', card: 'Acme', best: L('Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу…', 'Last year we moved payments to Kafka, and I disagreed with the plan to switch the old queue off at once…'), best_is_mine: true, attempts: [{ at_ms: now - 4 * DAY, strong: false, gist: L('бракує результату в цифрах', 'result numbers missing'), source: 'call' }, { at_ms: now - DAY, strong: true, gist: L('STAR повний', 'full STAR'), source: 'practice' }], level: 0, due_ms: now - 1000, state: 'learning', due: true },
  { key: 'k2', question: L('Чим Kafka відрізняється від RabbitMQ?', 'How is Kafka different from RabbitMQ?'), topic: 'technical', card_id: 'a', card: 'Acme', best: L('Kafka — журнал подій, RabbitMQ — черга повідомлень…', 'Kafka is an event log, RabbitMQ is a message queue…'), best_is_mine: false, attempts: [{ at_ms: now - 2 * DAY, strong: false, gist: L('плутав гарантії доставки', 'mixed up delivery guarantees'), source: 'practice' }], level: 0, due_ms: now - 1000, state: 'weak', due: true },
  { key: 'k3', question: L('Ваша найбільша помилка', 'Your biggest mistake'), topic: 'experience', card_id: 'b', card: 'Globex', best: L('Колись я викотив міграцію без плану відкату…', 'Once I shipped a migration without a rollback plan…'), best_is_mine: true, attempts: [{ at_ms: now - 10 * DAY, strong: true, gist: L('чесно й з висновком', 'honest, with a lesson'), source: 'practice' }], level: 4, due_ms: now + 9 * DAY, state: 'known', due: false },
  { key: 'k4', question: L('Чому ви йдете з поточної роботи?', 'Why are you leaving your current job?'), topic: 'company', card_id: 'b', card: 'Globex', best: L('Чернетка: шукаю більше відповідальності за архітектуру.', 'Draft: looking for more ownership of the architecture.'), best_is_mine: false, attempts: [], level: 0, due_ms: null, state: 'new', due: false },
]

// For trying events by hand from the console: __emit('answer://start', {...}).
;(window as unknown as Record<string, unknown>).__emit = emit

// ?demo (for the README animation): the other side finishes the question, a first sentence
// arrives, then the answer streams in word by word.
function playDemo() {
  const q = L('А якщо інстансів сервісу кілька?', 'And if there are several service instances?')
  const words = q.split(' ')
  const line = (text: string, closed: boolean) =>
    emit('transcript://update', { id: 3, speaker: 'them', final_text: closed ? text : '', interim_text: closed ? '' : text, closed, at_ms: Date.now() })
  let t = 300
  for (let i = 2; i <= words.length; i++) {
    const text = words.slice(0, i).join(' ')
    setTimeout(() => line(i === words.length ? text : `${text}…`, i === words.length), t)
    t += 260
  }
  t += 300
  const start = t
  setTimeout(() => emit('answer://start', { id: 1, trigger: 'auto', preset: L('Технічна співбесіда', 'Technical interview'), model: 'Claude Sonnet 5.5', question: q, prepared: false }), start)
  setTimeout(() => emit('answer://opener', { id: 1, model: 'Claude Haiku 5.5', text: L('Один лічильник на всіх: тримаю його в Redis, тож ліміт спільний для кожного інстансу.', 'One counter for all: I keep it in Redis, so the limit is shared by every instance.') }), start + 700)
  const chunks = answer.match(/\S+\s*/g) ?? []
  t = start + 1500
  for (const c of chunks) {
    setTimeout(() => emit('answer://delta', { id: 1, text: c }), t)
    t += 45
  }
  setTimeout(() => emit('answer://done', { id: 1, stop_reason: 'end_turn', stopped: false, usage: {} }), t + 100)
  setInterval(() => {
    emit('audio://level', { speaker: 'me', level: 0.05 + Math.random() * 0.1 })
    emit('audio://level', { speaker: 'them', level: 0.4 + Math.random() * 0.4 })
  }, 200)
}

// Stream a sample answer once the UI has subscribed.
if (params.has('demo')) setTimeout(playDemo, 400)
else setTimeout(() => {
  emit('answer://start', { id: 1, trigger: 'auto', preset: L('Технічна співбесіда', 'Technical interview'), model: 'Claude Sonnet 5.5', question: null, prepared: false })
  // ?opener: a fast model's first sentence came before the answer.
  if (params.has('opener')) emit('answer://opener', { id: 1, model: 'Claude Haiku 5.5', text: L('Я б почав із token bucket у Redis, бо він дає і рівний ліміт, і запас на сплески.', 'I’d start with a token bucket in Redis: it gives an even limit and room for bursts.') })
  if (params.has('source')) emit('answer://source', { id: 1, title: L('Міграція білінгу', 'Billing migration') })
  emit('answer://delta', { id: 1, text: params.has("reading") ? readAloud : answer })
  // ?reading: the user has read out the start of it.
  if (params.has('reading'))
    setTimeout(
      () =>
        emit('transcript://update', {
          id: 7,
          speaker: 'me',
          final_text: L('Торік ми переводили платежі на Kafka, і я не погодився з планом вимкнути стару чергу одразу. Ризик був простий: якщо нова схема дасть збій, ми втратимо події, а', 'Last year we moved payments to Kafka, and I disagreed with the plan to switch the old queue off at once. The risk was simple: if the new setup failed, we would lose events, and'),
          interim_text: L('повернутися буде нікуди. Я запропонував', 'there would be nothing to fall back to. I proposed'),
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
        { question: L('А що, якщо Redis упаде?', 'What if Redis goes down?'), answer: L('Тоді пропускаю запити з м’яким лімітом у пам’яті кожного інстансу й піднімаю тривогу.', 'Then I let requests through with a soft in-memory limit on each instance and raise an alert.') },
        { question: L('Як рахувати ліміти для різних тарифів?', 'How would you set limits for different plans?'), answer: L('Ємність і швидкість bucket беру з тарифу клієнта, кешую на хвилину.', 'I take bucket capacity and rate from the client’s plan and cache them for a minute.') },
        { question: L('Чому не sliding window?', 'Why not a sliding window?'), answer: L('Він точніший на межах вікон, але дорожчий у пам’яті.', 'It is more precise at window edges but costs more memory.') },
      ],
    })
  // ?switched: another model rewrote the answer.
  if (params.has('switched')) {
    emit('answer://start', { id: 3, trigger: 'auto', preset: L('Технічна співбесіда', 'Technical interview'), model: 'Gemini 4 Hydrogen', question: null })
    emit('answer://delta', { id: 3, text: L('Спершу я б', 'First I would') })
    emit('answer://switched', { id: 3, model: 'Claude Sonnet 5.5', note: L('Переписано іншою моделлю: Claude Sonnet 5.5. Gemini 4 Hydrogen: скінчився ліміт.', 'Rewritten by another model: Claude Sonnet 5.5. Gemini 4 Hydrogen: out of quota.') })
    emit('answer://delta', { id: 3, text: L('**Спершу статистика.** Беру `pg_stat_statements` і дивлюся найдорожчі запити.', '**Statistics first.** I take `pg_stat_statements` and look at the most expensive queries.') })
    emit('answer://done', { id: 3, stop_reason: 'end_turn', stopped: false, usage: {} })
  }
  // ?held: a new auto answer while the first is being read.
  if (params.has('held')) {
    emit('answer://start', { id: 4, trigger: 'auto', preset: L('Технічна співбесіда', 'Technical interview'), model: 'Claude Sonnet 5.5', question: L('А якщо інстансів сервісу кілька?', 'And if there are several service instances?') })
    emit('answer://delta', { id: 4, text: L('**Один лічильник на всіх.** Тримаю його в Redis.', '**One counter for all.** I keep it in Redis.') })
    emit('answer://done', { id: 4, stop_reason: 'end_turn', stopped: false, usage: {} })
  }
  // ?reminder: a card's time is near.
  if (params.has('reminder')) emit('reminder://due', { id: 'a', title: L('Acme, Технічна', 'Acme, Technical'), time: '15:00', link: 'https://meet.google.com/abc-defg-hij', minutes: 10 })
  if (params.has('pending')) emit('answer://pending', { question: L('А якщо інстансів сервісу кілька?', 'And if there are several service instances?') })
  if (params.has('warn')) {
    emit('overlay://warning', { message: L('Немає ключа Anthropic. Додайте його в меню ⚙ → Ключі API.', 'No Anthropic key. Add it in ⚙ → API keys.'), action: 'setup' })
    emit('overlay://warning', { message: L('Немає ключа Anthropic. Додайте його в меню ⚙ → Ключі API.', 'No Anthropic key. Add it in ⚙ → API keys.'), action: 'setup' })
  }
  if (params.has('answers')) {
    emit('answer://done', { id: 1, stop_reason: 'end_turn', stopped: false, usage: {} })
    emit('answer://start', { id: 2, trigger: 'manual', preset: L('Технічна співбесіда', 'Technical interview'), model: 'Claude Sonnet 5.5', question: null })
    emit('answer://delta', { id: 2, text: L('**Друга відповідь.** Шардування за ключем клієнта: один Redis на шард.', '**Second answer.** Shard by client key: one Redis per shard.') })
  }
  setInterval(() => {
    emit('audio://level', { speaker: 'me', level: 0.2 + Math.random() * 0.2 })
    emit('audio://level', { speaker: 'them', level: 0.5 + Math.random() * 0.3 })
  }, 300)
}, 400)
