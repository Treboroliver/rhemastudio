export interface ContextMenuItem {
  id: string
  label: string
  action?: () => void
  submenu?: ContextMenuItem[]
  disabled?: boolean
}

export interface ContextTargetInfo {
  x: number
  y: number
  source: 'bible' | 'commentary'
  selectedText: string
  verseNumber: number | null
  bibleId: string | null
  strongIds: string[]
  morph: string | null
  wordText: string
  isOriginalScript: boolean
}

const GREEK_OR_HEBREW_RE = /[\u0370-\u03FF\u1F00-\u1FFF\u0590-\u05FF]/

export function hasOriginalScript(text: string): boolean {
  return GREEK_OR_HEBREW_RE.test(text)
}

export function extractContextTarget(
  event: MouseEvent | KeyboardEvent,
  source: 'bible' | 'commentary'
): ContextTargetInfo {
  const el = event.target instanceof HTMLElement ? event.target : null
  let x = 120
  let y = 120
  if (typeof MouseEvent !== 'undefined' && event instanceof MouseEvent) {
    x = event.clientX
    y = event.clientY
  } else if (el && typeof el.getBoundingClientRect === 'function') {
    const rect = el.getBoundingClientRect()
    x = Math.round(rect.left + Math.min(rect.width / 2, 40))
    y = Math.round(rect.bottom + 4)
  }

  const selectedText = (typeof window !== 'undefined' ? window.getSelection()?.toString() ?? '' : '').trim()
  const rowEl = el?.closest('[data-verse]') as HTMLElement | null
  const verseRaw = rowEl?.dataset.verse
  const verseNumber = verseRaw ? Number.parseInt(verseRaw, 10) : null

  const cellEl = el?.closest('[data-bible-id]') as HTMLElement | null
  const bibleId = cellEl?.dataset.bibleId ?? null

  const strongEl = el?.closest('.strong-word') as HTMLElement | null
  const strongRaw = strongEl?.dataset.strong ?? ''
  const strongIds = strongRaw
    .split(/\s+/)
    .map((s) => s.trim())
    .filter(Boolean)
  const morph = strongEl?.dataset.morph?.trim() || null
  const wordText = (strongEl?.textContent ?? '').trim()

  return {
    x,
    y,
    source,
    selectedText,
    verseNumber: verseNumber !== null && Number.isFinite(verseNumber) ? verseNumber : null,
    bibleId,
    strongIds,
    morph,
    wordText,
    isOriginalScript: hasOriginalScript(wordText)
  }
}

export function isContextMenuShortcut(event: KeyboardEvent): boolean {
  return event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')
}
