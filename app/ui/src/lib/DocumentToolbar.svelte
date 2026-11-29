<script lang="ts">
  import type { Editor } from '@tiptap/core'
  import { isSafeUrl, MAX_IMAGE_BYTES } from './documentSchema'

  interface Props {
    editor: Editor | null
    /** Incrementado a cada transação do editor para reavaliar estados ativos. */
    revision: number
    t: (key: string, values?: Record<string, string | number>) => string
    onInsertImageFile?: (file: File) => Promise<void>
    onDetectReferences?: () => Promise<void>
    autoDetectRefs?: boolean
    onToggleAutoDetectRefs?: () => void
  }

  let {
    editor,
    revision,
    t,
    onInsertImageFile,
    onDetectReferences,
    autoDetectRefs = true,
    onToggleAutoDetectRefs
  }: Props = $props()

  let linkPromptOpen = $state(false)
  let linkUrl = $state('')
  let linkError = $state<string | null>(null)
  let imageError = $state<string | null>(null)
  let fileInput = $state<HTMLInputElement | null>(null)

  const TEXT_COLORS = [
    { label: 'Padrão', value: '' },
    { label: 'Âmbar', value: '#d97706' },
    { label: 'Carmesim', value: '#dc2626' },
    { label: 'Azul', value: '#2563eb' },
    { label: 'Verde', value: '#15803d' }
  ]

  const HIGHLIGHT_COLORS = [
    { label: 'Sem destaque', value: '' },
    { label: 'Amarelo', value: '#fef08a' },
    { label: 'Verde', value: '#bbf7d0' },
    { label: 'Azul', value: '#bfdbfe' },
    { label: 'Rosa', value: '#fbcfe8' }
  ]

  const blockStyle = $derived.by(() => {
    void revision
    if (!editor) return 'paragraph'
    if (editor.isActive('heading', { level: 1 })) return 'h1'
    if (editor.isActive('heading', { level: 2 })) return 'h2'
    if (editor.isActive('heading', { level: 3 })) return 'h3'
    if (editor.isActive('blockquote')) return 'blockquote'
    return 'paragraph'
  })

  const active = $derived.by(() => {
    void revision
    if (!editor) {
      return {
        bold: false,
        italic: false,
        underline: false,
        strike: false,
        superscript: false,
        subscript: false,
        alignLeft: false,
        alignCenter: false,
        alignRight: false,
        alignJustify: false,
        bulletList: false,
        orderedList: false,
        link: false,
        canUndo: false,
        canRedo: false,
        canIndent: false,
        canOutdent: false,
        color: '',
        highlight: ''
      }
    }
    return {
      bold: editor.isActive('bold'),
      italic: editor.isActive('italic'),
      underline: editor.isActive('underline'),
      strike: editor.isActive('strike'),
      superscript: editor.isActive('superscript'),
      subscript: editor.isActive('subscript'),
      alignLeft: editor.isActive({ textAlign: 'left' }),
      alignCenter: editor.isActive({ textAlign: 'center' }),
      alignRight: editor.isActive({ textAlign: 'right' }),
      alignJustify: editor.isActive({ textAlign: 'justify' }),
      bulletList: editor.isActive('bulletList'),
      orderedList: editor.isActive('orderedList'),
      link: editor.isActive('link'),
      canUndo: editor.can().undo(),
      canRedo: editor.can().redo(),
      canIndent: editor.can().sinkListItem('listItem'),
      canOutdent: editor.can().liftListItem('listItem'),
      color: String(editor.getAttributes('textStyle').color || ''),
      highlight: String(editor.getAttributes('highlight').color || '')
    }
  })

  function applyBlockStyle(event: Event) {
    if (!editor) return
    const val = (event.currentTarget as HTMLSelectElement).value
    const chain = editor.chain().focus()
    if (val === 'h1') chain.setHeading({ level: 1 }).run()
    else if (val === 'h2') chain.setHeading({ level: 2 }).run()
    else if (val === 'h3') chain.setHeading({ level: 3 }).run()
    else if (val === 'blockquote') chain.toggleBlockquote().run()
    else chain.setParagraph().run()
  }

  function applyColor(event: Event) {
    if (!editor) return
    const val = (event.currentTarget as HTMLSelectElement).value
    if (!val) editor.chain().focus().unsetColor().run()
    else editor.chain().focus().setColor(val).run()
  }

  function applyHighlight(event: Event) {
    if (!editor) return
    const val = (event.currentTarget as HTMLSelectElement).value
    if (!val) editor.chain().focus().unsetHighlight().run()
    else editor.chain().focus().setHighlight({ color: val }).run()
  }

  function openLinkPrompt() {
    if (!editor) return
    linkError = null
    linkUrl = String(editor.getAttributes('link').href || '')
    linkPromptOpen = !linkPromptOpen
  }

  function applyLink(event: Event) {
    event.preventDefault()
    if (!editor) return
    const trimmed = linkUrl.trim()
    if (!trimmed) {
      editor.chain().focus().unsetLink().run()
      linkPromptOpen = false
      linkError = null
      return
    }
    if (!isSafeUrl(trimmed)) {
      linkError = t('docInvalidUrl')
      return
    }
    editor.chain().focus().extendMarkRange('link').setLink({ href: trimmed }).run()
    linkPromptOpen = false
    linkError = null
  }

  async function handleImageSelected(event: Event) {
    const input = event.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    imageError = null
    if (!file) return
    if (file.size > MAX_IMAGE_BYTES) {
      imageError = t('docImageTooLarge')
      return
    }
    if (onInsertImageFile) {
      try {
        await onInsertImageFile(file)
      } catch {
        imageError = t('docImageError')
      }
    }
  }
