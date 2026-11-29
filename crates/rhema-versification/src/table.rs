use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use rhema_core::{Book, VerseRef};
use serde::{Deserialize, Serialize};

use crate::types::{BibleShape, DecisiveChapter, DetectionResult, MappedTarget, Tradition};

/// Referência simples serializável (livro 1..=66, capítulo, versículo; 0 = título).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CompactRef {
    pub b: u8,
    pub c: u16,
    pub v: u16,
}

impl CompactRef {
    pub fn to_verse_ref(self) -> Option<VerseRef> {
        let book = Book::from_number(self.b)?;
        let verse = if self.v == 0 { 1 } else { self.v };
        let r = VerseRef::new(book, self.c, verse);
        if r.chapter > 0 && r.chapter <= book.chapter_count() && r.verse > 0 {
            Some(r)
        } else {
            None
        }
    }
}

/// Elemento de uma célula TVTMS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefSpan {
    Single(CompactRef),
    Range { start: CompactRef, end: CompactRef },
}

impl RefSpan {
    /// Expande o span em versículos individuais (limitado a 200 por segurança).
    pub fn expand(&self) -> Vec<CompactRef> {
        match *self {
            Self::Single(r) => vec![r],
            Self::Range { start, end } => {
                if start.b != end.b {
                    return vec![start];
                }
                if start.c == end.c {
                    let lo = start.v.min(end.v);
                    let hi = start.v.max(end.v).min(lo.saturating_add(200));
                    return (lo..=hi)
                        .map(|v| CompactRef {
                            b: start.b,
                            c: start.c,
                            v,
                        })
                        .collect();
                }
                // Intervalo entre capítulos consecutivos
                let mut out = Vec::new();
                let Some(book) = Book::from_number(start.b) else {
                    return vec![start];
                };
                for ch in start.c..=end.c.min(book.chapter_count()) {
                    let v_lo = if ch == start.c { start.v } else { 1 };
                    let v_hi = if ch == end.c {
                        end.v
                    } else {
                        book.verses_in_chapter(ch).unwrap_or(50).saturating_add(5)
                    };
                    for v in v_lo..=v_hi {
                        out.push(CompactRef {
                            b: start.b,
                            c: ch,
                            v,
                        });
                        if out.len() >= 200 {
                            return out;
                        }
                    }
                }
                out
            }
        }
    }

    pub fn to_mapped_target(&self) -> Option<MappedTarget> {
        match *self {
            Self::Single(r) => r.to_verse_ref().map(MappedTarget::Verse),
            Self::Range { start, end } => {
                let s = start.to_verse_ref()?;
                let e = end.to_verse_ref()?;
                if s == e {
                    Some(MappedTarget::Verse(s))
                } else if s <= e {
                    Some(MappedTarget::Range { start: s, end: e })
                } else {
                    Some(MappedTarget::Range { start: e, end: s })
                }
            }
        }
    }
}

/// Valor de uma célula de tradição em uma linha TVTMS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellValue {
    Refs(Vec<RefSpan>),
    Absent { merged_into: Option<CompactRef> },
}

/// Condição de teste TVTMS para identificar uma tradição.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestCondition {
    Last { b: u8, c: u16, v: u16 },
    Exist { b: u8, c: u16, v: u16 },
    NotExist { b: u8, c: u16, v: u16 },
    TextBeforeV1 { b: u8, c: u16 },
    MoreWords { a: CompactRef, b: CompactRef },
    FewerWords { a: CompactRef, b: CompactRef },
}

