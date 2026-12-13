// Interface text. Catalogs are the JSON files in src/locales (shared with the Rust side); a new
// language is picked up automatically here once its file exists. Ukrainian is the fallback.
import uk from '../../locales/uk.json'
import { getLanguage, onLanguage } from '../ipc'
import { format, type Params } from './format'

export type MsgKey = keyof typeof uk

const files = import.meta.glob<Record<string, string>>('../../locales/*.json', { eager: true, import: 'default' })
const catalogs: Record<string, Record<string, string>> = Object.fromEntries(
  Object.entries(files).map(([path, cat]) => [path.match(/([\w-]+)\.json$/)![1], cat]),
)

let lang = $state('uk')

/** Text for `key` in the current language; reactive in templates. */
export function t(key: MsgKey, params?: Params): string {
  const text = catalogs[lang]?.[key] ?? (uk as Record<string, string>)[key] ?? key
  return format(text, params)
}

export function currentLang(): string {
  return lang
}

export function setLang(code: string) {
  lang = code in catalogs ? code : 'uk'
  document.documentElement.lang = lang
}

/** Loads the language chosen in the app (or by Windows) and follows changes from any window. */
export async function initI18n(): Promise<void> {
  try {
    setLang((await getLanguage()).resolved)
  } catch {
    setLang('uk')
  }
  onLanguage((code) => setLang(code))
}
