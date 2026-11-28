# 12 — Editor de Documentos Rico (E4a + E4b)

## Núcleo e licenças
- Motor: **TipTap 3.35.1** (ProseMirror), apenas pacotes de licença **MIT** (`@tiptap/core`, `@tiptap/pm`, `@tiptap/starter-kit`, `underline`, `subscript`, `superscript`, `text-style`, `color`, `highlight`, `text-align`, `link`, `image`, `table*`). Nenhuma extensão Pro e nenhum serviço em nuvem.
- Verificação ortográfica do sistema (`lang="pt-BR"`, `spellcheck="true"`), visão em folha com margens, contagem de palavras e atalhos padrão (`Ctrl+B/I/U/Z/Y`).

## Esquema do documento (`schema_version = 2`)
- Blocos padrão: `paragraph`, `heading` (níveis 1–3), `blockquote`, `bulletList`, `orderedList` (com recuo/aninhamento), `table`, `image` (local).
- Marcas de texto: `bold`, `italic`, `underline`, `strike`, `superscript`, `subscript`, `textStyle`/`color`, `highlight`, `textAlign`, `link`, `liveRef`.
- Nós e marca bíblicos (E4b, todos com validação de atributos, texto simples sem HTML bruto e equivalente em texto simples via `docNodeToPlainText` para o E4d):
  - **`bibleQuote`** (bloco): `reference`, `book` (1–66), `chapter`, `verseStart`, `verseEnd`, `bibleId`, `bibleAbbr`, `bibleTitle`, `savedText`, `showNumbers`, `edited`, `savedOnly`. Permite trocar tradução via `verse_bibles`/`verse_text`, mantém `savedText` com selo `texto salvo` se faltar módulo ou versículo, e permite edição manual com selo `editado`.
  - **`lexiconCard`** (bloco): `moduleId`, `moduleTitle`, `key`, `keyKind` (`strong` | `louw_nida` | `ditat` | `other`), `title`, `lemma`, `translit`, `shortDef` (≤ 400 chars em fronteira de palavra). Botão `Abrir verbete` leva à aba Léxico; funciona offline com o texto salvo.
  - **`liveRef`** (marca inline): `reference`, `book`, `chapter`, `verseStart`, `verseEnd`. Clique ou Enter abre a passagem no leitor; botão `Detectar refs` usa `detect_references` (`rhema-refs`) na seleção ou no documento inteiro e informa quantas referências converteu.
  - **`exegeticalNote`** (bloco de destaque): `kind` (`note` | `illustration`), `title` opcional e conteúdo rico (parágrafos e listas).

## Comandos, menu `/` e atalhos (E4b)
- Backend (`app/src-tauri/src/doc_nodes.rs`): `verse_text`, `verse_bibles`, `lexicon_card` (reutilizando `lex_entry`) e `detect_references` (`rhema-refs` com offsets UTF-16).
- Menu `/` no editor (`DocumentSlashMenu.svelte`): filtro por digitação e navegação por setas/Enter/Esc para Versículo, Cartão de léxico, Referência viva, Nota exegética e blocos básicos; Versículo e Referência usam `resolve_reference`, Cartão usa `lex_search`.
- `Alt+Enter` no leitor insere o versículo selecionado no cursor do documento aberto (aviso discreto se não houver documento aberto).
- Em modo `Documento`, os botões "Inserir no sermão" do leitor e da aba Léxico inserem no documento aberto; em modo `Leitura` seguem gravando no sermão em blocos.

## Persistência, versões e mídia (`rhema.db` v3)
- `documents(id, title, kind, passage, doc_json, schema_version, created_at, updated_at, archived)` — `kind` ∈ `{sermon, exegesis, note}`; limite de 5 MB por `doc_json`.
- `document_versions(id, document_id, created_at, title, doc_json, schema_version)` — no máximo 1 cópia por minuto, mantendo as 20 mais recentes.
- Proteção contra perda: gravações transacionais; JSON inválido é rejeitado; esvaziar documento preenchido força cópia prévia; restaurar versão salva antes o estado atual.
- `media(hash, mime, size, rel_path, created_at)` — imagens locais (`png`, `jpeg`, `webp`, `gif`, até 10 MB) em `<app_data>/media/<sha256>.<ext>`.
- Autosave com debounce de 500 ms e indicador `Salvo`/`Salvando…`/`Erro ao salvar`.

## Migrações (v3 de sermões e v1 → v2 de `doc_json`)
- Migração v3 (sermões em blocos → `documents`): idempotente, executada ao abrir `SermonStore` e via `doc_migrate_sermons`, preservando `sermons`, `sermon_blocks` e `sermon_versions` intactas.
- Migração `doc_json` v1 → v2 (`migrate_doc_json_v1_to_v2` em Rust e `migrateDocJsonToLatest` em TS): converte atributos de `bibleQuote`/`lexiconCard`/`exegeticalNote` e transforma nós `liveRef` da v1 em marca inline `liveRef` sem perda de dados.

## Segurança de colagem e layout
- `sanitizePastedHtml` remove `<script>`, `<style>`, `<iframe>`, `<svg>`, atributos `on*` e classes `Mso*`; aceita apenas `http://`, `https://`, `mailto:`; bloqueia imagens remotas (offline-first).
- Seletor no cabeçalho (`Leitura` | `Documento`): editor centralizado, Bíblia recolhível à esquerda e painel de estudo à direita.
