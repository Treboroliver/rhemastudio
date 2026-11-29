export interface ContextMenuItem {
  id: string
  label: string
  title?: string
  action?: () => void
  submenu?: ContextMenuItem[]
  disabled?: boolean
}

export interface ContextTargetInfo {
  x: number
  y: number
  source: 'bible' | 'commentary' | 'lexicon' | 'editor'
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

function wordAtPoint(x: number, y: number): string {
  if (typeof document === 'undefined') return ''
  let node: Node | null = null
  let offset = 0
  const docAny = document as unknown as {
    caretPositionFromPoint?: (px: number, py: number) => { offsetNode: Node; offset: number } | null
    caretRangeFromPoint?: (px: number, py: number) => Range | null
  }
  if (typeof docAny.caretPositionFromPoint === 'function') {
    const pos = docAny.caretPositionFromPoint(x, y)
    if (pos) {
      node = pos.offsetNode
      offset = pos.offset
    }
  } else if (typeof docAny.caretRangeFromPoint === 'function') {
    const range = docAny.caretRangeFromPoint(x, y)
    if (range) {
      node = range.startContainer
      offset = range.startOffset
    }
  }
  if (!node || node.nodeType !== Node.TEXT_NODE) return ''
  const text = node.textContent ?? ''
  if (!text) return ''
  const isWordChar = (ch: string) => /[\p{L}\p{N}_'-]/u.test(ch)
  let start = Math.min(offset, text.length)
  let end = start
  while (start > 0 && isWordChar(text[start - 1])) start -= 1
  while (end < text.length && isWordChar(text[end])) end += 1
  return text.slice(start, end).trim()
}

export function extractContextTarget(
  event: MouseEvent | KeyboardEvent,
  source: 'bible' | 'commentary' | 'lexicon' | 'editor'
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
  let wordText = (strongEl?.textContent ?? '').trim()
  if (!wordText && selectedText && !/\s/.test(selectedText)) {
    wordText = selectedText
  }
  if (!wordText && typeof MouseEvent !== 'undefined' && event instanceof MouseEvent) {
    wordText = wordAtPoint(event.clientX, event.clientY)
  }
  if (!wordText && selectedText) {
    wordText = selectedText
  }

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
    isOriginalScript: hasOriginalScript(wordText || selectedText)
  }
}

export function isContextMenuShortcut(event: KeyboardEvent): boolean {
  return event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')
}
