import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import LexiconTab from './LexiconTab.svelte'
import type { LexRelatedDto } from './study'

afterEach(() => cleanup())

const dict: Record<string, string> = {
  lexOtherDictionaries: 'Outros dicionários ({count})',
  lexOtherDictionariesLabel: 'Outros dicionários',
  lexPrimaryEntry: 'Principal',
  lexRelDirect: 'Entradas deste número',
  lexRelLouwNida: 'Louw-Nida',
  lexRelSameLemma: 'Mesmo lema',
  lexRelCited: 'Citado em outros verbetes ({count})',
  lexShowMore: 'Mostrar mais',
  ctxCitesVerse: 'cita este versículo',
  lexiconBack: 'Voltar'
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

describe('Seções de Outros dicionários em LexiconTab', () => {
  it('agrupa por seção, destaca citações do versículo no Louw-Nida e recolhe Citado em outros verbetes com limite de 15 e teto de 50', async () => {
    const citedItems = Array.from({ length: 60 }, (_, i) => ({
      module_id: 'nidntt',
      module_title: 'NIDNTT',
      kind: 'generic',
      key: `C${i + 1}`,
      topic_id: i + 100,
      title: `Tópico ${i + 1}`,
      reason: 'citado no verbete',
      section: 'cited',
      error: null
    }))

    const relatedDto: LexRelatedDto = {
      primary: {
        key: 'G746',
        title: 'G746',
        original_word: 'ἀρχή',
        module_id: 'strong',
        module_title: 'Strong',
        degraded: false,
        nodes: [{ type: 'text', value: 'Definição sintética.' }]
      },
      related: [
        {
          module_id: 'vine',
          module_title: 'Vine',
          kind: 'strong',
          key: 'G746',
          topic_id: null,
          title: 'G746',
          reason: 'sem entrada',
          section: 'direct',
          error: 'este módulo não tem entrada para este número'
        },
        {
          module_id: 'ln',
          module_title: 'Louw-Nida',
          kind: 'louw_nida',
          key: '67.65',
          topic_id: 1,
          title: '67.65',
          reason: 'ligação do Louw-Nida',
          section: 'louw_nida',
          short_sense: 'princípio, começo',
          cites_verse: true,
          error: null
        },
        {
          module_id: 'dtnt',
          module_title: 'DTNT',
          kind: 'ditnt',
          key: 'ἄρχω G757',
          topic_id: 101,
          title: 'ἄρχω G757',
          reason: 'mesmo lema',
          section: 'same_lemma',
          error: null
        },
        ...citedItems
      ]
    }

    const loadRelatedFn = vi.fn(async () => relatedDto)

    render(LexiconTab, {
      props: {
        t,
        request: { ids: ['G746'], seq: 1 },
        contextVerse: { book: 43, chapter: 1, verse: 1 },
        onVerse: vi.fn(),
        onManageFolders: vi.fn(),
        loadRelatedFn
      }
    })

    await waitFor(() => {
      expect(screen.getByText('Outros dicionários (63) ▾')).toBeTruthy()
    })

    await fireEvent.click(screen.getByText('Outros dicionários (63) ▾'))

    expect(screen.getByText('Entradas deste número')).toBeTruthy()
    expect(screen.getByText('este módulo não tem entrada para este número')).toBeTruthy()
    expect(screen.getByText('Louw-Nida')).toBeTruthy()
    expect(screen.getByText('cita este versículo')).toBeTruthy()
    expect(screen.getByText('princípio, começo')).toBeTruthy()
    expect(screen.getByText('Mesmo lema')).toBeTruthy()

    // Citado em outros verbetes começa recolhido
    expect(screen.queryByText('NIDNTT · Tópico 1')).toBeNull()

    await fireEvent.click(screen.getByText('Citado em outros verbetes (60) ▾'))
    expect(screen.getByText('NIDNTT · Tópico 15')).toBeTruthy()
    expect(screen.queryByText('NIDNTT · Tópico 16')).toBeNull()

    // Mostrar mais até o teto global de 50 itens renderizados
    await fireEvent.click(screen.getByText('Mostrar mais'))
    expect(screen.getByText('NIDNTT · Tópico 30')).toBeTruthy()
    expect(screen.getAllByRole('option').length).toBeLessThanOrEqual(50)
  })
})
