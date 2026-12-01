# Rhema Studio

**Rhema Studio** is an offline-first desktop application built with **Rust** and **Tauri 2** (Rust backend) and a **Svelte 5** and **TypeScript** interface for deep biblical study, textual exegesis, original-language reading, Strong's lexicon/dictionary research, occurrence analysis, and sermon/study preparation.

> **Status & content notice:** This project is in **early development (alpha)**. Rhema Studio **does not distribute any Bible or study modules**—it only opens modules that the user already owns locally. Compatible with theWord modules (`.ont`, `.ot`, `.nt`, and `.twm`), opened strictly in read-only mode. Not affiliated with theWord.

---

## Implemented Features

- **Flexible Biblical Reference Parser (`rhema-refs`):** Parses single verses, ranges, and chapter references across Portuguese (`pt-BR`) and English (`en`) book abbreviations (e.g., `Jo 3:16-18`, `1Co 13`), with live reference detection in the document editor.
- **Original Languages, Transliteration & Morphology (`rhema-lexicon`, `rhema-twformat`):**
  - Renders Hebrew (RTL with bidi isolation and optional cantillation) and polytonic Greek text.
  - Word-by-word interlinear alignment ("Words of the verse") with Strong's numbers, transliteration, and morphology decoding (raw codes alongside decoded explanations).
  - Strong's, lemma, Louw-Nida, and DITAT (TWOT) lookup across multiple dictionaries, plus dynamic Strong's occurrence concordances by book and most-used translations.
- **Offline Module Support (`rhema-twformat`, `rhema-library`):**
  - Strictly read-only readers for `.ont` / `.ot` / `.nt` Bibles and `.twm` SQLite modules (commentaries, dictionaries, lexicons), supporting RTF, RVF, HTML, and zlib-compressed entries.
  - Tolerant parsing that isolates malformed entries and detects protected/encrypted modules (`.ontx`, `do.encrypt=1`, `secure=1`) without attempting to bypass protection.
- **Cross-Bible Versification (`rhema-versification`):** Maps references between English, Hebrew, Latin, Greek, and other versification traditions using compact TVTMS data derived from STEPBible (CC BY 4.0).
- **Indexed Lexical Search & Concordance (`rhema-lexicon`):** Local lexical indexing powered by `tantivy` and SQLite (`rusqlite`), covering dictionary/lexicon entries, reverse word-to-Strong lookup, Strong's occurrences, and cross-dictionary links.
- **Rich Document & Sermon Editor (`rhema-sermon`, `app/ui`):**
  - TipTap-based rich text editor with embedded interactive Bible quotes (live translation switching), lexicon cards, exegetical notes, live biblical references, and sanitized paste detection.
  - Atomic autosave, rotating version history, and Markdown export backed by a local SQLite database (`rhema.db`).
- **DOCX Importer (`rhema-import`):** Streaming `.docx` parser and `.twm` writer for importing personal study notes into dictionary or commentary modules (`dict` and `comm`).

---

## Workspace Architecture

Rhema Studio is organized as a Cargo workspace with a Tauri 2 desktop shell and a Svelte 5 + TypeScript + Tailwind CSS frontend:

```text
RhemaStudio/
├─ Cargo.toml                  # Cargo workspace definition
├─ crates/
│  ├─ rhema-core/              # Domain types (Book, VerseRef, VerseRange, RichText nodes, ModuleInfo)
│  ├─ rhema-refs/              # Biblical reference parser and formatter (pt-BR / en)
│  ├─ rhema-twformat/          # Read-only readers for .ont/.ot/.nt and .twm (RTF, RVF, HTML)
│  ├─ rhema-library/           # Module discovery, cataloging, and metadata cache
│  ├─ rhema-search/            # Reserved placeholder for full-text Bible search (not yet implemented)
│  ├─ rhema-lexicon/           # Lexical index (tantivy), reverse word→Strong, occurrences & links (SQLite)
│  ├─ rhema-sermon/            # Document/sermon data model, SQLite persistence, version history & export
│  ├─ rhema-import/            # Streaming .docx importer and .twm exporter (dict/comm)
│  ├─ rhema-versification/     # TVTMS versification tables, tradition detection & reference mapping
│  └─ rhema-cli/               # CLI tool for module inspection, lexical search, and .docx import
├─ app/
│  ├─ src-tauri/               # Tauri 2 backend, IPC commands, and study/library state
│  └─ ui/                      # Svelte 5 + TypeScript + Tailwind CSS + TipTap frontend
├─ tools/gen-fixtures/         # Synthetic module generator for automated tests
├─ fixtures/                   # Synthetic test fixtures
└─ docs/                       # Architecture, format specifications, roadmap, and data credits
```

---

## Roadmap

Planned features (tracked in [docs/04-roadmap.md](docs/04-roadmap.md) and [docs/PENDENCIAS.md](docs/PENDENCIAS.md)) include:

- **Full-text Bible search (`M5`):** Implementing the reserved `rhema-search` crate for fast local searches across Bible modules.
- **Study & UI polish (`A3b`, `A4`):** Hover verse popups, draggable panels, full light/dark theme polish, versification-aligned parallel columns, and in-app data credits screen.
- **Document editor & research canvas (`E4c`, `E4d`, `E5`):** Footnotes, print/export workflows, and a persistent research/diagram canvas.
- **Authoring & preaching (`A1.3`, `M4b`, `M7`):** General book (`.gbk.twm`) export, cross-reference chips, and pulpit/projection mode.

---

## Prerequisites

- **Rust** (stable toolchain, edition 2021+) and **Cargo**
- **Node.js** (18+ / LTS) and **npm** (for building the `app/ui` frontend)
- **Tauri 2 system dependencies** for your platform (e.g., WebView2 + MSVC build tools on Windows; `libwebkit2gtk` and GTK dev packages on Linux)

---

## Building and Running

### Rust Workspace (Core Crates & CLI)

```bash
# Build all workspace crates
cargo build --workspace

# Run formatting, lints, and Rust test suite
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Inspect a module using the CLI
cargo run -p rhema-cli -- inspect <path-to-module>
```

### Desktop Application (`app/`)

```bash
# 1. Install frontend dependencies and verify UI checks/tests
cd app/ui
npm install
npm run check
npx vitest run
npm run build

# 2. Run the Tauri desktop app in development mode (from app/)
cd ..
cargo tauri dev

# Or build the release bundle
cargo tauri build
```

---

## Contributing

Contributions, bug reports, and pull requests are welcome! Before submitting a PR:

1. Ensure `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` pass.
2. In `app/ui`, verify `npm run check` and `npx vitest run` pass.
3. Keep tests self-contained using synthetic fixtures (`tools/gen-fixtures`); never commit copyrighted or protected third-party modules.

---

## License

This project is licensed under the **MIT License** — see the [LICENSE](LICENSE) file for details.

Third-party data attributions (such as STEPBible TVTMS versification data under CC BY 4.0) are documented in [docs/creditos-dados.md](docs/creditos-dados.md).
