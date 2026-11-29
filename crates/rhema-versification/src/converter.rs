use std::fs;
use std::path::Path;

use rhema_core::Book;

use crate::table::{
    CellValue, ColumnTests, CompactRef, MappingRow, RefSpan, SectionRule, TestCondition,
    VersificationTable,
};
use crate::types::{Tradition, VersificationError};

const TVTMS_FILENAME: &str =
    "TVTMS - Translators Versification Traditions with Methodology for Standardisation for Eng+Heb+Lat+Grk+Others - STEPBible.org CC BY.txt";

/// Converte a pasta `Versification` do STEPBible-Data em uma `VersificationTable`.
pub fn convert_tvtms_dir(dir: impl AsRef<Path>) -> Result<VersificationTable, VersificationError> {
    let dir = dir.as_ref();
    let candidate = dir.join(TVTMS_FILENAME);
    let file_path = if candidate.exists() {
        candidate
    } else {
        // Procura qualquer arquivo TVTMS*.txt na pasta
        let mut found = None;
        let entries = fs::read_dir(dir).map_err(|e| VersificationError::Io(e.to_string()))?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    if name.starts_with("TVTMS") && name.ends_with(".txt") {
                        found = Some(p);
                        break;
                    }
                }
            }
        }
        found.ok_or_else(|| {
            VersificationError::Io(format!("Arquivo TVTMS não encontrado em {}", dir.display()))
        })?
    };

    let content =
        fs::read_to_string(&file_path).map_err(|e| VersificationError::Io(e.to_string()))?;
    parse_tvtms_condensed(&content)
}

/// Faz o parsing da seção `1) CONDENSED VERSION` do arquivo TVTMS.
pub fn parse_tvtms_condensed(content: &str) -> Result<VersificationTable, VersificationError> {
    let mut in_condensed = false;
    let mut sections: Vec<SectionRule> = Vec::new();
    let mut current: Option<SectionRule> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim_start_matches('\u{feff}');
        if line.starts_with("#DataStart(Condensed)") {
            in_condensed = true;
            continue;
        }
        if line.starts_with("#DataEnd(Condensed)") || line.starts_with("2) EXPANDED VERSION") {
            break;
        }
        if !in_condensed {
            continue;
        }

        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with('\'')
            || trimmed.starts_with('#')
            || trimmed.starts_with(',')
            || trimmed.starts_with('>')
        {
            continue;
        }

        let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
        if cols.is_empty() {
            continue;
        }

        // Cabeçalho global de exemplo
        if cols[0].starts_with("$Section") {
            continue;
        }

        if let Some(section_name) = cols[0].strip_prefix('$') {
            if let Some(prev) = current.take() {
                if !prev.rows.is_empty() && is_canonical_section(&prev.section) {
                    sections.push(prev);
                }
            }
            let columns: Vec<ColumnTests> = cols[1..]
                .iter()
                .filter(|c| !c.is_empty())
                .map(|c| ColumnTests {
                    tradition: parse_column_tradition(c),
                    conditions: Vec::new(),
                })
                .collect();

            current = Some(SectionRule {
                section: section_name.trim().to_string(),
                columns,
                rows: Vec::new(),
            });
            continue;
        }

        let Some(sec) = current.as_mut() else {
            continue;
        };

        // Caso especial (ex.: $Psa.3): linha "BIBLES\tEnglish KJV\tHebrew..."
        if cols[0] == "BIBLES" {
            let new_cols: Vec<ColumnTests> = cols[1..]
                .iter()
                .filter(|c| !c.is_empty())
                .map(|c| {
                    let trad = parse_column_tradition(c);
                    let existing_conds = sec
                        .columns
                        .iter()
                        .find(|old| old.tradition == trad)
                        .map(|old| old.conditions.clone())
                        .unwrap_or_default();
                    ColumnTests {
                        tradition: trad,
                        conditions: existing_conds,
                    }
                })
                .collect();
            if !new_cols.is_empty() {
                sec.columns = new_cols;
            }
            continue;
        }

        if cols[0].starts_with("TEST:") {
            for (idx, cell) in cols[1..].iter().enumerate() {
                if cell.is_empty() {
                    continue;
                }
                if let Some(col) = sec.columns.get_mut(idx) {
                    col.conditions.extend(parse_test_conditions(cell));
                }
            }
            continue;
        }

        // Caso especial (ex.: $Psa.3): linhas de teste sem prefixo "TEST:" antes de "BIBLES"
        if sec.columns.is_empty()
            && cols
                .get(1)
                .is_some_and(|c| c.contains("=Last") || c.contains("TextBeforeV1"))
        {
            let trad = parse_column_tradition(cols[0]);
            let conds = parse_test_conditions(cols[1]);
            sec.columns.push(ColumnTests {
                tradition: trad,
                conditions: conds,
            });
            continue;
        }

        if sec.columns.is_empty() {
            continue;
        }

        // Linha de mapeamento
        let kind = cols[0].to_string();
        let mut cells = Vec::with_capacity(sec.columns.len());
        for idx in 0..sec.columns.len() {
            let raw_cell = cols.get(idx + 1).copied().unwrap_or("");
            cells.push(parse_cell_value(raw_cell));
        }
        sec.rows.push(MappingRow { kind, cells });
    }

    if let Some(prev) = current.take() {
        if !prev.rows.is_empty() && is_canonical_section(&prev.section) {
            sections.push(prev);
        }
    }

    if sections.is_empty() {
        return Err(VersificationError::InvalidFormat(
            "Nenhuma seção canônica encontrada no arquivo TVTMS".to_string(),
        ));
    }

    Ok(VersificationTable::new(
        "STEPBible-Data TVTMS (CC BY 4.0)",
        sections,
    ))
}

