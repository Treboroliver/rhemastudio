use std::collections::{BTreeMap, BTreeSet};

use rhema_core::{Book, VerseRef};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Tradição de versificação bíblica conforme a taxonomia TVTMS (STEP Bible).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tradition {
    /// Tradição inglesa padrão (KJV / 31.102 versículos).
    English,
    /// Tradição hebraica (Texto Massorético).
    Hebrew,
    /// Tradição latina (Vulgata).
    Latin,
    /// Tradição grega (Septuaginta / NT grego).
    Greek,
    /// Outra tradição ou variante nomeada (ex.: "NRSV", "Greek2", "Slavonic").
    Other(String),
}

impl Tradition {
    /// Rótulo legível em português do Brasil.
    pub fn label_pt(&self) -> String {
        match self {
            Self::English => "Inglesa (KJV)".to_string(),
            Self::Hebrew => "Hebraica (TM)".to_string(),
            Self::Latin => "Latina (Vulgata)".to_string(),
            Self::Greek => "Grega (LXX/NT)".to_string(),
            Self::Other(name) => format!("Outra ({name})"),
        }
    }

    /// Código estável para serialização/API.
    pub fn code(&self) -> String {
        match self {
            Self::English => "english".to_string(),
            Self::Hebrew => "hebrew".to_string(),
            Self::Latin => "latin".to_string(),
            Self::Greek => "greek".to_string(),
            Self::Other(name) => format!("other:{name}"),
        }
    }

    /// Converte um código ou nome em `Tradition`.
    pub fn from_code(raw: &str) -> Self {
        let trimmed = raw.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "english" | "inglesa" | "kjv" => Self::English,
            "hebrew" | "hebraica" | "mt" | "tm" => Self::Hebrew,
            "latin" | "latina" | "vulgate" | "vulgata" => Self::Latin,
            "greek" | "grega" | "lxx" => Self::Greek,
            _ => {
                if let Some(rest) = trimmed
                    .strip_prefix("other:")
                    .or_else(|| trimmed.strip_prefix("outra:"))
                {
                    Self::Other(rest.trim().to_string())
                } else {
                    Self::Other(trimmed.to_string())
                }
            }
        }
    }
}

/// Estrutura compacta com a forma de uma Bíblia (versículos por capítulo).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BibleShape {
    /// Para cada livro (índice `book.number() - 1`, 0..66), contagem de versículos por capítulo.
    /// Livros ausentes no módulo (ex.: apenas AT ou apenas NT) têm vetor vazio.
    pub chapters: Vec<Vec<u16>>,
    /// Capítulos com texto/título canônico antes do versículo 1 (ex.: títulos de Salmos `<TS>`).
    pub text_before_v1: BTreeSet<(u8, u16)>,
    /// Contagem de palavras em versículos-chave para desempate `>` / `<`.
    pub verse_word_counts: BTreeMap<(u8, u16, u16), usize>,
}

impl BibleShape {
    /// Constrói `BibleShape` a partir de contagens por livro/capítulo.
    pub fn from_counts(
        chapters: Vec<Vec<u16>>,
        text_before_v1: impl IntoIterator<Item = (u8, u16)>,
        verse_word_counts: impl IntoIterator<Item = ((u8, u16, u16), usize)>,
    ) -> Self {
        Self {
            chapters,
            text_before_v1: text_before_v1.into_iter().collect(),
            verse_word_counts: verse_word_counts.into_iter().collect(),
        }
    }

    /// Forma canônica inglesa (KJV, 66 livros).
    pub fn canonical_english() -> Self {
        let chapters = Book::ALL
            .iter()
            .map(|&book| {
                (1..=book.chapter_count())
                    .map(|ch| book.verses_in_chapter(ch).unwrap_or(0))
                    .collect()
            })
            .collect();
        Self {
            chapters,
            text_before_v1: BTreeSet::new(),
            verse_word_counts: BTreeMap::new(),
        }
    }

    /// Retorna quantos versículos o capítulo possui nesta Bíblia, ou `None` se o livro/capítulo não existir.
    pub fn verse_count(&self, book: Book, chapter: u16) -> Option<u16> {
        if chapter == 0 {
            return None;
        }
        let book_chapters = self.chapters.get(usize::from(book.number() - 1))?;
        book_chapters
            .get(usize::from(chapter - 1))
            .copied()
            .filter(|&count| count > 0)
    }

    /// Indica se o livro está presente nesta Bíblia.
    pub fn has_book(&self, book: Book) -> bool {
        self.chapters
            .get(usize::from(book.number() - 1))
            .is_some_and(|chs| chs.iter().any(|&c| c > 0))
    }
}

/// Capítulo decisivo observado durante a detecção de tradição.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisiveChapter {
    pub book: u8,
    pub chapter: u16,
    pub verse_count: Option<u16>,
}

/// Resultado da detecção de tradição para uma Bíblia.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectionResult {
    pub tradition: Tradition,
    pub confidence: f32,
    pub decisive_chapters: Vec<DecisiveChapter>,
    pub matched_sections: usize,
    pub total_sections: usize,
}

/// Destino de um mapeamento de versículo entre tradições.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MappedTarget {
    /// Versículo único na tradição de destino.
    Verse(VerseRef),
    /// Intervalo de versículos na tradição de destino (um-para-muitos).
    Range { start: VerseRef, end: VerseRef },
    /// Versículo ausente na tradição de destino.
    Absent {
        /// Se o conteúdo foi fundido em outro versículo, aponta para ele.
        merged_into: Option<VerseRef>,
    },
}

/// Erros do módulo de versificação.
#[derive(Debug, Error)]
pub enum VersificationError {
    #[error("Erro de E/S ao ler dados de versificação: {0}")]
    Io(String),
    #[error("Dados TVTMS inválidos: {0}")]
    InvalidFormat(String),
    #[error("Referência inválida: {0}")]
    InvalidReference(String),
}
