//! Palavras do versículo (E2b): lista interlinear do versículo em foco com original,
//! transliteração, Strong, morfologia decodificada e tradução em português alinhada por Strong.

use std::collections::HashSet;

use rhema_core::{Book, ModuleError, ModuleKind, Node, StrongLang, Testament, VerseRef};
use rhema_lexicon::{detect_bible_language, extract_strong};
use rhema_library::{ModuleInfo, ModuleState};
use rhema_twformat::{BibleScope, OntReader, plain_text, tokenize_markup};
use rhema_versification::{MappedTarget, Tradition};
use serde::Serialize;

use crate::lex::{self, LexState};
use crate::reader::{ApiError, ReaderCache, resolve_source_tradition};
use crate::study::{self, StudyCache};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BaseBibleOptionDto {
    pub module_id: String,
    pub title: String,
    pub abbreviation: Option<String>,
    pub lang: String,
    pub has_morph: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VerseWordDto {
    pub position: usize,
    pub original: Option<String>,
    pub dir: &'static str,
    pub transliteration: Option<String>,
    pub strong: String,
    pub morph_code: Option<String>,
    pub morph_short: Option<String>,
    pub morph_explanation: Option<String>,
    pub translation: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UnmatchedTranslationDto {
    pub word: String,
    pub strongs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VerseWordsDto {
    pub book: u8,
    pub chapter: u16,
    pub verse: u16,
    /// `"interlinear"` | `"portuguese_only"` | `"verse_missing_in_base"` | `"no_strong_bible"`
    pub mode: &'static str,
    pub original_module_id: Option<String>,
    pub translation_module_id: Option<String>,
    pub available_originals: Vec<BaseBibleOptionDto>,
    pub available_translations: Vec<BaseBibleOptionDto>,
    pub words: Vec<VerseWordDto>,
    pub unmatched_original_count: usize,
    pub unmatched_translations: Vec<UnmatchedTranslationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mapped_from: Option<String>,
}

#[derive(Debug, Clone)]
struct OriginalToken {
    word: String,
    strong: String,
    morph: Option<String>,
}

#[derive(Debug, Clone)]
struct PtToken {
    word: String,
    strongs: Vec<String>,
    morph: Option<String>,
}

struct BibleCandidate<'a> {
    module: &'a ModuleInfo,
    lang: String,
    has_morph: bool,
    is_bsb_style: bool,
}

fn covers_testament(scope: BibleScope, testament: Testament) -> bool {
    match scope {
        BibleScope::Full => true,
        BibleScope::OldTestament => testament == Testament::Old,
        BibleScope::NewTestament => testament == Testament::New,
        BibleScope::Degraded { .. } => false,
    }
}

fn probe_strong_and_morph(reader: &OntReader) -> (bool, bool, bool) {
    let limit = reader.verse_count().min(10);
    let mut has_strong = false;
    let mut has_morph = false;
    let mut is_bsb_style = false;
    for idx in 0..limit {
        if let Ok(line) = reader.line_by_index(idx) {
            if line.contains("<WG")
                || line.contains("<WH")
                || line.contains("<wg")
                || line.contains("<wh")
            {
                has_strong = true;
            }
            if line.contains("<WT") {
                has_morph = true;
            }
            if line.contains("<O>") && line.contains("<o>") {
                is_bsb_style = true;
            }
        }
    }
    (has_strong, has_morph, is_bsb_style)
}

fn is_original_script_char(ch: char, is_hebrew: bool) -> bool {
    let cp = ch as u32;
    if is_hebrew {
        (0x0590..=0x05FF).contains(&cp)
    } else {
        (0x0370..=0x03FF).contains(&cp) || (0x1F00..=0x1FFF).contains(&cp)
    }
}

/// Filtra o texto mantendo apenas palavras no alfabeto original (grego ou hebraico),
/// descartando glosas latinas (espanhol/inglês) de Bíblias interlineares.
fn keep_original_script(text: &str, is_hebrew: bool) -> String {
    let mut out = Vec::new();
    for part in text.split_whitespace() {
        if part.chars().any(|c| is_original_script_char(c, is_hebrew)) {
            out.push(part);
        }
    }
    out.join(" ")
}

/// Extrai tokens ordenados (palavra original, Strong, morfologia) de uma linha de Bíblia original.
/// Nunca usa glosas latinas (`<E>...<e>`, `<T>...<t>`, ou `<font>` de tradução em espanhol/inglês).
fn extract_original_tokens(line: &str, is_hebrew: bool) -> Vec<OriginalToken> {
    if line.contains("<O>") && line.contains("<o>") {
        return extract_bsb_interlinear_tokens(line, is_hebrew);
    }
    let nodes = tokenize_markup(line);
    let mut out = Vec::new();
    collect_original_nodes(&nodes, is_hebrew, &mut out);
    out
}

/// Formato BSB Interlinear: `<O>palavra_grega<o>...<WGn><WTcode ...>` — ignora `<T>` e `<E>`.
fn extract_bsb_interlinear_tokens(line: &str, is_hebrew: bool) -> Vec<OriginalToken> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(o_start) = rest.find("<O>") {
        let after_o = &rest[o_start + 3..];
        let Some(o_end) = after_o.find("<o>") else {
            break;
        };
        let orig_raw = &after_o[..o_end];
        let word = keep_original_script(orig_raw, is_hebrew);
        let tail = &after_o[o_end + 3..];
        let next_o = tail.find("<O>").unwrap_or(tail.len());
        let segment = &tail[..next_o];
        let (strongs, morph) = scan_tags_in_segment(segment);
        for strong in strongs {
            if !word.is_empty() {
                out.push(OriginalToken {
                    word: word.clone(),
                    strong,
                    morph: morph.clone(),
                });
            }
        }
        rest = &tail[next_o..];
    }
    out
}

fn scan_tags_in_segment(segment: &str) -> (Vec<String>, Option<String>) {
    let mut strongs = Vec::new();
    let mut morph = None;
    let mut cursor = 0;
    while let Some(rel_s) = segment[cursor..].find('<') {
        let s = cursor + rel_s;
        let Some(rel_e) = segment[s..].find('>') else {
            break;
        };
        let e = s + rel_e;
        let tag = &segment[s + 1..e];
        if let Some(rest) = tag.strip_prefix("WG").or_else(|| tag.strip_prefix("wg")) {
            if let Ok(num) = rest.trim().parse::<u32>()
                && num > 0
            {
                let key = format!("G{num}");
                if !strongs.contains(&key) {
                    strongs.push(key);
                }
            }
        } else if let Some(rest) = tag.strip_prefix("WH").or_else(|| tag.strip_prefix("wh")) {
            if let Ok(num) = rest.trim().parse::<u32>()
                && num > 0
            {
                let key = format!("H{num}");
                if !strongs.contains(&key) {
                    strongs.push(key);
                }
            }
        } else if let Some(rest) = tag.strip_prefix("WT")
            && morph.is_none()
        {
            let code = rest.split_whitespace().next().unwrap_or_default().trim();
            if !code.is_empty() {
                morph = Some(code.to_string());
            }
        }
        cursor = e + 1;
    }
    (strongs, morph)
}

fn collect_original_nodes(nodes: &[Node], is_hebrew: bool, out: &mut Vec<OriginalToken>) {
    for node in nodes {
        match node {
            Node::Strong {
                lang,
                num,
                children,
            } => {
                let prefix = match lang {
                    StrongLang::Greek => 'G',
                    StrongLang::Hebrew => 'H',
                };
                let strong = format!("{prefix}{num}");
                let mut inner_strongs = Vec::new();
                collect_strong_chain(children, &mut inner_strongs);
                let raw_text = plain_text(children);
                let word = keep_original_script(&raw_text, is_hebrew);
                if !word.is_empty() {
                    out.push(OriginalToken {
                        word: word.clone(),
                        strong,
                        morph: None,
                    });
                    for extra in inner_strongs {
                        out.push(OriginalToken {
                            word: word.clone(),
                            strong: extra,
                            morph: None,
                        });
                    }
                }
                // Também verifica se havia Node::Morph dentro dos filhos
                let mut inner_morph = None;
                find_morph_in_nodes(children, &mut inner_morph);
                if let (Some(code), Some(last)) = (inner_morph, out.last_mut())
                    && last.morph.is_none()
                {
                    last.morph = Some(code);
                }
            }
            Node::Morph(code) => {
                let clean = code.split_whitespace().next().unwrap_or_default().trim();
                if !clean.is_empty()
                    && let Some(last) = out.last_mut()
                    && last.morph.is_none()
                {
                    last.morph = Some(clean.to_string());
                }
            }
            Node::Italic(c)
            | Node::Bold(c)
            | Node::Underline(c)
            | Node::Strikethrough(c)
            | Node::Caps(c)
            | Node::Superscript(c)
            | Node::Subscript(c)
            | Node::WordsOfJesus(c)
            | Node::OtQuote(c)
            | Node::Heading(_, c)
            | Node::Link { children: c, .. }
            | Node::UnknownTag { children: c, .. } => {
                collect_original_nodes(c, is_hebrew, out);
            }
            Node::Text(_)
            | Node::Note(_)
            | Node::XRef(_)
            | Node::Grammar { .. }
            | Node::Paragraph
            | Node::LineBreak => {}
        }
    }
}

fn collect_strong_chain(nodes: &[Node], out: &mut Vec<String>) {
    for node in nodes {
        if let Node::Strong {
            lang,
            num,
            children,
        } = node
        {
            let prefix = match lang {
                StrongLang::Greek => 'G',
                StrongLang::Hebrew => 'H',
            };
            out.push(format!("{prefix}{num}"));
            collect_strong_chain(children, out);
        }
    }
}

fn find_morph_in_nodes(nodes: &[Node], out: &mut Option<String>) {
    if out.is_some() {
        return;
    }
    for node in nodes {
        match node {
            Node::Morph(code) => {
                let clean = code.split_whitespace().next().unwrap_or_default().trim();
                if !clean.is_empty() {
                    *out = Some(clean.to_string());
                    return;
                }
            }
            Node::Strong { children, .. }
            | Node::Italic(children)
            | Node::Bold(children)
            | Node::UnknownTag { children, .. } => find_morph_in_nodes(children, out),
            _ => {}
        }
    }
}

fn extract_pt_tokens(line: &str) -> Vec<PtToken> {
    let nodes = tokenize_markup(line);
    let mut out = Vec::new();
    collect_pt_nodes(&nodes, &mut out);
    out
}

fn collect_pt_nodes(nodes: &[Node], out: &mut Vec<PtToken>) {
    for node in nodes {
        match node {
            Node::Strong {
                lang,
                num,
                children,
            } => {
                let prefix = match lang {
                    StrongLang::Greek => 'G',
                    StrongLang::Hebrew => 'H',
                };
                let mut strongs = vec![format!("{prefix}{num}")];
                collect_strong_chain(children, &mut strongs);
                let mut seen = HashSet::new();
                strongs.retain(|s| seen.insert(s.clone()));
                let word = plain_text(children).trim().to_string();
                let mut morph = None;
                find_morph_in_nodes(children, &mut morph);
                if !word.is_empty() {
                    out.push(PtToken {
                        word,
                        strongs,
                        morph,
                    });
                }
            }
            Node::Morph(code) => {
                let clean = code.split_whitespace().next().unwrap_or_default().trim();
                if !clean.is_empty()
                    && let Some(last) = out.last_mut()
                    && last.morph.is_none()
                {
                    last.morph = Some(clean.to_string());
                }
            }
            Node::Italic(c)
            | Node::Bold(c)
            | Node::Underline(c)
            | Node::Strikethrough(c)
            | Node::Caps(c)
            | Node::Superscript(c)
            | Node::Subscript(c)
            | Node::WordsOfJesus(c)
            | Node::OtQuote(c)
            | Node::Heading(_, c)
            | Node::Link { children: c, .. }
            | Node::UnknownTag { children: c, .. } => {
                collect_pt_nodes(c, out);
            }
            Node::Text(_)
            | Node::Note(_)
            | Node::XRef(_)
            | Node::Grammar { .. }
            | Node::Paragraph
            | Node::LineBreak => {}
        }
    }
}

fn short_morph_label(explanation: &str) -> String {
    let trimmed = explanation.trim();
    if trimmed.chars().count() <= 44 {
        return trimmed.to_string();
    }
    if let Some(pos) = trimmed.find(['.', ';', '\n'])
        && pos > 4
        && trimmed[..pos].chars().count() <= 48
    {
        return trimmed[..pos].trim().to_string();
    }
    let prefix: String = trimmed.chars().take(42).collect();
    format!("{}…", prefix.trim_end())
}

fn lookup_transliteration(
    lex_state: &LexState,
    study_cache: &StudyCache,
    lexicons: &[ModuleInfo],
    strong: &str,
) -> Option<String> {
    if let Some(cached) = lex_state.cached_transliteration(strong) {
        return cached;
    }
    let resolved = study::lookup_strong(study_cache, lexicons, strong)
        .ok()
        .and_then(|dto| {
            let plain = plain_from_ui_nodes(&dto.nodes);
            extract_strong(&dto.key, dto.original_word.as_deref().unwrap_or(""), &plain)
                .and_then(|entry| entry.transliteration)
        });
    lex_state.store_transliteration(strong, resolved.clone());
    resolved
}

fn plain_from_ui_nodes(nodes: &[crate::reader::UiNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            crate::reader::UiNode::Text { value } => out.push_str(value),
            crate::reader::UiNode::Italic { children }
            | crate::reader::UiNode::Bold { children }
            | crate::reader::UiNode::Underline { children }
            | crate::reader::UiNode::Strikethrough { children }
            | crate::reader::UiNode::Caps { children }
            | crate::reader::UiNode::Superscript { children }
            | crate::reader::UiNode::Subscript { children }
            | crate::reader::UiNode::WordsOfJesus { children }
            | crate::reader::UiNode::OtQuote { children }
            | crate::reader::UiNode::Note { children }
            | crate::reader::UiNode::Heading { children, .. }
            | crate::reader::UiNode::Link { children, .. }
            | crate::reader::UiNode::VerseLink { children, .. }
            | crate::reader::UiNode::EntryLink { children, .. }
            | crate::reader::UiNode::Strong { children, .. } => {
                out.push_str(&plain_from_ui_nodes(children));
            }
            crate::reader::UiNode::Paragraph | crate::reader::UiNode::LineBreak => out.push(' '),
        }
    }
    out
}

