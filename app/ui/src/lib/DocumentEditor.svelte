<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { Editor, type JSONContent } from '@tiptap/core'
  import DocumentToolbar from './DocumentToolbar.svelte'
  import {
    AUTO_DETECT_DEBOUNCE_MS,
    countWordsInDoc,
    createDocumentExtensions,
    detectAndMarkReferences,
    EMPTY_DOCUMENT_JSON,
    MAX_IMAGE_BYTES,
    migrateDocJsonToLatest,
    sanitizePastedHtml,
    validateBibleQuoteAttrs,
    validateLexiconCardAttrs,
    validateLiveRefAttrs,
    type BibleQuoteAttrs,
    type DocumentNodeCallbacks,
    type LexiconCardAttrs,
    type LiveRefAttrs
  } from './documentSchema'
  import type { DetectedRefDto } from './documents'
  import { extractContextTarget, isContextMenuShortcut, type ContextTargetInfo } from './contextMenu'

  export type SaveState = 'saved' | 'saving' | 'error'

  interface Props {
    content: JSONContent
    t: (key: string, values?: Record<string, string | number>) => string
    saveState?: SaveState
    readonly?: boolean
    nodeCallbacks?: DocumentNodeCallbacks
    onDetectRefsFn?: (text: string) => Promise<DetectedRefDto[]>
    autoDetectRefs?: boolean
    onToggleAutoDetectRefs?: () => void
    autoDetectDebounceMs?: number
    onChange?: (doc: JSONContent) => void
    onRetrySave?: () => void
    onSaveMedia?: (file: File) => Promise<string | null>
    onSlashTrigger?: () => void
    onContextMenu?: (info: ContextTargetInfo) => void
  }

  let {
    content,
    t,
    saveState = 'saved',
    readonly = false,
    nodeCallbacks,
    onDetectRefsFn,
    autoDetectRefs = true,
    onToggleAutoDetectRefs,
    autoDetectDebounceMs = AUTO_DETECT_DEBOUNCE_MS,
    onChange,
    onRetrySave,
    onSaveMedia,
    onSlashTrigger,
    onContextMenu
  }: Props = $props()

  let host = $state<HTMLDivElement | null>(null)
  let editor = $state<Editor | null>(null)
  let revision = $state(0)
  let wordCount = $state(0)
  let detectNotice = $state<string | null>(null)
  let suppressEmit = false
  let applyingAutoDetect = false
  let skipNextSchedule = false
  let autoDetectTimer: ReturnType<typeof setTimeout> | undefined
  let lastEditedBlock: { from: number; to: number } | null = null

  async function autoDetectInRange(
    range?: { from: number; to: number },
    options?: { addToHistory?: boolean }
  ) {
    if (!editor || !onDetectRefsFn || !autoDetectRefs || applyingAutoDetect) return
    applyingAutoDetect = true
    try {
      await detectAndMarkReferences(editor, onDetectRefsFn, 'document', range, options)
    } catch {
      // Silencioso na detecção automática para nunca atrapalhar a digitação.
    } finally {
      applyingAutoDetect = false
    }
  }

  function currentBlockRange(ed: Editor): { from: number; to: number } | null {
    const { $from: fromPos } = ed.state.selection
    if (fromPos.depth < 1) return null
    return { from: fromPos.before(fromPos.depth), to: fromPos.after(fromPos.depth) }
  }

  function scheduleAutoDetect(ed: Editor) {
    if (!autoDetectRefs || !onDetectRefsFn || applyingAutoDetect) return
    const range = currentBlockRange(ed)
    if (!range) return
    lastEditedBlock = range
    clearTimeout(autoDetectTimer)
    autoDetectTimer = setTimeout(() => {
      autoDetectTimer = undefined
      const target = lastEditedBlock
      lastEditedBlock = null
      if (target) void autoDetectInRange(target)
    }, autoDetectDebounceMs)
  }

  async function insertImageFile(file: File) {
    if (!editor || !onSaveMedia || file.size > MAX_IMAGE_BYTES) return
    const src = await onSaveMedia(file)
    if (src) {
      editor
        .chain()
        .focus()
        .insertContent([
          { type: 'image', attrs: { src, alt: file.name || '' } },
          { type: 'paragraph' }
        ])
        .run()
    }
  }

  function handleLiveRefActivate(target: EventTarget | null) {
    const el = target instanceof HTMLElement ? target.closest('[data-mark="live-ref"]') as HTMLElement | null : null
    if (!el || !nodeCallbacks?.goToPassage) return
    const book = Number.parseInt(el.dataset.book ?? '', 10)
    const chapter = Number.parseInt(el.dataset.chapter ?? '', 10)
    const verse = Number.parseInt(el.dataset.verseStart ?? '', 10)
    if (Number.isFinite(book) && book >= 1 && book <= 66 && Number.isFinite(chapter) && chapter >= 1) {
      nodeCallbacks.goToPassage({
        book,
        chapter,
        verse: Number.isFinite(verse) && verse >= 1 ? verse : null
      })
    }
  }

  export async function runDetectReferences(): Promise<number> {
    if (!editor || !onDetectRefsFn) return 0
    const { selection, doc } = editor.state
    const selectedText = selection.empty ? '' : doc.textBetween(selection.from, selection.to, ' ')
    const scope = selectedText.trim().length > 0 ? 'selection' : 'document'
    const count = await detectAndMarkReferences(editor, onDetectRefsFn, scope)
    detectNotice = t('docDetectRefsResult', { count })
    return count
  }

  onMount(() => {
    if (!host) return
    const initial = migrateDocJsonToLatest(content)
    wordCount = countWordsInDoc(initial)

    const instance = new Editor({
      element: host,
      extensions: createDocumentExtensions({ t, ...nodeCallbacks }),
      content: initial,
      editable: !readonly,
      editorProps: {
        attributes: {
          class: 'doc-prosemirror',
          lang: 'pt-BR',
          spellcheck: 'true',
          role: 'textbox',
          'aria-multiline': 'true',
          'aria-label': t('docEditorLabel')
        },
        transformPastedHTML(html) {
          return sanitizePastedHtml(html)
        },
        handleKeyDown(_view, event) {
          if (event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && onSlashTrigger) {
            const { $from: fromPos, empty } = instance.state.selection
            const before = fromPos.parent.textBetween(0, fromPos.parentOffset, undefined, '\ufffc')
            if (empty && (before === '' || /\s$/.test(before))) {
              event.preventDefault()
              onSlashTrigger()
              return true
            }
          }
          if (event.key === 'Enter' && event.target instanceof HTMLElement && event.target.closest('[data-mark="live-ref"]')) {
            event.preventDefault()
            handleLiveRefActivate(event.target)
            return true
          }
          return false
        },
        handleDOMEvents: {
          click(_view, event) {
            if (event.target instanceof HTMLElement && event.target.closest('[data-mark="live-ref"]')) {
              handleLiveRefActivate(event.target)
              return true
            }
            return false
          }
        },
        handlePaste(_view, event) {
          const items = event.clipboardData?.items
          if (items && onSaveMedia) {
            for (const item of Array.from(items)) {
              if (item.kind === 'file' && item.type.startsWith('image/')) {
                const file = item.getAsFile()
                if (file && file.size <= MAX_IMAGE_BYTES) {
                  event.preventDefault()
                  void insertImageFile(file)
                  return true
                }
              }
            }
          }
          return false
        }
      },
      onTransaction({ transaction }) {
        revision += 1
        if (autoDetectRefs && onDetectRefsFn && transaction.getMeta('paste') && transaction.docChanged) {
          let from = Number.POSITIVE_INFINITY
          let to = 0
          for (let i = 0; i < transaction.mapping.maps.length; i++) {
            transaction.mapping.maps[i].forEach((_oldStart, _oldEnd, newStart, newEnd) => {
              if (newStart < from) from = newStart
              if (newEnd > to) to = newEnd
            })
          }
          if (Number.isFinite(from) && to > from) {
            clearTimeout(autoDetectTimer)
            autoDetectTimer = undefined
            lastEditedBlock = null
            skipNextSchedule = true
            queueMicrotask(() => {
              void autoDetectInRange({ from, to }, { addToHistory: false })
            })
          }
        }
      },
      onSelectionUpdate({ editor: ed }) {
        if (!autoDetectRefs || !onDetectRefsFn || !lastEditedBlock) return
        const cur = currentBlockRange(ed)
        if (!cur || cur.from !== lastEditedBlock.from) {
          clearTimeout(autoDetectTimer)
          autoDetectTimer = undefined
          const target = lastEditedBlock
          lastEditedBlock = null
          void autoDetectInRange(target)
        }
      },
      onUpdate({ editor: ed }) {
        const json = ed.getJSON()
        wordCount = countWordsInDoc(json)
        if (!suppressEmit) {
          onChange?.(json)
          if (skipNextSchedule) {
            skipNextSchedule = false
          } else if (!applyingAutoDetect) {
            scheduleAutoDetect(ed)
          }
        }
      }
    })
    editor = instance
  })

  onDestroy(() => {
    clearTimeout(autoDetectTimer)
    editor?.destroy()
    editor = null
  })

  export function getEditor(): Editor | null {
    return editor
  }

  export function getJSON(): JSONContent {
    return editor ? editor.getJSON() : content
  }

  export function setContent(next: JSONContent) {
    if (!editor) return
    suppressEmit = true
    try {
      const migrated = migrateDocJsonToLatest(next)
      editor.commands.setContent(migrated && migrated.type === 'doc' ? migrated : EMPTY_DOCUMENT_JSON, {
        emitUpdate: false
      })
      wordCount = countWordsInDoc(editor.getJSON())
      revision += 1
    } finally {
      suppressEmit = false
    }
  }

  export function insertBibleQuote(attrs: Partial<BibleQuoteAttrs>) {
    if (!editor) return
    const valid = validateBibleQuoteAttrs(attrs)
    editor
      .chain()
      .focus()
      .insertContent([
        { type: 'bibleQuote', attrs: valid },
        { type: 'paragraph' }
      ])
      .run()
  }

  export function insertLexiconCard(attrs: Partial<LexiconCardAttrs>) {
    if (!editor) return
    const valid = validateLexiconCardAttrs(attrs)
    editor
      .chain()
      .focus()
      .insertContent([
        { type: 'lexiconCard', attrs: valid },
        { type: 'paragraph' }
      ])
      .run()
  }

  export function insertLiveRef(attrs: Partial<LiveRefAttrs>) {
    if (!editor) return
    const valid = validateLiveRefAttrs(attrs)
    editor
      .chain()
      .focus()
      .insertContent({
        type: 'text',
        text: valid.reference,
        marks: [{ type: 'liveRef', attrs: valid }]
      })
      .run()
  }

  export function insertExegeticalNote(title = '', kind: 'note' | 'illustration' = 'note') {
    if (!editor) return
    editor
      .chain()
      .focus()
      .insertContent({
        type: 'exegeticalNote',
        attrs: { kind, title },
        content: [{ type: 'paragraph' }]
      })
      .run()
  }

  export function focus() {
    editor?.commands.focus()
  }
