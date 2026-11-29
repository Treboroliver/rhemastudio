import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import LexiconTab from './LexiconTab.svelte'
import type { StrongOccurrencesDto } from './study'

afterEach(() => cleanup())

const dict: Record<string, string> = {
  occToggle: 'Ocorrências',
  occBibleLabel: 'Bíblia',
  occSummary: '{verses} versículos · {occurrences} ocorrências',
  occByBook: 'Por livro',
  occReferences: 'Referências',
  occBookFilter: 'Filtro: {book} ✕',
  occLang_por: 'PT',
  occTranslations: 'Traduções'
}

const t = (key: string, values?: Record<string, string | number>) => {
  let out = dict[key] ?? key
  if (values) {
    for (const [k, v] of Object.entries(values)) {
      out = out.replace(`{${k}}`, String(v))
    }
  }
  return out
}

describe('Ocorrências dinâmicas em LexiconTab', () => {
  it('oculta Bíblias com 0 ocorrências e filtra referências ao clicar na barra do livro', async () => {
    const occDto: StrongOccurrencesDto = {
      strong: 'G25',
      selected_module_id: 'ara',
      bibles: [
        { module_id: 'ara', title: 'ARA+', abbreviation: 'ARA+', lang: 'por', total_verses: 10, total_occurrences: 12 },
        { module_id: 'tanakh', title: 'Tanakh+', abbreviation: 'TAN', lang: 'heb', total_verses: 0, total_occurrences: 0 }
      ],
      total_verses: 10,
      total_occurrences: 12,
      page: 1,
      page_size: 20,
      total_pages: 1,
      by_book: [
        { book: 40, verses: 4, occurrences: 5 },
        { book: 43, verses: 6, occurrences: 7 }
      ],
      items: [
        { book: 40, chapter: 5, verse: 43, n: 1 },
        { book: 43, chapter: 3, verse: 16, n: 1 }
      ]
    }

    const occurrencesFn = vi.fn(async () => occDto)
    const translationsFn = vi.fn(async () => ({
      strong: 'G25',
      module_id: 'ara',
      total: 12,
      total_occurrences: 12,
      items: [
        { word: 'amar', n: 8, percent: 80.0 },
        { word: 'gostar', n: 2, percent: 20.0 }
      ]
    }))

    const loadRelatedFn = vi.fn(async () => ({
      primary: {
        key: 'G25',
        title: 'G25',
        original_word: 'ἀγαπάω',
        module_id: 'strong',
        module_title: 'Strong',
        degraded: false,
        nodes: [{ type: 'text' as const, value: 'Amar.' }]
      },
      related: []
    }))

    const onVerse = vi.fn()
    render(LexiconTab, {
      props: {
        t,
        books: [
          { number: 40, abbreviation: 'Mt' },
          { number: 43, abbreviation: 'Jo' }
        ],
        request: { ids: ['G25'], seq: 1 },
        onVerse,
        onManageFolders: vi.fn(),
        loadRelatedFn,
        occurrencesFn,
        translationsFn
      }
    })

    await waitFor(() => {
      expect(screen.getByText('Mt 5:43')).toBeTruthy()
      expect(screen.getByText('Jo 3:16')).toBeTruthy()
    })

    // Bíblia com 0 ocorrências ocultada do seletor
    expect(screen.queryByText(/TAN/)).toBeNull()
    expect(screen.getByText(/ARA\+/)).toBeTruthy()

    // Clicar na barra de Jo filtra para Jo 3:16
    const joBtn = screen.getByRole('button', { name: /^Jo\s+7$/ })
    await fireEvent.click(joBtn)
    expect(joBtn.getAttribute('aria-pressed')).toBe('true')
    expect(screen.getByText('Filtro: Jo ✕')).toBeTruthy()
    expect(screen.queryByText('Mt 5:43')).toBeNull()
    expect(screen.getByText('Jo 3:16')).toBeTruthy()

    // Clicar novamente limpa o filtro
    await fireEvent.click(joBtn)
    expect(joBtn.getAttribute('aria-pressed')).toBe('false')
    expect(screen.getByText('Mt 5:43')).toBeTruthy()

    // Gráfico de Traduções mais usadas espelha os chips e é acessível por teclado
    const transChart = screen.getByRole('list', { name: 'Traduções' })
    expect(transChart).toBeTruthy()
    expect(screen.getByRole('button', { name: 'amar: 8 (80.0%)' })).toBeTruthy()

    // Clicar numa ocorrência navega na Bíblia ativa sem trocar de Bíblia (sem moduleId)
    await fireEvent.click(screen.getByRole('button', { name: 'Jo 3:16' }))
    expect(onVerse).toHaveBeenCalledWith({ book: 43, chapter: 3, verse: 16 })
  })
})
