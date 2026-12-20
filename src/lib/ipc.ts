// Typed bridge to the Rust side. Names mirror src-tauri/src/{overlay,session,secrets}.rs.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

// ---- overlay -------------------------------------------------------------------------------

export interface OverlayState {
  opacity: number
  click_through: boolean
  capture_protection: boolean
  /** Overlay text size multiplier, 0.8–1.6. */
  text_scale: number
  /** Answer text size on top of text_scale, 0.8–2.0. */
  answer_scale: number
  layout: Layout
  /** The overlay is the strip under the webcam. */
  camera_line: boolean
}
export interface Layout {
  /** Part of the height for the transcript, 0.15–0.85. */
  transcript_share: number
  answer_only: boolean
}

export type HotkeyAction =
  | 'toggle_visibility'
  | 'answer_now'
  | 'screenshot'
  | 'screenshot_region'
  | 'stop_generation'
  | 'toggle_click_through'
  | 'opacity_up'
  | 'opacity_down'
  | 'next_preset'
  | 'prev_preset'
  | 'toggle_pause'
  | 'clear_session'
  | 'prev_answer'
  | 'next_answer'
  | 'text_bigger'
  | 'text_smaller'
  | 'move_left'
  | 'move_right'
  | 'move_up'
  | 'move_down'
  | 'snap_corner'
  | 'open_main'
  | 'toggle_sheet'
  | 'scroll_down'
  | 'scroll_up'
  | 'camera_line'
  | 'finish_call'

export const getOverlayState = () => invoke<OverlayState>('get_overlay_state')
export const takePendingWarnings = () => invoke<string[]>('take_pending_warnings')
export const setOpacity = (value: number) => invoke<void>('set_opacity', { value })
export const setClickThrough = (enabled: boolean) => invoke<void>('set_click_through', { enabled })
export const setCaptureProtection = (enabled: boolean) =>
  invoke<void>('set_capture_protection', { enabled })
export const hideOverlay = () => invoke<void>('hide_overlay')

export const onOverlayState = (cb: (s: OverlayState) => void): Promise<UnlistenFn> =>
  listen<OverlayState>('overlay://state', (e) => cb(e.payload))
export interface Warning {
  message: string
  /** A fix the UI can offer: "setup" opens the keys. */
  action: string | null
}
export const onWarning = (cb: (message: string, action?: string) => void): Promise<UnlistenFn> =>
  listen<Warning>('overlay://warning', (e) => cb(e.payload.message, e.payload.action ?? undefined))
/** A change that needs no action. */
export const onNotice = (cb: (message: string) => void): Promise<UnlistenFn> =>
  listen<string>('overlay://notice', (e) => cb(e.payload))
export const onHotkey = (cb: (action: HotkeyAction) => void): Promise<UnlistenFn> =>
  listen<HotkeyAction>('hotkey://action', (e) => cb(e.payload))

// ---- keys ----------------------------------------------------------------------------------

export type SecretName = 'anthropic' | 'deepgram' | 'google'
export type KeyStatus = Record<SecretName, boolean>
export const apiKeyStatus = () => invoke<KeyStatus>('api_key_status')
export const setApiKey = (name: SecretName, value: string) =>
  invoke<void>('set_api_key', { name, value })
export const deleteApiKey = (name: SecretName) => invoke<void>('delete_api_key', { name })

// ---- session / transcript ------------------------------------------------------------------

export type Speaker = 'me' | 'them'
export type ChannelStatus = 'off' | 'connecting' | 'live' | 'reconnecting' | 'error'
export type SttLanguage = 'uk' | 'en' | 'no' | 'it' | 'auto'
/** In the order the lists show them. */
export const STT_LANGUAGES: SttLanguage[] = ['auto', 'uk', 'en', 'no', 'it']

export interface SessionState {
  listening: boolean
  /** How long this conversation was listened to before `since_ms` and, while listening, since when. */
  listened_ms: number
  since_ms: number | null
  me: ChannelStatus
  them: ChannelStatus
}

export interface Segment {
  id: number
  speaker: Speaker
  final_text: string
  interim_text: string
  closed: boolean
  /** Unix ms of the last change. */
  at_ms: number
}

export interface AudioDeviceInfo {
  id: string
  name: string
  is_default: boolean
}
export interface AudioDevices {
  inputs: AudioDeviceInfo[]
  outputs: AudioDeviceInfo[]
}
export type SttProviderKind = 'deepgram' | 'whisper' | 'gemini'