impl TestCondition {
    /// Avalia a condição contra a forma da Bíblia.
    /// Retorna `Some(true)` / `Some(false)` ou `None` se inconclusivo (ex.: livro ausente ou sem contagem de palavras).
    pub fn evaluate(&self, shape: &BibleShape) -> Option<bool> {
        match *self {
            Self::Last { b, c, v } => {
                let book = Book::from_number(b)?;
                if !shape.has_book(book) {
                    return None;
                }
                Some(shape.verse_count(book, c) == Some(v))
            }
            Self::Exist { b, c, v } => {
                let book = Book::from_number(b)?;
                if !shape.has_book(book) {
                    return None;
                }
                Some(shape.verse_count(book, c).is_some_and(|n| n >= v))
            }
            Self::NotExist { b, c, v } => {
                let book = Book::from_number(b)?;
                if !shape.has_book(book) {
                    return None;
                }
                Some(shape.verse_count(book, c).is_none_or(|n| n < v))
            }
            Self::TextBeforeV1 { b, c } => {
                let book = Book::from_number(b)?;
                if !shape.has_book(book) {
                    return None;
                }
                Some(shape.text_before_v1.contains(&(b, c)))
            }
            Self::MoreWords { a, b } => {
                let wa = shape.verse_word_counts.get(&(a.b, a.c, a.v))?;
                let wb = shape.verse_word_counts.get(&(b.b, b.c, b.v))?;
                Some(wa > wb)
            }
            Self::FewerWords { a, b } => {
                let wa = shape.verse_word_counts.get(&(a.b, a.c, a.v))?;
                let wb = shape.verse_word_counts.get(&(b.b, b.c, b.v))?;
                Some(wa < wb)
            }
        }
    }

    pub fn chapter(&self) -> (u8, u16) {
        match *self {
            Self::Last { b, c, .. }
            | Self::Exist { b, c, .. }
            | Self::NotExist { b, c, .. }
            | Self::TextBeforeV1 { b, c } => (b, c),
            Self::MoreWords { a, .. } | Self::FewerWords { a, .. } => (a.b, a.c),
        }
    }
}

/// Testes associados a uma coluna de tradição numa seção.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnTests {
    pub tradition: Tradition,
    pub conditions: Vec<TestCondition>,
}

/// Linha de alinhamento numa seção TVTMS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MappingRow {
    pub kind: String,
    pub cells: Vec<CellValue>,
}

/// Seção TVTMS (cabeçalho + testes por coluna + linhas de mapeamento).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionRule {
    pub section: String,
    pub columns: Vec<ColumnTests>,
    pub rows: Vec<MappingRow>,
}

type PairKey = (Tradition, Tradition, u8, u16, u16);

/// Tabela interna compacta de versificação derivada do TVTMS.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersificationTable {
    pub version: u32,
    pub source: String,
    pub sections: Vec<SectionRule>,
    #[serde(skip)]
    index: OnceLock<HashMap<PairKey, Vec<MappedTarget>>>,
}

impl PartialEq for VersificationTable {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
            && self.source == other.source
            && self.sections == other.sections
    }
}

impl Eq for VersificationTable {}

impl VersificationTable {
    pub fn new(source: impl Into<String>, sections: Vec<SectionRule>) -> Self {
        Self {
            version: 1,
            source: source.into(),
            sections,
            index: OnceLock::new(),
        }
    }

    fn lookup_index(&self) -> &HashMap<PairKey, Vec<MappedTarget>> {
        self.index.get_or_init(|| self.build_index())
    }

    fn build_index(&self) -> HashMap<PairKey, Vec<MappedTarget>> {
        let mut map: HashMap<PairKey, Vec<MappedTarget>> = HashMap::new();
        for section in &self.sections {
            for row in &section.rows {
                for (i, col_from) in section.columns.iter().enumerate() {
                    let Some(cell_from) = row.cells.get(i) else {
                        continue;
                    };
                    let CellValue::Refs(from_spans) = cell_from else {
                        continue;
                    };
                    let from_verses: Vec<CompactRef> =
                        from_spans.iter().flat_map(RefSpan::expand).collect();
                    if from_verses.is_empty() {
                        continue;
                    }
                    let from_trads = expand_traditions(&col_from.tradition);

                    for (j, col_to) in section.columns.iter().enumerate() {
                        if i == j {
                            continue;
                        }
                        let Some(cell_to) = row.cells.get(j) else {
                            continue;
                        };
                        let to_trads = expand_traditions(&col_to.tradition);
                        for ft in &from_trads {
                            for tt in &to_trads {
                                if ft == tt {
                                    continue;
                                }
                                insert_mapping(&mut map, ft, tt, &from_verses, cell_to);
                            }
                        }
                    }
                }
            }
        }
        map
    }

