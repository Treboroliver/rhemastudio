import { cleanup, render, waitFor } from '@testing-library/svelte'
import { afterEach, describe, expect, it, vi } from 'vitest'
import DocumentEditor from './DocumentEditor.svelte'
import type { DetectedRefDto } from './documents'

const emptyDoc = { type: 'doc', content: [{ type: 'paragraph' }] }

if (typeof globalThis.ClipboardEvent === 'undefined') {
  ;(globalThis as unknown as { ClipboardEvent: unknown }).ClipboardEvent = class extends Event {
    clipboardData: DataTransfer | null
    constructor(type: string, init?: EventInit & { clipboardData?: DataTransfer | null }) {
      super(type, init)
      this.clipboardData = init?.clipboardData ?? null
    }
  }
}

afterEach(() => cleanup())

const t = (key: string) => key

async function mockDetectRefs(text: string): Promise<DetectedRefDto[]> {
  const out: DetectedRefDto[] = []
  const re = /\b(?:Jo|Rm|Sl|1Co)[\s\u00a0]+\d+:\d+\b/g
  let m: RegExpExecArray | null
  while ((m = re.exec(text)) !== null) {
    out.push({
      start_utf16: m.index,
      end_utf16: m.index + m[0].length,
      raw: m[0],
      reference_label: m[0].replace('\u00a0', ' '),
      book: 43,
      chapter: 3,
      verse_start: 16,
      verse_end: 16
    })
  }
  return out
}

function countLiveRefs(json: ReturnType<DocumentEditor['getJSON']>): number {
  let count = 0
  function walk(node: Record<string, unknown>) {
    if (Array.isArray(node.marks)) {
      for (const m of node.marks as Array<{ type?: string }>) {
        if (m.type === 'liveRef') count += 1
      }
    }
    if (Array.isArray(node.content)) {
      for (const ch of node.content) {
        if (ch && typeof ch === 'object') walk(ch as Record<string, unknown>)
      }
    }
  }
  walk(json as unknown as Record<string, unknown>)
  return count
}

describe('Detecção de referências ao colar no DocumentEditor', () => {
  it('converte texto simples colado e Ctrl+Z desfaz tudo em um passo', async () => {
    const detectFn = vi.fn(mockDetectRefs)
    const { component } = render(DocumentEditor, {
      props: {
        content: emptyDoc,
        t,
        onDetectRefsFn: detectFn,
        autoDetectRefs: true,
        autoDetectDebounceMs: 20
      }
    })

    const ed = component.getEditor()!
    expect(ed).toBeTruthy()
    ed.view.pasteText('Veja Jo 3:16 e Rm 8:28 hoje.')

    await waitFor(() => {
      expect(countLiveRefs(component.getJSON())).toBe(2)
    })

    // Ctrl+Z (undo) desfaz colagem + conversão em um único passo
    ed.commands.undo()
    expect(ed.getText()).toBe('')
    expect(countLiveRefs(component.getJSON())).toBe(0)
  })

  it('converte HTML colado do Word/web com múltiplos parágrafos, <br> e NBSP, e Ctrl+Z desfaz em um passo', async () => {
    const detectFn = vi.fn(mockDetectRefs)
    const { component } = render(DocumentEditor, {
      props: {
        content: emptyDoc,
        t,
        onDetectRefsFn: detectFn,
        autoDetectRefs: true,
        autoDetectDebounceMs: 20
      }
    })

    const ed = component.getEditor()!
    ed.view.pasteHTML(
      '<p>Confira <strong>Jo&nbsp;3:16</strong><br>e também Sl 23:1.</p><p>Segundo parágrafo com 1Co 13:4.</p>'
    )

    await waitFor(() => {
      expect(countLiveRefs(component.getJSON())).toBe(3)
    })

    ed.commands.undo()
    expect(ed.getText()).toBe('')
    expect(countLiveRefs(component.getJSON())).toBe(0)
  })

  it('converte parágrafo longo colado com múltiplas referências', async () => {
    const detectFn = vi.fn(mockDetectRefs)
    const { component } = render(DocumentEditor, {
      props: {
        content: emptyDoc,
        t,
        onDetectRefsFn: detectFn,
        autoDetectRefs: true,
        autoDetectDebounceMs: 20
      }
    })

    const ed = component.getEditor()!
    const filler = 'Texto introdutório de estudo bíblico para alongar o parágrafo além de quinhentos caracteres. '.repeat(6)
    ed.view.pasteText(`${filler}Leia Jo 3:16, medite em Rm 8:28 e conclua com Sl 23:1.`)

    await waitFor(() => {
      expect(countLiveRefs(component.getJSON())).toBe(3)
    })
  })
})
