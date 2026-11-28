<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import { Editor, type JSONContent } from '@tiptap/core'
  import DocumentToolbar from './DocumentToolbar.svelte'
  import {
    countWordsInDoc,
    createDocumentExtensions,
    EMPTY_DOCUMENT_JSON,
    MAX_IMAGE_BYTES,
    sanitizePastedHtml
  } from './documentSchema'

  export type SaveState = 'saved' | 'saving' | 'error'

  interface Props {
    content: JSONContent
    t: (key: string, values?: Record<string, string | number>) => string
    saveState?: SaveState
    readonly?: boolean
    onChange?: (doc: JSONContent) => void
    onRetrySave?: () => void
    onSaveMedia?: (file: File) => Promise<string | null>
  }

  let {
    content,
    t,
    saveState = 'saved',
    readonly = false,
    onChange,
    onRetrySave,
    onSaveMedia
  }: Props = $props()

  let host = $state<HTMLDivElement | null>(null)
  let editor = $state<Editor | null>(null)
  let revision = $state(0)
  let wordCount = $state(0)
  let suppressEmit = false

  async function insertImageFile(file: File) {
    if (!editor || !onSaveMedia || file.size > MAX_IMAGE_BYTES) return
    const src = await onSaveMedia(file)
    if (src) {
      editor.chain().focus().setImage({ src, alt: file.name || '' }).run()
    }
  }

  onMount(() => {
    if (!host) return
    const initial = content && content.type === 'doc' ? content : EMPTY_DOCUMENT_JSON
    wordCount = countWordsInDoc(initial)

    const instance = new Editor({
      element: host,
      extensions: createDocumentExtensions(),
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
        handlePaste(_view, event) {
          const items = event.clipboardData?.items
          if (!items || !onSaveMedia) return false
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
          return false
        }
      },
      onTransaction() {
        revision += 1
      },
      onUpdate({ editor: ed }) {
        const json = ed.getJSON()
        wordCount = countWordsInDoc(json)
        if (!suppressEmit) onChange?.(json)
      }
    })
    editor = instance
  })

  onDestroy(() => {
    editor?.destroy()
    editor = null
  })

  export function getJSON(): JSONContent {
    return editor ? editor.getJSON() : content
  }

  export function setContent(next: JSONContent) {
    if (!editor) return
    suppressEmit = true
    try {
      editor.commands.setContent(next && next.type === 'doc' ? next : EMPTY_DOCUMENT_JSON, {
        emitUpdate: false
      })
      wordCount = countWordsInDoc(editor.getJSON())
      revision += 1
    } finally {
      suppressEmit = false
    }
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
  />
  <div class="doc-sheet-scroll">
    <div class="doc-sheet">
      <div bind:this={host} class="doc-editor-host"></div>
    </div>
  </div>
  <footer class="doc-statusbar">
    <span class="doc-word-count" aria-live="polite">
      {t('docWordCount', { count: wordCount })}
    </span>
    <span class="doc-save-status" class:error={saveState === 'error'} role={saveState === 'error' ? 'alert' : 'status'}>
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