fn format_short_ref(r: VerseRef) -> String {
    format!("{} {}:{}", r.book.primary_abbreviation_pt(), r.chapter, r.verse)
}

fn read_mapped_verse_line(
    readers: &ReaderCache,
    module: &ModuleInfo,
    orig_ref: VerseRef,
    source_tradition: Option<&str>,
) -> Result<(Option<String>, Option<String>), ApiError> {
    let target_tradition = readers.detect_versification(module)?.tradition;
    let Some(from_tradition) = resolve_source_tradition(
        orig_ref.book,
        orig_ref.chapter,
        orig_ref.verse,
        source_tradition,
        &target_tradition,
    ) else {
        return Ok((None, None));
    };

    let targets = rhema_versification::map_ref(orig_ref, &from_tradition, &target_tradition);
    let mut read_refs = Vec::new();
    let mut is_absent = false;
    for target in targets {
        match target {
            MappedTarget::Verse(r) => read_refs.push(r),
            MappedTarget::Range { start, end } => {
                if start.book == end.book && start.chapter == end.chapter {
                    for rv in start.verse..=end.verse {
                        read_refs.push(VerseRef::new(start.book, start.chapter, rv));
                        if read_refs.len() >= 20 {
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
            MappedTarget::Absent { merged_into: None } => is_absent = true,
        }
    }

    if read_refs.is_empty() || is_absent {
        return Ok((None, None));
    }

    let was_mapped = read_refs.len() != 1 || read_refs[0] != orig_ref;
    let mapped_note = if was_mapped {
        let dest = if read_refs.len() == 1 {
            format_short_ref(read_refs[0])
        } else {
            format!(
                "{}-{}",
                format_short_ref(read_refs[0]),
                read_refs[read_refs.len() - 1].verse
            )
        };
        Some(format!("{} → {dest}", format_short_ref(orig_ref)))
    } else {
        None
    };

    let reader = readers.get_or_open(module)?;
    let mut lines = Vec::new();
    for r in read_refs {
        match reader.verse_by_ref(r) {
            Ok(line) if !line.trim().is_empty() => lines.push(line),
            Ok(_) | Err(ModuleError::VerseNotFound(_)) => {}
            Err(err) => return Err(err.into()),
        }
    }
    if lines.is_empty() {
        Ok((None, mapped_note))
    } else {
        Ok((Some(lines.join(" ")), mapped_note))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn verse_words(
    readers: &ReaderCache,
    study_cache: &StudyCache,
    lex_state: &LexState,
    catalog: &[ModuleInfo],
    lexicon_ids: Option<&[String]>,
    book_num: u8,
    chapter: u16,
    verse: u16,
    base_original: Option<&str>,
    base_translation: Option<&str>,
) -> Result<VerseWordsDto, ApiError> {
    verse_words_with_tradition(
        readers,
        study_cache,
        lex_state,
        catalog,
        lexicon_ids,
        book_num,
        chapter,
        verse,
        base_original,
        base_translation,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn verse_words_with_tradition(
    readers: &ReaderCache,
    study_cache: &StudyCache,
    lex_state: &LexState,
    catalog: &[ModuleInfo],
    lexicon_ids: Option<&[String]>,
    book_num: u8,
    chapter: u16,
    verse: u16,
    base_original: Option<&str>,
    base_translation: Option<&str>,
    source_tradition: Option<&str>,
) -> Result<VerseWordsDto, ApiError> {
    let Some(book) = Book::from_number(book_num) else {
        return Err(ApiError::new(
            "invalid_reference",
            "Livro bíblico inválido (esperado 1 a 66).",
        ));
    };
    let Some(max_v) = book.verses_in_chapter(chapter) else {
        return Err(ApiError::new(
            "invalid_reference",
            "Capítulo fora dos limites do livro.",
        ));
    };
    if verse == 0 {
        return Err(ApiError::new(
            "invalid_reference",
            "Versículo fora dos limites do capítulo.",
        ));
    }
    if verse > max_v
        && resolve_source_tradition(
            book,
            chapter,
            verse,
            source_tradition,
            &Tradition::English,
        )
        .is_none()
    {
        return Err(ApiError::new(
            "invalid_reference",
            "Versículo fora dos limites do capítulo.",
        ));
    }

    let testament = book.testament();
    let wanted_orig_lang = match testament {
        Testament::Old => "heb",
        Testament::New => "grc",
    };

    let mut orig_candidates: Vec<BibleCandidate<'_>> = Vec::new();
    let mut pt_candidates: Vec<BibleCandidate<'_>> = Vec::new();

    for module in catalog
        .iter()
        .filter(|m| m.kind == ModuleKind::Bible && m.state == ModuleState::Ready)
    {
        let probe = if let Some(cached) = lex_state.cached_bible_probe(&module.id) {
            cached
        } else {
            let Ok(reader) = readers.get_or_open(module) else {
                continue;
            };
            let (has_strong, has_morph, is_bsb_style) = probe_strong_and_morph(&reader);
            let entry = lex::BibleProbeCacheEntry {
                scope: reader.scope(),
                lang: detect_bible_language(&reader),
                has_strong,
                has_morph,
                is_bsb_style,
            };
            lex_state.store_bible_probe(&module.id, entry.clone());
            entry
        };
        if !covers_testament(probe.scope, testament) || !probe.has_strong {
            continue;
        }
        if probe.lang == wanted_orig_lang {
            orig_candidates.push(BibleCandidate {
                module,
                lang: probe.lang,
                has_morph: probe.has_morph,
                is_bsb_style: probe.is_bsb_style,
            });
        } else if probe.lang == "por" {
            pt_candidates.push(BibleCandidate {
                module,
                lang: probe.lang,
                has_morph: probe.has_morph,
                is_bsb_style: probe.is_bsb_style,
            });
        }
    }

    // Ordena originais: com morfologia primeiro, depois não-BSB (Robinson 100%), depois título
    orig_candidates.sort_by(|a, b| {
        b.has_morph
            .cmp(&a.has_morph)
            .then_with(|| a.is_bsb_style.cmp(&b.is_bsb_style))
            .then_with(|| a.module.title.cmp(&b.module.title))
    });
    pt_candidates.sort_by(|a, b| a.module.title.cmp(&b.module.title));

    let available_originals: Vec<BaseBibleOptionDto> = orig_candidates
        .iter()
        .map(|c| BaseBibleOptionDto {
            module_id: c.module.id.clone(),
            title: c.module.title.clone(),
            abbreviation: c.module.abbreviation.clone(),
            lang: c.lang.clone(),
            has_morph: c.has_morph,
        })
        .collect();
    let available_translations: Vec<BaseBibleOptionDto> = pt_candidates
        .iter()
        .map(|c| BaseBibleOptionDto {
            module_id: c.module.id.clone(),
            title: c.module.title.clone(),
            abbreviation: c.module.abbreviation.clone(),
            lang: c.lang.clone(),
            has_morph: c.has_morph,
        })
        .collect();

    if orig_candidates.is_empty() && pt_candidates.is_empty() {
        return Ok(VerseWordsDto {
            book: book_num,
            chapter,
            verse,
            mode: "no_strong_bible",
            original_module_id: None,
            translation_module_id: None,
            available_originals,
            available_translations,
            words: Vec::new(),
            unmatched_original_count: 0,
            unmatched_translations: Vec::new(),
            mapped_from: None,
        });
    }

    let chosen_orig = base_original
        .and_then(|req| orig_candidates.iter().find(|c| c.module.id == req))
        .or_else(|| orig_candidates.first());
    let chosen_pt = base_translation
        .and_then(|req| pt_candidates.iter().find(|c| c.module.id == req))
        .or_else(|| pt_candidates.first());

    let vref = VerseRef::new(book, chapter, verse);
    let lexicons = study::effective_lexicons(lexicon_ids, catalog);

    // Modo só português quando não há Bíblia original para o testamento
    let Some(orig_cand) = chosen_orig else {
        let pt_cand = chosen_pt.expect("pt_candidates não vazio");
        let (pt_line_opt, mapped_from) =
            read_mapped_verse_line(readers, pt_cand.module, vref, source_tradition)?;
        let Some(pt_line) = pt_line_opt else {
            return Ok(VerseWordsDto {
                book: book_num,
                chapter,
                verse,
                mode: "verse_missing_in_base",
                original_module_id: None,
                translation_module_id: Some(pt_cand.module.id.clone()),
                available_originals,
                available_translations,
                words: Vec::new(),
                unmatched_original_count: 0,
                unmatched_translations: Vec::new(),
                mapped_from,
            });
        };
        let pt_tokens = extract_pt_tokens(&pt_line);
        let mut words = Vec::with_capacity(pt_tokens.len());
        for (idx, tok) in pt_tokens.into_iter().enumerate() {
            let primary_strong = tok.strongs.first().cloned().unwrap_or_default();
            let translit =
                lookup_transliteration(lex_state, study_cache, &lexicons, &primary_strong);
            let (morph_short, morph_explanation) = match tok.morph.as_deref() {
                Some(code) => {
                    let dec = lex::morph_decode(lex_state, catalog, code, None).ok();
                    let exp = dec
                        .map(|d| d.explanation)
                        .unwrap_or_else(|| code.to_string());
                    (Some(short_morph_label(&exp)), Some(exp))
                }
                None => (None, None),
            };
            words.push(VerseWordDto {
                position: idx + 1,
                original: None,
                dir: "ltr",
                transliteration: translit,
                strong: primary_strong,
                morph_code: tok.morph,
                morph_short,
                morph_explanation,
                translation: Some(tok.word),
            });
        }
        return Ok(VerseWordsDto {
            book: book_num,
            chapter,
            verse,
            mode: "portuguese_only",
            original_module_id: None,
            translation_module_id: Some(pt_cand.module.id.clone()),
            available_originals,
            available_translations,
            words,
            unmatched_original_count: 0,
            unmatched_translations: Vec::new(),
            mapped_from,
        });
    };

    let (orig_line_opt, orig_mapped_from) =
        read_mapped_verse_line(readers, orig_cand.module, vref, source_tradition)?;
    let Some(orig_line) = orig_line_opt else {
        return Ok(VerseWordsDto {
            book: book_num,
            chapter,
            verse,
            mode: "verse_missing_in_base",
            original_module_id: Some(orig_cand.module.id.clone()),
            translation_module_id: chosen_pt.map(|c| c.module.id.clone()),
            available_originals,
            available_translations,
            words: Vec::new(),
            unmatched_original_count: 0,
            unmatched_translations: Vec::new(),
            mapped_from: orig_mapped_from,
        });
    };

    let mut mapped_from = orig_mapped_from;
    let pt_tokens = if let Some(pt_cand) = chosen_pt {
        let (pt_line_opt, pt_mapped_from) =
            read_mapped_verse_line(readers, pt_cand.module, vref, source_tradition)?;
        if mapped_from.is_none() {
            mapped_from = pt_mapped_from;
        }
        match pt_line_opt {
            Some(line) => extract_pt_tokens(&line),
            None => {
                return Ok(VerseWordsDto {
                    book: book_num,
                    chapter,
                    verse,
                    mode: "verse_missing_in_base",
                    original_module_id: Some(orig_cand.module.id.clone()),
                    translation_module_id: Some(pt_cand.module.id.clone()),
                    available_originals,
                    available_translations,
                    words: Vec::new(),
                    unmatched_original_count: 0,
                    unmatched_translations: Vec::new(),
                    mapped_from,
                });
            }
        }
    } else {
        Vec::new()
    };

    let is_hebrew = orig_cand.lang == "heb";
    let dir = if is_hebrew { "rtl" } else { "ltr" };
    let orig_tokens = extract_original_tokens(&orig_line, is_hebrew);

    let mut used = vec![false; pt_tokens.len()];
    let mut words = Vec::with_capacity(orig_tokens.len());
    let mut unmatched_original_count = 0usize;

    for (idx, tok) in orig_tokens.into_iter().enumerate() {
        let matched = pt_tokens
            .iter()
            .enumerate()
            .find(|(i, pt)| !used[*i] && pt.strongs.iter().any(|s| s == &tok.strong))
            .map(|(i, pt)| {
                used[i] = true;
                pt.word.clone()
            });
        if matched.is_none() {
            unmatched_original_count += 1;
        }
        let translit = lookup_transliteration(lex_state, study_cache, &lexicons, &tok.strong);
        let (morph_short, morph_explanation) = match tok.morph.as_deref() {
            Some(code) => {
                let dec = lex::morph_decode(lex_state, catalog, code, None).ok();
                let exp = dec
                    .map(|d| d.explanation)
                    .unwrap_or_else(|| code.to_string());
                (Some(short_morph_label(&exp)), Some(exp))
            }
            None => (None, None),
        };
        words.push(VerseWordDto {
            position: idx + 1,
            original: Some(tok.word),
            dir,
            transliteration: translit,
            strong: tok.strong,
            morph_code: tok.morph,
            morph_short,
            morph_explanation,
            translation: matched,
        });
    }

    let unmatched_translations: Vec<UnmatchedTranslationDto> = pt_tokens
        .into_iter()
        .enumerate()
        .filter_map(|(i, pt)| {
            (!used[i]).then_some(UnmatchedTranslationDto {
                word: pt.word,
                strongs: pt.strongs,
            })
        })
        .collect();

    Ok(VerseWordsDto {
        book: book_num,
        chapter,
        verse,
        mode: "interlinear",
        original_module_id: Some(orig_cand.module.id.clone()),
        translation_module_id: chosen_pt.map(|c| c.module.id.clone()),
        available_originals,
        available_translations,
        words,
        unmatched_original_count,
        unmatched_translations,
        mapped_from,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::Instant;
    use tempfile::tempdir;

    fn write_nt(path: &std::path::Path, title: &str, lang: &str, verses: &[(usize, &str)]) {
        let mut lines: Vec<String> = vec![".".to_string(); 7957];
        for &(i, t) in verses {
            lines[i] = t.to_string();
        }
        let mut out = lines.join("\n");
        out.push_str(&format!(
            "\ntitle={title}\nshort.title={title}\nlang={lang}\ncharset=65001\n"
        ));
        fs::write(path, out).unwrap();
    }

    fn bible_info(id: &str, path: PathBuf, title: &str, lang: &str) -> ModuleInfo {
        ModuleInfo {
            id: id.into(),
            path,
            kind: ModuleKind::Bible,
            state: ModuleState::Ready,
            title: title.into(),
            abbreviation: Some(title.into()),
            language: Some(lang.into()),
            language_name: None,
            description: None,
            version: None,
            size: 100,
            has_strong: true,
        }
    }

    #[test]
    fn aligns_original_with_repeated_strong_unmatched_missing_and_pt_only() {
        let dir = tempdir().unwrap();
        let orig_path = dir.path().join("orig_grc.nt");
        let pt_path = dir.path().join("trad_pt.nt");

        // Mt 1:1 (idx 0): G25 repetido 2x + G3056 sem par no PT; glosa espanhola ignorada
        // Mt 1:2 (idx 1): vazio na base -> verse_missing_in_base
        write_nt(
            &orig_path,
            "OrigGrc",
            "grc",
            &[
                (
                    0,
                    "αβγ<WG25><WTV-AAI-3S> glosaesp δεζ<WG3056><WTN-NSM> ηθι<WG25>",
                ),
                (1, ""),
            ],
        );
        write_nt(
            &pt_path,
            "TradPT",
            "pt",
            &[
                (0, "primeiro<WG25> extra<WG99> segundo<WG25>"),
                (1, "outro<WG25>"),
            ],
        );

        let catalog = vec![
            bible_info("orig-1", orig_path, "OrigGrc", "grc"),
            bible_info("pt-1", pt_path.clone(), "TradPT", "pt"),
        ];
        let readers = ReaderCache::new(6);
        let study = StudyCache::new(4);
        let lex_state = LexState::new(&dir.path().join("appdata"));

        // Validação de entrada
        assert_eq!(
            verse_words(
                &readers, &study, &lex_state, &catalog, None, 0, 1, 1, None, None
            )
            .unwrap_err()
            .code,
            "invalid_reference"
        );
        assert_eq!(
            verse_words(
                &readers, &study, &lex_state, &catalog, None, 40, 1, 99, None, None
            )
            .unwrap_err()
            .code,
            "invalid_reference"
        );

        // Alinhamento em Mt 1:1
        let dto = verse_words(
            &readers, &study, &lex_state, &catalog, None, 40, 1, 1, None, None,
        )
        .unwrap();
        assert_eq!(dto.mode, "interlinear");
        assert_eq!(dto.words.len(), 3);
        assert_eq!(dto.words[0].original.as_deref(), Some("αβγ"));
        assert_eq!(dto.words[0].translation.as_deref(), Some("primeiro"));
        assert_eq!(dto.words[0].morph_code.as_deref(), Some("V-AAI-3S"));
        assert_eq!(dto.words[1].strong, "G3056");
        assert_eq!(dto.words[1].translation, None);
        assert_eq!(dto.words[2].strong, "G25");
        assert_eq!(dto.words[2].translation.as_deref(), Some("segundo"));
        assert_eq!(dto.unmatched_original_count, 1);
        assert_eq!(dto.unmatched_translations.len(), 1);
        assert_eq!(dto.unmatched_translations[0].word, "extra");

        // Versículo vazio na base -> verse_missing_in_base
        let missing = verse_words(
            &readers, &study, &lex_state, &catalog, None, 40, 1, 2, None, None,
        )
        .unwrap();
        assert_eq!(missing.mode, "verse_missing_in_base");

        // Sem Bíblia original no catálogo -> modo só português
        let pt_only_catalog = vec![bible_info("pt-1", pt_path, "TradPT", "pt")];
        let pt_only = verse_words(
            &readers,
            &study,
            &lex_state,
            &pt_only_catalog,
            None,
            40,
            1,
            1,
            None,
            None,
        )
        .unwrap();
        assert_eq!(pt_only.mode, "portuguese_only");
        assert_eq!(pt_only.words.len(), 3);
        assert_eq!(pt_only.words[0].translation.as_deref(), Some("primeiro"));
    }

    #[test]
    #[ignore = "verificação E2b com módulos reais via RHEMA_TEST_MODULES"]
    fn real_modules_e2b_verification() {
        let Ok(root) = std::env::var("RHEMA_TEST_MODULES") else {
            return;
        };
        let root_path = PathBuf::from(root);
        let dir = tempdir().unwrap();
        let lib = rhema_library::Library::new(dir.path().join("lib"));
        let scan = lib.scan(std::slice::from_ref(&root_path), |_| {}).unwrap();
        let catalog = scan.modules;

        let readers = ReaderCache::new(8);
        let study = StudyCache::new(6);
        let lex_state = LexState::new(&dir.path().join("appdata"));

        // Confirma também que BSB Interlinear NT-Grk agora abre João 1 sem erro!
        if let Some(bsb) = catalog
            .iter()
            .find(|m| m.path.to_string_lossy().contains("BSB Interlinear"))
        {
            let ch = crate::reader::read_chapter(&readers, bsb, 43, 1).unwrap();
            println!("BSB_JO_1: verses={}", ch.verses.len());
            assert_eq!(ch.verses.len(), 51);
        }

        let refs: [(u8, u16, u16); 10] = [
            (1, 1, 1),    // Gn 1:1
            (2, 20, 1),   // Ex 20:1
            (19, 23, 1),  // Sl 23:1
            (23, 53, 5),  // Is 53:5
            (40, 5, 3),   // Mt 5:3
            (43, 1, 1),   // Jo 1:1
            (43, 3, 16),  // Jo 3:16
            (45, 8, 28),  // Rm 8:28
            (46, 13, 4),  // 1Co 13:4
            (66, 22, 21), // Ap 22:21
        ];
        let mut tot_orig = 0usize;
        let mut tot_matched = 0usize;
        let mut tot_morph_dec = 0usize;
        for &(b, c, v) in &refs {
            let dto = verse_words(
                &readers, &study, &lex_state, &catalog, None, b, c, v, None, None,
            )
            .unwrap();
            let orig_n = dto.words.len();
            let match_n = dto.words.iter().filter(|w| w.translation.is_some()).count();
            let morph_n = dto
                .words
                .iter()
                .filter(|w| {
                    w.morph_explanation.as_deref() != w.morph_code.as_deref()
                        && w.morph_code.is_some()
                })
                .count();
            tot_orig += orig_n;
            tot_matched += match_n;
            tot_morph_dec += morph_n;
            println!(
                "V({b}:{c}:{v}): mode={} orig={orig_n} matched={match_n} morph_dec={morph_n} unm_pt={}",
                dto.mode,
                dto.unmatched_translations.len()
            );
        }
        println!(
            "E2B_TOTAL_10: orig={tot_orig} matched={tot_matched} ({:.1}%) morph_dec={tot_morph_dec} ({:.1}%)",
            (tot_matched as f64 * 100.0) / tot_orig.max(1) as f64,
            (tot_morph_dec as f64 * 100.0) / tot_orig.max(1) as f64
        );

        let mut times_ms = Vec::with_capacity(200);
        for i in 0..200 {
            let (b, c, v) = refs[i % refs.len()];
            let t0 = Instant::now();
            let _ = verse_words(
                &readers, &study, &lex_state, &catalog, None, b, c, v, None, None,
            )
            .unwrap();
            times_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        times_ms.sort_by(|a, b| a.total_cmp(b));
        println!(
            "E2B_LATENCY_200: p50={:.3}ms p95={:.3}ms max={:.3}ms",
            times_ms[100],
            times_ms[190],
            times_ms.last().unwrap()
        );
        assert!(times_ms[190] < 30.0, "p95 excedeu 30 ms");
    }
}
