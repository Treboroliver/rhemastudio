use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Result, SermonError};
use crate::model::{MAX_BASE_TEXT_CHARS, validate_id, validate_title};
use crate::store::{BACKUP_INTERVAL_MS, MAX_VERSIONS, SermonStore, fold_text, found};

pub const DOC_JSON_SCHEMA_VERSION: i64 = 2;
pub const MAX_DOC_JSON_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_MEDIA_BYTES: usize = 10 * 1024 * 1024;
pub const EMPTY_DOC_JSON: &str = r#"{"type":"doc","content":[{"type":"paragraph"}]}"#;
const COPY_SUFFIX: &str = " (cópia)";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Sermon,
    Exegesis,
    Note,
}

impl DocumentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sermon => "sermon",
            Self::Exegesis => "exegesis",
            Self::Note => "note",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        match raw {
            "sermon" => Ok(Self::Sermon),
            "exegesis" => Ok(Self::Exegesis),
            "note" => Ok(Self::Note),
            other => Err(SermonError::Corrupt(format!(
                "tipo de documento inválido: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub kind: DocumentKind,
    pub passage: String,
    pub doc_json: String,
    pub schema_version: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentSummary {
    pub id: String,
    pub title: String,
    pub kind: DocumentKind,
    pub passage: String,
    pub schema_version: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentVersionInfo {
    pub id: i64,
    pub document_id: String,
    pub created_at: i64,
    pub title: String,
    pub schema_version: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaRecord {
    pub hash: String,
    pub mime: String,
    pub size: usize,
    pub rel_path: String,
    pub created_at: i64,
}

impl Document {
    pub fn new(
        title: impl Into<String>,
        kind: DocumentKind,
        passage: impl Into<String>,
        now: i64,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.into(),
            kind,
            passage: passage.into(),
            doc_json: EMPTY_DOC_JSON.to_string(),
            schema_version: DOC_JSON_SCHEMA_VERSION,
            created_at: now,
            updated_at: now,
            archived: false,
        }
    }

    pub fn validate(&self) -> Result<()> {
        validate_id(&self.id)?;
        validate_title(&self.title)?;
        if self.passage.chars().count() > MAX_BASE_TEXT_CHARS {
            return Err(SermonError::BaseTextTooLong {
                max: MAX_BASE_TEXT_CHARS,
            });
        }
        if self.schema_version < 1 || self.schema_version > DOC_JSON_SCHEMA_VERSION {
            return Err(SermonError::UnsupportedSchema {
                found: self.schema_version,
            });
        }
        validate_doc_json(&self.doc_json)?;
        Ok(())
    }
}

pub fn validate_doc_json(doc_json: &str) -> Result<Value> {
    if doc_json.trim().is_empty() {
        return Err(SermonError::InvalidDocument("conteúdo vazio"));
    }
    if doc_json.len() > MAX_DOC_JSON_BYTES {
        return Err(SermonError::DocumentTooLarge {
            max: MAX_DOC_JSON_BYTES,
        });
    }
    let parsed: Value = serde_json::from_str(doc_json)
        .map_err(|_| SermonError::InvalidDocument("JSON inválido"))?;
    let Some(obj) = parsed.as_object() else {
        return Err(SermonError::InvalidDocument("raiz não é objeto"));
    };
    if obj.get("type").and_then(Value::as_str) != Some("doc") {
        return Err(SermonError::InvalidDocument("raiz deve ter type=doc"));
    }
    if !obj.get("content").is_some_and(Value::is_array) {
        return Err(SermonError::InvalidDocument("campo content ausente"));
    }
    Ok(parsed)
}

fn doc_has_meaningful_content(val: &Value) -> bool {
    if let Some(text) = val.get("text").and_then(Value::as_str)
        && !text.trim().is_empty()
    {
        return true;
    }
    if let Some(ty) = val.get("type").and_then(Value::as_str)
        && matches!(
            ty,
            "bibleQuote" | "lexiconCard" | "liveRef" | "image" | "table" | "horizontalRule"
        )
    {
        return true;
    }
    if let Some(children) = val.get("content").and_then(Value::as_array) {
        return children.iter().any(doc_has_meaningful_content);
    }
    false
}

fn mime_extension(mime: &str) -> Option<&'static str> {
    match mime.trim().to_ascii_lowercase().as_str() {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        _ => None,
    }
}

fn is_valid_sha256_hex(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl SermonStore {
    pub fn doc_create(&self, title: &str, kind: DocumentKind, passage: &str) -> Result<Document> {
        let doc = Document::new(title, kind, passage, self.now());
        self.doc_save(&doc)
    }

    pub fn doc_get(&self, id: &str) -> Result<Document> {
        validate_id(id)?;
        load_document(&self.lock(), id)?.ok_or(SermonError::NotFound)
    }

    pub fn doc_list(
        &self,
        include_archived: bool,
        kind: Option<DocumentKind>,
    ) -> Result<Vec<DocumentSummary>> {
        let conn = self.lock();
        let kind_str = kind.map(DocumentKind::as_str);
        let mut stmt = conn.prepare(
            "SELECT id, title, kind, passage, schema_version, created_at, updated_at, archived
             FROM documents
             WHERE (?1 OR archived = 0)
               AND (?2 IS NULL OR kind = ?2)
             ORDER BY updated_at DESC, id",
        )?;
        let rows = stmt.query_map(params![include_archived, kind_str], |row| {
            let kind_raw: String = row.get(2)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                kind_raw,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, i64>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, i64>(7)? != 0,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, title, kind_raw, passage, schema_version, created_at, updated_at, archived) =
                row?;
            out.push(DocumentSummary {
                id,
                title,
                kind: DocumentKind::parse(&kind_raw)?,
                passage,
                schema_version,
                created_at,
                updated_at,
                archived,
            });
        }
        Ok(out)
    }

    pub fn doc_search(
        &self,
        query: &str,
        include_archived: bool,
        kind: Option<DocumentKind>,
    ) -> Result<Vec<DocumentSummary>> {
        let needle = fold_text(query.trim());
        Ok(self
            .doc_list(include_archived, kind)?
            .into_iter()
            .filter(|summary| needle.is_empty() || fold_text(&summary.title).contains(&needle))
            .collect())
    }

    pub fn doc_save(&self, doc: &Document) -> Result<Document> {
        let incoming_val = validate_doc_json(&doc.doc_json)?;
        doc.validate()?;
        let now = self.now();
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let created_at = if let Some(previous) = load_document(&tx, &doc.id)? {
            if doc_differs(&previous, doc) {
                let prev_has_content = serde_json::from_str::<Value>(&previous.doc_json)
                    .map(|v| doc_has_meaningful_content(&v))
                    .unwrap_or(false);
                let next_has_content = doc_has_meaningful_content(&incoming_val);
                if prev_has_content && !next_has_content {
                    // Sempre guarda cópia antes de esvaziar um documento preenchido.
                    insert_doc_version(&tx, &previous, now)?;
                } else {
                    backup_doc_if_due(&tx, &previous, now)?;
                }
            }
            previous.created_at
        } else {
            now
        };

        tx.execute(
            "INSERT INTO documents (id, title, kind, passage, doc_json, schema_version, created_at, updated_at, archived)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                kind = excluded.kind,
                passage = excluded.passage,
                doc_json = excluded.doc_json,
                schema_version = excluded.schema_version,
                updated_at = excluded.updated_at,
                archived = excluded.archived",
            params![
                doc.id,
                doc.title,
                doc.kind.as_str(),
                doc.passage,
                doc.doc_json,
                doc.schema_version,
                created_at,
                now,
                i64::from(doc.archived)
            ],
        )?;
        tx.commit()?;
        Ok(Document {
            created_at,
            updated_at: now,
            ..doc.clone()
        })
    }

    pub fn doc_duplicate(&self, id: &str) -> Result<Document> {
        let source = self.doc_get(id)?;
        let now = self.now();
        let mut copy = source;
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.title = duplicate_doc_title(&copy.title);
        copy.created_at = now;
        copy.updated_at = now;
        copy.archived = false;
        self.doc_save(&copy)
    }

    pub fn doc_archive(&self, id: &str, archived: bool) -> Result<()> {
        validate_id(id)?;
        let changed = self.lock().execute(
            "UPDATE documents SET archived = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, i64::from(archived), self.now()],
        )?;
        found(changed)
    }

    pub fn doc_delete(&self, id: &str) -> Result<()> {
        validate_id(id)?;
        let changed = self
            .lock()
            .execute("DELETE FROM documents WHERE id = ?1", [id])?;
        found(changed)
    }

    pub fn doc_versions(&self, document_id: &str) -> Result<Vec<DocumentVersionInfo>> {
        validate_id(document_id)?;
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, document_id, created_at, title, schema_version
             FROM document_versions
             WHERE document_id = ?1
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([document_id], |row| {
            Ok(DocumentVersionInfo {
                id: row.get(0)?,
                document_id: row.get(1)?,
                created_at: row.get(2)?,
                title: row.get(3)?,
                schema_version: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn doc_restore_version(&self, document_id: &str, version_id: i64) -> Result<Document> {
        validate_id(document_id)?;
        let now = self.now();
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let row = tx
            .query_row(
                "SELECT title, doc_json, schema_version FROM document_versions WHERE id = ?1 AND document_id = ?2",
                params![version_id, document_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
            )
            .optional()?
            .ok_or(SermonError::NotFound)?;
        let (title, doc_json, schema_version) = row;
        validate_doc_json(&doc_json)?;
        let current = load_document(&tx, document_id)?.ok_or(SermonError::NotFound)?;
        if current.title != title || current.doc_json != doc_json {
            insert_doc_version(&tx, &current, now)?;
        }
        tx.execute(
            "UPDATE documents SET title = ?2, doc_json = ?3, schema_version = ?4, updated_at = ?5 WHERE id = ?1",
            params![document_id, title, doc_json, schema_version, now],
        )?;
        tx.commit()?;
        Ok(Document {
            title,
            doc_json,
            schema_version,
            updated_at: now,
            ..current
        })
    }

    pub fn media_save(&self, media_dir: &Path, mime: &str, bytes: &[u8]) -> Result<MediaRecord> {
        let Some(ext) = mime_extension(mime) else {
            return Err(SermonError::InvalidMedia("tipo de imagem não suportado"));
        };
        if bytes.is_empty() {
            return Err(SermonError::InvalidMedia("arquivo de imagem vazio"));
        }
        if bytes.len() > MAX_MEDIA_BYTES {
            return Err(SermonError::MediaTooLarge {
                max: MAX_MEDIA_BYTES,
            });
        }
        let hash = sha256_hex(bytes);
        let rel_path = format!("{hash}.{ext}");
        let target = media_dir.join(&rel_path);
        fs::create_dir_all(media_dir)?;
        if !target.exists() {
            let tmp = media_dir.join(format!("{hash}.{ext}.tmp"));
            fs::write(&tmp, bytes)?;
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::remove_file(&tmp);
                if !target.exists() {
                    fs::write(&target, bytes)?;
                }
            }
        }
        let now = self.now();
        let conn = self.lock();
        conn.execute(
            "INSERT OR IGNORE INTO media (hash, mime, size, rel_path, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                hash,
                mime.trim().to_ascii_lowercase(),
                bytes.len() as i64,
                rel_path,
                now
            ],
        )?;
        let record = conn.query_row(
            "SELECT hash, mime, size, rel_path, created_at FROM media WHERE hash = ?1",
            [&hash],
            |r| {
                Ok(MediaRecord {
                    hash: r.get(0)?,
                    mime: r.get(1)?,
                    size: r.get::<_, i64>(2)?.max(0) as usize,
                    rel_path: r.get(3)?,
                    created_at: r.get(4)?,
                })
            },
        )?;
        Ok(record)
    }

    pub fn media_get(&self, media_dir: &Path, hash: &str) -> Result<(MediaRecord, Vec<u8>)> {
        if !is_valid_sha256_hex(hash) {
            return Err(SermonError::InvalidMedia("identificador de mídia inválido"));
        }
        let record = self
            .lock()
            .query_row(
                "SELECT hash, mime, size, rel_path, created_at FROM media WHERE hash = ?1",
                [hash],
                |r| {
                    Ok(MediaRecord {
                        hash: r.get(0)?,
                        mime: r.get(1)?,
                        size: r.get::<_, i64>(2)?.max(0) as usize,
                        rel_path: r.get(3)?,
                        created_at: r.get(4)?,
                    })
                },
            )
            .optional()?
            .ok_or(SermonError::NotFound)?;
        let file_name = Path::new(&record.rel_path)
            .file_name()
            .ok_or(SermonError::InvalidMedia("caminho de mídia inválido"))?;
        let bytes = fs::read(media_dir.join(file_name))?;
        Ok((record, bytes))
    }
}

fn doc_differs(a: &Document, b: &Document) -> bool {
    a.title != b.title
        || a.kind != b.kind
        || a.passage != b.passage
        || a.doc_json != b.doc_json
        || a.schema_version != b.schema_version
}

fn load_document(conn: &Connection, id: &str) -> Result<Option<Document>> {
    let row = conn
        .query_row(
            "SELECT title, kind, passage, doc_json, schema_version, created_at, updated_at, archived
             FROM documents WHERE id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)? != 0,
                ))
            },
        )
        .optional()?;
    let Some((
        title,
        kind_raw,
        passage,
        doc_json,
        schema_version,
        created_at,
        updated_at,
        archived,
    )) = row
    else {
        return Ok(None);
    };
    Ok(Some(Document {
        id: id.to_string(),
        title,
        kind: DocumentKind::parse(&kind_raw)?,
        passage,
        doc_json: if schema_version < DOC_JSON_SCHEMA_VERSION {
            migrate_doc_json_v1_to_v2(&doc_json)
        } else {
            doc_json
        },
        schema_version: schema_version.max(DOC_JSON_SCHEMA_VERSION),
        created_at,
        updated_at,
        archived,
    }))
}

/// Migra idempotentemente `doc_json` da v1 (E4a) para v2 (E4b) sem perder dados.
pub fn migrate_doc_json_v1_to_v2(raw: &str) -> String {
    let Ok(mut val) = serde_json::from_str::<Value>(raw) else {
        return raw.to_string();
    };
    migrate_node_v1_to_v2(&mut val);
    val.to_string()
}

fn migrate_node_v1_to_v2(node: &mut Value) {
    let Some(obj) = node.as_object_mut() else {
        return;
    };
    let node_type = obj
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    if node_type == "bibleQuote"
        && let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
    {
        if !attrs.contains_key("bibleId")
            && let Some(v) = attrs.remove("moduleId")
        {
            attrs.insert("bibleId".into(), v);
        }
        if !attrs.contains_key("bibleAbbr")
            && let Some(v) = attrs.remove("moduleAbbr")
        {
            attrs.insert("bibleAbbr".into(), v);
        }
        if !attrs.contains_key("savedText")
            && let Some(v) = attrs.remove("snapshot")
        {
            attrs.insert("savedText".into(), v);
        }
        attrs
            .entry("bibleTitle")
            .or_insert_with(|| Value::String(String::new()));
        attrs.entry("showNumbers").or_insert(Value::Bool(false));
        attrs.entry("edited").or_insert(Value::Bool(false));
        attrs.entry("savedOnly").or_insert(Value::Bool(false));
    } else if node_type == "lexiconCard"
        && let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
    {
        if !attrs.contains_key("key")
            && let Some(v) = attrs.remove("strongId")
        {
            attrs.insert("key".into(), v);
        }
        if !attrs.contains_key("shortDef")
            && let Some(v) = attrs.remove("snapshot")
        {
            attrs.insert("shortDef".into(), v);
        }
        attrs
            .entry("keyKind")
            .or_insert_with(|| Value::String("strong".into()));
        attrs
            .entry("moduleTitle")
            .or_insert_with(|| Value::String(String::new()));
        attrs.entry("lemma").or_insert(Value::Null);
        attrs.entry("translit").or_insert(Value::Null);
    } else if node_type == "exegeticalNote"
        && let Some(attrs) = obj.get_mut("attrs").and_then(Value::as_object_mut)
    {
        attrs
            .entry("title")
            .or_insert_with(|| Value::String(String::new()));
    } else if node_type == "liveRef" {
        // v1 armazenava liveRef como nó inline atom; v2 usa texto com marca liveRef.
        let attrs_val = obj
            .get("attrs")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let ref_text = attrs_val
            .get("reference")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let verse = attrs_val.get("verse").cloned().unwrap_or(Value::Null);
        let mark_attrs = serde_json::json!({
            "reference": ref_text,
            "book": attrs_val.get("book").cloned().unwrap_or(Value::Null),
            "chapter": attrs_val.get("chapter").cloned().unwrap_or(Value::Null),
            "verseStart": attrs_val.get("verseStart").cloned().unwrap_or_else(|| verse.clone()),
            "verseEnd": attrs_val.get("verseEnd").cloned().unwrap_or(verse)
        });
        obj.clear();
        obj.insert("type".into(), Value::String("text".into()));
        obj.insert("text".into(), Value::String(ref_text));
        obj.insert(
            "marks".into(),
            Value::Array(vec![serde_json::json!({
                "type": "liveRef",
                "attrs": mark_attrs
            })]),
        );
        return;
    }

    if let Some(children) = obj.get_mut("content").and_then(Value::as_array_mut) {
        for child in children {
            migrate_node_v1_to_v2(child);
        }
    }
}

fn backup_doc_if_due(tx: &Transaction<'_>, doc: &Document, now: i64) -> Result<()> {
    let last_backup: Option<i64> = tx
        .query_row(
            "SELECT created_at FROM document_versions WHERE document_id = ?1 ORDER BY id DESC LIMIT 1",
            [&doc.id],
            |row| row.get(0),
        )
        .optional()?;
    if last_backup.is_none_or(|last| now - last >= BACKUP_INTERVAL_MS) {
        insert_doc_version(tx, doc, now)?;
    }
    Ok(())
}

fn insert_doc_version(tx: &Transaction<'_>, doc: &Document, now: i64) -> Result<()> {
    tx.execute(
        "INSERT INTO document_versions (document_id, created_at, title, doc_json, schema_version)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![doc.id, now, doc.title, doc.doc_json, doc.schema_version],
    )?;
    tx.execute(
        "DELETE FROM document_versions
         WHERE document_id = ?1 AND id NOT IN (
             SELECT id FROM document_versions WHERE document_id = ?1 ORDER BY id DESC LIMIT ?2
         )",
        params![doc.id, MAX_VERSIONS as i64],
    )?;
    Ok(())
}

fn duplicate_doc_title(title: &str) -> String {
    let limit = crate::model::MAX_TITLE_CHARS.saturating_sub(COPY_SUFFIX.chars().count());
    let base: String = title.chars().take(limit).collect();
    format!("{base}{COPY_SUFFIX}")
}

/// SHA-256 (FIPS 180-4) sem dependências externas.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let b = &chunk[i * 4..i * 4 + 4];
            *word = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI64, Ordering};

    use super::*;

    fn test_store(now: Arc<AtomicI64>) -> (tempfile::TempDir, SermonStore) {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = SermonStore::open_with_clock(
            &dir.path().join("rhema.db"),
            Box::new(move || now.load(Ordering::Relaxed)),
        )
        .expect("abrir store");
        (dir, store)
    }

    #[test]
    fn sha256_matches_nist_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn document_crud_versions_and_restore_work() {
        let clock = Arc::new(AtomicI64::new(1_000));
        let (_dir, store) = test_store(clock.clone());

        let mut doc = store
            .doc_create("Estudo sintético", DocumentKind::Exegesis, "Ref 1:1")
            .expect("criar");
        assert_eq!(store.doc_list(false, None).expect("listar").len(), 1);
        assert_eq!(
            store
                .doc_list(false, Some(DocumentKind::Sermon))
                .expect("filtro")
                .len(),
            0
        );

        // Alteração 1 gera backup do estado anterior
        doc.doc_json =
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Versão A"}]}]}"#
                .to_string();
        clock.store(2_000, Ordering::Relaxed);
        doc = store.doc_save(&doc).expect("salvar A");
        assert_eq!(store.doc_versions(&doc.id).expect("v1").len(), 1);

        // Dentro de 1 minuto não cria nova versão
        doc.doc_json =
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Versão B"}]}]}"#
                .to_string();
        clock.store(30_000, Ordering::Relaxed);
        doc = store.doc_save(&doc).expect("salvar B");
        assert_eq!(store.doc_versions(&doc.id).expect("v1b").len(), 1);

        // Após 1 minuto cria versão
        doc.doc_json =
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Versão C"}]}]}"#
                .to_string();
        clock.store(120_000, Ordering::Relaxed);
        doc = store.doc_save(&doc).expect("salvar C");
        let versions = store.doc_versions(&doc.id).expect("v2");
        assert_eq!(versions.len(), 2);

        // Restaurar guarda a versão atual antes
        clock.store(125_000, Ordering::Relaxed);
        let restored = store
            .doc_restore_version(&doc.id, versions[0].id)
            .expect("restaurar");
        assert!(restored.doc_json.contains("Versão B"));
        assert_eq!(store.doc_versions(&doc.id).expect("v3").len(), 3);

        // Duplicar, arquivar, excluir
        let copy = store.doc_duplicate(&doc.id).expect("duplicar");
        assert!(copy.title.ends_with("(cópia)"));
        store.doc_archive(&copy.id, true).expect("arquivar");
        assert_eq!(store.doc_list(false, None).expect("ativos").len(), 1);
        assert_eq!(store.doc_list(true, None).expect("todos").len(), 2);
        store.doc_delete(&copy.id).expect("excluir");
        assert_eq!(store.doc_list(true, None).expect("após excluir").len(), 1);
    }

    #[test]
    fn clearing_non_empty_doc_forces_backup_and_corrupt_json_is_rejected() {
        let clock = Arc::new(AtomicI64::new(1_000));
        let (_dir, store) = test_store(clock.clone());

        let mut doc = store
            .doc_create("Sermão seguro", DocumentKind::Sermon, "")
            .expect("criar");
        doc.doc_json =
            r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Conteúdo importante"}]}]}"#
                .to_string();
        doc = store.doc_save(&doc).expect("salvar conteúdo");

        // JSON corrompido é rejeitado sem tocar no banco
        let mut bad = doc.clone();
        bad.doc_json = "{corrupt".to_string();
        assert!(matches!(
            store.doc_save(&bad),
            Err(SermonError::InvalidDocument(_))
        ));
        assert!(
            store
                .doc_get(&doc.id)
                .expect("ler")
                .doc_json
                .contains("Conteúdo importante")
        );

        // Mesmo dentro de 1 minuto, esvaziar um documento preenchido força backup prévio
        clock.store(2_000, Ordering::Relaxed);
        let mut empty = doc.clone();
        empty.doc_json = EMPTY_DOC_JSON.to_string();
        store.doc_save(&empty).expect("esvaziar");
        let versions = store.doc_versions(&doc.id).expect("versões");
        assert!(versions.len() >= 2);
    }

    #[test]
    fn media_save_and_get_enforce_mime_size_and_hash() {
        let clock = Arc::new(AtomicI64::new(1_000));
        let (dir, store) = test_store(clock);
        let media_dir = dir.path().join("media");

        let payload = b"\x89PNG\r\n\x1a\nsynthetic";
        let rec = store
            .media_save(&media_dir, "image/png", payload)
            .expect("salvar png");
        assert_eq!(rec.size, payload.len());
        assert_eq!(rec.hash.len(), 64);

        let (loaded, bytes) = store.media_get(&media_dir, &rec.hash).expect("ler png");
        assert_eq!(loaded.hash, rec.hash);
        assert_eq!(bytes, payload);

        // Rejeita MIME não suportado e path traversal no hash
        assert!(matches!(
            store.media_save(&media_dir, "image/svg+xml", b"<svg/>"),
            Err(SermonError::InvalidMedia(_))
        ));
        assert!(matches!(
            store.media_get(&media_dir, "../etc/passwd"),
            Err(SermonError::InvalidMedia(_))
        ));
    }

    #[test]
    fn migrates_v1_doc_json_to_v2_idempotently_without_losing_data() {
        let v1 = serde_json::json!({
            "type": "doc",
            "content": [
                {
                    "type": "bibleQuote",
                    "attrs": {
                        "reference": "Jo 3:16",
                        "moduleId": "m1",
                        "moduleAbbr": "SINT",
                        "snapshot": "Texto sintetico.",
                        "book": 43, "chapter": 3, "verseStart": 16, "verseEnd": 16
                    }
                },
                {
                    "type": "lexiconCard",
                    "attrs": {
                        "strongId": "G25",
                        "moduleId": "d1",
                        "title": "agapao",
                        "snapshot": "Definicao sintetica."
                    }
                },
                {
                    "type": "paragraph",
                    "content": [
                        {
                            "type": "liveRef",
                            "attrs": { "reference": "Sl 23:1", "book": 19, "chapter": 23, "verse": 1 }
                        }
                    ]
                },
                {
                    "type": "exegeticalNote",
                    "attrs": { "kind": "note" },
                    "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": "Nota" }] }]
                }
            ]
        })
        .to_string();

        let v2_once = migrate_doc_json_v1_to_v2(&v1);
        let v2_twice = migrate_doc_json_v1_to_v2(&v2_once);
        assert_eq!(v2_once, v2_twice);

        let parsed: Value = serde_json::from_str(&v2_once).expect("v2 json");
        let items = parsed["content"].as_array().expect("content");
        assert_eq!(items[0]["attrs"]["bibleId"], "m1");
        assert_eq!(items[0]["attrs"]["savedText"], "Texto sintetico.");
        assert_eq!(items[1]["attrs"]["key"], "G25");
        assert_eq!(items[1]["attrs"]["shortDef"], "Definicao sintetica.");
        assert_eq!(items[2]["content"][0]["type"], "text");
        assert_eq!(items[2]["content"][0]["marks"][0]["type"], "liveRef");
        assert_eq!(items[3]["attrs"]["title"], "");
    }
}
