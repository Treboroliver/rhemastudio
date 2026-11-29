import { describe, expect, it, vi, afterEach, beforeEach } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte'
import WordsTab from './WordsTab.svelte'
import ptBR from '../i18n/pt-BR.json'
import type { VerseWordsDto } from './study'

const labels: Record<string, string> = ptBR
const t = (key: string, values?: Record<string, string | number>) => {
  let text = labels[key] ?? key
  if (values) {
    for (const [k, v] of Object.entries(values)) {
      text = text.replaceAll(`{${k}}`, String(v))
    }
  }
  return text
}

const sampleGreekDto: VerseWordsDto = {
  book: 43,
  chapter: 3,
  verse: 16,
  mode: 'interlinear',
  original_module_id: 'biz-1',
  translation_module_id: 'ara-1',
  available_originals: [
    { module_id: 'biz-1', title: 'Biz NT', abbreviation: 'BIZ', lang: 'grc', has_morph: true }
  ],
  available_translations: [
    { module_id: 'ara-1', title: 'ARA+', abbreviation: 'ARA+', lang: 'por', has_morph: false },
    { module_id: 'acf-1', title: 'ACF+', abbreviation: 'ACF+', lang: 'por', has_morph: true }
  ],
  words: [
    {
      position: 1,
      original: 'αβγδ',
      dir: 'ltr',
      transliteration: 'abgd',
      strong: 'G25',
      morph_code: 'V-AAI-3S',
      morph_short: 'Verbo, aoristo, ativo',
      morph_explanation: 'Verbo, aoristo, ativo, indicativo, 3ª singular',
      translation: 'luz'
    },
    {
      position: 2,
      original: 'εζηθ',
      dir: 'ltr',
      transliteration: 'ezeth',
      strong: 'G3056',
      morph_code: 'N-NSM',
      morph_short: 'Substantivo, nominativo',
      morph_explanation: 'Substantivo, nominativo, singular, masculino',
      translation: null
    }
  ],
  unmatched_original_count: 1,
  unmatched_translations: [{ word: 'extra', strongs: ['G99'] }]
}

const sampleHebrewDto: VerseWordsDto = {
  ...sampleGreekDto,
  book: 1,
  chapter: 1,
  verse: 1,
  original_module_id: 'tanakh-1',
  available_originals: [
    { module_id: 'tanakh-1', title: 'Tanakh+', abbreviation: 'TAN', lang: 'heb', has_morph: false }
  ],
  words: [
    {
      position: 1,
      original: 'א\u05B8\u0591בג',
      dir: 'rtl',
      transliteration: 'abg',
      strong: 'H430',
      morph_code: null,
      morph_short: null,
      morph_explanation: null,
      translation: 'estrela'
    }
  ],
  unmatched_original_count: 0,
  unmatched_translations: []
}

