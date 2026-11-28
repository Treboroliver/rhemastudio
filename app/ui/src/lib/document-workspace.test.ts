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

    // Abre versões e restaura
    await fireEvent.click(getByRole('button', { name: 'Versões anteriores' }))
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
})
