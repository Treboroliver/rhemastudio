import { invoke } from '@tauri-apps/api/core'
import type { JSONContent } from '@tiptap/core'
import { EMPTY_DOCUMENT_JSON } from './documentSchema'

export type DocumentKind = 'sermon' | 'exegesis' | 'note'

export interface DocumentDto {
  id: string
  title: string
  kind: DocumentKind
  passage: string
  doc_json: string
  schema_version: number
  created_at: number
  updated_at: number
  archived: boolean
}

export interface DocumentSummaryDto {
  id: string
  title: string
  kind: DocumentKind
  passage: string
  schema_version: number
  created_at: number
  updated_at: number
  archived: boolean
}

export interface DocumentVersionDto {
  id: number
  document_id: string
  created_at: number
  title: string
  schema_version: number
}

export interface MediaRecordDto {
  hash: string
  mime: string
  size: number
  rel_path: string
  created_at: number
}

export const DOC_AUTOSAVE_MS = 500

export function parseDocJson(raw: string): JSONContent {
  try {
    const parsed = JSON.parse(raw) as JSONContent
    if (parsed && parsed.type === 'doc' && Array.isArray(parsed.content)) {
      return parsed
    }
  } catch {
    // fallback seguro
  }
  return EMPTY_DOCUMENT_JSON
}

export function docList(options?: {
  includeArchived?: boolean
  kind?: DocumentKind | null
  query?: string
}): Promise<DocumentSummaryDto[]> {
  return invoke<DocumentSummaryDto[]>('doc_list', {
    includeArchived: options?.includeArchived ?? false,
    kind: options?.kind ?? null,
    query: options?.query ?? null
  })
}

export function docCreate(
  title: string,
  kind: DocumentKind = 'sermon',
  passage = ''
): Promise<DocumentDto> {
  return invoke<DocumentDto>('doc_create', { title, kind, passage })
}

export function docGet(id: string): Promise<DocumentDto> {
  return invoke<DocumentDto>('doc_get', { id })
}

export function docSave(document: DocumentDto): Promise<DocumentDto> {
  return invoke<DocumentDto>('doc_save', { document })
}

export function docDuplicate(id: string): Promise<DocumentDto> {
  return invoke<DocumentDto>('doc_duplicate', { id })
}

export function docArchive(id: string, archived = true): Promise<void> {
  return invoke<void>('doc_archive', { id, archived })
}

export function docDelete(id: string): Promise<void> {
  return invoke<void>('doc_delete', { id })
}

export function docVersions(id: string): Promise<DocumentVersionDto[]> {
  return invoke<DocumentVersionDto[]>('doc_versions', { id })
}

export function docRestore(id: string, versionId: number): Promise<DocumentDto> {
  return invoke<DocumentDto>('doc_restore', { id, versionId })
}

export interface MigrationReportDto {
  converted: number
  skipped: number
  reasons: string[]
}

export interface VerseTextDto {
  status: 'ok' | 'partial' | 'missing'
  reference_label: string
  book: number
  chapter: number
  verse_start: number
  verse_end: number
  bible_id: string
  bible_abbr: string
  bible_title: string
  show_numbers: boolean
  text: string
  missing_verses: number[]
}

export interface VerseBibleDto {
  id: string
  abbreviation: string
  title: string
  language: string | null
}

export type LexiconKeyKind = 'strong' | 'louw_nida' | 'ditat' | 'other'

export interface LexiconCardDto {
  module_id: string
  module_title: string
  key: string
  key_kind: LexiconKeyKind
  title: string
  lemma: string | null
  translit: string | null
  short_def: string
}

export interface DetectedRefDto {
  start_utf16: number
  end_utf16: number
  raw: string
  reference_label: string
  book: number
  chapter: number
  verse_start: number
  verse_end: number
}

export function verseText(params: {
  book: number
  chapter: number
  verseStart: number
  verseEnd: number
  bibleId: string
  showNumbers?: boolean
}): Promise<VerseTextDto> {
  return invoke<VerseTextDto>('verse_text', {
    book: params.book,
    chapter: params.chapter,
    verseStart: params.verseStart,
    verseEnd: params.verseEnd,
    bibleId: params.bibleId,
    showNumbers: params.showNumbers ?? null
  })
}

export function verseBibles(book: number): Promise<VerseBibleDto[]> {
  return invoke<VerseBibleDto[]>('verse_bibles', { book })
}

export function lexiconCard(
  moduleId: string,
  key: string,
  topicId?: number | null
): Promise<LexiconCardDto> {
  return invoke<LexiconCardDto>('lexicon_card', {
    moduleId,
    key,
    topicId: topicId ?? null
  })
}

export function detectReferences(text: string): Promise<DetectedRefDto[]> {
  return invoke<DetectedRefDto[]>('detect_references', { text })
}

export function docMigrateSermons(): Promise<MigrationReportDto> {
  return invoke<MigrationReportDto>('doc_migrate_sermons')
}

export async function docSaveMediaFile(file: File): Promise<string | null> {
  const buf = new Uint8Array(await file.arrayBuffer())
  const record = await invoke<MediaRecordDto>('doc_save_media', {
    mime: file.type,
    bytes: Array.from(buf)
  })
  // Gera data URL local para exibição imediata sem rede; o hash fica gravado em media/.
  let binary = ''
  for (let i = 0; i < buf.length; i++) binary += String.fromCharCode(buf[i])
  return `data:${record.mime};base64,${btoa(binary)}`
}