</script>

<div class="doc-toolbar" role="toolbar" aria-label={t('docToolbarLabel')}>
  <div class="doc-toolbar-group">
    <select
      class="doc-toolbar-select"
      aria-label={t('docBlockStyle')}
      value={blockStyle}
      onchange={applyBlockStyle}
      disabled={!editor}
    >
      <option value="paragraph">{t('docStyleNormal')}</option>
      <option value="h1">{t('docStyleH1')}</option>
      <option value="h2">{t('docStyleH2')}</option>
      <option value="h3">{t('docStyleH3')}</option>
      <option value="blockquote">{t('docStyleQuote')}</option>
    </select>
  </div>

  <div class="doc-toolbar-group">
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docBold')}
      title="{t('docBold')} (Ctrl+B)"
      aria-pressed={active.bold}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleBold().run()}
    >
      <strong>N</strong>
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docItalic')}
      title="{t('docItalic')} (Ctrl+I)"
      aria-pressed={active.italic}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleItalic().run()}
    >
      <em>I</em>
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docUnderline')}
      title="{t('docUnderline')} (Ctrl+U)"
      aria-pressed={active.underline}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleUnderline().run()}
    >
      <u>S</u>
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docStrike')}
      title={t('docStrike')}
      aria-pressed={active.strike}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleStrike().run()}
    >
      <s>T</s>
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docSuperscript')}
      title={t('docSuperscript')}
      aria-pressed={active.superscript}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleSuperscript().run()}
    >
      x<sup>2</sup>
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docSubscript')}
      title={t('docSubscript')}
      aria-pressed={active.subscript}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleSubscript().run()}
    >
      x<sub>2</sub>
    </button>
  </div>

  <div class="doc-toolbar-group">
    <select
      class="doc-toolbar-select compact"
      aria-label={t('docTextColor')}
      value={active.color}
      onchange={applyColor}
      disabled={!editor}
    >
      {#each TEXT_COLORS as c (c.value)}
        <option value={c.value}>{t('docColorPrefix')}: {c.label}</option>
      {/each}
    </select>
    <select
      class="doc-toolbar-select compact"
      aria-label={t('docHighlight')}
      value={active.highlight}
      onchange={applyHighlight}
      disabled={!editor}
    >
      {#each HIGHLIGHT_COLORS as h (h.value)}
        <option value={h.value}>{t('docHighlightPrefix')}: {h.label}</option>
      {/each}
    </select>
  </div>

  <div class="doc-toolbar-group">
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docAlignLeft')}
      title={t('docAlignLeft')}
      aria-pressed={active.alignLeft}
      disabled={!editor}
      onclick={() => editor?.chain().focus().setTextAlign('left').run()}
    >
      ⫷
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docAlignCenter')}
      title={t('docAlignCenter')}
      aria-pressed={active.alignCenter}
      disabled={!editor}
      onclick={() => editor?.chain().focus().setTextAlign('center').run()}
    >
      ≡
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docAlignRight')}
      title={t('docAlignRight')}
      aria-pressed={active.alignRight}
      disabled={!editor}
      onclick={() => editor?.chain().focus().setTextAlign('right').run()}
    >
      ⫸
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docAlignJustify')}
      title={t('docAlignJustify')}
      aria-pressed={active.alignJustify}
      disabled={!editor}
      onclick={() => editor?.chain().focus().setTextAlign('justify').run()}
    >
      ≣
    </button>
  </div>

  <div class="doc-toolbar-group">
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docBulletList')}
      title={t('docBulletList')}
      aria-pressed={active.bulletList}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleBulletList().run()}
    >
      •
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docOrderedList')}
      title={t('docOrderedList')}
      aria-pressed={active.orderedList}
      disabled={!editor}
      onclick={() => editor?.chain().focus().toggleOrderedList().run()}
    >
      1.
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docIndent')}
      title={t('docIndent')}
      disabled={!editor || !active.canIndent}
      onclick={() => editor?.chain().focus().sinkListItem('listItem').run()}
    >
      ⇥
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docOutdent')}
      title={t('docOutdent')}
      disabled={!editor || !active.canOutdent}
      onclick={() => editor?.chain().focus().liftListItem('listItem').run()}
    >
      ⇤
    </button>
  </div>

  <div class="doc-toolbar-group">
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docInsertTable')}
      title={t('docInsertTable')}
      disabled={!editor}
      onclick={() => editor?.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()}
    >
      ▦
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docInsertLink')}
      title={t('docInsertLink')}
      aria-pressed={active.link || linkPromptOpen}
      disabled={!editor}
      onclick={openLinkPrompt}
    >
      🔗
    </button>
    {#if onInsertImageFile}
      <button
        type="button"
        class="doc-tb-btn"
        aria-label={t('docInsertImage')}
        title={t('docInsertImage')}
        disabled={!editor}
        onclick={() => fileInput?.click()}
      >
        🖼
      </button>
      <input
        bind:this={fileInput}
        type="file"
        accept="image/png,image/jpeg,image/webp,image/gif"
        class="sr-only"
        tabindex="-1"
        onchange={handleImageSelected}
      />
    {/if}
  </div>

  <div class="doc-toolbar-group">
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docUndo')}
      title="{t('docUndo')} (Ctrl+Z)"
      disabled={!editor || !active.canUndo}
      onclick={() => editor?.chain().focus().undo().run()}
    >
      ↶
    </button>
    <button
      type="button"
      class="doc-tb-btn"
      aria-label={t('docRedo')}
      title="{t('docRedo')} (Ctrl+Y)"
      disabled={!editor || !active.canRedo}
      onclick={() => editor?.chain().focus().redo().run()}
    >
      ↷
    </button>
  </div>

  {#if onDetectReferences}
    <div class="doc-toolbar-group">
      <button
        type="button"
        class="doc-tb-btn doc-tb-text"
        aria-label={t('docDetectRefs')}
        title={t('docDetectRefs')}
        disabled={!editor}
        onclick={() => void onDetectReferences?.()}
      >
        {t('docDetectRefsShort')}
      </button>
      {#if onToggleAutoDetectRefs}
        <label class="doc-auto-detect-toggle" title={t('docAutoDetectRefs')}>
          <input
            type="checkbox"
            checked={autoDetectRefs}
            onchange={() => onToggleAutoDetectRefs?.()}
          />
          <span>{t('docAutoDetectRefsShort')}</span>
        </label>
      {/if}
    </div>
  {/if}
</div>

{#if linkPromptOpen}
  <form class="doc-link-bar" onsubmit={applyLink}>
    <label for="doc-link-url" class="sr-only">{t('docLinkUrlLabel')}</label>
    <input
      id="doc-link-url"
      type="url"
      bind:value={linkUrl}
      placeholder="https://…"
      class="doc-link-input"
    />
    <button type="submit" class="compact-control">{t('docApply')}</button>
    <button type="button" class="compact-control" onclick={() => (linkPromptOpen = false)}>
      {t('cancel')}
    </button>
    {#if linkError}
      <span class="doc-inline-error" role="alert">{linkError}</span>
    {/if}
  </form>
{/if}

{#if imageError}
  <div class="doc-inline-error" role="alert">{imageError}</div>
{/if}