export interface AudioConfig {
  mic_device: string | null
  output_device: string | null
  /** Leave out what the microphone hears from the speakers. */
  drop_echo: boolean
  provider: SttProviderKind
  whisper_model: string
  language_me: SttLanguage
  language_them: SttLanguage
  /** What "Auto" picks among. */
  auto_languages: SttLanguage[]
}

export interface WhisperModelInfo {
  id: string
  label: string
  size_bytes: number
  downloaded: boolean
}

export interface DownloadProgress {
  id: string
  received: number
  total: number
}

export const startListening = () => invoke<void>('start_listening')
export const stopListening = () => invoke<void>('stop_listening')
export const getSessionState = () => invoke<SessionState>('get_session_state')
export const getTranscript = () => invoke<Segment[]>('get_transcript')
export const clearTranscript = () => invoke<void>('clear_transcript')
export const listAudioDevices = () => invoke<AudioDevices>('list_audio_devices')
/** A device was plugged in, unplugged or became the default. */
export const onAudioDevices = (cb: (d: AudioDevices) => void): Promise<UnlistenFn> =>
  listen<AudioDevices>('audio://devices', (e) => cb(e.payload))
export const getAudioConfig = () => invoke<AudioConfig>('get_audio_config')
export const setAudioConfig = (config: AudioConfig) => invoke<void>('set_audio_config', { config })
export const listWhisperModels = () => invoke<WhisperModelInfo[]>('list_whisper_models')
export const downloadWhisperModel = (id: string) => invoke<void>('download_whisper_model', { id })
export const onModelDownload = (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
  listen<DownloadProgress>('whisper://download', (e) => cb(e.payload))

export const onSessionState = (cb: (s: SessionState) => void): Promise<UnlistenFn> =>
  listen<SessionState>('session://state', (e) => cb(e.payload))
export const onTranscript = (cb: (s: Segment) => void): Promise<UnlistenFn> =>
  listen<Segment>('transcript://update', (e) => cb(e.payload))
/** `canUndo`: the conversation can be brought back for UNDO_MS. */
export const onTranscriptCleared = (cb: (canUndo: boolean) => void): Promise<UnlistenFn> =>
  listen<boolean>('transcript://cleared', (e) => cb(e.payload))
export const UNDO_MS = 30_000
export const restoreConversation = () => invoke<void>('restore_conversation')
export const onTranscriptRestored = (cb: (segments: Segment[]) => void): Promise<UnlistenFn> =>
  listen<Segment[]>('transcript://restored', (e) => cb(e.payload))
export const onLevel = (cb: (speaker: Speaker, level: number) => void): Promise<UnlistenFn> =>
  listen<{ speaker: Speaker; level: number }>('audio://level', (e) =>
    cb(e.payload.speaker, e.payload.level),
  )

// ---- answers / presets ---------------------------------------------------------------------

export type Trigger = 'auto' | 'manual' | 'selection' | 'screenshot' | 'ask'
export type Effort = 'low' | 'medium' | 'high' | 'xhigh'
export type Length = 'concise' | 'detailed'
export type AnswerLanguage = 'auto' | 'uk' | 'en' | 'no' | 'it'

export interface Usage {
  input_tokens: number
  output_tokens: number
  cache_read_input_tokens: number
  cache_creation_input_tokens: number
}
export interface AnswerStart {
  id: number
  trigger: Trigger
  preset: string
  model: string
  question: string | null
  /** Prepared ahead, shown at once. */
  prepared: boolean
}
export interface AnswerDelta {
  id: number
  text: string
}
export interface AnswerDone {
  id: number
  stop_reason: string | null
  stopped: boolean
  usage: Usage
}
export interface AnswerError {
  id: number
  message: string
}

export interface Preset {
  id: string
  name: string
  prompt: string
  model: string
  max_tokens: number
  /** null: as the board says for the model. */
  effort: Effort | null
  length: Length
  language: AnswerLanguage
  use_profile: boolean
}
export interface PresetsSnapshot {
  presets: Preset[]
  active_id: string
  models: { id: string; label: string }[]
}
export interface AnswerSettings {
  auto: boolean
  sensitivity: 'questions' | 'any'
  manual_window_secs: number
  /** Auto answers stop past this session cost (USD); 0 = no limit. */
  session_budget_usd: number
  /** A new auto answer waits while the one on screen is probably still being read. */
  hold_reading: boolean
  /** The overlay's "no key for answers" banner; × turns it off. */
  key_banner: boolean
  /** The answer follows the user's voice. */
  follow_voice: boolean
  /** Answers start with a line of key phrases. */
  theses: boolean
  /** A sign when the user has been talking for long. */
  pace_hint: boolean
  pace_after_secs: number
  /** A small model writes the first sentence at once. */
  opener: boolean
  /** Answers prepared for likely follow-up questions. */
  ahead: boolean
}

export const answerNow = (selection: string | null) => invoke<void>('answer_now', { selection })
/** Asks for this answer again, with the conversation and preset as they are now. */
export const regenerateAnswer = (id: number) => invoke<void>('regenerate_answer', { id })
export const stopAnswer = () => invoke<void>('stop_answer')
export const getAnswerSettings = () => invoke<AnswerSettings>('get_answer_settings')
export const setAnswerSettings = (settings: AnswerSettings) =>
  invoke<void>('set_answer_settings', { settings })
export const getPresets = () => invoke<PresetsSnapshot>('get_presets')
export const savePreset = (preset: Preset) => invoke<void>('save_preset', { preset })
export const newPresetId = () => invoke<string>('new_preset_id')
export const deletePreset = (id: string) => invoke<void>('delete_preset', { id })
export const duplicatePreset = (id: string) => invoke<Preset>('duplicate_preset', { id })
export const setActivePreset = (id: string) => invoke<void>('set_active_preset', { id })
export const resetPresets = () => invoke<void>('reset_presets')
export interface IncomingPreset {
  name: string
  status: 'new' | 'same' | 'differs'
}
/** Writes all presets to a file in Documents and returns its path. */
export const exportPresets = () => invoke<string>('export_presets')
export const readPresets = (text: string) => invoke<IncomingPreset[]>('read_presets', { text })
/** Adds the chosen presets of the file, by position. */
export const importPresets = (text: string, chosen: number[]) => invoke<number>('import_presets', { text, chosen })

export const onAnswerStart = (cb: (e: AnswerStart) => void): Promise<UnlistenFn> =>
  listen<AnswerStart>('answer://start', (e) => cb(e.payload))
/** A small model's first sentence for an answer that is still coming (the text so far). */
export const onAnswerOpener = (cb: (e: { id: number; model: string; text: string }) => void): Promise<UnlistenFn> =>
  listen<{ id: number; model: string; text: string }>('answer://opener', (e) => cb(e.payload))
export interface PreparedAnswer {
  question: string
  answer: string
}
/** Answers prepared for likely follow-ups of answer `id`. */
export const onAnswerAhead = (cb: (e: { id: number; items: PreparedAnswer[] }) => void): Promise<UnlistenFn> =>
  listen<{ id: number; items: PreparedAnswer[] }>('answer://ahead', (e) => cb(e.payload))
export const answerPrepared = (index: number) => invoke<void>('answer_prepared', { index })
export const onAnswerDelta = (cb: (e: AnswerDelta) => void): Promise<UnlistenFn> =>
  listen<AnswerDelta>('answer://delta', (e) => cb(e.payload))
/** Another model took over and starts the answer from the beginning. */
export const onAnswerSwitched = (cb: (e: { id: number; model: string; note: string }) => void): Promise<UnlistenFn> =>
  listen<{ id: number; model: string; note: string }>('answer://switched', (e) => cb(e.payload))
export const onAnswerDone = (cb: (e: AnswerDone) => void): Promise<UnlistenFn> =>
  listen<AnswerDone>('answer://done', (e) => cb(e.payload))
export const onAnswerError = (cb: (e: AnswerError) => void): Promise<UnlistenFn> =>
  listen<AnswerError>('answer://error', (e) => cb(e.payload))
export const onPresets = (cb: (s: PresetsSnapshot) => void): Promise<UnlistenFn> =>
  listen<PresetsSnapshot>('presets://changed', (e) => cb(e.payload))

// ---- screenshots ---------------------------------------------------------------------------

export type CaptureMode = 'monitor' | 'window' | 'region'
/** Screenshots sent with one question. */
export const MAX_SHOTS = 5
export interface PendingShot {
  id: number
  thumbnail: string
  width: number
  height: number
}
export interface Selection {
  x: number
  y: number
  w: number
  h: number
}

export const takeScreenshot = (mode: CaptureMode | null = null) => invoke<void>('take_screenshot', { mode })
export const regionBackground = () => invoke<string>('region_background')
export const finishRegion = (selection: Selection | null) => invoke<void>('finish_region', { selection })
export const getPendingScreenshots = () => invoke<PendingShot[]>('get_pending_screenshots')
/** Removes one shot, or all of them. */
export const discardScreenshot = (id: number | null) => invoke<void>('discard_screenshot', { id })
/** Whether screenshots are answered as a coding task. */
export const getScreenshotCode = () => invoke<boolean>('get_screenshot_code')
export const setScreenshotCode = (code: boolean) => invoke<void>('set_screenshot_code', { code })
export const sendScreenshot = (note: string | null) => invoke<void>('send_screenshot', { note })
export const getScreenshotMode = () => invoke<CaptureMode>('get_screenshot_mode')
export const setScreenshotMode = (mode: CaptureMode) => invoke<void>('set_screenshot_mode', { mode })
export const onPendingScreenshots = (cb: (s: PendingShot[]) => void): Promise<UnlistenFn> =>
  listen<PendingShot[]>('screenshot://pending', (e) => cb(e.payload))

// ---- app / settings window -----------------------------------------------------------------

export interface AppFlags {
  show_tray: boolean
  save_history: boolean
  history_dir: string
  autostart: boolean
  open_main_on_start: boolean
  /** Minutes before a card's time to remind; 0: never. */
  remind_mins: number
}
export type HotkeyMap = Record<
  | 'toggle_visibility'
  | 'answer_now'
  | 'screenshot'
  | 'screenshot_region'
  | 'stop_generation'
  | 'toggle_click_through'
  | 'opacity_up'
  | 'opacity_down'
  | 'next_preset'
  | 'prev_preset'
  | 'toggle_pause'
  | 'clear_session'
  | 'prev_answer'
  | 'next_answer'
  | 'text_bigger'
  | 'text_smaller'
  | 'move_left'
  | 'move_right'
  | 'move_up'
  | 'move_down'
  | 'snap_corner'
  | 'open_main'
  | 'toggle_sheet'
  | 'scroll_down'
  | 'scroll_up'
  | 'camera_line'
  | 'finish_call',
  string
>

export const getAppFlags = () => invoke<AppFlags>('get_app_flags')
export const setShowTray = (enabled: boolean) => invoke<void>('set_show_tray', { enabled })
export const setSaveHistory = (enabled: boolean) => invoke<void>('set_save_history', { enabled })
export const setAutostart = (enabled: boolean) => invoke<void>('set_autostart', { enabled })
export const deleteAllData = () => invoke<void>('delete_all_data')
/** Opens (or focuses) the main window, optionally on one of its settings sections. */
// ---- moving to another computer ----
export interface BackupParts {
  cards: boolean
  me: boolean
  styles: boolean
  history: boolean
}
export interface BackupContents {
  cards: number
  cards_here: number
  questions: number
  stories: number
  profile: boolean
  styles: number
  settings: boolean
  sessions: number
  parts: BackupParts
}
export const exportBackup = (parts: BackupParts) => invoke<string>('export_backup', { parts })
export const readBackup = (text: string) => invoke<BackupContents>('read_backup', { text })
export const importBackup = (text: string, mode: 'merge' | 'replace') => invoke<void>('import_backup', { text, mode })
// ---- updates ----
export interface UpdateInfo {
  version: string
  current: string
  date_ms: number | null
  notes: string
}
export const checkUpdate = () => invoke<UpdateInfo | null>('check_update')
export const installUpdate = () => invoke<void>('install_update')
export const onUpdateProgress = (cb: (p: { downloaded: number; total: number | null }) => void) =>
  listen<{ downloaded: number; total: number | null }>('update://progress', (e) => cb(e.payload))
export const toggleCameraLine = () => invoke<void>('toggle_camera_line')
export const countFillers = (text: string) => invoke<{ word: string; count: number }[]>('count_fillers', { text })
export const openMain = (section: 'general' | 'hotkeys' | 'keys' | 'audio' | 'models' | null = null) => invoke<void>('open_main', { section })
export const onMainSection = (cb: (section: string, session: string | null) => void) =>
  listen<{ section: string; session: string | null }>('main://section', (e) => cb(e.payload.section, e.payload.session))
export const showOverlay = () => invoke<void>('show_overlay')
export interface Unfinished {
  listening: boolean
  unsaved: boolean
}
/** Closes the app, or returns what to ask about first; `how` is the user's answer. */
export const quitApp = (how: 'discard' | 'save' | null = null) => invoke<Unfinished | null>('quit_app', { how })
export const onAskQuit = (cb: (u: Unfinished) => void) => listen<Unfinished>('quit://ask', (e) => cb(e.payload))
export const getHotkeys = () => invoke<HotkeyMap>('get_hotkeys')
export const defaultHotkeys = () => invoke<HotkeyMap>('default_hotkeys')
export const setHotkeys = (hotkeys: HotkeyMap) => invoke<string[]>('set_hotkeys', { hotkeys })
/** Bindings that type a character on one of the installed keyboard layouts. */
export interface HotkeyClash {
  action: keyof HotkeyMap
  layout: string
  typed: string
  instead: string | null
}
export const hotkeyClashes = (hotkeys: HotkeyMap) => invoke<HotkeyClash[]>('hotkey_clashes', { hotkeys })
export const suspendHotkeys = (suspended: boolean) => invoke<string[]>('suspend_hotkeys', { suspended })

// ---- theme ---------------------------------------------------------------------------------

export type ThemeMode = 'system' | 'light' | 'dark'
export const getTheme = () => invoke<ThemeMode>('get_theme')
export const setTheme = (mode: ThemeMode) => invoke<void>('set_theme', { mode })
export const onTheme = (cb: (mode: ThemeMode) => void) => listen<ThemeMode>('theme://changed', (e) => cb(e.payload))

// ---- interface language ----------------------------------------------------------------------

export interface LanguageInfo {
  /** "system" or a language code. */
  choice: string
  /** The language in effect. */
  resolved: string
  available: { code: string; name: string }[]
}
export const getLanguage = () => invoke<LanguageInfo>('get_language')
export const setLanguage = (choice: string) => invoke<LanguageInfo>('set_language', { choice })
export const onLanguage = (cb: (code: string) => void) => listen<string>('language://changed', (e) => cb(e.payload))
export const onHotkeysChanged = (cb: (map: HotkeyMap) => void) =>
  listen<HotkeyMap>('hotkeys://changed', (e) => cb(e.payload))

// ---- readiness -------------------------------------------------------------------------------

export interface Readiness {
  /** The engine that would listen now. */
  provider: SttProviderKind
  deepgram_key: boolean
  google_key: boolean
  anthropic_key: boolean
  whisper_model_ready: boolean
  listen_ready: boolean
  /** The model that would answer now; null: no key for any of them. */
  answer_model: string | null
  answer_key: SecretName | null
  /** Preparation, debrief and practice have a model with a key. */
  prep_ready: boolean
}
export const getReadiness = () => invoke<Readiness>('get_readiness')
export const onReadiness = (cb: (r: Readiness) => void) => listen<Readiness>('readiness://changed', (e) => cb(e.payload))

// ---- which model or engine works, in what order ------------------------------------------------

export interface OrderCard {
  id: string
  label: string
  /** A rough hour of interview; 0: on this computer. */
  usd_per_hour: number
  free_tier: boolean
  state: 'ok' | 'no_key' | 'bad_key' | 'limit' | 'busy' | 'no_model'
  /** When a limit ends. */
  until_ms: number | null
  /** How deep it thinks, and the levels it knows; null and none for speech. */
  effort: Effort | null
  efforts: Effort[]
}
export interface OrderGroup {
  id: 'live' | 'prep' | 'voice'
  /** Most wanted first. */
  on: OrderCard[]
  off: OrderCard[]
}
export const getOrder = () => invoke<OrderGroup[]>('get_order')
export const setOrder = (group: OrderGroup['id'], ids: string[]) => invoke<void>('set_order', { group, ids })
export const setEffort = (group: OrderGroup['id'], id: string, effort: Effort) => invoke<void>('set_effort', { group, id, effort })
export const onOrder = (cb: (g: OrderGroup[]) => void) => listen<OrderGroup[]>('order://changed', (e) => cb(e.payload))

export const openOnboarding = () => invoke<void>('open_onboarding')

// ---- setup wizard ----------------------------------------------------------------------------

export const startAudioTest = (mic: string | null, output: string | null) =>
  invoke<void>('start_audio_test', { mic, output })
/** The main window's level check; does nothing while a session listens. */
export const startPreflightAudio = (mic: string | null, output: string | null) =>
  invoke<void>('start_preflight_audio', { mic, output })
export const stopAudioTest = () => invoke<void>('stop_audio_test')
export const playTestTone = (output: string | null) => invoke<void>('play_test_tone', { output })
export const finishOnboarding = () => invoke<void>('finish_onboarding')

export const stepTextScale = (deltaSteps: number) => invoke<void>('step_text_scale', { deltaSteps })
export const stepAnswerScale = (deltaSteps: number) => invoke<void>('step_answer_scale', { deltaSteps })
export const setLayout = (layout: Layout) => invoke<void>('set_layout', { layout })
export const onAnswerSettings = (cb: (s: AnswerSettings) => void) =>
  listen<AnswerSettings>('answer://settings', (e) => cb(e.payload))
export const onAnswerPending = (cb: (p: { question: string } | null) => void) =>
  listen<{ question: string } | null>('answer://pending', (e) => cb(e.payload))
export const cancelPendingAnswer = () => invoke<void>('cancel_pending_answer')
export const ask = (question: string, previous: string | null) => invoke<void>('ask', { question, previous })

export interface ProfileFile {
  name: string
  kind: 'text' | 'pdf'
  /** Text, or base64 for PDFs. */
  content: string
}
export interface Profile {
  about: string
  job: string
  company: string
  notes: string
  files: ProfileFile[]
}
export const PROFILE_MAX_TEXT = 60_000
export const PROFILE_MAX_PDFS = 3
export const PROFILE_MAX_PDF_MB = 4
export const getProfile = () => invoke<Profile>('get_profile')
export const setProfile = (profile: Profile) => invoke<void>('set_profile', { profile })
export interface ExportAnswer {
  preset: string
  question: string | null
  text: string
}
/** Writes the export to Documents\\Tellwise and returns the file path. */
export const exportSession = (answers: ExportAnswer[]) => invoke<string>('export_session', { answers })
export type KeyCheck =
  | { status: 'ok' }
  | { status: 'invalid' }
  | { status: 'missing' }
  | { status: 'error'; message: string }
export const checkApiKey = (name: SecretName) => invoke<KeyCheck>('check_api_key', { name })
export const openKeyConsole = (name: SecretName) => invoke<void>('open_key_console', { name })
export interface SessionCost {
  usd: number
  requests: number
  input_tokens: number
  output_tokens: number
  cache_read_tokens: number
  cache_write_tokens: number
}
export const getSessionCost = () => invoke<SessionCost>('get_session_cost')
export const onSessionCost = (cb: (c: SessionCost) => void) => listen<SessionCost>('cost://changed', (e) => cb(e.payload))

// ---- interviews ------------------------------------------------------------------------------

export type Stage = 'hr' | 'technical' | 'behavioral' | 'system_design' | 'final' | 'other'
export const STAGES: Stage[] = ['hr', 'technical', 'behavioral', 'system_design', 'final', 'other']
export interface Interview {
  id: string
  /** A work meeting: company is its title, role the participants, notes the agenda. */
  kind: 'interview' | 'meeting'
  /** No reminder before its time. */
  no_reminder: boolean
  company: string
  role: string
  stage: Stage
  /** Local date and time, "2026-12-15T15:00". */
  at: string | null
  preset_id: string | null
  language_them: SttLanguage
  job: string
  notes: string
  /** One question per line. */
  questions: string
  prep: PrepQuestion[]
  sheet: Sheet
}
export interface Interviews {
  interviews: Interview[]
  active_id: string | null
}

export type Topic = 'technical' | 'experience' | 'company' | 'own'
/** A likely question with its draft answer. */
export interface PrepQuestion {
  id: string
  topic: Topic
  question: string
  answer: string
  story_id: string | null
  /** Nothing in the user's experience answers it. */
  needs_story: boolean
  /** Shown on the cheat sheet. */
  pinned: boolean
}
export interface Sheet {
  /** One fact per line. */
  facts: string
  stories: string[]
}
export const getInterviews = () => invoke<Interviews>('get_interviews')
export const newInterview = (kind: 'interview' | 'meeting' = 'interview') => invoke<Interview>('new_interview', { kind })
export interface Invite {
  summary: string
  company: string
  role: string
  stage: Stage
  at: string | null
  minutes: number | null
  link: string | null
  notes: string
}
export const readInvite = (text: string) => invoke<Invite>('read_invite', { text })
export const setRemindMins = (minutes: number) => invoke<void>('set_remind_mins', { minutes })
export interface ReminderDue {
  id: string
  title: string
  time: string
  link: string | null
  minutes: number
}
/** The call that just ended, for the «Розмова завершена» card. */
export interface CallSummary {
  card: SessionCard | null
  started_ms: number
  ended_ms: number
  lines: number
  usd: number
}
export const finishCall = () => invoke<void>('finish_call')
export const getCall = () => invoke<boolean>('get_call')
/** Main window → the running call: shows the overlay and closes this window. */
export const returnToCall = () => invoke<void>('return_to_call')
export const getLastCall = () => invoke<CallSummary | null>('get_last_call')
export const dismissLastCall = () => invoke<void>('dismiss_last_call')
export const discardLastCall = () => invoke<void>('discard_last_call')
export const takeReminder = () => invoke<ReminderDue | null>('take_reminder')
export const exportCurrentSession = () => invoke<string>('export_current_session')
export const openCallLink = (url: string) => invoke<void>('open_call_link', { url })
export const onCallEnded = (cb: (s: CallSummary | null) => void) => listen<CallSummary | null>('call://ended', (e) => cb(e.payload))
export const onReminder = (cb: (d: ReminderDue) => void) => listen<ReminderDue>('reminder://due', (e) => cb(e.payload))
/** Saves the form; questions and the cheat sheet have their own commands below. */
export const saveInterview = (interview: Interview) => invoke<void>('save_interview', { interview })
export const deleteInterview = (id: string) => invoke<void>('delete_interview', { id })
/** Copies the card for the next stage. */
export const duplicateInterview = (id: string) => invoke<Interview>('duplicate_interview', { id })
export const setActiveInterview = (id: string | null) => invoke<void>('set_active_interview', { id })
/** Activates the card, shows the overlay and starts listening; `fresh` clears the old transcript. */
export const startInterview = (id: string | null, fresh: boolean) => invoke<void>('start_interview', { id, fresh })
export const onInterviews = (cb: (s: Interviews) => void) => listen<Interviews>('interviews://changed', (e) => cb(e.payload))

// ---- stories and preparation -----------------------------------------------------------------

export interface Story {
  id: string
  title: string
  tags: string[]
  situation: string
  task: string
  action: string
  result: string
  /** One line for the cheat sheet. */
  short: string
}
export interface StoryDraft extends Omit<Story, 'id' | 'tags'> {
  /** What the story lacks, as questions to the user. */
  missing: string[]
}
export const getStories = () => invoke<Story[]>('get_stories')
export const newStory = () => invoke<Story>('new_story')
export const saveStory = (story: Story) => invoke<void>('save_story', { story })
export const deleteStory = (id: string) => invoke<void>('delete_story', { id })
/** Claude sorts what is written into the fields; nothing is saved. */
export const completeStory = (story: Story) => invoke<StoryDraft>('complete_story', { story })
export const onStories = (cb: (s: Story[]) => void) => listen<Story[]>('stories://changed', (e) => cb(e.payload))

export const generateQuestions = (interviewId: string) =>
  invoke<{ added: number; usd: number }>('generate_questions', { interviewId })
export const redraftQuestion = (interviewId: string, questionId: string) =>
  invoke<PrepQuestion>('redraft_question', { interviewId, questionId })
export const addQuestion = (interviewId: string) => invoke<PrepQuestion>('add_question', { interviewId })
export const saveQuestion = (interviewId: string, question: PrepQuestion) =>
  invoke<void>('save_question', { interviewId, question })
export const deleteQuestion = (interviewId: string, questionId: string) =>
  invoke<void>('delete_question', { interviewId, questionId })
export const saveSheet = (interviewId: string, sheet: Sheet) => invoke<void>('save_sheet', { interviewId, sheet })
/** The answer being streamed relies on this story. */
export const onAnswerSource = (cb: (s: { id: number; title: string }) => void) =>
  listen<{ id: number; title: string }>('answer://source', (e) => cb(e.payload))

// ---- history and debrief ---------------------------------------------------------------------

export interface SessionCard {
  id: string
  kind?: 'interview' | 'meeting'
  company: string
  role: string
  stage: Stage
}
export interface SessionSummary {
  id: string
  started_ms: number
  ended_ms: number
  card: SessionCard | null
  /** The debrief's conclusion; null before a debrief. */
  conclusion: string | null
  /** The app asked the questions. */
  practice: boolean
}
export interface WeakAnswer {
  topic: Topic
  question: string
  /** Index of the transcript line to show. */
  line: number | null
  quote: string
  issue: string
  advice: string
  answer: string
  story: string
  added: boolean
}
export interface Debrief {
  summary: string
  weak: WeakAnswer[]
  strong: string[]
  agreed: string[]
  /** How many lines it covered. */
  lines: number
}
export interface MeetingSummary {
  decisions: string[]
  tasks: { who: string; what: string; due: string }[]
  open: string[]
  lines: number
}
export interface BankItem {
  key: string
  question: string
  topic: Topic
  card_id: string | null
  card: string
  best: string
  best_is_mine: boolean
  attempts: { at_ms: number; strong: boolean; gist: string; source: 'practice' | 'call' }[]
  level: number
  due_ms: number | null
  state: 'new' | 'weak' | 'learning' | 'known'
  due: boolean
}
export const getBank = () => invoke<BankItem[]>('get_bank')
export const markKnown = (key: string, question: string, topic: Topic) => invoke<void>('mark_known', { key, question, topic })
export const onBank = (cb: () => void) => listen('bank://changed', () => cb())
export const summariseMeeting = (id: string) => invoke<number>('summarise_meeting', { id })
export const meetingMarkdown = (id: string) => invoke<string>('meeting_markdown_of', { id })
export const saveMeetingSummary = (id: string) => invoke<string>('save_meeting_summary', { id })
export interface SavedSession {
  id: string
  card: SessionCard | null
  lines: { speaker: Speaker; text: string; at_ms: number }[]
  answers: { at_ms: number; preset: string; question: string | null; text: string }[]
  debrief: Debrief | null
  meeting: MeetingSummary | null
  letter: string
  started_ms: number
  ended_ms: number
  stats: { my_share: number; questions: number; longest_answer_ms: number }
}
export interface SessionHit {
  id: string
  count: number
  snippet: string
}
export const listSessions = () => invoke<SessionSummary[]>('list_sessions')
export const getSession = (id: string) => invoke<SavedSession>('get_session', { id })
export const searchSessions = (query: string) => invoke<SessionHit[]>('search_sessions', { query })
export const deleteSession = (id: string) => invoke<void>('delete_session', { id })
export const exportSavedSession = (id: string) => invoke<string>('export_saved_session', { id })
/** Saves the current conversation and opens it in the main window. */
export const keepSession = () => invoke<void>('keep_session')
/** Returns the cost in USD. */
export const debriefSession = (id: string) => invoke<number>('debrief_session', { id })
export const writeLetter = (id: string, language: SttLanguage) => invoke<string>('write_letter', { id, language })
export const saveLetter = (id: string, text: string) => invoke<void>('save_letter', { id, text })
export const addWeakQuestion = (id: string, index: number) => invoke<void>('add_weak_question', { id, index })
export const nextStageCard = (interviewId: string) => invoke<Interview>('next_stage_card', { interviewId })

// ---- practice --------------------------------------------------------------------------------

export interface PracticeItem {
  /** The card's question it came from. */
  question_id: string | null
  topic: Topic
  question: string
}
export interface PracticeSources {
  /** Answers that went badly in conversations or practice. */
  weak: PracticeItem[]
  undrafted: PracticeItem[]
}
/** An answer as recognised, with the numbers computed on this computer. */
export interface Heard {
  /** Empty: nothing was recognised. */
  text: string
  duration_ms: number
  length: 'short' | 'ok' | 'long'
  fillers: { word: string; count: number }[]
  many_fillers: boolean
}
export interface Mark {
  ok: boolean
  note: string
}
export interface PracticeReview {
  point: Mark
  structure: Mark
  specifics: Mark
  strong: boolean
  gist: string
  lead: string
  /** Missing facts are asked for in [brackets]. */
  better: string
  usd: number
}
export const practiceSources = (interviewId: string) => invoke<PracticeSources>('practice_sources', { interviewId })
/** Claude's questions for a whole interview, none of `asked`. */
export const practiceQuestions = (interviewId: string, count: number, asked: string[]) =>
  invoke<PracticeItem[]>('practice_questions', { interviewId, count, asked })
export const practiceOpen = (interviewId: string) => invoke<void>('practice_open', { interviewId })
/** Turns the microphone on for one answer. */
export const practiceListen = () => invoke<void>('practice_listen')
export const practiceCancel = () => invoke<void>('practice_cancel')
export const practiceFinish = (item: PracticeItem) => invoke<Heard>('practice_finish', { item })
export const practiceReview = (question: string) => invoke<PracticeReview>('practice_review', { question })
export const practiceSummary = () => invoke<string>('practice_summary')
export const practiceClose = () => invoke<void>('practice_close')
export const savePracticeDraft = (interviewId: string, item: PracticeItem, answer: string) =>
  invoke<void>('save_practice_draft', { interviewId, item, answer })
/** The answer so far; with `error` the microphone is already off. */
export const onPracticeHeard = (cb: (h: { text: string; started_ms: number | null; error: string | null }) => void) =>
  listen<{ text: string; started_ms: number | null; error: string | null }>('practice://heard', (e) => cb(e.payload))
/** A conversation was added, changed or deleted. */
export const onSessions = (cb: () => void) => listen<null>('sessions://changed', () => cb())
