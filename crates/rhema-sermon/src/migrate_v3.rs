use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::document::{DOC_JSON_SCHEMA_VERSION, DocumentKind, EMPTY_DOC_JSON};
use crate::error::Result;
use crate::model::Block;
use crate::store::SermonStore;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationReport {
    pub converted: usize,
    pub skipped: usize,
    pub reasons: Vec<String>,
}

impl SermonStore {
    /// Migra sermões em blocos (`sermons` + `sermon_blocks`) para `documents` (`doc_json`).
    /// Idempotente: ignora sermões cujo `id` já existe em `documents` e mantém as tabelas antigas intactas.
    pub fn migrate_sermons_to_documents(&self) -> Result<MigrationReport> {
        let mut conn = self.lock();
        migrate_sermons_in_conn(&mut conn)
    }
}

pub(crate) fn migrate_sermons_in_conn(conn: &mut Connection) -> Result<MigrationReport> {
    let mut report = MigrationReport::default();
    let sermons = {
        let mut stmt = conn.prepare(
            "SELECT id, title, base_text, created_at, updated_at, archived FROM sermons ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
            ))
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    if sermons.is_empty() {
        return Ok(report);
    }

    let tx = conn.transaction()?;
    for (id, title, base_text, created_at, updated_at, archived) in sermons {
        let exists: Option<i64> = tx
            .query_row("SELECT 1 FROM documents WHERE id = ?1", [&id], |r| r.get(0))
            .optional()?;
        if exists.is_some() {
            report.skipped += 1;
            continue;
        }

        let block_jsons: Vec<String> = {
            let mut stmt = tx.prepare_cached(
                "SELECT json FROM sermon_blocks WHERE sermon_id = ?1 ORDER BY position",
            )?;
            let rows = stmt.query_map([&id], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };

        let mut blocks = Vec::with_capacity(block_jsons.len());
        let mut parse_failed = false;
        for (idx, raw) in block_jsons.iter().enumerate() {
            match serde_json::from_str::<Block>(raw) {
                Ok(block) => blocks.push(block),
                Err(_) => {
                    report.skipped += 1;
                    report
                        .reasons
                        .push(format!("sermon {id}: bloco {idx} ilegível"));
                    parse_failed = true;
                    break;
                }
            }
        }
        if parse_failed {
            continue;
        }

        let doc_json = blocks_to_doc_json(&blocks);
        tx.execute(
            "INSERT INTO documents (id, title, kind, passage, doc_json, schema_version, created_at, updated_at, archived)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                title,
                DocumentKind::Sermon.as_str(),
                base_text,
                doc_json,
                DOC_JSON_SCHEMA_VERSION,
                created_at,
                updated_at,
                archived
            ],
        )?;
        report.converted += 1;
    }
    tx.commit()?;
    Ok(report)
}

pub fn blocks_to_doc_json(blocks: &[Block]) -> String {
    if blocks.is_empty() {
        return EMPTY_DOC_JSON.to_string();
    }
    let mut nodes: Vec<Value> = Vec::with_capacity(blocks.len());
    for block in blocks {
        match block {
            Block::Heading { level, text, .. } => {
                let lvl = (*level).clamp(1, 3);
                if text.is_empty() {
                    nodes.push(json!({ "type": "heading", "attrs": { "level": lvl } }));
                } else {
                    nodes.push(json!({
                        "type": "heading",
                        "attrs": { "level": lvl },
                        "content": [{ "type": "text", "text": text }]
                    }));
                }
            }
            Block::Text { markdown, .. } => {
                nodes.extend(markdown_to_paragraphs(markdown));
            }
            Block::Verse {
                range,
                module_id,
                module_abbr,
                snapshot,
                ..
            } => {
                let reference = format_verse_range(range);
                let show_numbers = range.start != range.end;
                nodes.push(json!({
                    "type": "bibleQuote",
                    "attrs": {
                        "reference": reference,
                        "bibleId": module_id,
                        "bibleAbbr": module_abbr,
                        "bibleTitle": module_abbr,
                        "savedText": snapshot,
                        "book": range.start.book.number(),
                        "chapter": range.start.chapter,
                        "verseStart": range.start.verse,
                        "verseEnd": range.end.verse,
                        "showNumbers": show_numbers,
                        "edited": false,
                        "savedOnly": false
                    }
                }));
            }
            Block::Lexicon {
                strong_id,
                module_id,
                title,
                snapshot,
                ..
            } => {
                nodes.push(json!({
                    "type": "lexiconCard",
                    "attrs": {
                        "key": strong_id,
                        "keyKind": "strong",
                        "moduleId": module_id,
                        "moduleTitle": module_id,
                        "title": title,
                        "lemma": null,
                        "translit": null,
                        "shortDef": snapshot
                    }
                }));
            }
            Block::Note { markdown, .. } => {
                nodes.push(json!({
                    "type": "exegeticalNote",
                    "attrs": { "kind": "note", "title": "" },
                    "content": markdown_to_paragraphs(markdown)
                }));
            }
            Block::Illustration { markdown, .. } => {
                nodes.push(json!({
                    "type": "exegeticalNote",
                    "attrs": { "kind": "illustration", "title": "" },
                    "content": markdown_to_paragraphs(markdown)
                }));
            }
        }
    }
    if nodes.is_empty() {
        return EMPTY_DOC_JSON.to_string();
    }
    json!({ "type": "doc", "content": nodes }).to_string()
}

