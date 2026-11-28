<script lang="ts">
  import { onMount } from 'svelte'
  import type { ResolveDto } from './reader'
  import type { LexSearchDto, LexSearchHitDto } from './study'
  import {
    lexiconCard,
    verseBibles,
    verseText,
    type LexiconCardDto,
    type VerseTextDto
  } from './documents'
  import type { BibleQuoteAttrs, LexiconCardAttrs, LiveRefAttrs } from './documentSchema'

  export type SlashBasicAction = 'note' | 'h1' | 'h2' | 'h3' | 'bulletList' | 'orderedList' | 'table' | 'blockquote'

  interface Props {
    t: (key: string, values?: Record<string, string | number>) => string
    activeBibleId: string | null
    resolveReference: (text: string) => Promise<ResolveDto>
    searchLexicon: (query: string, limit?: number) => Promise<LexSearchDto>
    fetchVerseText?: typeof verseText
    listVerseBibles?: typeof verseBibles
    fetchLexiconCard?: typeof lexiconCard
    onInsertVerse: (attrs: Partial<BibleQuoteAttrs>) => void
    onInsertLexicon: (attrs: Partial<LexiconCardAttrs>) => void
    onInsertLiveRef: (attrs: Partial<LiveRefAttrs>) => void
    onBasicAction: (action: SlashBasicAction) => void
    onClose: () => void
  }

  let {
    t,
    activeBibleId,
    resolveReference,
    searchLexicon,
    fetchVerseText = verseText,
    listVerseBibles = verseBibles,
    fetchLexiconCard = lexiconCard,
    onInsertVerse,
    onInsertLexicon,
    onInsertLiveRef,
    onBasicAction,
    onClose
  }: Props = $props()

  type MenuStep = 'menu' | 'verse' | 'liveRef' | 'lexicon'

  interface MenuItem {
    id: 'verse' | 'lexicon' | 'liveRef' | SlashBasicAction
    label: string
    keywords: string
  }

  const allItems = $derived<MenuItem[]>([
    { id: 'verse', label: t('docSlashVerse'), keywords: 'versiculo biblia citacao passagem' },
    { id: 'lexicon', label: t('docSlashLexicon'), keywords: 'lexico strong grego hebraico cartao dicionario' },
    { id: 'liveRef', label: t('docSlashLiveRef'), keywords: 'referencia viva link passagem' },
    { id: 'note', label: t('docSlashNote'), keywords: 'nota exegetica destaque observacao' },
    { id: 'h1', label: t('docStyleH1'), keywords: 'titulo h1 cabecalho' },
    { id: 'h2', label: t('docStyleH2'), keywords: 'titulo h2 subtitulo' },
    { id: 'h3', label: t('docStyleH3'), keywords: 'titulo h3' },
    { id: 'bulletList', label: t('docBulletList'), keywords: 'lista marcadores topicos' },
    { id: 'orderedList', label: t('docOrderedList'), keywords: 'lista numerada numeros' },
    { id: 'table', label: t('docInsertTable'), keywords: 'tabela grade' },
    { id: 'blockquote', label: t('docStyleQuote'), keywords: 'citacao bloco' }
  ])

  let step = $state<MenuStep>('menu')
  let filter = $state('')
  let selectedIndex = $state(0)
  let inputEl = $state<HTMLInputElement | null>(null)

  let refQuery = $state('')
  let refResult = $state<ResolveDto | null>(null)
  let refLoading = $state(false)
  let stepError = $state<string | null>(null)

  let lexQuery = $state('')
  let lexHits = $state<LexSearchHitDto[]>([])
  let lexLoading = $state(false)

  let debounceTimer: ReturnType<typeof setTimeout> | undefined

  const filteredItems = $derived.by(() => {
    const q = filter.trim().toLowerCase()
    if (!q) return allItems
    return allItems.filter(
      (item) => item.label.toLowerCase().includes(q) || item.keywords.includes(q)
    )
  })

  const refOptions = $derived.by(() => {
    if (!refResult) return []
    const out: {
      label: string
      book: number
      chapter: number
      verseStart: number
      verseEnd: number
    }[] = []
    for (const r of refResult.ranges) {
      out.push({
        label: r.label,
        book: r.start.book,
        chapter: r.start.chapter,
        verseStart: r.start.verse,
        verseEnd: r.start.chapter === r.end.chapter ? r.end.verse : r.start.verse
      })
    }
    for (const s of refResult.suggestions) {
      if (s.range && !out.some((x) => x.label === s.range!.label)) {
        out.push({
          label: s.range.label,
          book: s.range.start.book,
          chapter: s.range.start.chapter,
          verseStart: s.range.start.verse,
          verseEnd: s.range.start.chapter === s.range.end.chapter ? s.range.end.verse : s.range.start.verse
        })
      }
    }
    return out
  })

  function focusInput() {
    setTimeout(() => inputEl?.focus(), 0)
  }

  onMount(focusInput)

  function chooseMenuItem(item: MenuItem) {
    stepError = null
    selectedIndex = 0
    if (item.id === 'verse' || item.id === 'liveRef') {
      step = item.id
      refQuery = ''
      refResult = null
      focusInput()
    } else if (item.id === 'lexicon') {
      step = 'lexicon'
      lexQuery = ''
      lexHits = []
      focusInput()
    } else {
      onBasicAction(item.id)
      onClose()
    }
  }

  function scheduleRefResolve() {
    clearTimeout(debounceTimer)
    stepError = null
    const q = refQuery.trim()
    if (!q) {
      refResult = null
      return
    }
    debounceTimer = setTimeout(async () => {
      refLoading = true
      try {
        refResult = await resolveReference(q)
        selectedIndex = 0
      } catch {
        stepError = t('sermonVerseError')
      } finally {
        refLoading = false
      }
    }, 120)
  }

  function scheduleLexSearch() {
    clearTimeout(debounceTimer)
    stepError = null
    const q = lexQuery.trim()
    if (!q) {
      lexHits = []
      return
    }
    debounceTimer = setTimeout(async () => {
      lexLoading = true
      try {
        const res = await searchLexicon(q, 20)
        lexHits = res.groups.flatMap((g) => g.hits).slice(0, 20)
        selectedIndex = 0
      } catch {
        stepError = t('lexSearchError')
      } finally {
        lexLoading = false
      }
    }, 150)
  }

  async function pickRefOption(opt: (typeof refOptions)[number]) {
    stepError = null
    if (step === 'liveRef') {
      onInsertLiveRef({
        reference: opt.label,
        book: opt.book,
        chapter: opt.chapter,
        verseStart: opt.verseStart,
        verseEnd: opt.verseEnd
      })
      onClose()
      return
    }
    try {
      let targetBibleId = activeBibleId
      if (!targetBibleId) {
        const bibles = await listVerseBibles(opt.book)
        targetBibleId = bibles[0]?.id ?? null
      }
      if (!targetBibleId) {
        stepError = t('sermonVerseNoBible')
        return
      }
      const res: VerseTextDto = await fetchVerseText({
        book: opt.book,
        chapter: opt.chapter,
        verseStart: opt.verseStart,
        verseEnd: opt.verseEnd,
        bibleId: targetBibleId
      })
      if (res.status === 'missing') {
        stepError = t('sermonVerseMissing')
        return
      }
      onInsertVerse({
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
      onClose()
    } catch {
      stepError = t('sermonVerseError')
    }
  }

  async function pickLexHit(hit: LexSearchHitDto) {
    stepError = null
    try {
      const card: LexiconCardDto = await fetchLexiconCard(hit.module_id, hit.key, hit.topic_id)
      onInsertLexicon({
        moduleId: card.module_id,
        moduleTitle: card.module_title,
        key: card.key,
        keyKind: card.key_kind,
        title: card.title,
        lemma: card.lemma,
        translit: card.translit,
        shortDef: card.short_def
      })
      onClose()
    } catch {
      stepError = t('sermonLexiconError')
    }
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      if (step !== 'menu') {
        step = 'menu'
        selectedIndex = 0
        focusInput()
      } else {
        onClose()
      }
      return
    }
    const len =
      step === 'menu'
        ? filteredItems.length
        : step === 'lexicon'
          ? lexHits.length
          : refOptions.length

    if (event.key === 'ArrowDown' && len > 0) {
      event.preventDefault()
      selectedIndex = (selectedIndex + 1) % len
    } else if (event.key === 'ArrowUp' && len > 0) {
      event.preventDefault()
      selectedIndex = (selectedIndex - 1 + len) % len
    } else if (event.key === 'Enter') {
      event.preventDefault()
      if (step === 'menu' && filteredItems[selectedIndex]) {
        chooseMenuItem(filteredItems[selectedIndex])
      } else if ((step === 'verse' || step === 'liveRef') && refOptions[selectedIndex]) {
        void pickRefOption(refOptions[selectedIndex])
      } else if (step === 'lexicon' && lexHits[selectedIndex]) {
        void pickLexHit(lexHits[selectedIndex])
      }
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="doc-slash-backdrop" role="dialog" aria-modal="true" tabindex="-1" aria-label={t('docSlashMenuLabel')} onkeydown={onKeydown}>
  <div class="doc-slash-card">
    {#if step === 'menu'}
      <input
        bind:this={inputEl}
        type="text"
        class="doc-slash-input"
        placeholder={t('docSlashPlaceholder')}
        aria-label={t('docSlashPlaceholder')}
        bind:value={filter}
        oninput={() => (selectedIndex = 0)}
      />
      <ul class="doc-slash-list" role="listbox">
        {#each filteredItems as item, idx (item.id)}
          <li role="option" aria-selected={idx === selectedIndex}>
            <button
              type="button"
              class="doc-slash-item"
              class:selected={idx === selectedIndex}
              onclick={() => chooseMenuItem(item)}
            >
              {item.label}
            </button>
          </li>
        {/each}
        {#if filteredItems.length === 0}
          <li class="doc-slash-empty">{t('docSlashEmpty')}</li>
        {/if}
      </ul>
    {:else if step === 'verse' || step === 'liveRef'}
      <div class="doc-slash-subhead">
        <strong>{step === 'verse' ? t('docSlashVerse') : t('docSlashLiveRef')}</strong>
        <button type="button" class="compact-control" onclick={() => ((step = 'menu'), focusInput())}>
          {t('back')}
        </button>
      </div>
      <input
        bind:this={inputEl}
        type="text"
        class="doc-slash-input"
        placeholder={t('sermonVerseRefPlaceholder')}
        aria-label={t('sermonVerseRefLabel')}
        bind:value={refQuery}
        oninput={scheduleRefResolve}
      />
      {#if refLoading}
        <p class="doc-slash-empty">{t('sermonVerseLoading')}</p>
      {/if}
      {#if stepError}
        <p class="doc-inline-error" role="alert">{stepError}</p>
      {/if}
      <ul class="doc-slash-list" role="listbox">
        {#each refOptions as opt, idx (`${opt.book}-${opt.chapter}-${opt.verseStart}-${opt.verseEnd}`)}
          <li role="option" aria-selected={idx === selectedIndex}>
            <button
              type="button"
              class="doc-slash-item"
              class:selected={idx === selectedIndex}
              onclick={() => void pickRefOption(opt)}
            >
              {opt.label}
            </button>
          </li>
        {/each}
      </ul>
    {:else}
      <div class="doc-slash-subhead">
        <strong>{t('docSlashLexicon')}</strong>
        <button type="button" class="compact-control" onclick={() => ((step = 'menu'), focusInput())}>
          {t('back')}
        </button>
      </div>
      <input
        bind:this={inputEl}
        type="text"
        class="doc-slash-input"
        placeholder={t('lexSearchPlaceholder')}
        aria-label={t('lexSearchLabel')}
        bind:value={lexQuery}
        oninput={scheduleLexSearch}
      />
      {#if lexLoading}
        <p class="doc-slash-empty">{t('lexiconLoading')}</p>
      {/if}
      {#if stepError}
        <p class="doc-inline-error" role="alert">{stepError}</p>
      {/if}
      <ul class="doc-slash-list" role="listbox">
        {#each lexHits as hit, idx (`${hit.module_id}-${hit.key}-${hit.topic_id ?? idx}`)}
          <li role="option" aria-selected={idx === selectedIndex}>
            <button
              type="button"
              class="doc-slash-item"
              class:selected={idx === selectedIndex}
              onclick={() => void pickLexHit(hit)}
            >
              <span>{hit.key}</span>
              <span class="doc-slash-meta">{hit.module_title}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>
