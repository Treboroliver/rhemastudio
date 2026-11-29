pub mod converter;
pub mod table;
pub mod types;

use std::sync::OnceLock;

use rhema_core::VerseRef;

pub use converter::{convert_tvtms_dir, parse_tvtms_condensed};
pub use table::{
    CellValue, ColumnTests, CompactRef, MappingRow, RefSpan, SectionRule, TestCondition,
    VersificationTable,
};
pub use types::{
    BibleShape, DecisiveChapter, DetectionResult, MappedTarget, Tradition, VersificationError,
};

const EMBEDDED_TABLE_JSON: &str = include_str!("../data/tvtms-table.json");

static BUILTIN_TABLE: OnceLock<VersificationTable> = OnceLock::new();

/// Retorna a tabela embutida de versificação TVTMS.
pub fn builtin_table() -> &'static VersificationTable {
    BUILTIN_TABLE.get_or_init(|| {
        serde_json::from_str(EMBEDDED_TABLE_JSON).unwrap_or_else(|_| {
            VersificationTable::new("STEPBible-Data TVTMS (vazia)", Vec::new())
        })
    })
}

/// Detecta a tradição predominante de uma Bíblia pela metodologia TVTMS.
pub fn detect_tradition(shape: &BibleShape) -> DetectionResult {
    builtin_table().detect_tradition(shape)
}

/// Mapeia uma referência entre tradições usando a tabela TVTMS embutida.
pub fn map_ref(reference: VerseRef, from: &Tradition, to: &Tradition) -> Vec<MappedTarget> {
    builtin_table().map_ref(reference, from, to)
}
