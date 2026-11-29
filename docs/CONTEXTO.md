# Contexto — M6b-2

Atualizado em 2026-11-02. M6b-2 concluído (sermão ligado à leitura); M4b continua fora do escopo. Pendências conhecidas: `docs/PENDENCIAS.md`.

## Plano de exegese

Referências: [plano](06-plano-exegese.md) e [inventário E0](07-inventario-exegetico.md).

- E0: concluído — inventário local e CLI somente leitura.
- E0b: concluído — testes de mapeamento lexical e recomendação E1a em [08-mapeamento-lexical.md](08-mapeamento-lexical.md).
- E1a.1: concluído — núcleo lexical, extração e ligações locais; detalhes e limites em [09-indice-lexical.md](09-indice-lexical.md).
- E1a.2: concluído — índice de léxicos (tantivy), busca e CLI; detalhes em [09-indice-lexical.md](09-indice-lexical.md).
- E1a.3: concluído — decodificador HTML, desempate por tipo e total real; ver [09-indice-lexical.md](09-indice-lexical.md).
- E1b.1: concluído — índice reverso palavra → Strong e integração na busca; ver [09-indice-lexical.md](09-indice-lexical.md).
- E1b.2: concluído — busca léxica no app (`Ctrl+K`, aba Léxico e índices em segundo plano); ver [09-indice-lexical.md](09-indice-lexical.md).
- E1b.3: concluído — abertura por `topic_id`, títulos limpos (`clean_title`), mensagens específicas e remoção de pastas; ver [09-indice-lexical.md](09-indice-lexical.md).
- E1b.4: concluído — correção de abertura dos dicionários comuns (`twm.rs`/`rhema-library`), lemas/refs em genéricos (`v3`) e menu `Outros dicionários (N)` (`lex_related`); ver [09-indice-lexical.md](09-indice-lexical.md).
- E1b.5: concluído — links RTF inline (`\fldrslt`), descompressão zlib (`compressed=1`, teto de 64 MB `content_too_large`), classificação por `config.type`, resolução `meta`, `topics_flags.hidden=1` e erros de comentário com `lex-errors.log`; ver [09-indice-lexical.md](09-indice-lexical.md).
- A1.1: concluído — crate `rhema-import` (leitura `.docx` em fluxo, limites contra bomba de zip/entrada/imagem/tabela, gramática de marcadores, IR e relatório de validação) e CLI `rhema-cli import docx`; ver [11-importador-docx.md](11-importador-docx.md).
- A1.2: concluído — gravador `.twm` de dicionário e comentário a partir da IR (`--out`, RTF Tahoma 10 pt com `\uN?`, `rhema_keys`, links internos/bíblicos, `--problemas`); ver [11-importador-docx.md](11-importador-docx.md).
- A1.3: pendente — formato próprio apenas se o `.twm` não bastar, e `kind book` (`.gbk.twm`).
- E2a: concluído — concordância por Strong (`occurrences.sqlite`, `strong_occurrences`, `strong_translations` e seção recolhível `Ocorrências` na aba Léxico); ver [09-indice-lexical.md](09-indice-lexical.md).
- E2b: concluído — "Palavras do versículo" (`verse_words`, alinhamento por Strong sem glosas interlineares, aba `Palavras` na `StudyPanel`, correção de continuação `\` em `.ont/.nt`); ver [09-indice-lexical.md](09-indice-lexical.md).
- E3: concluído — decodificação RTF por `\fcharset`/`\cpg`, colunas RTL, isolamento bidi, cantilação opcional, pilha de fontes locais e morfologia (`morph_decode` + cartão na aba Léxico); ver [09-indice-lexical.md](09-indice-lexical.md).
- E4a: concluído — editor rico TipTap MIT, barra de ferramentas, colagem sanitizada, persistência v3 (`documents`, `document_versions`, `media`), migração v3 idempotente dos sermões em blocos e modo `Documento` no cabeçalho; ver [12-editor-documentos.md](12-editor-documentos.md).
- E4b: concluído — nós bíblicos interativos (`bibleQuote` com troca de tradução/edição/texto salvo, `lexiconCard` com `Abrir verbete`, marca inline `liveRef` + `Detectar refs`, `exegeticalNote` com título opcional), esquema v2 com migração idempotente, comandos `verse_text`/`verse_bibles`/`lexicon_card`/`detect_references`, menu `/` por teclado, `Alt+Enter` e redirecionamento dos botões de inserção em modo Documento; próximo: E4d; ver [12-editor-documentos.md](12-editor-documentos.md).
- S1: concluído — versificação entre Bíblias com dados TVTMS do STEP Bible (CC BY 4.0): crate `rhema-versification` (`Tradition`, `detect_tradition`, `map_ref`, tabela compacta em `crates/rhema-versification/data/tvtms-table.json`), `OntReader::shape_snapshot`, integração em `verse_text`/`verse_words` (`mapped_from`), cache por módulo invalidado por tamanho/data e comando `bible_versification(module_id)`; ver [creditos-dados.md](creditos-dados.md).
- A2: concluído — "Buscar por" imediato (com Louw-Nida/DITAT/Morfologia em todos os painéis), abertura do DTNT corrigida, "Outros dicionários" em 4 seções, morfologia RTF legível, Ocorrências dinâmicas por livro e detecção de referências ao colar com `Ctrl+Z` em 1 passo.
- A3a: concluído — chaves compostas em `lex_entry`, estado de erro resiliente em `LexiconTab` (mantém `Outros dicionários` e alterna no fallback), parágrafo final + saída com `Enter`/`ArrowDown` no editor, menu `...` e quebra de linha 1100–1920 px, "Buscar por" imediato em todos os painéis, derivação de Louw-Nida/DITAT por lema, código cru de morfologia em `WordsTab`, navegação de ocorrências na Bíblia ativa e gráfico de traduções mais usadas; próximo: A3b, A4.
- E4c: pendente — recursos avançados do editor.
- E4d: pendente — exportação e impressão.
- E5.0: pendente — avaliação das bibliotecas de quadro.
- E5a: pendente — quadro persistente.
- E5b: pendente — diagramas e incorporação.
- M7: pendente — púlpito e projeção.
- M5, M4b, M8: pendentes — busca, referências cruzadas e acabamento.

- Sermão × leitura (M6b-2): comandos `get_verse_snapshot` (≤80 versículos, faixas numeradas, sem notas/títulos) e `get_lexicon_snapshot` (≤1.500 caracteres) em `app/src-tauri/src/snapshot.rs`. UI: `sermonSession.ts` (sermão ativo = último aberto; insere no editor aberto depois do último bloco focado, ou grava direto no banco), `SermonPicker` ("Em qual sermão?"), `VerseRefBox` (menu "/" → referência), aviso com Desfazer (8 s) no `App.svelte`, Ctrl+Enter global. Bloco Versículo: trocar tradução, ir para a leitura, módulo ausente mostra o texto salvo. O teste de 1.000 blocos só roda com `RHEMA_SLOW_TESTS=1`.
- UI do sermão (M6b-1): aba Sermão no painel direito (lista, editor de blocos, autosave 500 ms com fila, Ctrl+S, gravação ao voltar/trocar de aba/fechar, versões, exportação Markdown). Botão Expandir (420 px ↔ 50%, `study_panel_expanded`). Código em `app/ui/src/lib/Sermon*.svelte` e `sermon.ts`. Busca por título sem acentos no backend. Inserção de versículo/léxico: M6b-2.
- Sermão: crate `rhema-sermon` (modelo de blocos, SQLite WAL + `user_version` v2, versões rotativas: ≤1/min, 20 mais recentes, restore reversível, export Markdown). Comandos Tauri `sermon_*` em `app/src-tauri/src/sermon.rs`; banco `rhema.db` na pasta de dados do app; `sermon_save_export` usa o diálogo nativo. 1.000 blocos em release: salvar 16 ms, carregar 5 ms.

## M1.5.1 (anterior)

- RVF: cabeçalhos com campos extras, tag entre aspas e espaço final agora são reconhecidos; blobs de célula/tabela descartados; UTF-16 validado (>30% suspeitos → Windows-1252). 0 entradas suspeitas nos 4 módulos. Links: só `tw://bible` é de versículo; marcadores `-9 … 3/4` são estruturais.
- UI: `FootnoteMarker` não gera mais espaço ao redor da nota (`textContent` == `plain_text`, teste `node-spacing.test.ts`).
- RVF: `rvf.rs` converte as entradas de VidaNova (110), Strong_AMG2 (32, incl. G3056), BEP (1.181) para `Vec<Node>`; Holman tem 1 entrada RVF com dados NULL. Estrutura estranha vira `degraded` (aviso discreto na interface), nunca erro. Especificação em `docs/02-apendice-schemas.md`.
- RTF/espaços: a medição (2.000 entradas) mostrou que o conversor não descarta espaços reais; o "espaço perdido" é o delimitador após palavra de controle (RTF). Sem alteração no conversor.
- Biblioteca: valores de propriedade têm espaços e o sufixo `<-` removidos (o marcador está no arquivo da BJ, em `lang` e `description`); `CATALOG_VERSION` = 5.
- Abertura `.twm` consulta só chaves selecionadas de `config`, nunca `about`.
- Comentários seguem paginados por até 60 parágrafos e 8.000 caracteres.
- Restrições observadas: conteúdo de módulos protegidos não foi aberto; nenhum texto real de módulo foi salvo em código, testes ou documentos.
