import { describe, it, expect, vi, afterEach } from 'vitest'
import { render, fireEvent, cleanup } from '@testing-library/svelte'
import DocumentEditor from './DocumentEditor.svelte'

afterEach(cleanup)
import {
  countWordsInDoc,
  EMPTY_DOCUMENT_JSON,
  isSafeUrl,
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
})
