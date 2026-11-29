//! Comandos de suporte aos nós bíblicos do editor de documentos (E4b):
//! `verse_text`, `verse_bibles`, `lexicon_card` e `detect_references`.

use std::cmp::Ordering;

use rhema_core::{Book, ModuleKind, Node, VerseRange, VerseRef};
use rhema_library::{ModuleInfo, ModuleState};
use rhema_refs::{FormatStyle, Language, format, parse};
use rhema_versification::MappedTarget;
use serde::Serialize;

use crate::lex;
use crate::reader::{
    ApiError, ReaderCache, UiNode, ensure_readable_bible, parse_language, resolve_source_tradition,
};
use crate::snapshot::MAX_SNAPSHOT_VERSES;
use crate::study::StudyCache;

pub const MAX_CARD_DEF_CHARS: usize = 400;
pub const MAX_DETECT_TEXT_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VerseTextDto {
    /// `"ok"`, `"partial"` ou `"missing"`.
    pub status: &'static str,
    pub reference_label: String,
    pub book: u8,
    pub chapter: u16,
    pub verse_start: u16,
    pub verse_end: u16,
    pub bible_id: String,
    pub bible_abbr: String,
    pub bible_title: String,
    pub show_numbers: bool,
    pub text: String,
    pub missing_verses: Vec<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapped_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VerseBibleDto {
    pub id: String,
    pub abbreviation: String,
    pub title: String,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LexiconCardDto {
    pub module_id: String,
    pub module_title: String,
    pub key: String,
    /// `"strong"`, `"louw_nida"`, `"ditat"` ou `"other"`.
    pub key_kind: &'static str,
    pub title: String,
    pub lemma: Option<String>,
    pub translit: Option<String>,
    pub short_def: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DetectedRefDto {
    pub start_utf16: usize,
    pub end_utf16: usize,
    pub raw: String,
    pub reference_label: String,
    pub book: u8,
    pub chapter: u16,
    pub verse_start: u16,
    pub verse_end: u16,
}

fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn verse_plain_text(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            Node::Heading(..) | Node::Note(..) => {}
            Node::Paragraph | Node::LineBreak => out.push(' '),
            other => out.push_str(&other.to_plain_text()),
        }
    }
    collapse_spaces(&out)
}

/// Detecta Bíblias interlineares (cujas glosas não devem ser inseridas como texto de citação).
pub fn is_interlinear_bible(module: &ModuleInfo) -> bool {
    let title = module.title.to_ascii_lowercase();
    let abbr = module
        .abbreviation
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let file = module
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    title.contains("interlinear")
        || title.contains("interlin")
        || abbr.contains("interlin")
        || file.contains("interlinear")
        || file.contains("interlin")
}

fn is_portuguese_clean_bible(module: &ModuleInfo) -> bool {
    if module.kind != ModuleKind::Bible
        || module.state != ModuleState::Ready
        || is_interlinear_bible(module)
    {
        return false;
    }
    let lang = module
        .language
        .as_deref()
        .unwrap_or_default()
        .to_ascii_lowercase();
    lang.starts_with("pt") || lang.starts_with("por")
}

/// Se a Bíblia pedida for interlinear, substitui pela Bíblia em português escolhida pelo usuário
/// (paralela ativa, padrão ou primeira Bíblia em português pronta) para nunca inserir glosas.
pub fn resolve_clean_bible<'a>(
    requested: &'a ModuleInfo,
    catalog: &'a [ModuleInfo],
    selected_ids: &[String],
    default_id: Option<&str>,
) -> &'a ModuleInfo {
    if !is_interlinear_bible(requested) {
        return requested;
    }
    for id in selected_ids {
        if let Some(m) = catalog.iter().find(|m| m.id == *id)
            && is_portuguese_clean_bible(m)
        {
            return m;
        }
    }
    if let Some(def) = default_id
        && let Some(m) = catalog.iter().find(|m| m.id == def)
        && is_portuguese_clean_bible(m)
    {
        return m;
    }
    catalog
        .iter()
        .find(|m| is_portuguese_clean_bible(m))
        .unwrap_or(requested)
}

