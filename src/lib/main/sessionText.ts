// Words for a saved conversation, shared by "History" and the card's "Conversations" tab.
import { t } from '../i18n/index.svelte'
import type { SessionSummary } from '../ipc'
import { spanParts } from './history'

/** "Acme, Технічна", "Acme, Тренування", or "Без картки". */
export function title({ card, practice }: SessionSummary): string {
  if (!card) return t('interview.no_card')
  const kind = practice ? t('hist.practice') : card.kind === 'meeting' ? t('interview.meeting') : t(`stage.${card.stage}`)
  return `${card.company.trim() || t('interview.untitled')}, ${kind}`
}

/** "47 хв", "1 год 5 хв"; with seconds for short spans when `exact`. */
export function span(ms: number, exact = false): string {
  const { h, m, s } = spanParts(ms)
  const parts: string[] = []
  if (h) parts.push(t('units.h', { n: h }))
  if (m) parts.push(t('units.min', { n: m }))
  if (exact && !h && (s || !m)) parts.push(t('units.s', { n: s }))
  return parts.join(' ') || t('units.under_min')
}
