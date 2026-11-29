<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { stripCantillation } from './bidi'
  import { asApiError } from './reader'
  import {
    COMMENTARY_FOLLOW_DELAY_MS,
    verseWords,
    type VerseWordDto,
    type VerseWordsDto
  } from './study'

  interface Props {
    t: (key: string, values?: Record<string, string | number>) => string
    selection: { book: number; chapter: number; verse: number } | null
    active?: boolean
    showCantillation?: boolean
    onSelectWord: (strong: string, morph?: string | null) => void
    wordsFn?: (
      book: number,
      chapter: number,
      verse: number,
      baseOriginal?: string | null,
      baseTranslation?: string | null
    ) => Promise<VerseWordsDto>
    followDelay?: number
  }

  const STORAGE_TRANSLIT = 'rhema:words:showTranslit'
  const STORAGE_MORPH = 'rhema:words:showMorph'

  function readPref(key: string, fallback: boolean): boolean {
    if (typeof localStorage === 'undefined') return fallback
    const raw = localStorage.getItem(key)
    if (raw === 'true') return true
    if (raw === 'false') return false
    return fallback
  }

  let {
    t,
    selection,
    active = true,
    showCantillation = false,
    onSelectWord,
    wordsFn = verseWords,
    followDelay = COMMENTARY_FOLLOW_DELAY_MS
  }: Props = $props()

  let data = $state<VerseWordsDto | null>(null)
  let loading = $state(false)
  let errorCode = $state<string | null>(null)
  let selectedOriginal = $state<string | null>(null)
  let selectedTranslation = $state<string | null>(null)
  let showTranslit = $state(readPref(STORAGE_TRANSLIT, true))
  let showMorph = $state(readPref(STORAGE_MORPH, true))
  let activeIndex = $state(0)
  let rowButtons = $state<(HTMLButtonElement | undefined)[]>([])

  let timer: ReturnType<typeof setTimeout> | undefined
  let sequence = 0

  function langLabel(lang: string): string {
    const key = `occLang_${lang}`
    const translated = t(key)
    return translated === key ? lang.toUpperCase() : translated
  }

  function displayOriginal(word: VerseWordDto): string {
    if (!word.original) return ''
    return word.dir === 'rtl' && !showCantillation
      ? stripCantillation(word.original)
      : word.original
  }

  function toggleTranslit() {
    showTranslit = !showTranslit
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(STORAGE_TRANSLIT, String(showTranslit))
    }
  }

  function toggleMorph() {
    showMorph = !showMorph
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(STORAGE_MORPH, String(showMorph))
    }
  }

  async function load(
    sel: { book: number; chapter: number; verse: number },
    orig: string | null,
    trans: string | null
  ) {
    const hasTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
    if (!hasTauri && wordsFn === verseWords) return
    const id = ++sequence
    loading = true
    errorCode = null
    try {
      const res = await wordsFn(sel.book, sel.chapter, sel.verse, orig, trans)
      if (id !== sequence) return
      data = res
      selectedOriginal = res.original_module_id
      selectedTranslation = res.translation_module_id
      activeIndex = 0
    } catch (cause) {
      if (id !== sequence) return
      data = null
      errorCode = asApiError(cause).code
    } finally {
      if (id === sequence) loading = false
    }
  }

  $effect(() => {
    const sel = selection
    const isActive = active
    clearTimeout(timer)
    if (!sel) {
      data = null
      errorCode = null
      loading = false
      return
    }
    if (!isActive) return
    untrack(() => {
      if (followDelay <= 0) {
        void load(sel, selectedOriginal, selectedTranslation)
      } else {
        timer = setTimeout(() => void load(sel, selectedOriginal, selectedTranslation), followDelay)
      }
    })
  })

  function onChangeOriginal(event: Event) {
    const next = (event.currentTarget as HTMLSelectElement).value || null
    selectedOriginal = next
    if (selection) void load(selection, next, selectedTranslation)
  }

  function onChangeTranslation(event: Event) {
    const next = (event.currentTarget as HTMLSelectElement).value || null
    selectedTranslation = next
    if (selection) void load(selection, selectedOriginal, next)
  }

  function onRowKeydown(event: KeyboardEvent, idx: number, word: VerseWordDto) {
    const len = data?.words.length ?? 0
    if (!len) return
    let next: number | null = null
    if (event.key === 'ArrowDown') next = (idx + 1) % len
    else if (event.key === 'ArrowUp') next = (idx - 1 + len) % len
    else if (event.key === 'Home') next = 0
    else if (event.key === 'End') next = len - 1
    else if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      onSelectWord(word.strong, word.morph_code)
      return
    }
    if (next !== null) {
      event.preventDefault()
      activeIndex = next
      rowButtons[next]?.focus()
    }
  }

  onDestroy(() => clearTimeout(timer))