fn is_canonical_section(section: &str) -> bool {
    let prefix = section.split('.').next().unwrap_or("").trim();
    tvtms_book_number(prefix).is_some()
}

fn parse_column_tradition(raw: &str) -> Tradition {
    let lower = raw.trim().to_ascii_lowercase();
    if lower.starts_with("english") {
        if lower.contains("nrsv") || lower.starts_with("english2") {
            return Tradition::Other("NRSV".to_string());
        }
        if lower.contains("esv") || lower.starts_with("english3") {
            return Tradition::Other("ESV".to_string());
        }
        return Tradition::English;
    }
    if (lower == "hebrew" || lower.starts_with("hebrew ") || lower.starts_with("hebrew+"))
        && !lower.contains("greek")
        && !lower.contains("latin")
        && !lower.contains("english")
    {
        return Tradition::Hebrew;
    }
    if lower == "latin" || lower == "latin*" {
        return Tradition::Latin;
    }
    if lower == "greek" || lower == "greek*" {
        return Tradition::Greek;
    }
    Tradition::Other(raw.trim().to_string())
}

fn parse_test_conditions(cell: &str) -> Vec<TestCondition> {
    let mut out = Vec::new();
    for part in cell.split('&') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some((lhs, rhs)) = p.split_once('=') {
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            if rhs.eq_ignore_ascii_case("Last") {
                if let Some(r) = parse_compact_ref(lhs) {
                    out.push(TestCondition::Last {
                        b: r.b,
                        c: r.c,
                        v: r.v,
                    });
                }
            } else if rhs.eq_ignore_ascii_case("Exist") {
                if lhs.contains("TextBeforeV1") {
                    if let Some((b, c)) = parse_book_chapter(lhs) {
                        out.push(TestCondition::TextBeforeV1 { b, c });
                    }
                } else if !lhs.contains(".2") && !lhs.contains(".1") {
                    if let Some(r) = parse_compact_ref(lhs) {
                        out.push(TestCondition::Exist {
                            b: r.b,
                            c: r.c,
                            v: r.v,
                        });
                    }
                }
            } else if rhs.eq_ignore_ascii_case("NotExist")
                && !lhs.contains("TextBeforeV1")
                && !lhs.contains(".2")
                && !lhs.contains(".1")
            {
                if let Some(r) = parse_compact_ref(lhs) {
                    out.push(TestCondition::NotExist {
                        b: r.b,
                        c: r.c,
                        v: r.v,
                    });
                }
            }
        } else if let Some((lhs, rhs)) = p.split_once('>') {
            if let (Some(a), Some(b)) =
                (parse_compact_ref(lhs.trim()), parse_compact_ref(rhs.trim()))
            {
                out.push(TestCondition::MoreWords { a, b });
            }
        } else if let Some((lhs, rhs)) = p.split_once('<') {
            if let (Some(a), Some(b)) =
                (parse_compact_ref(lhs.trim()), parse_compact_ref(rhs.trim()))
            {
                out.push(TestCondition::FewerWords { a, b });
            }
        }
    }
    out
}

fn parse_book_chapter(raw: &str) -> Option<(u8, u16)> {
    let mut parts = raw.split('.');
    let book_str = parts.next()?.trim();
    let ch_str = parts.next()?.split(':').next()?.trim();
    let b = tvtms_book_number(book_str)?;
    let c = ch_str.parse::<u16>().ok()?;
    Some((b, c))
}

fn parse_cell_value(raw: &str) -> CellValue {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return CellValue::Absent { merged_into: None };
    }
    if trimmed.eq_ignore_ascii_case("Absent")
        || trimmed.starts_with("Absent ")
        || trimmed.starts_with("Absent[")
    {
        let merged_into = trimmed
            .split("[=")
            .nth(1)
            .and_then(|s| s.split(']').next())
            .and_then(parse_compact_ref);
        return CellValue::Absent { merged_into };
    }

    let mut spans = Vec::new();
    let mut last_book: Option<u8> = None;
    let mut last_chapter: Option<u16> = None;
    for part in trimmed.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        // Remove anotações entre colchetes ou parênteses
        let clean = p.split('[').next().unwrap_or(p).trim();
        if let Some(span) = parse_ref_span(clean, &mut last_book, &mut last_chapter) {
            spans.push(span);
        }
    }
    if spans.is_empty() {
        CellValue::Absent { merged_into: None }
    } else {
        CellValue::Refs(spans)
    }
}