fn ui_nodes_plain_text(nodes: &[UiNode], out: &mut String) {
    for node in nodes {
        match node {
            UiNode::Text { value } => out.push_str(value),
            UiNode::Paragraph | UiNode::LineBreak => out.push(' '),
            UiNode::Note { .. } => {}
            UiNode::Italic { children }
            | UiNode::Bold { children }
            | UiNode::Underline { children }
            | UiNode::Strikethrough { children }
            | UiNode::Caps { children }
            | UiNode::Superscript { children }
            | UiNode::Subscript { children }
            | UiNode::WordsOfJesus { children }
            | UiNode::OtQuote { children }
            | UiNode::Heading { children, .. }
            | UiNode::Link { children, .. }
            | UiNode::VerseLink { children, .. }
            | UiNode::EntryLink { children, .. }
            | UiNode::Strong { children, .. } => ui_nodes_plain_text(children, out),
        }
    }
}

pub fn truncate_word_boundary(text: &str, max_chars: usize) -> String {
    let cleaned = collapse_spaces(text);
    if cleaned.chars().count() <= max_chars {
        return cleaned;
    }
    let limit = max_chars.saturating_sub(1);
    let mut end_byte = 0;
    for (idx, (byte_idx, ch)) in cleaned.char_indices().enumerate() {
        if idx >= limit {
            break;
        }
        end_byte = byte_idx + ch.len_utf8();
    }
    let slice = &cleaned[..end_byte];
    let cut = slice
        .rfind(char::is_whitespace)
        .filter(|&pos| pos >= slice.len() / 2)
        .unwrap_or(slice.len());
    format!("{}…", slice[..cut].trim_end())
}

fn classify_lexicon_key(module: &ModuleInfo, key: &str) -> &'static str {
    let k = key.trim();
    if let Some(first) = k.chars().next()
        && matches!(first, 'G' | 'g' | 'H' | 'h')
        && k.len() >= 2
        && k[1..].chars().all(|c| c.is_ascii_digit())
    {
        return "strong";
    }
    if let Some((a, b)) = k.split_once('.')
        && !a.is_empty()
        && !b.is_empty()
        && a.chars().all(|c| c.is_ascii_digit())
        && b.chars().all(|c| c.is_ascii_digit())
    {
        return "louw_nida";
    }
    let title_low = module.title.to_ascii_lowercase();
    let id_low = module.id.to_ascii_lowercase();
    if title_low.contains("ditat")
        || title_low.contains("twot")
        || id_low.contains("ditat")
        || id_low.contains("twot")
        || k.to_ascii_lowercase().starts_with("twot")
    {
        return "ditat";
    }
    "other"
}

