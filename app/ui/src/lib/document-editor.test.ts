import { describe, it, expect, vi, afterEach } from 'vitest'
import { render, fireEvent, cleanup } from '@testing-library/svelte'
import DocumentEditor from './DocumentEditor.svelte'

afterEach(cleanup)
import {
  countWordsInDoc,
  docNodeToPlainText,
  EMPTY_DOCUMENT_JSON,
  isSafeUrl,
  migrateDocJsonToLatest,
  sanitizePastedHtml
} from './documentSchema'
import ptBr from '../i18n/pt-BR.json'

const t = (key: string, values: Record<string, string | number> = {}) => {
  const tpl = (ptBr as Record<string, string>)[key] ?? key
  return tpl.replace(/\{(\w+)\}/g, (_, k: string) => String(values[k] ?? ''))
}

describe('documentSchema sanitizePastedHtml & isSafeUrl', () => {
  it('permite apenas http, https e mailto', () => {
    expect(isSafeUrl('https://example.org/estudo')).toBe(true)
    expect(isSafeUrl('http://example.org')).toBe(true)
    expect(isSafeUrl('mailto:pastor@example.org')).toBe(true)
    expect(isSafeUrl('javascript:alert(1)')).toBe(false)
    expect(isSafeUrl('data:text/html,<script>alert(1)</script>')).toBe(false)
    expect(isSafeUrl('vbscript:msgbox(1)')).toBe(false)
    expect(isSafeUrl('file:///etc/passwd')).toBe(false)
  })

  it('remove scripts, eventos, estilos perigosos, links javascript e imagens remotas mantendo formatação básica', () => {
    const dirty = `
      <p class="MsoNormal" style="color: #dc2626; mso-bidi-font-size: 12pt; background: url(https://evil.test/x)">
        <strong onclick="alert(1)">Título</strong> e <em>ênfase</em>
      </p>
      <script>window.__hacked = true</script>
      <a href="javascript:alert(2)">ruim</a>
      <a href="https://example.org/ok">seguro</a>
      <img src="https://remote.example/tracker.png" onerror="alert(3)" />
      <ul><li>Item 1</li><li>Item 2</li></ul>
      <table><tr><th>Col</th></tr><tr><td>Val</td></tr></table>
    `
    const clean = sanitizePastedHtml(dirty)
    expect(clean).not.toContain('<script')
    expect(clean).not.toContain('onclick')
    expect(clean).not.toContain('onerror')
    expect(clean).not.toContain('javascript:')
    expect(clean).not.toContain('remote.example')
    expect(clean).not.toContain('mso-bidi')
    expect(clean).not.toContain('evil.test')
    expect(clean).toContain('<strong>Título</strong>')
    expect(clean).toContain('<em>ênfase</em>')
    expect(clean).toContain('https://example.org/ok')
    expect(clean).toContain('<li>Item 1</li>')
    expect(clean).toContain('<table>')
  })

  it('conta palavras em parágrafos e nós bíblicos', () => {
    const doc = {
      type: 'doc',
      content: [
        { type: 'paragraph', content: [{ type: 'text', text: 'Um dois três' }] },
        {
          type: 'bibleQuote',
          attrs: { reference: 'Ref 1:1', moduleAbbr: 'SINT', snapshot: 'quatro cinco' }
        }
      ]
    }
    expect(countWordsInDoc(doc)).toBe(5)
  })
})

