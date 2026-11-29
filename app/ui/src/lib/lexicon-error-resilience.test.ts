import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import LexiconTab from './LexiconTab.svelte'
import type { LexiconEntryDto, LexRelatedDto } from './study'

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
  lexiconBack: 'Voltar',
  lexiconError: 'Não foi possível abrir este verbete.',
  lexiconEntryNotFound: 'Verbete não encontrado.',
  retry: 'Tentar novamente'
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

const primaryStrong: LexiconEntryDto = {
  key: 'G3056',
  title: 'G3056',
  original_word: 'λόγος',
  module_id: 'strong',
  module_title: 'Strong',
  degraded: false,
  nodes: [{ type: 'text', value: 'Definição sintética Strong.' }]
}

const dtntEntry: LexiconEntryDto = {
  key: 'G3056',
  title: 'DTNT λόγος',
  original_word: 'λόγος',
  module_id: 'dtnt',
  module_title: 'Dicionário Teológico do Novo Testamento',
  degraded: false,
  nodes: [{ type: 'text', value: 'Verbete sintético DTNT.' }]
}

const relatedDto: LexRelatedDto = {
  primary: primaryStrong,
  related: [
    {
      module_id: 'dtnt',
      module_title: 'Dicionário Teológico do Novo Testamento',
      kind: 'generic',
      key: 'A'.repeat(250),
      topic_id: 430,
      title: 'λόγος',
      reason: 'mesmo lema',
      section: 'same_lemma',
      error: null
    },
    {
      module_id: 'other',
      module_title: 'Outro Léxico',
      kind: 'strong',
      key: 'G3056',
      topic_id: 10,
      title: 'G3056',
      reason: 'chave Strong',
      section: 'direct',
      error: null
    }
  ]
}

describe('Resiliência de erros em LexiconTab (A3a)', () => {
  it('mantém Outros dicionários visível ao falhar verbete, oculta Tentar novamente em invalid_argument e permite voltar ou trocar', async () => {
    const loadRelatedFn = vi.fn().mockResolvedValue(relatedDto)
    const loadEntryFn = vi.fn().mockImplementation(async (moduleId: string) => {
      if (moduleId === 'dtnt') {
        throw { code: 'invalid_argument', message: 'invalid_argument' }
      }
      return {
        ...primaryStrong,
        module_id: moduleId,
        module_title: 'Outro Léxico',
        nodes: [{ type: 'text', value: 'Conteúdo alternativo sintético.' }]
      }
    })

    render(LexiconTab, {
      props: {
        t,
        request: { ids: ['G3056'], seq: 1 },
        loadRelatedFn,
        loadEntryFn,
        onVerse: vi.fn(),
        onManageFolders: vi.fn()
      }
    })

    await waitFor(() => {
      expect(screen.getByText('Definição sintética Strong.')).toBeTruthy()
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Outros dicionários' }))
    await fireEvent.click(
      screen.getByRole('option', { name: /Dicionário Teológico do Novo Testamento/i })
    )

    await waitFor(() => {
      expect(screen.getByText('Não foi possível abrir este verbete.')).toBeTruthy()
    })

    // Não deve exibir Tentar novamente para invalid_argument
    expect(screen.queryByRole('button', { name: 'Tentar novamente' })).toBeNull()

    // Seletor Outros dicionários deve permanecer visível mesmo no estado de erro
    const switcher = screen.getByRole('button', { name: 'Outros dicionários' })
    expect(switcher).toBeTruthy()
    await fireEvent.click(switcher)

    // Item que falhou fica marcado/desabilitado e permite escolher outro
    const dtntOption = screen.getByRole('option', {
      name: /Dicionário Teológico do Novo Testamento/i
    }) as HTMLButtonElement
    expect(dtntOption.disabled).toBe(true)

    await fireEvent.click(screen.getByRole('option', { name: /Outro Léxico/i }))
    await waitFor(() => {
      expect(screen.getByText('Conteúdo alternativo sintético.')).toBeTruthy()
    })
  })

  it('passa automaticamente para o próximo disponível quando o dicionário preferido falha no load', async () => {
    const loadRelatedFn = vi.fn().mockImplementation(async (arg: { strongId?: string }) => {
      if (arg?.strongId === 'G25') {
        return {
          primary: { ...primaryStrong, key: 'G25', title: 'G25' },
          related: [
            {
              module_id: 'dtnt',
              module_title: 'Dicionário Teológico do Novo Testamento',
              kind: 'generic',
              key: 'G25',
              topic_id: 1603,
              title: 'ἀγάπη',
              reason: 'mesmo lema',
              section: 'same_lemma',
              error: null
            }
          ]
        }
      }
      return relatedDto
    })
    const loadEntryFn = vi.fn().mockImplementation(async (moduleId: string, key: string) => {
      if (moduleId === 'dtnt' && key === 'G25') {
        return dtntEntry
      }
      if (moduleId === 'dtnt') {
        throw { code: 'invalid_argument', message: 'invalid_argument' }
      }
      return primaryStrong
    })

    const { rerender } = render(LexiconTab, {
      props: {
        t,
        request: { ids: ['G25'], seq: 1 },
        loadRelatedFn,
        loadEntryFn,
        onVerse: vi.fn(),
        onManageFolders: vi.fn()
      }
    })

    await waitFor(() => {
      expect(screen.getByText('Definição sintética Strong.')).toBeTruthy()
    })

    // Seleciona DTNT como dicionário preferido
    await fireEvent.click(screen.getByRole('button', { name: 'Outros dicionários' }))
    await fireEvent.click(
      screen.getByRole('option', { name: /Dicionário Teológico do Novo Testamento/i })
    )
    await waitFor(() => {
      expect(screen.getByText('Verbete sintético DTNT.')).toBeTruthy()
    })

    // Ao buscar outro Strong onde DTNT falha, deve cair automaticamente para o principal
    await rerender({
      t,
      request: { ids: ['G3056'], seq: 2 },
      loadRelatedFn,
      loadEntryFn,
      onVerse: vi.fn(),
      onManageFolders: vi.fn()
    })

    await waitFor(() => {
      expect(screen.getByText('Definição sintética Strong.')).toBeTruthy()
    })
  })

  it('exibe Tentar novamente apenas para erro transitório', async () => {
    const loadRelatedFn = vi.fn().mockResolvedValue(relatedDto)
    const loadEntryFn = vi.fn().mockRejectedValue({ code: 'io_error', message: 'disk busy' })

    render(LexiconTab, {
      props: {
        t,
        request: { ids: ['G3056'], seq: 1 },
        loadRelatedFn,
        loadEntryFn,
        onVerse: vi.fn(),
        onManageFolders: vi.fn()
      }
    })

    await waitFor(() => {
      expect(screen.getByText('Definição sintética Strong.')).toBeTruthy()
    })

    await fireEvent.click(screen.getByRole('button', { name: 'Outros dicionários' }))
    await fireEvent.click(screen.getByRole('option', { name: /Outro Léxico/i }))

    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Tentar novamente' })).toBeTruthy()
    })
  })
})
