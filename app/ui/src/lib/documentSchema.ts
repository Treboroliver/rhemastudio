import { Node, mergeAttributes, type Extensions, type JSONContent } from '@tiptap/core'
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

export const DOCUMENT_SCHEMA_VERSION = 1
export const MAX_IMAGE_BYTES = 10 * 1024 * 1024

export const EMPTY_DOCUMENT_JSON: JSONContent = {
  type: 'doc',
  content: [{ type: 'paragraph' }]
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

const SAFE_COLOR_RE = /^(#[0-9a-f]{3,8}|rgb\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*\)|rgba\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*(0|1|0?\.\d+)\s*\)|[a-z]{3,20})$/i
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

/**
 * Sanitiza HTML colado do Word ou da web: remove scripts, manipuladores de evento,
 * estilos perigosos, URLs fora de http/https/mailto e imagens remotas.
 */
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

export const BibleQuoteNode = Node.create({
  name: 'bibleQuote',
  group: 'block',
  atom: true,
  selectable: true,

  addAttributes() {
    return {
      reference: { default: '' },
      moduleId: { default: '' },
      moduleAbbr: { default: '' },
      snapshot: { default: '' },
      book: { default: null },
      chapter: { default: null },
      verseStart: { default: null },
      verseEnd: { default: null }
    }
  },

  parseHTML() {
    return [{ tag: 'figure[data-node="bible-quote"]' }]
  },

  renderHTML({ HTMLAttributes }) {
    const refText = String(HTMLAttributes.reference || '')
    const abbr = String(HTMLAttributes.moduleAbbr || '')
    const caption = abbr ? `${refText} (${abbr})` : refText
    const snapshot = String(HTMLAttributes.snapshot || '')
    return [
      'figure',
      mergeAttributes(
        {
          'data-node': 'bible-quote',
          'data-reference': refText,
          'data-module-id': String(HTMLAttributes.moduleId || ''),
          'data-module-abbr': abbr,
          class: 'doc-bible-quote'
        },
        HTMLAttributes.book ? { 'data-book': String(HTMLAttributes.book) } : {}
      ),
      ['blockquote', { class: 'doc-bible-quote-text' }, snapshot],
      ['figcaption', { class: 'doc-bible-quote-ref' }, caption]
    ]
  }
})

export const LexiconCardNode = Node.create({
  name: 'lexiconCard',
  group: 'block',
  atom: true,
  selectable: true,

  addAttributes() {
    return {
      strongId: { default: '' },
      moduleId: { default: '' },
      title: { default: '' },
      snapshot: { default: '' }
    }
  },

  parseHTML() {
    return [{ tag: 'aside[data-node="lexicon-card"]' }]
  },

  renderHTML({ HTMLAttributes }) {
    const strongId = String(HTMLAttributes.strongId || '')
    const title = String(HTMLAttributes.title || '')
    const header = title ? `${strongId} — ${title}` : strongId
    const snapshot = String(HTMLAttributes.snapshot || '')
    return [
      'aside',
      mergeAttributes({
        'data-node': 'lexicon-card',
        'data-strong-id': strongId,
        'data-module-id': String(HTMLAttributes.moduleId || ''),
        class: 'doc-lexicon-card'
      }),
      ['strong', { class: 'doc-lexicon-card-title' }, header],
      ['p', { class: 'doc-lexicon-card-body' }, snapshot]
    ]
  }
})

export const LiveRefNode = Node.create({
  name: 'liveRef',
  group: 'inline',
  inline: true,
  atom: true,
  selectable: true,

  addAttributes() {
    return {
      reference: { default: '' },
      book: { default: null },
      chapter: { default: null },
      verse: { default: null }
    }
  },

  parseHTML() {
    return [{ tag: 'span[data-node="live-ref"]' }]
  },

  renderHTML({ HTMLAttributes }) {
    const refText = String(HTMLAttributes.reference || '')
    return [
      'span',
      mergeAttributes({
        'data-node': 'live-ref',
        'data-reference': refText,
        class: 'doc-live-ref'
      }),
      refText
    ]
  }
})

export const ExegeticalNoteNode = Node.create({
  name: 'exegeticalNote',
  group: 'block',
  content: 'block+',
  defining: true,

  addAttributes() {
    return {
      kind: { default: 'note' }
    }
  },

  parseHTML() {
    return [{ tag: 'aside[data-node="exegetical-note"]' }]
  },

  renderHTML({ HTMLAttributes }) {
    const kind = HTMLAttributes.kind === 'illustration' ? 'illustration' : 'note'
    return [
      'aside',
      mergeAttributes({
        'data-node': 'exegetical-note',
        'data-kind': kind,
        class: `doc-exegetical-note doc-note-${kind}`
      }),
      0
    ]
  }
})

export function createDocumentExtensions(): Extensions {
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
    BibleQuoteNode,
    LexiconCardNode,
    LiveRefNode,
    ExegeticalNoteNode
  ]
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
  if (node.type === 'bibleQuote' || node.type === 'lexiconCard') {
    const snap = node.attrs?.snapshot
    if (typeof snap === 'string') total += countWordsFromText(snap)
  }
  if (Array.isArray(node.content)) {
    for (const child of node.content) {
      total += countWordsInDoc(child)
    }
  }
  return total
}