</script>

<div class="words-tab">
  {#if !selection}
    <p class="panel-empty" role="status">{t('wordsHint')}</p>
  {:else}
    <div class="words-toolbar">
      {#if data && (data.available_originals.length > 0 || data.available_translations.length > 0)}
        <div class="words-selectors">
          {#if data.available_originals.length > 0}
            <label class="words-select-label">
              <span>{t('wordsOriginalBase')}</span>
              <select
                aria-label={t('wordsOriginalBase')}
                value={selectedOriginal ?? ''}
                onchange={onChangeOriginal}
              >
                {#each data.available_originals as opt (opt.module_id)}
                  <option value={opt.module_id}>
                    {opt.abbreviation ?? opt.title} ({langLabel(opt.lang)})
                  </option>
                {/each}
              </select>
            </label>
          {/if}
          {#if data.available_translations.length > 0}
            <label class="words-select-label">
              <span>{t('wordsTranslationBase')}</span>
              <select
                aria-label={t('wordsTranslationBase')}
                value={selectedTranslation ?? ''}
                onchange={onChangeTranslation}
              >
                {#each data.available_translations as opt (opt.module_id)}
                  <option value={opt.module_id}>
                    {opt.abbreviation ?? opt.title} ({langLabel(opt.lang)})
                  </option>
                {/each}
              </select>
            </label>
          {/if}
        </div>
      {/if}
      <div class="words-toggles">
        <label class="words-toggle">
          <input type="checkbox" checked={showTranslit} onchange={toggleTranslit} />
          <span>{t('wordsShowTranslit')}</span>
        </label>
        <label class="words-toggle">
          <input type="checkbox" checked={showMorph} onchange={toggleMorph} />
          <span>{t('wordsShowMorph')}</span>
        </label>
      </div>
    </div>

    {#if loading}
      <p class="panel-empty" role="status">{t('wordsLoading')}</p>
    {:else if errorCode === 'lex_index_building'}
      <p class="panel-empty" role="status">{t('wordsBuilding')}</p>
    {:else if errorCode}
      <p class="panel-empty" role="alert">{t('wordsError')}</p>
    {:else if data}
      {#if data.mode === 'no_strong_bible'}
        <p class="panel-empty" role="status">{t('wordsNoStrongBible')}</p>
      {:else if data.mode === 'verse_missing_in_base'}
        <p class="panel-empty" role="status">{t('wordsMissingInBase')}</p>
      {:else}
        {#if data.mode === 'portuguese_only'}
          <p class="panel-note" role="status">{t('wordsPortugueseOnly')}</p>
        {/if}
        <ul class="words-list" role="listbox" aria-label={t('wordsListLabel')}>
          {#each data.words as word, idx (`${word.position}-${word.strong}`)}
            <li role="none">
              <button
                type="button"
                role="option"
                aria-selected={idx === activeIndex}
                tabindex={idx === activeIndex ? 0 : -1}
                class="word-row"
                bind:this={rowButtons[idx]}
                onclick={() => {
                  activeIndex = idx
                  onSelectWord(word.strong, word.morph_code)
                }}
                onkeydown={(e) => onRowKeydown(e, idx, word)}
              >
                <div class="word-row-main">
                  {#if word.original}
                    <span
                      class="word-orig"
                      class:script-heb={word.dir === 'rtl'}
                      class:script-grc={word.dir === 'ltr'}
                      dir={word.dir}
                    >{displayOriginal(word)}</span>
                  {/if}
                  <span class="word-trans">
                    {word.translation ?? t('wordsNoTranslation')}
                  </span>
                </div>
                <div class="word-row-meta">
                  <code class="word-strong">{word.strong}</code>
                  {#if showTranslit && word.transliteration}
                    <span class="word-translit">{word.transliteration}</span>
                  {/if}
                  {#if showMorph && word.morph_code}
                    <span
                      class="word-morph"
                      title={word.morph_explanation ?? word.morph_code}
                    >
                      <code class="word-morph-raw">{word.morph_code}</code>
                      {#if word.morph_short && word.morph_short !== word.morph_code}
                        <span class="word-morph-short">{word.morph_short}</span>
                      {/if}
                    </span>
                  {/if}
                </div>
              </button>
            </li>
          {/each}
        </ul>

        {#if data.unmatched_original_count > 0}
          <p class="panel-note" role="status">
            {t('wordsUnmatchedOrig', { count: data.unmatched_original_count })}
          </p>
        {/if}

        {#if data.unmatched_translations.length > 0}
          <div class="words-unmatched">
            <h4 class="words-unmatched-title">{t('wordsUnmatchedPt')}</h4>
            <div class="words-unmatched-chips">
              {#each data.unmatched_translations as item, i (`${item.word}-${i}`)}
                <span class="words-unmatched-chip">
                  {item.word} <code>{item.strongs.join(', ')}</code>
                </span>
              {/each}
            </div>
          </div>
        {/if}
      {/if}
    {/if}
  {/if}
</div>

<style>
  .words-tab {
    display: flex;
    flex-direction: column;
    gap: 0.65rem;
  }

  .words-toolbar {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    padding-bottom: 0.5rem;
    border-bottom: 1px solid var(--border, rgba(128, 128, 128, 0.25));
  }

  .words-selectors {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .words-select-label {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.82rem;
  }

  .words-select-label select {
    flex: 1;
    min-width: 0;
    padding: 0.2rem 0.4rem;
    border-radius: 4px;
    border: 1px solid var(--border, rgba(128, 128, 128, 0.35));
    background: var(--surface, transparent);
    color: inherit;
    font: inherit;
  }

  .words-toggles {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    font-size: 0.82rem;
  }

  .words-toggle {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    cursor: pointer;
  }

  .words-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .word-row {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    width: 100%;
    padding: 0.45rem 0.55rem;
    border-radius: 6px;
    border: 1px solid var(--border, rgba(128, 128, 128, 0.25));
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .word-row:hover,
  .word-row:focus-visible {
    border-color: var(--accent, #c28b42);
    outline: none;
  }

  .word-row-main {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .word-orig {
    font-size: 1.05rem;
    font-weight: 500;
  }

  .word-trans {
    font-size: 0.92rem;
    font-weight: 600;
  }

  .word-row-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    font-size: 0.8rem;
    opacity: 0.82;
  }

  .word-strong {
    font-weight: 600;
  }

  .word-translit {
    font-style: italic;
  }

  .word-morph {
    border-bottom: 1px dotted currentColor;
  }

  .words-unmatched {
    margin-top: 0.25rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--border, rgba(128, 128, 128, 0.25));
  }

  .words-unmatched-title {
    margin: 0 0 0.35rem;
    font-size: 0.78rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    opacity: 0.7;
  }

  .words-unmatched-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .words-unmatched-chip {
    font-size: 0.8rem;
    padding: 0.15rem 0.45rem;
    border-radius: 999px;
    border: 1px solid var(--border, rgba(128, 128, 128, 0.3));
  }
</style>
