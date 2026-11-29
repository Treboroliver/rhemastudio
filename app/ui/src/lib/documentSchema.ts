import { Editor, Extension, Mark, Node, mergeAttributes, type Extensions, type JSONContent } from '@tiptap/core'
import { NodeSelection, Plugin, PluginKey, TextSelection } from '@tiptap/pm/state'
import StarterKit from '@tiptap/starter-kit'
import Underline from '@tiptap/extension-underline'
import Subscript from '@tiptap/extension-subscript'
import Superscript from '@tiptap/extension-superscript'
import { TextStyle } from '@tiptap/extension-text-style'
import Color from '@tiptap/extension-color'
import Highlight from '@tiptap/extension-highlight'
import TextAlign from '@tiptap/extension-text-align'
import Link from '@tiptap/extension-link'
import Image from '@tiptap/extension-image'
import { Table, TableRow, TableCell, TableHeader } from '@tiptap/extension-table'
import type { DetectedRefDto, LexiconKeyKind, VerseBibleDto, VerseTextDto } from './documents'

export const DOCUMENT_SCHEMA_VERSION = 2
export const MAX_IMAGE_BYTES = 10 * 1024 * 1024
export const MAX_REF_CHARS = 80
export const MAX_SAVED_TEXT_CHARS = 20_000
export const MAX_CARD_DEF_CHARS = 400
export const MAX_NOTE_TITLE_CHARS = 160

export const EMPTY_DOCUMENT_JSON: JSONContent = {
  type: 'doc',
  content: [{ type: 'paragraph' }]
}

export interface BibleQuoteAttrs {
  reference: string
  book: number | null
  chapter: number | null
  verseStart: number | null
  verseEnd: number | null
  bibleId: string
  bibleAbbr: string
  bibleTitle: string
  savedText: string
  showNumbers: boolean
  edited: boolean
  savedOnly: boolean
}

export interface LexiconCardAttrs {
  moduleId: string
  moduleTitle: string
  key: string
  keyKind: LexiconKeyKind
  title: string
  lemma: string | null
  translit: string | null
  shortDef: string
}

export interface LiveRefAttrs {
  reference: string
  book: number | null
  chapter: number | null
  verseStart: number | null
  verseEnd: number | null
}

export interface DocumentNodeCallbacks {
  t?: (key: string, values?: Record<string, string | number>) => string
  listVerseBibles?: (book: number) => Promise<VerseBibleDto[]>
  fetchVerseText?: (params: {
    book: number
    chapter: number
    verseStart: number
    verseEnd: number
    bibleId: string
    showNumbers?: boolean
  }) => Promise<VerseTextDto>
  goToPassage?: (target: { book: number; chapter: number; verse: number | null }) => void
  openLexiconEntry?: (moduleId: string, key: string) => void
}

const ALLOWED_URL_PROTOCOLS = new Set(['http:', 'https:', 'mailto:'])

export function isSafeUrl(raw: string): boolean {
  const value = raw.trim()
  if (!value) return false
  try {
    const parsed = new URL(value)
    return ALLOWED_URL_PROTOCOLS.has(parsed.protocol.toLowerCase())
  } catch {
    return false
  }
}

/** Remove qualquer marcação HTML bruta e limita o tamanho, garantindo texto simples. */
export function sanitizePlainText(raw: unknown, maxChars: number): string {
  if (typeof raw !== 'string') return ''
  const stripped = raw.replace(/<[^>]*>/g, '').replace(/\u0000/g, '').trim()
  return stripped.length > maxChars ? stripped.slice(0, maxChars) : stripped
}

function clampInt(raw: unknown, min: number, max: number): number | null {
  const n = typeof raw === 'number' ? Math.trunc(raw) : Number.parseInt(String(raw ?? ''), 10)
  if (!Number.isFinite(n) || n < min || n > max) return null
  return n
}

function normalizeKeyKind(raw: unknown): LexiconKeyKind {
  if (raw === 'strong' || raw === 'louw_nida' || raw === 'ditat' || raw === 'other') return raw
  return 'other'
}

export function validateBibleQuoteAttrs(raw: Partial<BibleQuoteAttrs>): BibleQuoteAttrs {
  const book = clampInt(raw.book, 1, 66)
  const chapter = clampInt(raw.chapter, 1, 150)
  const v1 = clampInt(raw.verseStart, 1, 176)
  const v2 = clampInt(raw.verseEnd ?? v1, 1, 176)
  const verseStart = v1 !== null && v2 !== null ? Math.min(v1, v2) : v1
  const verseEnd = v1 !== null && v2 !== null ? Math.max(v1, v2) : v2
  return {
    reference: sanitizePlainText(raw.reference ?? '', MAX_REF_CHARS),
    book,
    chapter,
    verseStart,
    verseEnd,
    bibleId: sanitizePlainText(raw.bibleId ?? '', 200),
    bibleAbbr: sanitizePlainText(raw.bibleAbbr ?? '', 40),
    bibleTitle: sanitizePlainText(raw.bibleTitle ?? '', 200),
    savedText: sanitizePlainText(raw.savedText ?? '', MAX_SAVED_TEXT_CHARS),
    showNumbers: Boolean(raw.showNumbers),
    edited: Boolean(raw.edited),
    savedOnly: Boolean(raw.savedOnly)
  }
}

