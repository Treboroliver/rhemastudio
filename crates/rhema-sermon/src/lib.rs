//! Modelo, armazenamento SQLite e exportação Markdown de sermões e documentos ricos.

mod document;
mod error;
mod export;
mod migrate_v3;
mod model;
mod store;

pub use document::{
    DOC_JSON_SCHEMA_VERSION, Document, DocumentKind, DocumentSummary, DocumentVersionInfo,
    EMPTY_DOC_JSON, MAX_DOC_JSON_BYTES, MAX_MEDIA_BYTES, MediaRecord, migrate_doc_json_v1_to_v2,
    sha256_hex, validate_doc_json,
};
pub use error::{Result, SermonError};
pub use export::export_markdown;
pub use migrate_v3::{MigrationReport, blocks_to_doc_json};
pub use model::{
    Block, MAX_BASE_TEXT_CHARS, MAX_BLOCK_BYTES, MAX_BLOCKS, MAX_TITLE_CHARS, Sermon,
    SermonSummary, VersionInfo,
};
pub use store::{BACKUP_INTERVAL_MS, LATEST_SCHEMA, MAX_VERSIONS, SermonStore};