</script>

<div class="doc-editor-root">
  <DocumentToolbar
    {editor}
    {revision}
    {t}
    onInsertImageFile={onSaveMedia ? insertImageFile : undefined}
    onDetectReferences={onDetectRefsFn ? async () => { await runDetectReferences() } : undefined}
    {autoDetectRefs}
    {onToggleAutoDetectRefs}
  />
  {#if detectNotice}
    <div class="doc-notice" role="status">{detectNotice}</div>
  {/if}
  <div class="doc-sheet-scroll">
    <div class="doc-sheet">
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        bind:this={host}
        class="doc-editor-host"
        oncontextmenu={(event) => {
          if (!onContextMenu) return
          event.preventDefault()
          onContextMenu(extractContextTarget(event, 'editor'))
        }}
        onkeydown={(event) => {
          if (!onContextMenu || !isContextMenuShortcut(event)) return
          event.preventDefault()
          onContextMenu(extractContextTarget(event, 'editor'))
        }}
      ></div>
    </div>
  </div>
  <footer class="doc-statusbar">
    <span class="doc-word-count" aria-live="polite">
      {t('docWordCount', { count: wordCount })}
    </span>
    <span
      class="doc-save-status"
      class:error={saveState === 'error'}
      role={saveState === 'error' ? 'alert' : 'status'}
    >
      {#if saveState === 'saving'}
        {t('sermonSaving')}
      {:else if saveState === 'error'}
        {#if onRetrySave}
          <button type="button" class="compact-control" onclick={onRetrySave}>
            {t('sermonSaveError')}
          </button>
        {:else}
          {t('sermonSaveError')}
        {/if}
      {:else}
        {t('sermonSaved')}
      {/if}
    </span>
  </footer>
</div>