export function validateLexiconCardAttrs(raw: Partial<LexiconCardAttrs>): LexiconCardAttrs {
  return {
    moduleId: sanitizePlainText(raw.moduleId ?? '', 200),
    moduleTitle: sanitizePlainText(raw.moduleTitle ?? '', 200),
    key: sanitizePlainText(raw.key ?? '', 120),
    keyKind: normalizeKeyKind(raw.keyKind),
    title: sanitizePlainText(raw.title ?? '', 200),
    lemma: raw.lemma ? sanitizePlainText(raw.lemma, 120) : null,
    translit: raw.translit ? sanitizePlainText(raw.translit, 120) : null,
    shortDef: sanitizePlainText(raw.shortDef ?? '', MAX_CARD_DEF_CHARS)
  }
}

export function validateLiveRefAttrs(raw: Partial<LiveRefAttrs>): LiveRefAttrs {
  const book = clampInt(raw.book, 1, 66)
  const chapter = clampInt(raw.chapter, 1, 150)
  const v1 = clampInt(raw.verseStart, 1, 176)
  const v2 = clampInt(raw.verseEnd ?? v1, 1, 176)
  return {
    reference: sanitizePlainText(raw.reference ?? '', MAX_REF_CHARS),
    book,
    chapter,
    verseStart: v1 !== null && v2 !== null ? Math.min(v1, v2) : v1,
    verseEnd: v1 !== null && v2 !== null ? Math.max(v1, v2) : v2
  }
}

/** Migra idempotentemente qualquer doc_json v1 (E4a) para v2 (E4b) sem perder dados. */
export function migrateDocJsonToLatest(doc: JSONContent | null | undefined): JSONContent {
  if (!doc || doc.type !== 'doc' || !Array.isArray(doc.content)) {
    return EMPTY_DOCUMENT_JSON
  }
  const transform = (node: JSONContent): JSONContent => {
    const attrs = (node.attrs ?? {}) as Record<string, unknown>
    if (node.type === 'bibleQuote') {
      return {
        type: 'bibleQuote',
        attrs: validateBibleQuoteAttrs({
          reference: String(attrs.reference ?? ''),
          book: attrs.book as number | null,
          chapter: attrs.chapter as number | null,
          verseStart: attrs.verseStart as number | null,
          verseEnd: attrs.verseEnd as number | null,
          bibleId: String(attrs.bibleId ?? attrs.moduleId ?? ''),
          bibleAbbr: String(attrs.bibleAbbr ?? attrs.moduleAbbr ?? ''),
          bibleTitle: String(attrs.bibleTitle ?? attrs.bibleAbbr ?? attrs.moduleAbbr ?? ''),
          savedText: String(attrs.savedText ?? attrs.snapshot ?? ''),
          showNumbers: Boolean(attrs.showNumbers ?? false),
          edited: Boolean(attrs.edited ?? false),
          savedOnly: Boolean(attrs.savedOnly ?? false)
        })
      }
    }
    if (node.type === 'lexiconCard') {
      return {
        type: 'lexiconCard',
        attrs: validateLexiconCardAttrs({
          moduleId: String(attrs.moduleId ?? ''),
          moduleTitle: String(attrs.moduleTitle ?? attrs.moduleId ?? ''),
          key: String(attrs.key ?? attrs.strongId ?? ''),
          keyKind: normalizeKeyKind(attrs.keyKind ?? 'strong'),
          title: String(attrs.title ?? ''),
          lemma: typeof attrs.lemma === 'string' ? attrs.lemma : null,
          translit: typeof attrs.translit === 'string' ? attrs.translit : null,
          shortDef: String(attrs.shortDef ?? attrs.snapshot ?? '')
        })
      }
    }
    if (node.type === 'liveRef') {
      const refAttrs = validateLiveRefAttrs({
        reference: String(attrs.reference ?? ''),
        book: attrs.book as number | null,
        chapter: attrs.chapter as number | null,
        verseStart: (attrs.verseStart ?? attrs.verse) as number | null,
        verseEnd: (attrs.verseEnd ?? attrs.verse) as number | null
      })
      return {
        type: 'text',
        text: refAttrs.reference || 'Ref',
        marks: [{ type: 'liveRef', attrs: refAttrs }]
      }
    }
    if (node.type === 'exegeticalNote') {
      return {
        ...node,
        attrs: {
          kind: attrs.kind === 'illustration' ? 'illustration' : 'note',
          title: sanitizePlainText(attrs.title ?? '', MAX_NOTE_TITLE_CHARS)
        },
        content: Array.isArray(node.content) ? node.content.map(transform) : [{ type: 'paragraph' }]
      }
    }
    if (Array.isArray(node.content)) {
      return { ...node, content: node.content.map(transform) }
    }
    return node
  }
  return {
    type: 'doc',
    content: doc.content.map(transform)
  }
}

function isSafeImageSrc(raw: string): boolean {
  const value = raw.trim()
  if (!value) return false
  if (/^data:image\/(png|jpeg|jpg|gif|webp);base64,[A-Za-z0-9+/=\s]+$/i.test(value)) {
    return true
  }
  if (/^(blob:|asset:|https?:\/\/asset\.localhost\/)/i.test(value)) {
    return true
  }
  return false
}