fn bible_abbr(module: &ModuleInfo) -> String {
    module
        .abbreviation
        .clone()
        .filter(|abbr| !abbr.trim().is_empty())
        .unwrap_or_else(|| module.title.clone())
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn verse_text(
    cache: &ReaderCache,
    module: &ModuleInfo,
    book_num: u8,
    chapter: u16,
    verse_start: u16,
    verse_end: u16,
    show_numbers: Option<bool>,
    interface_language: &str,
) -> Result<VerseTextDto, ApiError> {
    verse_text_with_tradition(
        cache,
        module,
        book_num,
        chapter,
        verse_start,
        verse_end,
        show_numbers,
        interface_language,
        None,
    )
}

fn format_raw_ref(book: Book, chapter: u16, verse: u16, lang: Language) -> String {
    let abbr = match lang {
        Language::PtBr => book.primary_abbreviation_pt(),
        Language::En => book.primary_abbreviation_en(),
    };
    format!("{abbr} {chapter}:{verse}")
}

#[allow(clippy::too_many_arguments)]
pub fn verse_text_with_tradition(
    cache: &ReaderCache,
    module: &ModuleInfo,
    book_num: u8,
    chapter: u16,
    verse_start: u16,
    verse_end: u16,
    show_numbers: Option<bool>,
    interface_language: &str,
    source_tradition: Option<&str>,
) -> Result<VerseTextDto, ApiError> {
    ensure_readable_bible(module)?;
    let book = Book::from_number(book_num)
        .ok_or_else(|| ApiError::new("invalid_reference", format!("Livro inválido: {book_num}")))?;
    if chapter == 0 || chapter > book.chapter_count() {
        return Err(ApiError::new(
            "invalid_reference",
            format!("Capítulo inválido: {chapter}"),
        ));
    }
    if verse_start == 0 || verse_end == 0 {
        return Err(ApiError::new("invalid_reference", "Versículo inválido."));
    }
    let (v_start, v_end) = match verse_start.cmp(&verse_end) {
        Ordering::Greater => (verse_end, verse_start),
        _ => (verse_start, verse_end),
    };
    let count = usize::from(v_end.saturating_sub(v_start)) + 1;
    if count > MAX_SNAPSHOT_VERSES {
        return Err(ApiError {
            max: Some(MAX_SNAPSHOT_VERSES as u16),
            ..ApiError::new(
                "range_too_large",
                format!("A passagem tem mais de {MAX_SNAPSHOT_VERSES} versículos."),
            )
        });
    }

    let target_tradition = cache.detect_versification(module)?.tradition;
    let max_v = book.verses_in_chapter(chapter).unwrap_or(0);
    let from_tradition =
        resolve_source_tradition(book, chapter, v_end, source_tradition, &target_tradition)
            .ok_or_else(|| {
                ApiError::new(
                    "invalid_reference",
                    format!("Versículo fora do limite do capítulo ({max_v})."),
                )
            })?;

    let lang = parse_language(interface_language);
    let reference_label = if v_end <= max_v {
        let range = VerseRange::new(
            VerseRef::new(book, chapter, v_start),
            VerseRef::new(book, chapter, v_end),
        )
        .map_err(|e| ApiError::new("invalid_reference", e.to_string()))?;
        format(&range, lang, FormatStyle::Short)
    } else if v_start == v_end {
        format_raw_ref(book, chapter, v_start, lang)
    } else {
        format!("{}-{v_end}", format_raw_ref(book, chapter, v_start, lang))
    };

    let numbered = show_numbers.unwrap_or(count > 1);
    let abbr = bible_abbr(module);

    let reader = cache.get_or_open(module)?;
    let mut parts = Vec::with_capacity(count);
    let mut missing = Vec::new();
    let mut mapped_notes = Vec::new();

    for v in v_start..=v_end {
        let orig_ref = VerseRef::new(book, chapter, v);
        let targets = rhema_versification::map_ref(orig_ref, &from_tradition, &target_tradition);
        let mut read_refs: Vec<VerseRef> = Vec::new();
        let mut is_absent = false;

        for target in targets {
            match target {
                MappedTarget::Verse(r) => read_refs.push(r),
                MappedTarget::Range { start, end } => {
                    if start.book == end.book && start.chapter == end.chapter {
                        for rv in start.verse..=end.verse {
                            read_refs.push(VerseRef::new(start.book, start.chapter, rv));
                            if read_refs.len() >= MAX_SNAPSHOT_VERSES {
                                break;
                            }
                        }
                    } else {
                        read_refs.push(start);
                    }
                }
                MappedTarget::Absent {
                    merged_into: Some(r),
                } => read_refs.push(r),
                MappedTarget::Absent { merged_into: None } => {
                    is_absent = true;
                }
            }
        }

        if read_refs.is_empty() || is_absent {
            missing.push(v);
            continue;
        }

        let was_mapped = read_refs.len() != 1 || read_refs[0] != orig_ref;
        if was_mapped {
            let dest_label = if read_refs.len() == 1 {
                format_raw_ref(
                    read_refs[0].book,
                    read_refs[0].chapter,
                    read_refs[0].verse,
                    lang,
                )
            } else {
                let first = read_refs[0];
                let last = read_refs[read_refs.len() - 1];
                format!(
                    "{}-{}",
                    format_raw_ref(first.book, first.chapter, first.verse, lang),
                    last.verse
                )
            };
            mapped_notes.push(format!(
                "{} → {dest_label}",
                format_raw_ref(book, chapter, v, lang)
            ));
        }

        let mut verse_fragments = Vec::new();
        for target in read_refs {
            if let Ok(nodes) = reader.verse_nodes(target.book, target.chapter, target.verse) {
                let txt = verse_plain_text(&nodes);
                if !txt.is_empty() {
                    verse_fragments.push(txt);
                }
            }
        }

        if verse_fragments.is_empty() {
            missing.push(v);
        } else {
            let joined = verse_fragments.join(" ");
            if numbered {
                parts.push(format!("{v} {joined}"));
            } else {
                parts.push(joined);
            }
        }
    }

    let status = if parts.is_empty() {
        "missing"
    } else if !missing.is_empty() {
        "partial"
    } else {
        "ok"
    };

    let mapped_from = if mapped_notes.is_empty() {
        None
    } else {
        Some(mapped_notes.join("; "))
    };

    Ok(VerseTextDto {
        status,
        reference_label,
        book: book_num,
        chapter,
        verse_start: v_start,
        verse_end: v_end,
        bible_id: module.id.clone(),
        bible_abbr: abbr,
        bible_title: module.title.clone(),
        show_numbers: numbered,
        text: parts.join(" "),
        missing_verses: missing,
        mapped_from,
    })
}

pub fn verse_bibles(
    cache: &ReaderCache,
    catalog: &[ModuleInfo],
    book_num: u8,
) -> Result<Vec<VerseBibleDto>, ApiError> {
    let book = Book::from_number(book_num)
        .ok_or_else(|| ApiError::new("invalid_reference", format!("Livro inválido: {book_num}")))?;
    let mut out = Vec::new();
    for module in catalog
        .iter()
        .filter(|m| m.kind == ModuleKind::Bible && m.state == ModuleState::Ready)
    {
        let Ok(reader) = cache.get_or_open(module) else {
            continue;
        };
        let has_book = reader
            .chapter(book, 1)
            .map(|verses| verses.iter().any(|(_, text)| !text.trim().is_empty()))
            .unwrap_or(false);
        if has_book {
            out.push(VerseBibleDto {
                id: module.id.clone(),
                abbreviation: bible_abbr(module),
                title: module.title.clone(),
                language: module.language.clone(),
            });
        }
    }
    Ok(out)
}

pub fn lexicon_card(
    cache: &StudyCache,
    catalog: &[ModuleInfo],
    module_id: &str,
    key: &str,
    topic_id: Option<i64>,
) -> Result<LexiconCardDto, ApiError> {
    let entry = lex::entry(cache, catalog, module_id, key, topic_id)?;
    let module = catalog
        .iter()
        .find(|m| {
            m.id == entry.module_id
                || m.path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n == module_id)
        })
        .ok_or_else(|| ApiError::new("module_not_found", "Módulo não encontrado na biblioteca."))?;

    let mut plain = String::new();
    ui_nodes_plain_text(&entry.nodes, &mut plain);
    let short_def = truncate_word_boundary(&plain, MAX_CARD_DEF_CHARS);
    let title = if entry.title.trim().is_empty() {
        entry.key.clone()
    } else {
        entry.title.clone()
    };
    let translit = entry.original_word.as_deref().and_then(|w| {
        let tr = rhema_lexicon::translit_greek(w);
        (!tr.trim().is_empty()).then_some(tr)
    });

    Ok(LexiconCardDto {
        module_id: entry.module_id,
        module_title: entry.module_title,
        key_kind: classify_lexicon_key(module, &entry.key),
        key: entry.key,
        title,
        lemma: entry.original_word,
        translit,
        short_def,
    })
}