describe('Aba Palavras do versículo (E2b)', () => {
  beforeEach(() => {
    localStorage.clear()
  })

  afterEach(() => {
    cleanup()
  })

  it('exibe linhas, seletores, interruptores lembrados, aviso de sem par e navega por teclado/clique', async () => {
    const onSelectWord = vi.fn()
    const wordsFn = vi.fn(async () => sampleGreekDto)

    render(WordsTab, {
      props: {
        t,
        selection: { book: 43, chapter: 3, verse: 16 },
        active: true,
        onSelectWord,
        wordsFn,
        followDelay: 0
      }
    })

    expect(await screen.findByText('αβγδ')).toBeTruthy()
    expect(screen.getByText('abgd')).toBeTruthy()
    expect(screen.getByText('V-AAI-3S')).toBeTruthy()
    expect(screen.getByText('Verbo, aoristo, ativo')).toBeTruthy()
    expect(screen.getByText('luz')).toBeTruthy()
    expect(screen.getByText('1 palavra(s) do original sem par na tradução.')).toBeTruthy()
    expect(screen.getByText('extra')).toBeTruthy()

    // Clicar numa linha abre o Strong com a morfologia
    const firstRow = screen.getByRole('option', { name: /αβγδ/ })
    await fireEvent.click(firstRow)
    expect(onSelectWord).toHaveBeenCalledWith('G25', 'V-AAI-3S')

    // Navegação por teclado: seta para baixo + Enter na segunda linha
    await fireEvent.keyDown(firstRow, { key: 'ArrowDown' })
    const secondRow = screen.getByRole('option', { name: /εζηθ/ })
    await fireEvent.keyDown(secondRow, { key: 'Enter' })
    expect(onSelectWord).toHaveBeenCalledWith('G3056', 'N-NSM')

    // Interruptores Transliteração e Morfologia ocultam e persistem no localStorage
    await fireEvent.click(screen.getByLabelText('Transliteração'))
    expect(screen.queryByText('abgd')).toBeNull()
    expect(localStorage.getItem('rhema:words:showTranslit')).toBe('false')

    await fireEvent.click(screen.getByLabelText('Morfologia'))
    expect(screen.queryByText('Verbo, aoristo, ativo')).toBeNull()
    expect(localStorage.getItem('rhema:words:showMorph')).toBe('false')

    // Trocar Tradução base recarrega passando o módulo escolhido
    const transSelect = screen.getByLabelText('Tradução base') as HTMLSelectElement
    await fireEvent.change(transSelect, { target: { value: 'acf-1' } })
    expect(wordsFn).toHaveBeenLastCalledWith(43, 3, 16, 'biz-1', 'acf-1')
  })

  it('exibe hebraico em RTL com classe script-heb e remove cantilação quando desligada', async () => {
    const { container } = render(WordsTab, {
      props: {
        t,
        selection: { book: 1, chapter: 1, verse: 1 },
        active: true,
        showCantillation: false,
        onSelectWord: vi.fn(),
        wordsFn: vi.fn().mockResolvedValue(sampleHebrewDto),
        followDelay: 0
      }
    })

    const orig = await screen.findByText('א\u05B8בג')
    expect(orig.getAttribute('dir')).toBe('rtl')
    expect(orig.classList.contains('script-heb')).toBe(true)
    expect(container.textContent).not.toContain('\u0591')
  })

  it('trata estados: sem seleção, só português, versículo ausente, sem Bíblia Strong e índice em construção', async () => {
    // 1) Sem seleção
    render(WordsTab, {
      props: { t, selection: null, active: true, onSelectWord: vi.fn(), followDelay: 0 }
    })
    expect(screen.getByText('Selecione um versículo na leitura para ver as palavras.')).toBeTruthy()
    cleanup()

    // 2) Modo só português
    render(WordsTab, {
      props: {
        t,
        selection: { book: 1, chapter: 1, verse: 1 },
        active: true,
        onSelectWord: vi.fn(),
        wordsFn: vi.fn().mockResolvedValue({
          ...sampleHebrewDto,
          mode: 'portuguese_only',
          original_module_id: null,
          available_originals: []
        }),
        followDelay: 0
      }
    })
    expect(
      await screen.findByText(
        'Sem Bíblia original para este testamento — exibindo a Bíblia em português com Strong.'
      )
    ).toBeTruthy()
    cleanup()

    // 3) Versículo ausente na base
    render(WordsTab, {
      props: {
        t,
        selection: { book: 1, chapter: 1, verse: 1 },
        active: true,
        onSelectWord: vi.fn(),
        wordsFn: vi.fn().mockResolvedValue({
          ...sampleHebrewDto,
          mode: 'verse_missing_in_base',
          words: []
        }),
        followDelay: 0
      }
    })
    expect(await screen.findByText('Versículo ausente na Bíblia base escolhida.')).toBeTruthy()
    cleanup()

    // 4) Sem Bíblia com Strong
    render(WordsTab, {
      props: {
        t,
        selection: { book: 1, chapter: 1, verse: 1 },
        active: true,
        onSelectWord: vi.fn(),
        wordsFn: vi.fn().mockResolvedValue({
          ...sampleHebrewDto,
          mode: 'no_strong_bible',
          available_originals: [],
          available_translations: [],
          words: []
        }),
        followDelay: 0
      }
    })
    expect(
      await screen.findByText('Nenhuma Bíblia com números de Strong disponível para este testamento.')
    ).toBeTruthy()
    cleanup()

    // 5) Índice em construção
    render(WordsTab, {
      props: {
        t,
        selection: { book: 1, chapter: 1, verse: 1 },
        active: true,
        onSelectWord: vi.fn(),
        wordsFn: vi.fn().mockRejectedValue({ code: 'lex_index_building', message: 'building' }),
        followDelay: 0
      }
    })
    expect(
      await screen.findByText('Índice em construção — tente novamente em instantes.')
    ).toBeTruthy()
  })
})