fn markdown_to_paragraphs(markdown: &str) -> Vec<Value> {
    let normalized = markdown.replace("\r\n", "\n");
    let parts: Vec<&str> = normalized
        .split("\n\n")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return vec![json!({ "type": "paragraph" })];
    }
    parts
        .into_iter()
        .map(|part| {
            json!({
                "type": "paragraph",
                "content": [{ "type": "text", "text": part }]
            })
        })
        .collect()
}

fn format_verse_range(range: &rhema_core::VerseRange) -> String {
    range.to_string()
}

#[cfg(test)]
mod tests {
    use rhema_core::{Book, VerseRange, VerseRef};
    use serde_json::Value;

    use super::*;
    use crate::document::validate_doc_json;
    use crate::model::Sermon;

    #[test]
    fn migrates_all_six_block_kinds_idempotently_keeping_old_tables() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("rhema.db");
        let store = SermonStore::open(&db_path).expect("abrir");

        let mut sermon = Sermon::new("Sermão completo sintético", "Jo 3:16", 1_000);
        let v_start = VerseRef::new(Book::John, 3, 16);
        let v_end = VerseRef::new(Book::John, 3, 17);
        sermon.blocks = vec![
            Block::Heading {
                id: "b1".into(),
                level: 2,
                text: "Introdução sintética".into(),
            },
            Block::Text {
                id: "b2".into(),
                markdown: "Parágrafo um.\n\nParágrafo dois.".into(),
            },
            Block::Verse {
                id: "b3".into(),
                range: VerseRange::new(v_start, v_end).expect("range"),
                module_id: "mod-sint".into(),
                module_abbr: "SINT".into(),
                snapshot: "Texto sintético de passagem.".into(),
            },
            Block::Lexicon {
                id: "b4".into(),
                strong_id: "G25".into(),
                module_id: "dict-sint".into(),
                title: "agapao".into(),
                snapshot: "Glosa sintética.".into(),
            },
            Block::Note {
                id: "b5".into(),
                markdown: "Observação exegética sintética.".into(),
            },
            Block::Illustration {
                id: "b6".into(),
                markdown: "Exemplo sintético.".into(),
            },
        ];
        let saved = store.save(&sermon).expect("salvar sermão");

        let first = store.migrate_sermons_to_documents().expect("migrar 1");
        assert_eq!(first.converted, 1);
        assert_eq!(first.skipped, 0);
        assert!(first.reasons.is_empty());

        let doc = store.doc_get(&saved.id).expect("ler documento migrado");
        assert_eq!(doc.title, "Sermão completo sintético");
        assert_eq!(doc.kind, DocumentKind::Sermon);
        assert_eq!(doc.passage, "Jo 3:16");
        let parsed: Value = validate_doc_json(&doc.doc_json).expect("json válido");
        let types: Vec<&str> = parsed["content"]
            .as_array()
            .expect("array")
            .iter()
            .filter_map(|n| n["type"].as_str())
            .collect();
        assert_eq!(
            types,
            vec![
                "heading",
                "paragraph",
                "paragraph",
                "bibleQuote",
                "lexiconCard",
                "exegeticalNote",
                "exegeticalNote"
            ]
        );

        // Tabelas antigas intactas para rollback
        assert_eq!(
            store
                .get(&saved.id)
                .expect("sermão antigo intacto")
                .blocks
                .len(),
            6
        );

        // Idempotente: segunda execução pula o já migrado
        let second = store.migrate_sermons_to_documents().expect("migrar 2");
        assert_eq!(second.converted, 0);
        assert_eq!(second.skipped, 1);
    }
}
