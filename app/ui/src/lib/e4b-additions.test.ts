import { describe, it, expect, vi, afterEach } from 'vitest'
import { render, fireEvent, cleanup, waitFor } from '@testing-library/svelte'
import ContextMenu from './ContextMenu.svelte'
import DocumentEditor from './DocumentEditor.svelte'
import { extractContextTarget, isContextMenuShortcut } from './contextMenu'
import ptBr from '../i18n/pt-BR.json'

afterEach(cleanup)

const t = (key: string, values: Record<string, string | number> = {}) => {
  const tpl = (ptBr as Record<string, string>)[key] ?? key
  return tpl.replace(/\{(\w+)\}/g, (_, k: string) => String(values[k] ?? ''))
}

describe('Auto-detecção de referências no editor (E4b+)', () => {
  it('converte referências após debounce, ignora links e permite desfazer com Ctrl+Z', async () => {
    const onDetectRefsFn = vi.fn(async (txt: string) => {
      const idx = txt.indexOf('Jo 3:16')
      if (idx < 0) return []
      return [
        {
          start_utf16: idx,
          end_utf16: idx + 7,
          raw: 'Jo 3:16',
          reference_label: 'Jo 3:16',
          book: 43,
          chapter: 3,
          verse_start: 16,
          verse_end: 16
        }
      ]
    })

    const { component, container } = render(DocumentEditor, {
      props: {
        content: {
          type: 'doc',
          content: [
            {
              type: 'paragraph',
              content: [
                {
                  type: 'text',
                  text: 'Jo 3:16',
                  marks: [{ type: 'link', attrs: { href: 'https://example.org' } }]
                }
              ]
            },
            { type: 'paragraph', content: [{ type: 'text', text: 'Estude ' }] }
          ]
        },
        t,
        onDetectRefsFn,
        autoDetectRefs: true,
        autoDetectDebounceMs: 40
      }
    })

    const ed = component.getEditor()!
    // Digita "Jo 3:16" no segundo parágrafo (sem focus() para evitar getClientRects no jsdom)
    ed.commands.insertContentAt(ed.state.doc.content.size - 1, 'Jo 3:16')

    await waitFor(
      () => {
        expect(container.querySelectorAll('[data-mark="live-ref"]').length).toBe(1)
      },
      { timeout: 1000 }
    )

    // Link no primeiro parágrafo NÃO foi convertido
    const linkEl = container.querySelector('a')
    expect(linkEl?.closest('[data-mark="live-ref"]')).toBeNull()

    // Desfazer (Ctrl+Z / undo) reverte a marca liveRef
    ed.commands.undo()
    await waitFor(() => {
      expect(container.querySelectorAll('[data-mark="live-ref"]').length).toBe(0)
    })
  })

  it('não converte automaticamente quando autoDetectRefs está desligado', async () => {
    const onDetectRefsFn = vi.fn(async () => [])
    const { component } = render(DocumentEditor, {
      props: {
        content: { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Oi ' }] }] },
        t,
        onDetectRefsFn,
        autoDetectRefs: false,
        autoDetectDebounceMs: 20
      }
    })
    const ed = component.getEditor()!
    ed.commands.insertContentAt(ed.state.doc.content.size - 1, 'Jo 3:16')
    await new Promise((r) => setTimeout(r, 80))
    expect(onDetectRefsFn).not.toHaveBeenCalled()
  })
})

describe('ContextMenu — teclado, submenu Buscar por e extração de alvo', () => {
  it('abre submenu com ArrowRight e executa item com Enter; Shift+F10 e ContextMenu reconhecidos', async () => {
    const onStrongSearch = vi.fn()
    const onClose = vi.fn()

    expect(isContextMenuShortcut(new KeyboardEvent('keydown', { key: 'ContextMenu' }))).toBe(true)
    expect(isContextMenuShortcut(new KeyboardEvent('keydown', { key: 'F10', shiftKey: true }))).toBe(true)
    expect(isContextMenuShortcut(new KeyboardEvent('keydown', { key: 'F10' }))).toBe(false)

    const { getByRole, findByText } = render(ContextMenu, {
      props: {
        x: 50,
        y: 50,
        t,
        onClose,
        items: [
          { id: 'copy', label: 'Copiar versículo', action: vi.fn() },
          {
            id: 'search-by',
            label: 'Buscar por',
            submenu: [
              { id: 'strong', label: 'Número Strong (G3056)', action: onStrongSearch }
            ]
          }
        ]
      }
    })

    const menu = getByRole('menu', { name: 'Menu de contexto' })
    await fireEvent.keyDown(menu, { key: 'ArrowDown' })
    await fireEvent.keyDown(menu, { key: 'ArrowRight' })
    await findByText('Número Strong (G3056)')
    await fireEvent.keyDown(menu, { key: 'Enter' })

    expect(onStrongSearch).toHaveBeenCalledTimes(1)
    expect(onClose).toHaveBeenCalledTimes(1)
  })

  it('extrai versículo, bibleId, Strong e morfologia do alvo clicado', () => {
    const row = document.createElement('div')
    row.dataset.verse = '16'
    const cell = document.createElement('div')
    cell.dataset.bibleId = 'ara-1'
    const btn = document.createElement('button')
    btn.className = 'strong-word'
    btn.dataset.strong = 'G3056'
    btn.dataset.morph = 'N-NSM'
    btn.textContent = 'Palavra'
    cell.appendChild(btn)
    row.appendChild(cell)
    document.body.appendChild(row)

    const evt = new MouseEvent('contextmenu', { clientX: 80, clientY: 90, bubbles: true })
    Object.defineProperty(evt, 'target', { value: btn })
    const info = extractContextTarget(evt, 'bible')

    expect(info.verseNumber).toBe(16)
    expect(info.bibleId).toBe('ara-1')
    expect(info.strongIds).toEqual(['G3056'])
    expect(info.morph).toBe('N-NSM')
    expect(info.wordText).toBe('Palavra')
    expect(info.isOriginalScript).toBe(false)
    row.remove()
  })
})
