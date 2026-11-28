# 12 — Editor de Documentos Rico (E4a)

## Núcleo e licenças
- Motor: **TipTap 3.35.1** (ProseMirror), apenas pacotes de licença **MIT** (`@tiptap/core`, `@tiptap/pm`, `@tiptap/starter-kit`, `underline`, `subscript`, `superscript`, `text-style`, `color`, `highlight`, `text-align`, `link`, `image`, `table*`). Nenhuma extensão Pro e nenhum serviço em nuvem.
- Verificação ortográfica do sistema (`lang="pt-BR"`, `spellcheck="true"`), visão em folha com margens, contagem de palavras e atalhos padrão (`Ctrl+B/I/U/Z/Y`).

## Esquema do documento (`schema_version = 1`)
- Blocos padrão: `paragraph`, `heading` (níveis 1–3), `blockquote`, `bulletList`, `orderedList` (com recuo/aninhamento), `table`, `image` (local).
- Marcas de texto: `bold`, `italic`, `underline`, `strike`, `superscript`, `subscript`, `textStyle`/`color`, `highlight`, `textAlign`, `link`.
- Nós bíblicos declarados no esquema (renderização básica; edição interativa e menu `/` em **E4b**):
  - `bibleQuote`: citação de versículo (`reference`, `moduleId`, `moduleAbbr`, `snapshot`, `book`, `chapter`, `verseStart`, `verseEnd`).
  - `lexiconCard`: cartão de léxico (`strongId`, `moduleId`, `title`, `snapshot`).
  - `liveRef`: referência viva inline (`reference`, `book`, `chapter`, `verse`).
  - `exegeticalNote`: destaque/nota exegética ou ilustração (`kind`: `note` | `illustration`).

## Persistência, versões e mídia (`rhema.db` v3)
- `documents(id, title, kind, passage, doc_json, schema_version, created_at, updated_at, archived)` — `kind` ∈ `{sermon, exegesis, note}`; limite de 5 MB por `doc_json`.
- `document_versions(id, document_id, created_at, title, doc_json, schema_version)` — política rotativa: no máximo 1 cópia por minuto, mantendo as 20 mais recentes.
- Proteção contra perda: gravações são transacionais; JSON inválido/corrompido é rejeitado antes de tocar o banco; esvaziar um documento previamente preenchido força cópia de segurança imediata; restaurar uma versão salva primeiro o estado atual.
- `media(hash, mime, size, rel_path, created_at)` — imagens locais (`png`, `jpeg`, `webp`, `gif`, até 10 MB) salvas em `<app_data>/media/<sha256>.<ext>`, validadas contra path traversal.
- Autosave com debounce de 500 ms e indicador `Salvo`/`Salvando…`/`Erro ao salvar`.

## Migração v3 (sermões em blocos → documentos)
- Executada automaticamente (e idempotente) ao abrir `SermonStore` e exposta via `doc_migrate_sermons`.
- Mapeamento: `Heading` → `heading`, `Text` → `paragraph`s, `Verse` → `bibleQuote`, `Lexicon` → `lexiconCard`, `Note`/`Illustration` → `exegeticalNote`.
- As tabelas legadas (`sermons`, `sermon_blocks`, `sermon_versions`) permanecem intactas para rollback; a aba `Sermão` no modo `Leitura` continua funcionando.

## Segurança de colagem
- `sanitizePastedHtml` filtra HTML colado do Word e da web via `DOMParser`:
  - Remove `<script>`, `<style>`, `<iframe>`, `<object>`, `<embed>`, `<form>`, `<svg>`, `<math>`, atributos `on*`, `srcdoc` e classes `Mso*`.
  - Aceita apenas links `http://`, `https://` e `mailto:`.
  - Bloqueia imagens remotas (`http/https`) para manter o app 100% offline; imagens coladas da área de transferência são gravadas localmente via `doc_save_media`.
  - Mantém apenas propriedades CSS seguras (`color`, `background-color`, `text-align`, `font-weight`, `font-style`, `text-decoration`) sem `url()` ou `expression()`.

## Modo Documento
- Seletor no cabeçalho (`Leitura` | `Documento`): no modo `Documento`, o editor fica centralizado, a leitura bíblica vira painel lateral recolhível e o painel de estudo permanece à direita.