    /// Mapeia uma referência da tradição `from` para a tradição `to`.
    /// Retorna uma lista de destinos (`Verse`, `Range`, ou `Absent`).
    pub fn map_ref(
        &self,
        reference: VerseRef,
        from: &Tradition,
        to: &Tradition,
    ) -> Vec<MappedTarget> {
        if from == to {
            return vec![MappedTarget::Verse(reference)];
        }
        let key = (
            from.clone(),
            to.clone(),
            reference.book.number(),
            reference.chapter,
            reference.verse,
        );
        if let Some(found) = self.lookup_index().get(&key) {
            return found.clone();
        }
        vec![MappedTarget::Verse(reference)]
    }

    /// Detecta a tradição predominante de uma Bíblia pela metodologia TVTMS.
    pub fn detect_tradition(&self, shape: &BibleShape) -> DetectionResult {
        let mut scores: BTreeMap<Tradition, usize> = BTreeMap::new();
        let mut decisive_by_tradition: BTreeMap<Tradition, Vec<DecisiveChapter>> = BTreeMap::new();
        let mut total_decisive_sections = 0usize;

        for section in &self.sections {
            let mut col_outcomes: Vec<(Tradition, Option<bool>)> =
                Vec::with_capacity(section.columns.len());
            for col in &section.columns {
                if col.conditions.is_empty() {
                    continue;
                }
                let mut all_true = true;
                let mut any_false = false;
                let mut any_eval = false;
                for cond in &col.conditions {
                    match cond.evaluate(shape) {
                        Some(true) => any_eval = true,
                        Some(false) => {
                            any_eval = true;
                            any_false = true;
                            all_true = false;
                            break;
                        }
                        None => {
                            all_true = false;
                        }
                    }
                }
                if any_eval {
                    let result = if any_false {
                        Some(false)
                    } else if all_true {
                        Some(true)
                    } else {
                        None
                    };
                    col_outcomes.push((col.tradition.clone(), result));
                }
            }

            let passing: Vec<Tradition> = col_outcomes
                .iter()
                .filter_map(|(t, res)| (*res == Some(true)).then_some(t.clone()))
                .collect();
            let failing: Vec<Tradition> = col_outcomes
                .iter()
                .filter_map(|(t, res)| (*res == Some(false)).then_some(t.clone()))
                .collect();

            // Seção decisiva: pelo menos uma tradição passou e pelo menos uma falhou
            if passing.is_empty() || failing.is_empty() {
                continue;
            }
            total_decisive_sections += 1;

            let decisive_ch = section
                .columns
                .first()
                .and_then(|c| c.conditions.first())
                .map(TestCondition::chapter);

            let mut seen_t = HashSet::new();
            for trad in passing {
                if !seen_t.insert(trad.clone()) {
                    continue;
                }
                *scores.entry(trad.clone()).or_insert(0) += 1;
                if let Some((b, c)) = decisive_ch {
                    if let Some(book) = Book::from_number(b) {
                        let vc = shape.verse_count(book, c);
                        let list = decisive_by_tradition.entry(trad).or_default();
                        if list.len() < 32 && !list.iter().any(|d| d.book == b && d.chapter == c) {
                            list.push(DecisiveChapter {
                                book: b,
                                chapter: c,
                                verse_count: vc,
                            });
                        }
                    }
                }
            }
        }

        if total_decisive_sections == 0 || scores.is_empty() {
            return DetectionResult {
                tradition: Tradition::English,
                confidence: 0.0,
                decisive_chapters: Vec::new(),
                matched_sections: 0,
                total_sections: 0,
            };
        }

        // Em caso de empate, prioriza English > Hebrew > Latin > Greek > Other
        let tradition_priority = |t: &Tradition| -> u8 {
            match t {
                Tradition::English => 4,
                Tradition::Hebrew => 3,
                Tradition::Latin => 2,
                Tradition::Greek => 1,
                Tradition::Other(_) => 0,
            }
        };

        let (best_tradition, best_score) = scores
            .into_iter()
            .max_by(|(ta, sa), (tb, sb)| {
                sa.cmp(sb)
                    .then_with(|| tradition_priority(ta).cmp(&tradition_priority(tb)))
            })
            .unwrap_or((Tradition::English, 0));

        let confidence = (best_score as f32 / total_decisive_sections as f32).clamp(0.0, 1.0);
        let decisive_chapters = decisive_by_tradition
            .remove(&best_tradition)
            .unwrap_or_default();

        DetectionResult {
            tradition: best_tradition,
            confidence,
            decisive_chapters,
            matched_sections: best_score,
            total_sections: total_decisive_sections,
        }
    }
}

