import { describe, it, expect, vi, afterEach, beforeEach } from 'vitest'
import { render, fireEvent, cleanup, waitFor } from '@testing-library/svelte'
import { invoke } from '@tauri-apps/api/core'
import DocumentWorkspace from './DocumentWorkspace.svelte'
import ptBr from '../i18n/pt-BR.json'

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn()
}))

const mockInvoke = vi.mocked(invoke)

const t = (key: string, values: Record<string, string | number> = {}) => {
  const tpl = (ptBr as Record<string, string>)[key] ?? key
  return tpl.replace(/\{(\w+)\}/g, (_, k: string) => String(values[k] ?? ''))
}

const sampleDoc = {
  id: '11111111-1111-4111-8111-111111111111',
  title: 'Documento sintético',
  kind: 'sermon' as const,
  passage: 'Ref 1:1',
  doc_json: JSON.stringify({
    type: 'doc',
    content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Texto inicial' }] }]
  }),
  schema_version: 1,
  created_at: 1000,
  updated_at: 1000,
  archived: false
}

beforeEach(() => {
  mockInvoke.mockReset()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
})

describe('DocumentWorkspace — autosave, versões e painel da Bíblia', () => {
  it('carrega documento, faz autosave com debounce e restaura versão anterior', async () => {
    const restoredDoc = {
      ...sampleDoc,
      title: 'Versão antiga',
      doc_json: JSON.stringify({
        type: 'doc',
        content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Conteúdo restaurado' }] }]
      }),
      updated_at: 2000
    }

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'doc_list') return [sampleDoc]
      if (cmd === 'doc_get') return sampleDoc
      if (cmd === 'doc_save') return { ...sampleDoc, updated_at: 1500 }
      if (cmd === 'doc_versions') {
        return [
          {
            id: 7,
            document_id: sampleDoc.id,
            created_at: 900,
            title: 'Versão antiga',
            schema_version: 1
          }
        ]
      }
      if (cmd === 'doc_restore') return restoredDoc
      return null
    })

    const onToggleBible = vi.fn()
    const { getByRole, findByDisplayValue, findByText } = render(DocumentWorkspace, {
      props: { t, language: 'pt-BR', bibleOpen: true, onToggleBible }
    })

    const titleInput = await findByDisplayValue('Documento sintético')
    await fireEvent.input(titleInput, { target: { value: 'Título editado' } })

    // Aguarda debounce de 500 ms
    await waitFor(
      () => {
        expect(mockInvoke).toHaveBeenCalledWith(
          'doc_save',
          expect.objectContaining({
            document: expect.objectContaining({ title: 'Título editado' })
          })
        )
      },
      { timeout: 1500 }
    )

    // Abre versões via menu de transbordo (...) e restaura
    await fireEvent.click(getByRole('button', { name: 'Mais ações' }))
    await fireEvent.click(getByRole('menuitem', { name: 'Versões anteriores' }))
    const restoreBtn = await findByText('Restaurar')
    await fireEvent.click(restoreBtn)

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith('doc_restore', {
        id: sampleDoc.id,
        versionId: 7
      })
    })
    await findByDisplayValue('Versão antiga')

    // Alterna painel da Bíblia
    await fireEvent.click(getByRole('button', { name: 'Ocultar Bíblia' }))
    expect(onToggleBible).toHaveBeenCalledTimes(1)
  })

  it('menu "/" filtra por teclado e insere versículo e cartão de léxico; inserção do leitor funciona', async () => {
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'doc_list') return [sampleDoc]
      if (cmd === 'doc_get') return sampleDoc
      if (cmd === 'doc_save') return { ...sampleDoc, updated_at: 1600 }
      if (cmd === 'verse_text') {
        return {
          status: 'ok',
          reference_label: 'Jo 3:16',
          book: 43,
          chapter: 3,
          verse_start: 16,
          verse_end: 16,
          bible_id: 'b1',
          bible_abbr: 'SINT',
          bible_title: 'Biblia Sintetica',
          show_numbers: false,
          text: 'Texto sintetico inserido.',
          missing_verses: []
        }
      }
      if (cmd === 'lexicon_card') {
        return {
          module_id: 'd1',
          module_title: 'Dic Sintetico',
          key: 'G25',
          key_kind: 'strong',
          title: 'agapao',
          lemma: 'ἀγαπάω',
          translit: 'agapao',
          short_def: 'Definicao sintetica.'
        }
      }
      return null
    })

    const resolveReference = vi.fn(async () => ({
      ranges: [
        {
          label: 'Jo 3:16',
          short_label: 'Jo 3:16',
          full_label: 'João 3:16',
          whole: false,
          start: { book: 43, chapter: 3, verse: 16 },
          end: { book: 43, chapter: 3, verse: 16 }
        }
      ],
      errors: [],
      suggestions: []
    }))

    const searchLexicon = vi.fn(async () => ({
      query: 'G25',
      total: 1,
      shown: 1,
      interpretations: [],
      groups: [
        {
          label: 'Dic Sintetico',
          module_id: 'd1',
          kind: 'strong',
          is_suggestions: false,
          is_linked: false,
          hits: [
            {
              module_id: 'd1',
              module_title: 'Dic Sintetico',
              kind: 'strong',
              key: 'G25',
              topic_id: 1,
              field: 'key',
              score: 10,
              provenance: null,
              dice: null
            }
          ]
        }
      ],
      notes: []
    }))

    const { component, container, findByDisplayValue, findByPlaceholderText, findByText } = render(
      DocumentWorkspace,
      {
        props: {
          t,
          language: 'pt-BR',
          bibleOpen: true,
          activeBibleId: 'b1',
          resolveReference,
          searchLexicon,
          onToggleBible: vi.fn()
        }
      }
    )

    await findByDisplayValue('Documento sintético')

    // Abre menu "/", filtra por "vers", seleciona Versículo, digita Jo 3:16 e insere
    component.openSlashMenu()
    const filterInput = await findByPlaceholderText(/Filtrar comando/i)
    await fireEvent.input(filterInput, { target: { value: 'vers' } })
    await fireEvent.keyDown(filterInput, { key: 'Enter' })

    const refInput = await findByPlaceholderText(/Jo 3:16/i)
    await fireEvent.input(refInput, { target: { value: 'Jo 3:16' } })
    await findByText('Jo 3:16')
    await fireEvent.keyDown(refInput, { key: 'Enter' })

    await findByText('Texto sintetico inserido.')
    expect(container.querySelector('[data-node="bible-quote"]')).not.toBeNull()

    // Inserção direta do leitor (Alt+Enter / botão Inserir no sermão)
    const res = await component.insertVerseFromReader({ book: 43, chapter: 3, verse: 16 }, 'b1')
    expect(res.ok).toBe(true)

    // Inserção de cartão de léxico via estudo
    const lexRes = await component.insertLexiconFromStudy('d1', 'G25')
    expect(lexRes.ok).toBe(true)
    await findByText('Definicao sintetica.')
  })

  it('menu de transbordo (...) agrupa ações secundárias e regras de quebra de linha cobrem 1100..1920px', async () => {
    const fs = await import('node:fs')
    const path = await import('node:path')
    const css = fs.readFileSync(path.resolve(process.cwd(), 'src/app.css'), 'utf8')
    expect(css).toMatch(/\.doc-header\s*\{[^}]*flex-wrap:\s*wrap/s)
    expect(css).toMatch(/\.doc-toolbar\s*\{[^}]*flex-wrap:\s*wrap/s)
    expect(css).toMatch(/\.doc-meta-fields\s*\{[^}]*flex-wrap:\s*wrap[^}]*min-width:\s*0/s)

    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'doc_list') return [sampleDoc]
      if (cmd === 'doc_get') return sampleDoc
      return null
    })

    const { getByRole, findByDisplayValue } = render(DocumentWorkspace, {
      props: {
        t,
        language: 'pt-BR',
        bibleOpen: true,
        activeBibleId: 'b1',
        resolveReference: vi.fn(),
        searchLexicon: vi.fn(),
        onGoToPassage: vi.fn(),
        onOpenLexiconEntry: vi.fn(),
        onToggleBible: vi.fn()
      }
    })

    await findByDisplayValue('Documento sintético')

    for (const width of [1100, 1280, 1440, 1920]) {
      Object.defineProperty(window, 'innerWidth', { value: width, configurable: true })
      const overflowBtn = getByRole('button', { name: 'Mais ações' })
      expect(overflowBtn.getAttribute('aria-haspopup')).toBe('menu')
    }

    await fireEvent.click(getByRole('button', { name: 'Mais ações' }))
    expect(getByRole('menuitem', { name: 'Versões anteriores' })).toBeTruthy()
    expect(getByRole('menuitem', { name: 'Duplicar' })).toBeTruthy()
    expect(getByRole('menuitem', { name: 'Arquivar' })).toBeTruthy()
    expect(getByRole('menuitem', { name: 'Excluir' })).toBeTruthy()
  })
})