describe('DocumentEditor & DocumentToolbar', () => {
  it('monta editor com spellcheck pt-BR, contagem de palavras e nós bíblicos', () => {
    const doc = {
      type: 'doc',
      content: [
        { type: 'heading', attrs: { level: 1 }, content: [{ type: 'text', text: 'Esboço sintético' }] },
        { type: 'paragraph', content: [{ type: 'text', text: 'Primeiro parágrafo de estudo.' }] },
        {
          type: 'bibleQuote',
          attrs: {
            reference: 'Jo 3:16',
            moduleId: 'm1',
            moduleAbbr: 'SINT',
            snapshot: 'Texto sintético de teste.'
          }
        },
        {
          type: 'lexiconCard',
          attrs: {
            strongId: 'G25',
            moduleId: 'd1',
            title: 'agapao',
            snapshot: 'Definição sintética.'
          }
        },
        {
          type: 'exegeticalNote',
          attrs: { kind: 'note' },
          content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Nota sintética.' }] }]
        }
      ]
    }

    const { container, getByRole } = render(DocumentEditor, {
      props: { content: doc, t, saveState: 'saved' }
    })

    const textbox = getByRole('textbox', { name: 'Editor de documento' })
    expect(textbox.getAttribute('lang')).toBe('pt-BR')
    expect(textbox.getAttribute('spellcheck')).toBe('true')
    expect(container.querySelector('[data-node="bible-quote"]')).not.toBeNull()
    expect(container.querySelector('[data-node="lexicon-card"]')).not.toBeNull()
    expect(container.querySelector('[data-node="exegetical-note"]')).not.toBeNull()
    expect(container.textContent).toContain('14 palavras')
  })

  it('aciona botões da barra (negrito, lista, estilo e desfazer) sem erro', async () => {
    const onChange = vi.fn()
    const { getByRole } = render(DocumentEditor, {
      props: {
        content: {
          type: 'doc',
          content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Palavra' }] }]
        },
        t,
        onChange
      }
    })

    const boldBtn = getByRole('button', { name: 'Negrito' })
    const bulletBtn = getByRole('button', { name: 'Lista com marcadores' })
    const styleSelect = getByRole('combobox', { name: 'Estilo do parágrafo' })

    await fireEvent.click(boldBtn)
    await fireEvent.click(bulletBtn)
    expect(bulletBtn.getAttribute('aria-pressed')).toBe('true')

    await fireEvent.change(styleSelect, { target: { value: 'h2' } })
    expect(onChange).toHaveBeenCalled()
  })

  it('renderiza documento vazio sem erro', () => {
    const { container } = render(DocumentEditor, {
      props: { content: EMPTY_DOCUMENT_JSON, t }
    })
    expect(container.textContent).toContain('0 palavras')
  })

  it('migra v1 para v2 idempotentemente, exporta texto simples e valida atributos sem HTML bruto', () => {
    const v1 = {
      type: 'doc',
      content: [
        {
          type: 'bibleQuote',
          attrs: {
            reference: 'Jo 3:16',
            moduleId: 'm1',
            moduleAbbr: 'SINT',
            snapshot: '<b>Texto</b> sintetico',
            book: 43,
            chapter: 3,
            verseStart: 16,
            verseEnd: 16
          }
        },
        {
          type: 'lexiconCard',
          attrs: {
            strongId: 'G25',
            moduleId: 'd1',
            title: 'agapao',
            snapshot: '<script>x</script>Definicao sintetica'
          }
        },
        {
          type: 'paragraph',
          content: [{ type: 'liveRef', attrs: { reference: 'Sl 23:1', book: 19, chapter: 23, verse: 1 } }]
        }
      ]
    }
    const v2a = migrateDocJsonToLatest(v1)
    const v2b = migrateDocJsonToLatest(v2a)
    expect(v2b).toEqual(v2a)
    expect(v2a.content?.[0].attrs?.savedText).toBe('Texto sintetico')
    expect(v2a.content?.[1].attrs?.shortDef).toBe('xDefinicao sintetica')
    expect(v2a.content?.[2].content?.[0].marks?.[0].type).toBe('liveRef')

    const plain = docNodeToPlainText(v2a)
    expect(plain).toContain('Jo 3:16 (SINT)')
    expect(plain).toContain('G25')
    expect(plain).toContain('Sl 23:1')
  })

  it('troca tradução, mantém texto salvo quando versículo falta e abre verbete do cartão', async () => {
    const openLexiconEntry = vi.fn()
    const goToPassage = vi.fn()
    const listVerseBibles = vi.fn(async () => [
      { id: 'b2', abbreviation: 'S2', title: 'Sintetica 2', language: 'por' },
      { id: 'b3', abbreviation: 'S3', title: 'Sintetica 3', language: 'por' }
    ])
    const fetchVerseText = vi.fn(async ({ bibleId }: { bibleId: string }) => {
      if (bibleId === 'b3') {
        return {
          status: 'missing' as const,
          reference_label: 'Jo 3:16',
          book: 43,
          chapter: 3,
          verse_start: 16,
          verse_end: 16,
          bible_id: 'b3',
          bible_abbr: 'S3',
          bible_title: 'Sintetica 3',
          show_numbers: false,
          text: '',
          missing_verses: [16]
        }
      }
      return {
        status: 'ok' as const,
        reference_label: 'Jo 3:16',
        book: 43,
        chapter: 3,
        verse_start: 16,
        verse_end: 16,
        bible_id: 'b2',
        bible_abbr: 'S2',
        bible_title: 'Sintetica 2',
        show_numbers: false,
        text: 'Texto atualizado sintetico.',
        missing_verses: []
      }
    })

    const doc = {
      type: 'doc',
      content: [
        {
          type: 'bibleQuote',
          attrs: {
            reference: 'Jo 3:16',
            book: 43,
            chapter: 3,
            verseStart: 16,
            verseEnd: 16,
            bibleId: 'b1',
            bibleAbbr: 'S1',
            bibleTitle: 'Sintetica 1',
            savedText: 'Texto inicial sintetico.'
          }
        },
        {
          type: 'lexiconCard',
          attrs: {
            moduleId: 'd1',
            moduleTitle: 'Dic Sintetico',
            key: 'G25',
            keyKind: 'strong',
            title: 'agapao',
            lemma: 'ἀγαπάω',
            translit: 'agapao',
            shortDef: 'Definicao sintetica.'
          }
        },
        {
          type: 'paragraph',
          content: [{ type: 'text', text: 'Estude Jo 3:16 hoje.' }]
        }
      ]
    }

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

    const { getByRole, findByText, container } = render(DocumentEditor, {
      props: {
        content: doc,
        t,
        nodeCallbacks: { listVerseBibles, fetchVerseText, openLexiconEntry, goToPassage },
        onDetectRefsFn
      }
    })

    // Trocar tradução para b2 (sucesso)
    await fireEvent.click(getByRole('button', { name: 'Trocar tradução' }))
    const b2Btn = await findByText('S2')
    await fireEvent.click(b2Btn)
    await findByText('Texto atualizado sintetico.')

    // Trocar tradução para b3 (ausente -> mantém texto salvo + badge)
    await fireEvent.click(getByRole('button', { name: 'Trocar tradução' }))
    const b3Btn = await findByText('S3')
    await fireEvent.click(b3Btn)
    await findByText('texto salvo')
    expect(container.textContent).toContain('Texto atualizado sintetico.')

    // Abrir verbete no cartão de léxico
    await fireEvent.click(getByRole('button', { name: 'Abrir verbete' }))
    expect(openLexiconEntry).toHaveBeenCalledWith('d1', 'G25')

    // Detectar referências no parágrafo e clicar na referência viva
    await fireEvent.click(getByRole('button', { name: 'Detectar referências bíblicas' }))
    await findByText('1 referência(s) convertida(s).')
    const liveRefEl = container.querySelector('[data-mark="live-ref"]') as HTMLElement
    expect(liveRefEl).not.toBeNull()
    await fireEvent.click(liveRefEl)
    expect(goToPassage).toHaveBeenCalledWith({ book: 43, chapter: 3, verse: 16 })
  })

  it('garante parágrafo final após inserir versículo, cartão, nota ou tabela e permite sair com Enter e ArrowDown', async () => {
    const { createDocumentExtensions } = await import('./documentSchema')
    const { Editor } = await import('@tiptap/core')

    const host = document.createElement('div')
    document.body.appendChild(host)
    const editor = new Editor({
      element: host,
      extensions: createDocumentExtensions({}),
      content: { type: 'doc', content: [{ type: 'paragraph' }] }
    })

    // Inserir versículo como único/último bloco -> TrailingParagraph garante parágrafo abaixo
    editor.commands.setContent({
      type: 'doc',
      content: [
        {
          type: 'bibleQuote',
          attrs: { reference: 'Jo 3:16', savedText: 'Texto.' }
        }
      ]
    })
    let json = editor.getJSON()
    expect(json.content?.at(-1)?.type).toBe('paragraph')

    // Inserir tabela como último bloco -> TrailingParagraph garante parágrafo abaixo
    editor.commands.insertTable({ rows: 2, cols: 2, withHeaderRow: true })
    json = editor.getJSON()
    expect(json.content?.at(-1)?.type).toBe('paragraph')

    // Inserir nota exegética como último bloco -> TrailingParagraph garante parágrafo abaixo
    editor.commands.setContent({
      type: 'doc',
      content: [
        {
          type: 'exegeticalNote',
          attrs: { kind: 'note', title: 'Nota' },
          content: [{ type: 'paragraph', content: [{ type: 'text', text: 'Corpo' }] }]
        }
      ]
    })
    json = editor.getJSON()
    expect(json.content?.at(-1)?.type).toBe('paragraph')

    // Cursor no fim da nota exegética + ArrowDown sai para o parágrafo abaixo
    const noteNode = editor.state.doc.firstChild!
    editor.commands.setTextSelection(noteNode.nodeSize - 2)
    const arrowHandled = editor.view.someProp('handleKeyDown', (fn) =>
      fn(editor.view, new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))
    )
    expect(arrowHandled).toBe(true)
    expect(editor.state.selection.$from.parent.type.name).toBe('paragraph')
    expect(editor.state.selection.$from.depth).toBe(1)

    // Enter em parágrafo vazio ao fim da nota exegética sai para o parágrafo abaixo
    editor.commands.setContent({
      type: 'doc',
      content: [
        {
          type: 'exegeticalNote',
          attrs: { kind: 'note', title: 'Nota' },
          content: [
            { type: 'paragraph', content: [{ type: 'text', text: 'Linha 1' }] },
            { type: 'paragraph' }
          ]
        }
      ]
    })
    const n2 = editor.state.doc.firstChild!
    editor.commands.setTextSelection(n2.nodeSize - 2)
    const enterHandled = editor.view.someProp('handleKeyDown', (fn) =>
      fn(editor.view, new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    )
    expect(enterHandled).toBe(true)
    expect(editor.state.selection.$from.depth).toBe(1)

    editor.destroy()
    host.remove()
  })
})