/// Detecta referências bíblicas em texto livre usando `rhema-refs`, devolvendo posições UTF-16.
pub fn detect_references(
    text: &str,
    interface_language: &str,
) -> Result<Vec<DetectedRefDto>, ApiError> {
    if text.len() > MAX_DETECT_TEXT_BYTES {
        return Err(ApiError::new(
            "text_too_large",
            "Texto grande demais para detecção de referências.",
        ));
    }
    let lang = parse_language(interface_language);
    let mut results = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;

    while i < text.len() {
        let ch = match text[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        let at_word_start = i == 0
            || text[..i]
                .chars()
                .next_back()
                .is_none_or(|prev| !prev.is_alphanumeric());
        if !at_word_start || (!ch.is_alphabetic() && !matches!(ch, '1'..='3')) {
            i += ch.len_utf8();
            continue;
        }

        // Busca um candidato de livro + capítulo:versículo (ex.: "1Co 13:4-7", "João 3:16").
        if let Some((end_byte, range)) = try_match_ref_at(text, i, lang) {
            let raw = &text[i..end_byte];
            let start_utf16 = text[..i].encode_utf16().count();
            let end_utf16 = start_utf16 + raw.encode_utf16().count();
            results.push(DetectedRefDto {
                start_utf16,
                end_utf16,
                raw: raw.to_string(),
                reference_label: format(&range, lang, FormatStyle::Short),
                book: range.start.book.number(),
                chapter: range.start.chapter,
                verse_start: range.start.verse,
                verse_end: if range.start.chapter == range.end.chapter {
                    range.end.verse
                } else {
                    range.start.verse
                },
            });
            i = end_byte;
            continue;
        }
        let _ = bytes;
        i += ch.len_utf8();
    }

    Ok(results)
}

fn try_match_ref_at(text: &str, start: usize, lang: Language) -> Option<(usize, VerseRange)> {
    // Limite de janela para um candidato único (ex.: "1 Tessalonicenses 5:16-18").
    let window_end = text
        .char_indices()
        .skip_while(|(idx, _)| *idx < start)
        .take(48)
        .last()
        .map(|(idx, ch)| idx + ch.len_utf8())
        .unwrap_or(text.len());
    let window = &text[start..window_end];

    // Exige separador de capítulo:versículo (':' ou '.' entre dígitos) para evitar falsos positivos em prosa.
    let colon_pos = window.find([':', '.'])?;
    if colon_pos < 2 {
        return None;
    }
    let after_colon = &window[colon_pos + 1..];
    let first_after = after_colon.chars().next()?;
    if !first_after.is_ascii_digit() {
        return None;
    }

    // Avança enquanto houver dígitos ou hífen de faixa (ex.: "16-18").
    let mut tail_len = 0usize;
    let mut seen_dash = false;
    for (idx, ch) in after_colon.char_indices() {
        if ch.is_ascii_digit() {
            tail_len = idx + ch.len_utf8();
        } else if matches!(ch, '-' | '–') && !seen_dash && tail_len > 0 {
            seen_dash = true;
            tail_len = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    let candidate_raw = &window[..colon_pos + 1 + tail_len];
    let candidate = candidate_raw.trim_end_matches(['-', '–', ' ']);
    if candidate.is_empty() {
        return None;
    }
    // Não pode cruzar pontuação de frase antes do capítulo.
    if candidate[..colon_pos].contains(['\n', '\r', ';', '(', ')', '[', ']', '!', '?']) {
        return None;
    }
    // Deve haver pelo menos uma letra no nome do livro.
    if !candidate[..colon_pos].chars().any(char::is_alphabetic) {
        return None;
    }

    let normalized_candidate;
    let parse_input = if candidate.contains('\u{00a0}') {
        normalized_candidate = candidate.replace('\u{00a0}', " ");
        normalized_candidate.as_str()
    } else {
        candidate
    };
    let outcome = parse(parse_input, lang);
    if outcome.faixas.len() == 1 && outcome.erros.is_empty() {
        let range = outcome.faixas[0];
        let end_byte = start + candidate.len();
        return Some((end_byte, range));
    }
    None
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn write_synthetic_nt(dir: &std::path::Path, name: &str, verse_john_3_16: &str) -> ModuleInfo {
        let mut out = String::new();
        for &book in Book::ALL.iter().filter(|b| b.number() >= 40) {
            for ch in 1..=book.chapter_count() {
                let max_v = book.verses_in_chapter(ch).unwrap_or(0);
                for v in 1..=max_v {
                    let line = match (book, ch, v) {
                        (Book::John, 1, 1) => "Texto sintetico inicial.",
                        (Book::John, 3, 16) => verse_john_3_16,
                        (Book::John, 3, 17) => "Segundo versiculo sintetico.",
                        (Book::John, 3, 18) => "",
                        _ => "Verso sintetico.",
                    };
                    out.push_str(line);
                    out.push_str("\r\n");
                }
            }
        }
        out.push_str("\r\ntitle = Biblia Sintetica NT\r\nshort.title = SNT\r\nlang = por\r\ncharset = 65001\r\n");
        let path = dir.join(name);
        fs::write(&path, out).expect("escrever nt");
        ModuleInfo {
            id: format!("id-{name}"),
            path,
            kind: ModuleKind::Bible,
            state: ModuleState::Ready,
            title: "Biblia Sintetica NT".into(),
            abbreviation: Some("SNT".into()),
            language: Some("por".into()),
            language_name: Some("Português".into()),
            description: None,
            version: None,
            size: 100,
            has_strong: false,
        }
    }

    #[test]
    fn verse_text_reads_range_handles_swapped_and_missing_verses() {
        let dir = tempfile::tempdir().expect("tempdir");
        let module = write_synthetic_nt(dir.path(), "snt.nt", "Texto sintetico <RF>nota<Rf> um.");
        let cache = ReaderCache::new(4);

        // Faixa com números invertidos (17..16) normaliza para 16..17
        let dto = verse_text(&cache, &module, 43, 3, 17, 16, Some(true), "pt-BR").expect("ler");
        assert_eq!(dto.status, "ok");
        assert_eq!(dto.verse_start, 16);
        assert_eq!(dto.verse_end, 17);
        assert_eq!(dto.bible_abbr, "SNT");
        assert!(dto.text.contains("16 Texto sintetico um."));
        assert!(dto.text.contains("17 Segundo versiculo sintetico."));
        assert!(!dto.text.contains("nota"));

        // Versículo vazio na Bíblia sintética devolve status "missing"
        let miss = verse_text(&cache, &module, 43, 3, 18, 18, Some(false), "pt-BR").expect("miss");
        assert_eq!(miss.status, "missing");
        assert_eq!(miss.missing_verses, vec![18]);

        // Livro ausente (Gênesis em NT) devolve status "missing"
        let ot_miss = verse_text(&cache, &module, 1, 1, 1, 1, None, "pt-BR").expect("ot miss");
        assert_eq!(ot_miss.status, "missing");

        // Validação de livro inválido
        assert!(verse_text(&cache, &module, 99, 1, 1, 1, None, "pt-BR").is_err());
    }

    #[test]
    fn verse_bibles_lists_only_ready_bibles_with_book() {
        let dir = tempfile::tempdir().expect("tempdir");
        let nt = write_synthetic_nt(dir.path(), "snt.nt", "Verso sintetico.");
        let mut protected = nt.clone();
        protected.id = "locked".into();
        protected.state = ModuleState::Protected;
        let catalog = vec![nt.clone(), protected];
        let cache = ReaderCache::new(4);

        let for_john = verse_bibles(&cache, &catalog, 43).expect("joao");
        assert_eq!(for_john.len(), 1);
        assert_eq!(for_john[0].id, nt.id);

        let for_gen = verse_bibles(&cache, &catalog, 1).expect("genesis");
        assert!(for_gen.is_empty());
    }

    #[test]
    fn lexicon_card_truncates_on_word_boundary_and_classifies_key() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/synthetic-dictionary.dct.twm");
        let module = ModuleInfo {
            id: "dict-sint".into(),
            path: fixture,
            kind: ModuleKind::Dictionary,
            state: ModuleState::Ready,
            title: "Dicionário Sintético".into(),
            abbreviation: Some("DSINT".into()),
            language: Some("pt".into()),
            language_name: None,
            description: None,
            version: None,
            size: 100,
            has_strong: true,
        };
        let cache = StudyCache::new(4);
        let card = lexicon_card(&cache, &[module], "dict-sint", "G25", None).expect("card");
        assert_eq!(card.key_kind, "strong");
        assert_eq!(card.module_id, "dict-sint");
        assert!(card.short_def.chars().count() <= MAX_CARD_DEF_CHARS);

        let long = "palavra ".repeat(100);
        let trunc = truncate_word_boundary(&long, 40);
        assert!(trunc.chars().count() <= 40);
        assert!(trunc.ends_with('…'));
    }

    #[test]
    fn detect_references_finds_multiple_refs_with_utf16_offsets() {
        let text = "Veja Jo 3:16 e também 1Co 13:4-7, além de Sl 23:1 no estudo.";
        let found = detect_references(text, "pt-BR").expect("detect");
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].raw, "Jo 3:16");
        assert_eq!(found[0].book, 43);
        assert_eq!(found[1].raw, "1Co 13:4-7");
        assert_eq!(found[1].book, 46);
        assert_eq!(found[1].verse_start, 4);
        assert_eq!(found[1].verse_end, 7);
        assert_eq!(found[2].raw, "Sl 23:1");
        assert_eq!(found[2].book, 19);

        // Confere slicing UTF-16 exato
        let u16s: Vec<u16> = text.encode_utf16().collect();
        for item in &found {
            let sliced = String::from_utf16(&u16s[item.start_utf16..item.end_utf16]).expect("u16");
            assert_eq!(sliced, item.raw);
        }
    }

    #[test]
    fn interlinear_bible_resolves_to_chosen_portuguese_bible() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pt = write_synthetic_nt(dir.path(), "pt.nt", "Texto limpo sintetico.");
        let mut inter = write_synthetic_nt(
            dir.path(),
            "bsb_interlinear.nt",
            "glosa glosa glosa repetida.",
        );
        inter.id = "inter-1".into();
        inter.title = "BSB Interlinear NT-Grk".into();
        inter.abbreviation = Some("BSBI".into());
        inter.language = Some("grc".into());

        let catalog = vec![inter.clone(), pt.clone()];
        let chosen = resolve_clean_bible(&inter, &catalog, std::slice::from_ref(&pt.id), None);
        assert_eq!(chosen.id, pt.id);
        let cache = ReaderCache::new(4);
        let dto = verse_text(&cache, chosen, 43, 3, 16, 16, Some(false), "pt-BR").expect("ler");
        assert_eq!(dto.text, "Texto limpo sintetico.");
        assert_eq!(dto.bible_abbr, "SNT");
    }

    #[test]
    #[ignore = "verificação E4b de latência e cobertura com módulos reais via RHEMA_TEST_MODULES"]
    fn real_modules_e4b_latency_and_coverage() {
        let Ok(folder) = std::env::var("RHEMA_TEST_MODULES") else {
            return;
        };
        let dir = PathBuf::from(folder);
        if !dir.is_dir() {
            return;
        }
        let lib =
            rhema_library::Library::new(tempfile::tempdir().expect("tmp").path().join("c.json"));
        let catalog = lib.scan(&[dir], |_| {}).expect("scan").modules;
        let rcache = ReaderCache::new(6);
        let scache = StudyCache::new(6);

        let gn = verse_bibles(&rcache, &catalog, 1).expect("gn");
        let jn = verse_bibles(&rcache, &catalog, 43).expect("jn");
        let rev = verse_bibles(&rcache, &catalog, 66).expect("rev");

        let gn_ok = gn
            .iter()
            .filter(|b| {
                catalog
                    .iter()
                    .find(|m| m.id == b.id)
                    .and_then(|m| verse_text(&rcache, m, 1, 1, 1, 1, None, "pt-BR").ok())
                    .is_some_and(|r| r.status == "ok")
            })
            .count();
        let jn_ok = jn
            .iter()
            .filter(|b| {
                catalog
                    .iter()
                    .find(|m| m.id == b.id)
                    .and_then(|m| verse_text(&rcache, m, 43, 3, 16, 16, None, "pt-BR").ok())
                    .is_some_and(|r| r.status == "ok")
            })
            .count();
        let rev_ok = rev
            .iter()
            .filter(|b| {
                catalog
                    .iter()
                    .find(|m| m.id == b.id)
                    .and_then(|m| verse_text(&rcache, m, 66, 12, 18, 18, None, "pt-BR").ok())
                    .is_some_and(|r| r.status == "ok")
            })
            .count();

        let mut vt_us = Vec::with_capacity(200);
        if let Some(first_bible) = catalog
            .iter()
            .find(|m| m.kind == ModuleKind::Bible && m.state == ModuleState::Ready)
        {
            for i in 0..200u16 {
                let v = (i % 20) + 1;
                let t0 = std::time::Instant::now();
                let _ = verse_text(&rcache, first_bible, 43, 1, v, v, None, "pt-BR");
                vt_us.push(t0.elapsed().as_micros());
            }
        }
        vt_us.sort_unstable();

        let mut lc_us = Vec::with_capacity(200);
        if let Some(first_dict) = catalog
            .iter()
            .find(|m| m.kind == ModuleKind::Dictionary && m.state == ModuleState::Ready)
        {
            for i in 0..200u32 {
                let key = format!("G{}", (i % 50) + 1);
                let t0 = std::time::Instant::now();
                let _ = lexicon_card(&scache, &catalog, &first_dict.id, &key, None);
                lc_us.push(t0.elapsed().as_micros());
            }
        }
        lc_us.sort_unstable();

        let p = |v: &[u128], pct: usize| -> f64 {
            if v.is_empty() {
                0.0
            } else {
                let idx = (v.len() * pct / 100).min(v.len() - 1);
                v[idx] as f64 / 1000.0
            }
        };
        println!(
            "E4B_METRICS gn1_1={} jn3_16={} rev12_18={} verse_text_p50_ms={:.3} verse_text_p95_ms={:.3} lexicon_card_p50_ms={:.3} lexicon_card_p95_ms={:.3}",
            gn_ok,
            jn_ok,
            rev_ok,
            p(&vt_us, 50),
            p(&vt_us, 95),
            p(&lc_us, 50),
            p(&lc_us, 95)
        );
    }

    #[test]
    fn verse_text_maps_out_of_kjv_bounds_and_caches_versification() {
        let dir = tempfile::tempdir().unwrap();
        let module = write_synthetic_nt(dir.path(), "syn.nt", "Texto sintetico.");

        let cache = ReaderCache::new(4);
        // Ap 12:17-18 em Bíblia inglesa (KJV): 18 mapeia para Ap 13:1
        let dto = verse_text(&cache, &module, 66, 12, 17, 18, Some(true), "pt-BR").unwrap();
        assert_eq!(dto.status, "ok");
        assert!(dto.missing_verses.is_empty());
        assert!(
            dto.mapped_from
                .as_deref()
                .is_some_and(|m| m.contains("12:18"))
        );
        assert!(
            dto.mapped_from
                .as_deref()
                .is_some_and(|m| m.contains("13:1"))
        );

        // Segunda chamada usa cache de versificação sem reabrir o arquivo
        let open_before = cache.open_count();
        let det1 = cache.detect_versification(&module).unwrap();
        let det2 = cache.detect_versification(&module).unwrap();
        assert_eq!(det1.tradition, det2.tradition);
        assert_eq!(cache.open_count(), open_before);
    }
}
