<script lang="ts">
  import { onDestroy, onMount } from 'svelte'
  import type { JSONContent } from '@tiptap/core'
  import DocumentEditor, { type SaveState } from './DocumentEditor.svelte'
  import DocumentSlashMenu, { type SlashBasicAction } from './DocumentSlashMenu.svelte'
  import {
    detectReferences,
    DOC_AUTOSAVE_MS,
    docArchive,
    docCreate,
    docDelete,
    docDuplicate,
    docGet,
    docList,
    docRestore,
    docSave,
    docSaveMediaFile,
    docVersions,
    lexiconCard,
    parseDocJson,
    verseBibles,
    verseText,
    type DocumentDto,
    type DocumentKind,
    type DocumentSummaryDto,
    type DocumentVersionDto
  } from './documents'
  import type { ResolveDto } from './reader'
  import type { LexSearchDto } from './study'
  import type { BibleQuoteAttrs, LexiconCardAttrs, LiveRefAttrs } from './documentSchema'
  import type { ContextTargetInfo } from './contextMenu'

  interface Props {
    t: (key: string, values?: Record<string, string | number>) => string
    language: string
    bibleOpen: boolean
    activeBibleId?: string | null
    resolveReference?: (text: string) => Promise<ResolveDto>
    searchLexicon?: (query: string, limit?: number) => Promise<LexSearchDto>
    onGoToPassage?: (target: { book: number; chapter: number; verse: number | null }) => void
    onOpenLexiconEntry?: (moduleId: string, key: string) => void
    autoDetectRefs?: boolean
    onToggleAutoDetectRefs?: () => void
    onToggleBible: () => void
    onContextMenu?: (info: ContextTargetInfo) => void
  }

  let {
    t,
    language,
    bibleOpen,
    activeBibleId = null,
    resolveReference,
    searchLexicon,
    onGoToPassage,
    onOpenLexiconEntry,
    autoDetectRefs = true,
    onToggleAutoDetectRefs,
    onToggleBible,
    onContextMenu
  }: Props = $props()

  let slashOpen = $state(false)
  let actionsMenuOpen = $state(false)

  let docs = $state<DocumentSummaryDto[]>([])
  let listLoading = $state(true)
  let listError = $state<string | null>(null)
  let searchQuery = $state('')
  let showArchived = $state(false)

  let activeDoc = $state<DocumentDto | null>(null)
  let activeContent = $state<JSONContent | null>(null)
  let saveState = $state<SaveState>('saved')
  let editorRef = $state<ReturnType<typeof DocumentEditor> | null>(null)

  let versionsOpen = $state(false)
  let versions = $state<DocumentVersionDto[]>([])
  let versionsLoading = $state(false)
  let confirmDeleteId = $state<string | null>(null)
  let statusNotice = $state<string | null>(null)

  let saveTimer: ReturnType<typeof setTimeout> | undefined
  let dirty = false
  let savingPromise: Promise<boolean> | null = null

  async function refreshList() {
    listLoading = true
    listError = null
    try {
      docs = await docList({
        includeArchived: showArchived,
        query: searchQuery.trim() || undefined
      })
    } catch {
      listError = t('docListError')
    } finally {
      listLoading = false
    }
  }

  async function flushSave(): Promise<boolean> {
    if (saveTimer) {
      clearTimeout(saveTimer)
      saveTimer = undefined
    }
    if (!dirty || !activeDoc) return true
    if (savingPromise) return savingPromise
    const snapshot: DocumentDto = { ...activeDoc }
    saveState = 'saving'
    dirty = false
    savingPromise = docSave(snapshot)
      .then((saved) => {
        if (activeDoc && activeDoc.id === saved.id) {
          activeDoc = { ...activeDoc, updated_at: saved.updated_at, created_at: saved.created_at }
        }
        saveState = 'saved'
        void refreshList()
        return true
      })
      .catch(() => {
        dirty = true
        saveState = 'error'
        return false
      })
      .finally(() => {
        savingPromise = null
      })
    return savingPromise
  }

  function scheduleSave() {
    dirty = true
    saveState = 'saving'
    if (saveTimer) clearTimeout(saveTimer)
    saveTimer = setTimeout(() => {
      saveTimer = undefined
      void flushSave()
    }, DOC_AUTOSAVE_MS)
  }

  async function openDocument(id: string) {
    if (activeDoc?.id === id) return
    await flushSave()
    versionsOpen = false
    statusNotice = null
    try {
      const loaded = await docGet(id)
      activeDoc = loaded
      activeContent = parseDocJson(loaded.doc_json)
      saveState = 'saved'
      dirty = false
    } catch {
      listError = t('docLoadError')
    }
  }

  async function createDocument(kind: DocumentKind = 'sermon') {
    await flushSave()
    statusNotice = null
    try {
      const created = await docCreate(t('docUntitled'), kind, '')
      await refreshList()
      activeDoc = created
      activeContent = parseDocJson(created.doc_json)
      saveState = 'saved'
      dirty = false
    } catch {
      listError = t('docCreateError')
    }
  }

  async function duplicateCurrent() {
    if (!activeDoc) return
    await flushSave()
    try {
      const copy = await docDuplicate(activeDoc.id)
      await refreshList()
      activeDoc = copy
      activeContent = parseDocJson(copy.doc_json)
      saveState = 'saved'
      dirty = false
    } catch {
      listError = t('sermonActionError')
    }
  }

  async function toggleArchiveCurrent() {
    if (!activeDoc) return
    await flushSave()
    const next = !activeDoc.archived
    try {
      await docArchive(activeDoc.id, next)
      activeDoc = { ...activeDoc, archived: next }
      await refreshList()
    } catch {
      listError = t('sermonActionError')
    }
  }

  async function deleteConfirmed() {
    if (!confirmDeleteId) return
    const targetId = confirmDeleteId
    confirmDeleteId = null
    try {
      await docDelete(targetId)
      if (activeDoc?.id === targetId) {
        activeDoc = null
        activeContent = null
        dirty = false
      }
      await refreshList()
    } catch {
      listError = t('sermonActionError')
    }
  }

  async function openVersions() {
    if (!activeDoc) return
    await flushSave()
    versionsOpen = !versionsOpen
    if (!versionsOpen) return
    versionsLoading = true
    try {
      versions = await docVersions(activeDoc.id)
    } catch {
      versions = []
    } finally {
      versionsLoading = false
    }
  }

  async function restoreVersion(versionId: number) {
    if (!activeDoc) return
    try {
      const restored = await docRestore(activeDoc.id, versionId)
      activeDoc = restored
      const parsed = parseDocJson(restored.doc_json)
      activeContent = parsed
      editorRef?.setContent(parsed)
      saveState = 'saved'
      dirty = false
      versionsOpen = false
      statusNotice = t('sermonRestored')
      await refreshList()
    } catch {
      statusNotice = t('sermonRestoreError')
    }
  }

  function onEditorChange(json: JSONContent) {
    if (!activeDoc) return
    activeDoc = { ...activeDoc, doc_json: JSON.stringify(json) }
    scheduleSave()
  }

  function onTitleInput(event: Event) {
    if (!activeDoc) return
    const val = (event.currentTarget as HTMLInputElement).value
    activeDoc = { ...activeDoc, title: val }
    if (val.trim()) scheduleSave()
  }

  function onPassageInput(event: Event) {
    if (!activeDoc) return
    activeDoc = { ...activeDoc, passage: (event.currentTarget as HTMLInputElement).value }
    scheduleSave()
  }

  function onKindChange(event: Event) {
    if (!activeDoc) return
    activeDoc = { ...activeDoc, kind: (event.currentTarget as HTMLSelectElement).value as DocumentKind }
    scheduleSave()
  }

  function applyBasicSlashAction(action: SlashBasicAction) {
    const ed = editorRef?.getEditor()
    if (!ed) return
    if (action === 'note') {
      editorRef?.insertExegeticalNote()
    } else if (action === 'h1') {
      ed.chain().focus().setHeading({ level: 1 }).run()
    } else if (action === 'h2') {
      ed.chain().focus().setHeading({ level: 2 }).run()
    } else if (action === 'h3') {
      ed.chain().focus().setHeading({ level: 3 }).run()
    } else if (action === 'bulletList') {
      ed.chain().focus().toggleBulletList().run()
    } else if (action === 'orderedList') {
      ed.chain().focus().toggleOrderedList().run()
    } else if (action === 'table') {
      ed.chain().focus().insertTable({ rows: 3, cols: 3, withHeaderRow: true }).run()
    } else if (action === 'blockquote') {
      ed.chain().focus().toggleBlockquote().run()
    }
  }

  export function hasOpenDocument(): boolean {
    return Boolean(activeDoc && editorRef)
  }

  export function openSlashMenu() {
    if (activeDoc) slashOpen = true
  }

  export function insertVerseAttrs(attrs: Partial<BibleQuoteAttrs>): boolean {
    if (!activeDoc || !editorRef) return false
    editorRef.insertBibleQuote(attrs)
    return true
  }

  export function insertLexiconAttrs(attrs: Partial<LexiconCardAttrs>): boolean {
    if (!activeDoc || !editorRef) return false
    editorRef.insertLexiconCard(attrs)
    return true
  }

  export async function insertVerseFromReader(
    point: { book: number; chapter: number; verse: number },
    bibleId: string
  ): Promise<{ ok: boolean; title?: string; error?: string }> {
    if (!activeDoc || !editorRef) {
      return { ok: false, error: t('docNoOpenDocument') }
    }
    const res = await verseText({
      book: point.book,
      chapter: point.chapter,
      verseStart: point.verse,
      verseEnd: point.verse,
      bibleId
    })
    if (res.status === 'missing') {
      return { ok: false, error: t('sermonVerseMissing') }
    }
    editorRef.insertBibleQuote({
      reference: res.reference_label,
      book: res.book,
      chapter: res.chapter,
      verseStart: res.verse_start,
      verseEnd: res.verse_end,
      bibleId: res.bible_id,
      bibleAbbr: res.bible_abbr,
      bibleTitle: res.bible_title,
      savedText: res.text,
      showNumbers: res.show_numbers,
      edited: false,
      savedOnly: false
    })
    return { ok: true, title: activeDoc.title }
  }

  export async function insertLexiconFromStudy(
    moduleId: string,
    key: string,
    topicId?: number | null
  ): Promise<{ ok: boolean; title?: string; error?: string }> {
    if (!activeDoc || !editorRef) {
      return { ok: false, error: t('docNoOpenDocument') }
    }
    const card = await lexiconCard(moduleId, key, topicId)
    editorRef.insertLexiconCard({
      moduleId: card.module_id,
      moduleTitle: card.module_title,
      key: card.key,
      keyKind: card.key_kind,
      title: card.title,
      lemma: card.lemma,
      translit: card.translit,
      shortDef: card.short_def
    })
    return { ok: true, title: activeDoc.title }
  }

  function formatDate(ms: number): string {
    try {
      return new Intl.DateTimeFormat(language, { dateStyle: 'short', timeStyle: 'short' }).format(new Date(ms))
    } catch {
      return String(ms)
    }
  }

  onMount(async () => {
    await refreshList()
    if (docs.length > 0 && !activeDoc) {
      await openDocument(docs[0].id)
    }
  })

  onDestroy(() => {
    void flushSave()
  })