const SAFE_STYLE_PROPS = new Set([
  'color',
  'background-color',
  'text-align',
  'font-weight',
  'font-style',
  'text-decoration'
])

const SAFE_COLOR_RE =
  /^(#[0-9a-f]{3,8}|rgb\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*\)|rgba\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*(0|1|0?\.\d+)\s*\)|[a-z]{3,20})$/i
const SAFE_ALIGN_RE = /^(left|center|right|justify)$/i
const SAFE_WEIGHT_RE = /^(normal|bold|bolder|lighter|[1-9]00)$/i
const SAFE_STYLE_RE = /^(normal|italic|oblique)$/i
const SAFE_DECO_RE = /^(none|underline|line-through)(\s+(underline|line-through))*$/i

function sanitizeInlineStyle(style: string): string {
  const kept: string[] = []
  for (const part of style.split(';')) {
    const idx = part.indexOf(':')
    if (idx <= 0) continue
    const prop = part.slice(0, idx).trim().toLowerCase()
    const val = part.slice(idx + 1).trim()
    if (!SAFE_STYLE_PROPS.has(prop) || !val) continue
    if (/url\s*\(|expression\s*\(|@import|javascript:/i.test(val)) continue
    let ok = false
    if (prop === 'color' || prop === 'background-color') ok = SAFE_COLOR_RE.test(val)
    else if (prop === 'text-align') ok = SAFE_ALIGN_RE.test(val)
    else if (prop === 'font-weight') ok = SAFE_WEIGHT_RE.test(val)
    else if (prop === 'font-style') ok = SAFE_STYLE_RE.test(val)
    else if (prop === 'text-decoration') ok = SAFE_DECO_RE.test(val)
    if (ok) kept.push(`${prop}: ${val}`)
  }
  return kept.join('; ')
}

const STRIP_ELEMENTS = new Set([
  'SCRIPT',
  'STYLE',
  'IFRAME',
  'OBJECT',
  'EMBED',
  'FORM',
  'INPUT',
  'BUTTON',
  'SELECT',
  'TEXTAREA',
  'META',
  'LINK',
  'BASE',
  'SVG',
  'MATH',
  'TEMPLATE',
  'NOSCRIPT'
])

export function sanitizePastedHtml(html: string): string {
  if (!html || typeof DOMParser === 'undefined') return ''
  const doc = new DOMParser().parseFromString(html, 'text/html')
  const walk = (root: Element) => {
    const children = Array.from(root.children)
    for (const el of children) {
      if (STRIP_ELEMENTS.has(el.tagName)) {
        el.remove()
        continue
      }
      for (const attr of Array.from(el.attributes)) {
        const name = attr.name.toLowerCase()
        if (name.startsWith('on') || name === 'srcdoc' || name === 'formaction' || name === 'xmlns') {
          el.removeAttribute(attr.name)
          continue
        }
        if (name === 'href') {
          if (!isSafeUrl(attr.value)) el.removeAttribute(attr.name)
          continue
        }
        if (name === 'src') {
          if (el.tagName === 'IMG' && isSafeImageSrc(attr.value)) continue
          el.removeAttribute(attr.name)
          if (el.tagName === 'IMG') el.remove()
          continue
        }
        if (name === 'style') {
          const clean = sanitizeInlineStyle(attr.value)
          if (clean) el.setAttribute('style', clean)
          else el.removeAttribute('style')
          continue
        }
        if (name === 'class' && /Mso/i.test(attr.value)) {
          el.removeAttribute('class')
        }
      }
      if (el.isConnected) walk(el)
    }
  }
  walk(doc.body)
  return doc.body.innerHTML
}

function createBibleQuoteNode(callbacks: DocumentNodeCallbacks) {
  const tr = (key: string, fallback: string) => callbacks.t?.(key) ?? fallback

  return Node.create({
    name: 'bibleQuote',
    group: 'block',
    atom: true,
    selectable: true,

    addAttributes() {
      return {
        reference: { default: '' },
        book: { default: null },
        chapter: { default: null },
        verseStart: { default: null },
        verseEnd: { default: null },
        bibleId: { default: '' },
        bibleAbbr: { default: '' },
        bibleTitle: { default: '' },
        savedText: { default: '' },
        showNumbers: { default: false },
        edited: { default: false },
        savedOnly: { default: false }
      }
    },

    parseHTML() {
      return [{ tag: 'figure[data-node="bible-quote"]' }]
    },

    renderHTML({ HTMLAttributes }) {
      const a = validateBibleQuoteAttrs(HTMLAttributes)
      const caption = a.bibleAbbr ? `${a.reference} (${a.bibleAbbr})` : a.reference
      return [
        'figure',
        mergeAttributes({
          'data-node': 'bible-quote',
          'data-reference': a.reference,
          'data-bible-id': a.bibleId,
          'data-bible-abbr': a.bibleAbbr,
          class: 'doc-bible-quote'
        }),
        ['blockquote', { class: 'doc-bible-quote-text' }, a.savedText],
        ['figcaption', { class: 'doc-bible-quote-ref' }, caption]
      ]
    },

    addNodeView() {
      return ({ node, editor, getPos }) => {
        let current = validateBibleQuoteAttrs(node.attrs as Partial<BibleQuoteAttrs>)
        let editing = false
        let swapOpen = false
        let notice: string | null = null
        let availableBibles: VerseBibleDto[] = []

        const dom = document.createElement('figure')
        dom.className = 'doc-bible-quote'
        dom.dataset.node = 'bible-quote'
        dom.setAttribute('contenteditable', 'false')

        const updateAttrs = (patch: Partial<BibleQuoteAttrs>) => {
          const pos = typeof getPos === 'function' ? getPos() : null
          if (typeof pos !== 'number') return
          const next = validateBibleQuoteAttrs({ ...current, ...patch })
          current = next
          editor.view.dispatch(editor.state.tr.setNodeMarkup(pos, undefined, next))
        }

        const render = () => {
          dom.innerHTML = ''
          dom.dataset.reference = current.reference
          dom.dataset.bibleId = current.bibleId

          const head = document.createElement('div')
          head.className = 'doc-node-head'

          const refSpan = document.createElement('strong')
          refSpan.className = 'doc-bible-quote-ref'
          refSpan.textContent = current.bibleAbbr
            ? `${current.reference} (${current.bibleAbbr})`
            : current.reference
          head.appendChild(refSpan)

          if (current.savedOnly) {
            const badge = document.createElement('span')
            badge.className = 'doc-node-badge warn'
            badge.textContent = tr('docSavedTextBadge', 'texto salvo')
            head.appendChild(badge)
          }
          if (current.edited) {
            const badge = document.createElement('span')
            badge.className = 'doc-node-badge'
            badge.textContent = tr('docEditedBadge', 'editado')
            head.appendChild(badge)
          }

          const actions = document.createElement('div')
          actions.className = 'doc-node-actions'

          if (current.book && callbacks.listVerseBibles && callbacks.fetchVerseText) {
            const swapBtn = document.createElement('button')
            swapBtn.type = 'button'
            swapBtn.className = 'doc-node-btn'
            swapBtn.textContent = tr('sermonSwapTranslation', 'Trocar tradução')
            swapBtn.setAttribute('aria-expanded', String(swapOpen))
            swapBtn.addEventListener('click', async () => {
              swapOpen = !swapOpen
              notice = null
              if (swapOpen && current.book && callbacks.listVerseBibles) {
                try {
                  availableBibles = await callbacks.listVerseBibles(current.book)
                } catch {
                  availableBibles = []
                  notice = tr('sermonSwapError', 'Não foi possível buscar o texto nesta Bíblia.')
                }
              }
              render()
            })
            actions.appendChild(swapBtn)
          }

          const editBtn = document.createElement('button')
          editBtn.type = 'button'
          editBtn.className = 'doc-node-btn'
          editBtn.textContent = editing ? tr('docApply', 'Aplicar') : tr('docEditText', 'Editar texto')
          editBtn.addEventListener('click', () => {
            editing = !editing
            render()
          })
          actions.appendChild(editBtn)

          if (current.book && current.chapter && callbacks.goToPassage) {
            const goBtn = document.createElement('button')
            goBtn.type = 'button'
            goBtn.className = 'doc-node-btn'
            goBtn.textContent = tr('sermonGoToReading', 'Ir para a leitura')
            goBtn.addEventListener('click', () => {
              if (current.book && current.chapter) {
                callbacks.goToPassage?.({
                  book: current.book,
                  chapter: current.chapter,
                  verse: current.verseStart
                })
              }
            })
            actions.appendChild(goBtn)
          }

          head.appendChild(actions)
          dom.appendChild(head)

          if (swapOpen) {
            const swapBar = document.createElement('div')
            swapBar.className = 'doc-node-swap'
            if (availableBibles.length === 0) {
              const msg = document.createElement('span')
              msg.textContent = tr('docNoBibleForBook', 'Nenhuma Bíblia disponível para este livro.')
              swapBar.appendChild(msg)
            } else {
              for (const b of availableBibles) {
                const pick = document.createElement('button')
                pick.type = 'button'
                pick.className = 'doc-node-btn'
                pick.textContent = b.abbreviation
                pick.title = b.title
                pick.addEventListener('click', async () => {
                  if (!current.book || !current.chapter || !current.verseStart || !callbacks.fetchVerseText) return
                  try {
                    const res = await callbacks.fetchVerseText({
                      book: current.book,
                      chapter: current.chapter,
                      verseStart: current.verseStart,
                      verseEnd: current.verseEnd ?? current.verseStart,
                      bibleId: b.id,
                      showNumbers: current.showNumbers
                    })
                    if (res.status === 'missing') {
                      notice = tr('docVerseMissingKeepSaved', 'Versículo ausente nesta Bíblia; mantendo texto salvo.')
                      updateAttrs({ savedOnly: true })
                    } else {
                      notice = null
                      swapOpen = false
                      updateAttrs({
                        bibleId: res.bible_id,
                        bibleAbbr: res.bible_abbr,
                        bibleTitle: res.bible_title,
                        reference: res.reference_label,
                        savedText: res.text,
                        savedOnly: false,
                        edited: false
                      })
                    }
                  } catch {
                    notice = tr('docVerseMissingKeepSaved', 'Módulo indisponível; mantendo texto salvo.')
                    updateAttrs({ savedOnly: true })
                  }
                  render()
                })
                swapBar.appendChild(pick)
              }
            }
            dom.appendChild(swapBar)
          }

          if (notice) {
            const p = document.createElement('p')
            p.className = 'doc-node-notice'
            p.setAttribute('role', 'status')
            p.textContent = notice
            dom.appendChild(p)
          }

          if (editing) {
            const area = document.createElement('textarea')
            area.className = 'doc-node-textarea'
            area.setAttribute('aria-label', tr('docEditVerseAria', 'Editar texto do versículo'))
            area.value = current.savedText
            area.rows = 3
            area.addEventListener('change', () => {
              const cleaned = sanitizePlainText(area.value, MAX_SAVED_TEXT_CHARS)
              updateAttrs({ savedText: cleaned, edited: true })
            })
            dom.appendChild(area)
          } else {
            const bq = document.createElement('blockquote')
            bq.className = 'doc-bible-quote-text'
            bq.textContent = current.savedText
            dom.appendChild(bq)
          }
        }

        render()
        return {
          dom,
          stopEvent: (event) => {
            const target = event.target as HTMLElement | null
            return Boolean(target && target.closest('button, textarea, select, input'))
          },
          update(updated) {
            if (updated.type.name !== 'bibleQuote') return false
            current = validateBibleQuoteAttrs(updated.attrs as Partial<BibleQuoteAttrs>)
            render()
            return true
          }
        }
      }
    }
  })
}

function createLexiconCardNode(callbacks: DocumentNodeCallbacks) {
  const tr = (key: string, fallback: string) => callbacks.t?.(key) ?? fallback

  const kindLabel = (kind: LexiconKeyKind): string => {
    if (kind === 'strong') return 'Strong'
    if (kind === 'louw_nida') return 'Louw-Nida'
    if (kind === 'ditat') return 'DITAT'
    return tr('tabLexicon', 'Léxico')
  }

  return Node.create({
    name: 'lexiconCard',
    group: 'block',
    atom: true,
    selectable: true,

    addAttributes() {
      return {
        moduleId: { default: '' },
        moduleTitle: { default: '' },
        key: { default: '' },
        keyKind: { default: 'strong' },
        title: { default: '' },
        lemma: { default: null },
        translit: { default: null },
        shortDef: { default: '' }
      }
    },

    parseHTML() {
      return [{ tag: 'aside[data-node="lexicon-card"]' }]
    },

    renderHTML({ HTMLAttributes }) {
      const a = validateLexiconCardAttrs(HTMLAttributes)
      const header = a.title ? `${a.key} — ${a.title}` : a.key
      return [
        'aside',
        mergeAttributes({
          'data-node': 'lexicon-card',
          'data-key': a.key,
          'data-module-id': a.moduleId,
          class: 'doc-lexicon-card'
        }),
        ['strong', { class: 'doc-lexicon-card-title' }, header],
        ['p', { class: 'doc-lexicon-card-body' }, a.shortDef]
      ]
    },

    addNodeView() {
      return ({ node }) => {
        let current = validateLexiconCardAttrs(node.attrs as Partial<LexiconCardAttrs>)
        const dom = document.createElement('aside')
        dom.className = 'doc-lexicon-card'
        dom.dataset.node = 'lexicon-card'
        dom.setAttribute('contenteditable', 'false')

        const render = () => {
          dom.innerHTML = ''
          dom.dataset.key = current.key
          dom.dataset.moduleId = current.moduleId

          const head = document.createElement('div')
          head.className = 'doc-node-head'

          const left = document.createElement('div')
          left.className = 'doc-lexicon-meta'

          const badge = document.createElement('span')
          badge.className = 'doc-node-badge'
          badge.textContent = kindLabel(current.keyKind)
          left.appendChild(badge)

          const titleEl = document.createElement('strong')
          titleEl.className = 'doc-lexicon-card-title'
          const parts = [current.key]
          if (current.lemma) parts.push(current.lemma)
          if (current.translit) parts.push(`(${current.translit})`)
          if (current.title && current.title !== current.key) parts.push(`— ${current.title}`)
          titleEl.textContent = parts.join(' ')
          left.appendChild(titleEl)

          head.appendChild(left)

          if (callbacks.openLexiconEntry && current.key) {
            const btn = document.createElement('button')
            btn.type = 'button'
            btn.className = 'doc-node-btn'
            btn.textContent = tr('docOpenEntry', 'Abrir verbete')
            btn.addEventListener('click', () => {
              callbacks.openLexiconEntry?.(current.moduleId, current.key)
            })
            head.appendChild(btn)
          }

          dom.appendChild(head)

          const body = document.createElement('p')
          body.className = 'doc-lexicon-card-body'
          body.textContent = current.shortDef
          dom.appendChild(body)

          if (current.moduleTitle) {
            const foot = document.createElement('div')
            foot.className = 'doc-lexicon-source'
            foot.textContent = current.moduleTitle
            dom.appendChild(foot)
          }
        }

        render()
        return {
          dom,
          stopEvent: (event) => {
            const target = event.target as HTMLElement | null
            return Boolean(target && target.closest('button'))
          },
          update(updated) {
            if (updated.type.name !== 'lexiconCard') return false
            current = validateLexiconCardAttrs(updated.attrs as Partial<LexiconCardAttrs>)
            render()
            return true
          }
        }
      }
    }
  })
}

function createLiveRefMark(callbacks: DocumentNodeCallbacks) {
  return Mark.create({
    name: 'liveRef',
    inclusive: false,

    addAttributes() {
      return {
        reference: { default: '' },
        book: { default: null },
        chapter: { default: null },
        verseStart: { default: null },
        verseEnd: { default: null }
      }
    },

    parseHTML() {
      return [{ tag: 'span[data-mark="live-ref"]' }]
    },

    renderHTML({ HTMLAttributes }) {
      const a = validateLiveRefAttrs(HTMLAttributes)
      return [
        'span',
        mergeAttributes({
          'data-mark': 'live-ref',
          'data-reference': a.reference,
          'data-book': a.book ?? '',
          'data-chapter': a.chapter ?? '',
          'data-verse-start': a.verseStart ?? '',
          class: 'doc-live-ref',
          role: 'link',
          tabindex: '0'
        }),
        0
      ]
    },

    onSelectionUpdate() {
      // Navegação por clique/Enter é tratada no handler de DOM do DocumentEditor.
      void callbacks
    }
  })
}

function createExegeticalNoteNode(callbacks: DocumentNodeCallbacks) {
  const tr = (key: string, fallback: string) => callbacks.t?.(key) ?? fallback

  return Node.create({
    name: 'exegeticalNote',
    group: 'block',
    content: 'block+',
    defining: true,

    addAttributes() {
      return {
        kind: { default: 'note' },
        title: { default: '' }
      }
    },

    parseHTML() {
      return [{ tag: 'aside[data-node="exegetical-note"]' }]
    },

    renderHTML({ HTMLAttributes }) {
      const kind = HTMLAttributes.kind === 'illustration' ? 'illustration' : 'note'
      const title = sanitizePlainText(HTMLAttributes.title ?? '', MAX_NOTE_TITLE_CHARS)
      return [
        'aside',
        mergeAttributes({
          'data-node': 'exegetical-note',
          'data-kind': kind,
          'data-title': title,
          class: `doc-exegetical-note doc-note-${kind}`
        }),
        0
      ]
    },

    addNodeView() {
      return ({ node, editor, getPos }) => {
        const dom = document.createElement('aside')
        dom.dataset.node = 'exegetical-note'
        const kind = node.attrs.kind === 'illustration' ? 'illustration' : 'note'
        dom.dataset.kind = kind
        dom.className = `doc-exegetical-note doc-note-${kind}`

        const head = document.createElement('div')
        head.className = 'doc-note-head'
        head.setAttribute('contenteditable', 'false')

        const titleInput = document.createElement('input')
        titleInput.type = 'text'
        titleInput.className = 'doc-note-title-input'
        titleInput.placeholder = tr('docNoteTitlePlaceholder', 'Nota exegética (título opcional)')
        titleInput.setAttribute('aria-label', tr('docNoteTitleAria', 'Título da nota exegética'))
        titleInput.value = sanitizePlainText(node.attrs.title ?? '', MAX_NOTE_TITLE_CHARS)
        titleInput.addEventListener('change', () => {
          const pos = typeof getPos === 'function' ? getPos() : null
          if (typeof pos !== 'number') return
          const clean = sanitizePlainText(titleInput.value, MAX_NOTE_TITLE_CHARS)
          editor.view.dispatch(
            editor.state.tr.setNodeMarkup(pos, undefined, { ...node.attrs, title: clean })
          )
        })
        head.appendChild(titleInput)
        dom.appendChild(head)

        const contentDOM = document.createElement('div')
        contentDOM.className = 'doc-exegetical-note-body'
        dom.appendChild(contentDOM)

        return {
          dom,
          contentDOM,
          stopEvent: (event) => event.target === titleInput,
          update(updated) {
            if (updated.type.name !== 'exegeticalNote') return false
            const nextTitle = sanitizePlainText(updated.attrs.title ?? '', MAX_NOTE_TITLE_CHARS)
            if (titleInput.value !== nextTitle && document.activeElement !== titleInput) {
              titleInput.value = nextTitle
            }
            return true
          }
        }
      }
    }
  })
}

export function createDocumentExtensions(callbacks: DocumentNodeCallbacks = {}): Extensions {
  return [
    StarterKit.configure({
      heading: { levels: [1, 2, 3] },
      link: false,
      underline: false
    }),
    Underline,
    Subscript,
    Superscript,
    TextStyle,
    Color,
    Highlight.configure({ multicolor: true }),
    TextAlign.configure({ types: ['heading', 'paragraph'] }),
    Link.configure({
      openOnClick: false,
      autolink: false,
      protocols: ['http', 'https', 'mailto'],
      validate: isSafeUrl,
      HTMLAttributes: {
        rel: 'noopener noreferrer nofollow'
      }
    }),
    Image.configure({
      inline: false,
      allowBase64: true
    }),
    Table.configure({ resizable: false }),
    TableRow,
    TableHeader,
    TableCell,
    createBibleQuoteNode(callbacks),
    createLexiconCardNode(callbacks),
    createLiveRefMark(callbacks),
    createExegeticalNoteNode(callbacks),
    createTrailingParagraphExtension()
  ]
}

const TRAILING_PARAGRAPH_KEY = new PluginKey('trailingParagraph')

function createTrailingParagraphExtension() {
  return Extension.create({
    name: 'trailingParagraph',
    addProseMirrorPlugins() {
      return [
        new Plugin({
          key: TRAILING_PARAGRAPH_KEY,
          appendTransaction(_transactions, _oldState, newState) {
            const { doc, schema } = newState
            const last = doc.lastChild
            if (last && last.type.name === 'paragraph') return null
            const paragraph = schema.nodes.paragraph?.create()
            if (!paragraph) return null
            return newState.tr.insert(doc.content.size, paragraph)
          }
        })
      ]
    },
    addKeyboardShortcuts() {
      const moveAfterNode = (afterPos: number) => {
        return this.editor.commands.command(({ state, tr, dispatch }) => {
          const { doc, schema } = state
          const next = doc.nodeAt(afterPos)
          let targetPos: number
          if (next && next.isTextblock) {
            targetPos = afterPos + 1
          } else {
            const paragraph = schema.nodes.paragraph?.create()
            if (!paragraph) return false
            tr.insert(afterPos, paragraph)
            targetPos = afterPos + 1
          }
          tr.setSelection(TextSelection.near(tr.doc.resolve(targetPos)))
          if (dispatch) dispatch(tr.scrollIntoView())
          return true
        })
      }

      return {
        ArrowDown: () => {
          const { selection } = this.editor.state
          if (selection instanceof NodeSelection) {
            return moveAfterNode(selection.to)
          }
          const { $from } = selection
          if (!selection.empty) return false
          for (let d = $from.depth; d >= 1; d--) {
            const node = $from.node(d)
            if (node.type.name === 'exegeticalNote' || node.type.name === 'table') {
              const endOfBlock = $from.end(d)
              const atEnd = $from.pos >= endOfBlock - 1
              if (atEnd) {
                return moveAfterNode($from.after(d))
              }
              return false
            }
          }
          return false
        },
        Enter: () => {
          const { selection } = this.editor.state
          if (selection instanceof NodeSelection) {
            return moveAfterNode(selection.to)
          }
          const { $from } = selection
          if (!selection.empty) return false
          for (let d = $from.depth; d >= 1; d--) {
            const node = $from.node(d)
            if (node.type.name === 'exegeticalNote') {
              const isLastChild = $from.index(d) === node.childCount - 1
              const parent = $from.parent
              if (isLastChild && parent.type.name === 'paragraph' && parent.content.size === 0) {
                return this.editor.commands.command(({ state, tr, dispatch }) => {
                  const afterNote = $from.after(d)
                  const paragraph = state.schema.nodes.paragraph?.create()
                  if (!paragraph) return false
                  tr.insert(afterNote, paragraph)
                  if (node.childCount > 1) {
                    const pFrom = $from.before($from.depth)
                    const pTo = $from.after($from.depth)
                    tr.delete(pFrom, pTo)
                    const mappedAfter = tr.mapping.map(afterNote)
                    tr.setSelection(TextSelection.near(tr.doc.resolve(mappedAfter + 1)))
                  } else {
                    tr.setSelection(TextSelection.near(tr.doc.resolve(afterNote + 1)))
                  }
                  if (dispatch) dispatch(tr.scrollIntoView())
                  return true
                })
              }
              return false
            }
          }
          return false
        }
      }
    }
  })
}

/** Exporta texto simples equivalente de cada nó (usado também na futura exportação E4d). */
export function docNodeToPlainText(node: JSONContent | null | undefined): string {
  if (!node) return ''
  if (node.type === 'text') return typeof node.text === 'string' ? node.text : ''
  if (node.type === 'hardBreak') return '\n'
  if (node.type === 'bibleQuote') {
    const a = validateBibleQuoteAttrs((node.attrs ?? {}) as Partial<BibleQuoteAttrs>)
    const suffix = a.bibleAbbr ? `${a.reference} (${a.bibleAbbr})` : a.reference
    return `“${a.savedText}” — ${suffix}`
  }
  if (node.type === 'lexiconCard') {
    const a = validateLexiconCardAttrs((node.attrs ?? {}) as Partial<LexiconCardAttrs>)
    const head = [a.key, a.lemma, a.title !== a.key ? a.title : ''].filter(Boolean).join(' ')
    const src = a.moduleTitle ? ` [${a.moduleTitle}]` : ''
    return `${head}: ${a.shortDef}${src}`.trim()
  }
  if (node.type === 'exegeticalNote') {
    const title = sanitizePlainText(node.attrs?.title ?? '', MAX_NOTE_TITLE_CHARS)
    const body = Array.isArray(node.content)
      ? node.content.map(docNodeToPlainText).filter(Boolean).join('\n')
      : ''
    return title ? `[${title}]\n${body}` : body
  }
  if (Array.isArray(node.content)) {
    const sep = node.type === 'doc' || node.type === 'blockquote' ? '\n\n' : node.type === 'bulletList' || node.type === 'orderedList' ? '\n' : ''
    return node.content.map(docNodeToPlainText).filter((s) => s.length > 0).join(sep)
  }
  return ''
}

export const AUTO_DETECT_DEBOUNCE_MS = 800

/**
 * Detecta referências bíblicas via `detectFn` (backend `rhema-refs`) na seleção,
 * em uma faixa específica ou no documento inteiro e aplica a marca `liveRef`.
 * Ignora trechos já dentro de `link` ou `liveRef` (e nós atom como `bibleQuote`).
 * Dispara uma única transação ProseMirror para que Ctrl+Z desfaça a conversão.
 */
export async function detectAndMarkReferences(
  editor: Editor,
  detectFn: (text: string) => Promise<DetectedRefDto[]>,
  scope: 'selection' | 'document' = 'document',
  rangeOverride?: { from: number; to: number },
  options?: { addToHistory?: boolean }
): Promise<number> {
  const { state } = editor
  const liveRefMark = state.schema.marks.liveRef
  const linkMark = state.schema.marks.link
  if (!liveRefMark) return 0

  const docSize = state.doc.content.size
  const from = rangeOverride
    ? Math.max(0, Math.min(rangeOverride.from, docSize))
    : scope === 'selection' && !state.selection.empty
      ? state.selection.from
      : 0
  const to = rangeOverride
    ? Math.max(from, Math.min(rangeOverride.to, docSize))
    : scope === 'selection' && !state.selection.empty
      ? state.selection.to
      : docSize

  interface TextSegment {
    utf16Start: number
    utf16End: number
    pmStart: number
  }
  interface TextBlockEntry {
    text: string
    segments: TextSegment[]
  }

  const textBlocks: TextBlockEntry[] = []
  state.doc.nodesBetween(from, to, (node, pos) => {
    if (node.isTextblock && node.textContent.trim().length > 0) {
      let text = ''
      const segments: TextSegment[] = []
      node.descendants((child, childOffset) => {
        if (child.isText && child.text) {
          const utf16Start = text.length
          text += child.text
          segments.push({
            utf16Start,
            utf16End: text.length,
            pmStart: pos + 1 + childOffset
          })
        } else if (child.type.name === 'hardBreak') {
          text += '\n'
        }
        return false
      })
      if (text.trim().length > 0 && segments.length > 0) {
        textBlocks.push({ text, segments })
      }
      return false
    }
    return true
  })

  if (textBlocks.length === 0) return 0

  const foundPerBlock: { segments: TextSegment[]; refs: DetectedRefDto[] }[] = []
  for (const block of textBlocks) {
    const found = await detectFn(block.text)
    if (found.length > 0) foundPerBlock.push({ segments: block.segments, refs: found })
  }
  if (foundPerBlock.length === 0) return 0

  const resolvePmPos = (segments: TextSegment[], utf16Offset: number): number | null => {
    for (const seg of segments) {
      if (utf16Offset >= seg.utf16Start && utf16Offset <= seg.utf16End) {
        return seg.pmStart + (utf16Offset - seg.utf16Start)
      }
    }
    return null
  }

  // Revalida sobre o estado atual do editor após as chamadas assíncronas.
  const currentState = editor.state
  const curSize = currentState.doc.content.size
  let converted = 0
  let tr = currentState.tr
  if (options?.addToHistory === false) {
    tr = tr.setMeta('addToHistory', false)
  }
  for (const block of foundPerBlock) {
    for (const ref of block.refs) {
      const markFrom = resolvePmPos(block.segments, ref.start_utf16)
      const markTo = resolvePmPos(block.segments, ref.end_utf16)
      if (markFrom === null || markTo === null) continue
      if (markFrom < from || markTo > Math.min(to, curSize) || markFrom >= markTo) continue
      if (currentState.doc.textBetween(markFrom, markTo, '') !== ref.raw) continue
      if (linkMark && currentState.doc.rangeHasMark(markFrom, markTo, linkMark)) continue
      if (currentState.doc.rangeHasMark(markFrom, markTo, liveRefMark)) continue
      const attrs = validateLiveRefAttrs({
        reference: ref.reference_label,
        book: ref.book,
        chapter: ref.chapter,
        verseStart: ref.verse_start,
        verseEnd: ref.verse_end
      })
      tr = tr.addMark(markFrom, markTo, liveRefMark.create(attrs))
      converted += 1
    }
  }
  if (converted > 0) {
    editor.view.dispatch(tr)
  }
  return converted
}

export function countWordsFromText(text: string): number {
  const trimmed = text.trim()
  if (!trimmed) return 0
  return trimmed.split(/\s+/).filter(Boolean).length
}

export function countWordsInDoc(node: JSONContent | null | undefined): number {
  if (!node) return 0
  let total = 0
  if (typeof node.text === 'string') {
    total += countWordsFromText(node.text)
  }
  if (node.type === 'bibleQuote') {
    const txt = node.attrs?.savedText ?? node.attrs?.snapshot
    if (typeof txt === 'string') total += countWordsFromText(txt)
  } else if (node.type === 'lexiconCard') {
    const txt = node.attrs?.shortDef ?? node.attrs?.snapshot
    if (typeof txt === 'string') total += countWordsFromText(txt)
  }
  if (Array.isArray(node.content)) {
    for (const child of node.content) {
      total += countWordsInDoc(child)
    }
  }
  return total
}
