import { cleanup, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import LexiconTab from './LexiconTab.svelte'
import type { LexSearchDto, LexSearchRequest } from './study'

afterEach(() => cleanup())

const dict: Record<string, string> = {
  lexSearchPlaceholder: 'Buscar…',
  lexSearchLabel: 'Buscar no léxico',
  lexSearching: 'Buscando no léxico…',
  lexSearchEmpty: 'Nenhum resultado.',
  lexiconHint: 'Selecione um verbete.',
  morphCardLabel: 'Morfologia',
  ctxSearchLouwNida: 'Número Louw-Nida',
  ctxSearchDitat: 'Número DITAT/TWOT',
  ctxCitesVerse: 'cita este versículo',
  lexFieldKey: 'Chave',
  lexFieldRefs: 'Referência'
}

const t = (key: string) => dict[key] ?? key

function makeSearchDto(query: string, hits: LexSearchDto['groups'][number]['hits']): LexSearchDto {
  return {
    query,
    total: hits.length,
    shown: hits.length,
    interpretations: [],
    groups: hits.length
      ? [
          {
            label: 'Strong',
            module_id: hits[0].module_id,
            kind: hits[0].kind,
            is_suggestions: false,
            is_linked: false,
            hits
          }
        ]
      : [],
    notes: []
  }
}

describe('Buscar por em LexiconTab', () => {
  it('executa busca na hora e foca o primeiro resultado para grego/hebraico, Strong e português', async () => {
    const searchFn = vi.fn(async (query: string) =>
      makeSearchDto(query, [
        {
          module_id: 'strong',
          module_title: 'Strong',
          kind: 'strong',
          key: query === 'amor' ? 'G26' : query,
          topic_id: 1,
          field: 'key',
          score: 100,
          provenance: null,
          dice: null
        }
      ])
    )

    const { rerender } = render(LexiconTab, {
      props: {
        t,
        request: null,
        searchRequest: null,
        onVerse: vi.fn(),
        onManageFolders: vi.fn(),
        searchFn
      }
    })

    for (const [seq, query] of [
      [1, 'ἀγάπη'],
      [2, 'G26'],
      [3, 'amor']
    ] as const) {
      const req: LexSearchRequest = { query, seq }
      await rerender({
        t,
        request: null,
        searchRequest: req,
        onVerse: vi.fn(),
        onManageFolders: vi.fn(),
        searchFn
      })
      await waitFor(() => {
        expect(searchFn).toHaveBeenCalledWith(query, 30)
        const firstOpt = screen.getByRole('option')
        expect(document.activeElement).toBe(firstOpt)
      })
    }
  })

  it('decodifica morfologia diretamente quando mode=morph', async () => {
    const morphDecodeFn = vi.fn(async (code: string) => ({
      code,
      found: true,
      explanation: 'Classe: Substantivo · Caso: Dativo',
      module_id: 'robinson',
      module_title: 'Robinson'
    }))

    render(LexiconTab, {
      props: {
        t,
        request: null,
        searchRequest: { query: 'N-DSF', mode: 'morph', morphCode: 'N-DSF', seq: 1 },
        onVerse: vi.fn(),
        onManageFolders: vi.fn(),
        morphDecodeFn
      }
    })

    await waitFor(() => {
      expect(morphDecodeFn).toHaveBeenCalledWith('N-DSF', null)
      expect(screen.getByText('Classe: Substantivo · Caso: Dativo')).toBeTruthy()
    })
  })

  it('lista Louw-Nida (com selo cita este versículo) e DITAT/TWOT e foca o primeiro item', async () => {
    const contextOptionsFn = vi.fn(async (strongId: string) => ({
      strong: strongId,
      is_nt: strongId.startsWith('G'),
      is_ot: strongId.startsWith('H'),
      louw_nida: strongId.startsWith('G')
        ? [
            {
              module_id: 'ln',
              module_title: 'Louw-Nida',
              kind: 'louw_nida',
              key: '67.65',
              topic_id: null,
              field: 'key',
              score: 200,
              provenance: 'lema',
              dice: null,
              cites_verse: true,
              short_sense: 'princípio, começo'
            }
          ]
        : [],
      ditat: strongId.startsWith('H')
        ? [
            {
              module_id: 'ditat',
              module_title: 'DITAT',
              kind: 'ditat',
              key: '93',
              topic_id: null,
              field: 'refs',
              score: 100,
              provenance: 'citado',
              dice: null,
              cites_verse: null,
              short_sense: 'Deus'
            }
          ]
        : []
    }))

    const { rerender } = render(LexiconTab, {
      props: {
        t,
        request: null,
        searchRequest: {
          query: 'G746',
          mode: 'louw_nida',
          strongId: 'G746',
          contextVerse: { book: 43, chapter: 1, verse: 1 },
          seq: 1
        },
        onVerse: vi.fn(),
        onManageFolders: vi.fn(),
        contextOptionsFn
      }
    })

    await waitFor(() => {
      expect(screen.getByText('67.65')).toBeTruthy()
      expect(screen.getByText('cita este versículo')).toBeTruthy()
      expect(document.activeElement).toBe(screen.getByRole('option'))
    })

    await rerender({
      t,
      request: null,
      searchRequest: {
        query: 'H430',
        mode: 'ditat',
        strongId: 'H430',
        seq: 2
      },
      onVerse: vi.fn(),
      onManageFolders: vi.fn(),
      contextOptionsFn
    })

    await waitFor(() => {
      expect(screen.getByText('93')).toBeTruthy()
      expect(document.activeElement).toBe(screen.getByRole('option'))
    })
  })
})