fn expand_traditions(t: &Tradition) -> Vec<Tradition> {
    let Tradition::Other(raw) = t else {
        return vec![t.clone()];
    };
    if !raw.contains('+') {
        return vec![t.clone()];
    }
    let mut out = Vec::new();
    for part in raw.split('+') {
        let p = part.trim().to_ascii_lowercase();
        if p.starts_with("english") && !p.contains("nrsv") && !p.contains("esv") {
            out.push(Tradition::English);
        } else if p.contains("nrsv") {
            out.push(Tradition::Other("NRSV".to_string()));
        } else if p.starts_with("hebrew") {
            out.push(Tradition::Hebrew);
        } else if p.starts_with("latin") {
            out.push(Tradition::Latin);
        } else if p.starts_with("greek") {
            out.push(Tradition::Greek);
        } else if !p.is_empty() {
            out.push(Tradition::Other(part.trim().to_string()));
        }
    }
    if out.is_empty() {
        vec![t.clone()]
    } else {
        out
    }
}

fn insert_mapping(
    map: &mut HashMap<PairKey, Vec<MappedTarget>>,
    from: &Tradition,
    to: &Tradition,
    from_verses: &[CompactRef],
    cell_to: &CellValue,
) {
    match cell_to {
        CellValue::Absent { merged_into } => {
            let target = vec![MappedTarget::Absent {
                merged_into: merged_into.and_then(CompactRef::to_verse_ref),
            }];
            for fv in from_verses {
                if fv.v == 0 {
                    continue;
                }
                map.entry((from.clone(), to.clone(), fv.b, fv.c, fv.v))
                    .or_insert_with(|| target.clone());
            }
        }
        CellValue::Refs(to_spans) => {
            let to_verses: Vec<CompactRef> = to_spans.iter().flat_map(RefSpan::expand).collect();
            if to_verses.is_empty() {
                return;
            }
            if from_verses.len() == to_verses.len() {
                for (fv, tv) in from_verses.iter().zip(to_verses.iter()) {
                    if fv.v == 0 {
                        continue;
                    }
                    if let Some(vr) = tv.to_verse_ref() {
                        map.entry((from.clone(), to.clone(), fv.b, fv.c, fv.v))
                            .or_insert_with(|| vec![MappedTarget::Verse(vr)]);
                    }
                }
            } else {
                let targets: Vec<MappedTarget> = to_spans
                    .iter()
                    .filter_map(RefSpan::to_mapped_target)
                    .collect();
                if targets.is_empty() {
                    return;
                }
                for fv in from_verses {
                    if fv.v == 0 {
                        continue;
                    }
                    map.entry((from.clone(), to.clone(), fv.b, fv.c, fv.v))
                        .or_insert_with(|| targets.clone());
                }
            }
        }
    }
}