fn parse_ref_span(
    raw: &str,
    last_book: &mut Option<u8>,
    last_chapter: &mut Option<u16>,
) -> Option<RefSpan> {
    if let Some((lhs, rhs)) = raw.split_once("--") {
        let start = parse_compact_ref_ctx(lhs.trim(), last_book, last_chapter)?;
        let end = parse_compact_ref_ctx(rhs.trim(), last_book, last_chapter)?;
        return Some(RefSpan::Range { start, end });
    }
    if let Some((lhs, rhs)) = raw.split_once('-') {
        let start = parse_compact_ref_ctx(lhs.trim(), last_book, last_chapter)?;
        let end = if rhs.contains(':') || rhs.contains('.') {
            parse_compact_ref_ctx(rhs.trim(), last_book, last_chapter)?
        } else {
            let v = parse_verse_num(rhs.trim())?;
            CompactRef {
                b: start.b,
                c: start.c,
                v,
            }
        };
        return Some(RefSpan::Range { start, end });
    }
    let single = parse_compact_ref_ctx(raw, last_book, last_chapter)?;
    Some(RefSpan::Single(single))
}

fn parse_compact_ref(raw: &str) -> Option<CompactRef> {
    let mut b = None;
    let mut c = None;
    parse_compact_ref_ctx(raw, &mut b, &mut c)
}

fn parse_compact_ref_ctx(
    raw: &str,
    last_book: &mut Option<u8>,
    last_chapter: &mut Option<u16>,
) -> Option<CompactRef> {
    let clean = raw.trim();
    if let Some((book_part, rest)) = clean.split_once('.') {
        if let Some(b) = tvtms_book_number(book_part.trim()) {
            *last_book = Some(b);
            let (c, v) = parse_ch_verse(rest, last_chapter)?;
            return Some(CompactRef { b, c, v });
        }
    }
    let b = (*last_book)?;
    let (c, v) = parse_ch_verse(clean, last_chapter)?;
    Some(CompactRef { b, c, v })
}

fn parse_ch_verse(raw: &str, last_chapter: &mut Option<u16>) -> Option<(u16, u16)> {
    let clean = raw.trim();
    if let Some((ch_str, v_str)) = clean.split_once(':') {
        let c = ch_str.trim().parse::<u16>().ok()?;
        *last_chapter = Some(c);
        let v = parse_verse_num(v_str)?;
        return Some((c, v));
    }
    if let Some((ch_str, v_str)) = clean.split_once('.') {
        let c = ch_str.trim().parse::<u16>().ok()?;
        *last_chapter = Some(c);
        let v = parse_verse_num(v_str)?;
        return Some((c, v));
    }
    let c = (*last_chapter)?;
    let v = parse_verse_num(clean)?;
    Some((c, v))
}

fn parse_verse_num(raw: &str) -> Option<u16> {
    let base = raw
        .trim()
        .split('!')
        .next()
        .unwrap_or("")
        .split('.')
        .next()
        .unwrap_or("")
        .trim();
    if base.eq_ignore_ascii_case("Title") {
        return Some(0);
    }
    let digits: String = base.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u16>().ok()
}

fn tvtms_book_number(code: &str) -> Option<u8> {
    let norm = code.trim().to_ascii_lowercase();
    let idx = match norm.as_str() {
        "gen" => 1,
        "exo" => 2,
        "lev" => 3,
        "num" => 4,
        "deu" => 5,
        "jos" => 6,
        "jdg" => 7,
        "rut" => 8,
        "1sa" | "1sam" => 9,
        "2sa" | "2sam" => 10,
        "1ki" => 11,
        "2ki" => 12,
        "1ch" => 13,
        "2ch" => 14,
        "ezr" => 15,
        "neh" => 16,
        "est" => 17,
        "job" => 18,
        "psa" => 19,
        "pro" => 20,
        "ecc" => 21,
        "sng" | "sol" => 22,
        "isa" => 23,
        "jer" => 24,
        "lam" => 25,
        "ezk" | "eze" => 26,
        "dan" => 27,
        "hos" => 28,
        "jol" | "joe" => 29,
        "amo" => 30,
        "oba" => 31,
        "jon" => 32,
        "mic" => 33,
        "nam" | "nah" => 34,
        "hab" => 35,
        "zep" => 36,
        "hag" => 37,
        "zec" => 38,
        "mal" => 39,
        "mat" => 40,
        "mrk" => 41,
        "luk" => 42,
        "jhn" | "joh" => 43,
        "act" => 44,
        "rom" => 45,
        "1co" => 46,
        "2co" => 47,
        "gal" => 48,
        "eph" => 49,
        "php" | "phi" => 50,
        "col" => 51,
        "1th" => 52,
        "2th" => 53,
        "1ti" => 54,
        "2ti" => 55,
        "tit" => 56,
        "phm" => 57,
        "heb" => 58,
        "jas" => 59,
        "1pe" => 60,
        "2pe" => 61,
        "1jn" => 62,
        "2jn" => 63,
        "3jn" => 64,
        "jud" => 65,
        "rev" => 66,
        _ => return None,
    };
    Book::from_number(idx).map(Book::number)
}