</script>

<section class="doc-workspace" aria-label={t('docWorkspaceLabel')}>
  <aside class="doc-sidebar" aria-label={t('docListLabel')}>
    <div class="doc-sidebar-head">
      <button
        type="button"
        class="compact-control"
        aria-pressed={bibleOpen}
        onclick={onToggleBible}
      >
        {bibleOpen ? t('docHideBible') : t('docShowBible')}
      </button>
      <button type="button" class="compact-control primary" onclick={() => void createDocument('sermon')}>
        + {t('docNew')}
      </button>
    </div>

    <div class="doc-sidebar-filter">
      <input
        type="search"
        class="doc-search-input"
        placeholder={t('sermonSearch')}
        aria-label={t('sermonSearch')}
        bind:value={searchQuery}
        oninput={() => void refreshList()}
      />
      <label class="doc-archived-toggle">
        <input
          type="checkbox"
          bind:checked={showArchived}
          onchange={() => void refreshList()}
        />
        <span>{t('sermonShowArchived')}</span>
      </label>
    </div>

    {#if listError}
      <p class="doc-inline-error" role="alert">{listError}</p>
    {/if}

    <div class="doc-list" role="list">
      {#if listLoading && docs.length === 0}
        <p class="doc-list-empty">{t('loading')}</p>
      {:else if docs.length === 0}
        <p class="doc-list-empty">{t('docEmptyList')}</p>
      {:else}
        {#each docs as item (item.id)}
          <button
            type="button"
            class="doc-list-item"
            class:active={activeDoc?.id === item.id}
            onclick={() => void openDocument(item.id)}
          >
            <span class="doc-list-title">{item.title}</span>
            <span class="doc-list-meta">
              {t(`docKind_${item.kind}`)}{item.passage ? ` · ${item.passage}` : ''}{item.archived ? ` · ${t('sermonArchivedTag')}` : ''}
            </span>
          </button>
        {/each}
      {/if}
    </div>
  </aside>

  <div class="doc-main">
    {#if activeDoc && activeContent}
      <header class="doc-header">
        <div class="doc-meta-fields">
          <input
            type="text"
            class="doc-title-input"
            aria-label={t('sermonTitleLabel')}
            value={activeDoc.title}
            maxlength={200}
            oninput={onTitleInput}
          />
          <input
            type="text"
            class="doc-passage-input"
            aria-label={t('sermonBaseLabel')}
            placeholder={t('sermonBasePlaceholder')}
            value={activeDoc.passage}
            maxlength={200}
            oninput={onPassageInput}
          />
          <select
            class="doc-toolbar-select compact"
            aria-label={t('docKindLabel')}
            value={activeDoc.kind}
            onchange={onKindChange}
          >
            <option value="sermon">{t('docKind_sermon')}</option>
            <option value="exegesis">{t('docKind_exegesis')}</option>
            <option value="note">{t('docKind_note')}</option>
          </select>
        </div>

        <div class="doc-header-actions">
          <button
            type="button"
            class="compact-control doc-overflow-btn"
            aria-haspopup="menu"
            aria-expanded={actionsMenuOpen}
            aria-label={t('docMoreActions')}
            title={t('docMoreActions')}
            onclick={() => (actionsMenuOpen = !actionsMenuOpen)}
            onkeydown={(event) => {
              if (event.key === 'Escape') actionsMenuOpen = false
            }}
          >
            ⋯
          </button>
          {#if actionsMenuOpen}
            <div
              class="doc-actions-menu"
              role="menu"
              tabindex="-1"
              aria-label={t('docMoreActions')}
              onkeydown={(event) => {
                if (event.key === 'Escape') actionsMenuOpen = false
              }}
            >
              <button
                type="button"
                role="menuitem"
                class="doc-action-item"
                onclick={() => {
                  actionsMenuOpen = false
                  void openVersions()
                }}
              >
                {t('sermonVersions')}
              </button>
              <button
                type="button"
                role="menuitem"
                class="doc-action-item"
                onclick={() => {
                  actionsMenuOpen = false
                  void duplicateCurrent()
                }}
              >
                {t('sermonDuplicate')}
              </button>
              <button
                type="button"
                role="menuitem"
                class="doc-action-item"
                onclick={() => {
                  actionsMenuOpen = false
                  void toggleArchiveCurrent()
                }}
              >
                {activeDoc.archived ? t('sermonUnarchive') : t('sermonArchive')}
              </button>
              <button
                type="button"
                role="menuitem"
                class="doc-action-item danger"
                onclick={() => {
                  actionsMenuOpen = false
                  confirmDeleteId = activeDoc?.id ?? null
                }}
              >
                {t('sermonDelete')}
              </button>
            </div>
          {/if}
        </div>
      </header>

      {#if statusNotice}
        <div class="doc-notice" role="status">{statusNotice}</div>
      {/if}

      {#if confirmDeleteId === activeDoc.id}
        <div class="doc-confirm-bar" role="alertdialog" aria-label={t('docDeleteConfirm')}>
          <span>{t('docDeleteBody', { title: activeDoc.title })}</span>
          <button type="button" class="compact-control" onclick={() => void deleteConfirmed()}>
            {t('sermonDeleteConfirm')}
          </button>
          <button type="button" class="compact-control" onclick={() => (confirmDeleteId = null)}>
            {t('cancel')}
          </button>
        </div>
      {/if}

      {#if versionsOpen}
        <div class="doc-versions-drawer" role="region" aria-label={t('sermonVersions')}>
          <div class="doc-versions-head">
            <strong>{t('sermonVersions')}</strong>
            <button type="button" class="compact-control" onclick={() => (versionsOpen = false)}>
              {t('close')}
            </button>
          </div>
          {#if versionsLoading}
            <p class="doc-list-empty">{t('loading')}</p>
          {:else if versions.length === 0}
            <p class="doc-list-empty">{t('sermonVersionsEmpty')}</p>
          {:else}
            <ul class="doc-versions-list">
              {#each versions as ver (ver.id)}
                <li>
                  <span>{formatDate(ver.created_at)} — {ver.title}</span>
                  <button
                    type="button"
                    class="compact-control"
                    onclick={() => void restoreVersion(ver.id)}
                  >
                    {t('sermonRestore')}
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
      {/if}

      {#key activeDoc.id}
        <DocumentEditor
          bind:this={editorRef}
          content={activeContent}
          {t}
          {saveState}
          {onContextMenu}
          nodeCallbacks={{
            listVerseBibles: verseBibles,
            fetchVerseText: verseText,
            goToPassage: onGoToPassage,
            openLexiconEntry: onOpenLexiconEntry
          }}
          onDetectRefsFn={detectReferences}
          {autoDetectRefs}
          {onToggleAutoDetectRefs}
          onChange={onEditorChange}
          onRetrySave={() => void flushSave()}
          onSaveMedia={docSaveMediaFile}
          onSlashTrigger={() => (slashOpen = true)}
        />
      {/key}
      {#if slashOpen && resolveReference && searchLexicon}
        <DocumentSlashMenu
          {t}
          {activeBibleId}
          {resolveReference}
          {searchLexicon}
          onInsertVerse={(attrs: Partial<BibleQuoteAttrs>) => editorRef?.insertBibleQuote(attrs)}
          onInsertLexicon={(attrs: Partial<LexiconCardAttrs>) => editorRef?.insertLexiconCard(attrs)}
          onInsertLiveRef={(attrs: Partial<LiveRefAttrs>) => editorRef?.insertLiveRef(attrs)}
          onBasicAction={applyBasicSlashAction}
          onClose={() => {
            slashOpen = false
            editorRef?.focus()
          }}
        />
      {/if}
    {:else}
      <div class="doc-empty-state">
        <p>{t('docSelectOrCreate')}</p>
        <button type="button" class="compact-control primary" onclick={() => void createDocument('sermon')}>
          + {t('docNew')}
        </button>
      </div>
    {/if}
  </div>
</section>
