use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use memmap2::Mmap;
use rhema_core::{
    Book, ModuleError, ModuleInfo, ModuleKind, Testament, VerseRef, NEW_TESTAMENT_VERSES,
    OLD_TESTAMENT_VERSES, TOTAL_CANONICAL_VERSES,
};

use crate::detect::detect_signature;
use crate::markup::tokenize_markup;

const UTF8_OVERRIDE_MIN_TWO_BYTE_SEQUENCES: usize = 20;

pub struct Utf8VerseProbe {
    all_valid: bool,
    two_byte_sequences: usize,
    trailing_bytes: Vec<u8>,
}

impl Utf8VerseProbe {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn observe_bytes(&mut self, bytes: &[u8]) {
        if !self.all_valid {
            return;
        }
        let mut combined = std::mem::take(&mut self.trailing_bytes);
        combined.extend_from_slice(bytes);
        let valid_len = match std::str::from_utf8(&combined) {
            Ok(_) => combined.len(),
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => {
                self.all_valid = false;
                return;
            }
        };
        self.two_byte_sequences = self.two_byte_sequences.saturating_add(
            combined[..valid_len]
                .windows(2)
                .filter(|pair| (0xC2..=0xDF).contains(&pair[0]) && (0x80..=0xBF).contains(&pair[1]))
                .count(),
        );
        self.trailing_bytes
            .extend_from_slice(&combined[valid_len..]);
    }

    pub fn qualifies(&self) -> bool {
        self.all_valid
            && self.trailing_bytes.is_empty()
            && self.two_byte_sequences >= UTF8_OVERRIDE_MIN_TWO_BYTE_SEQUENCES
    }
}

impl Default for Utf8VerseProbe {
    fn default() -> Self {
        Self {
            all_valid: true,
            two_byte_sequences: 0,
            trailing_bytes: Vec::new(),
        }
    }
}

pub fn should_use_utf8_for_windows_1252(verse_bytes: &[u8]) -> bool {
    let mut probe = Utf8VerseProbe::new();
    probe.observe_bytes(verse_bytes);
    probe.qualifies()
}

/// Resumo rápido da estrutura de capítulos e títulos de um módulo `.ont/.ot/.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OntShapeSnapshot {
    pub chapters: Vec<Vec<u16>>,
    pub text_before_v1: Vec<(u8, u16)>,
    pub verse_word_counts: Vec<((u8, u16, u16), usize)>,
}

/// Escopo do texto bíblico contido no módulo
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BibleScope {
    /// Bíblia completa (Antigo e Novo Testamento — 31.102 versículos)
    Full,
    /// Somente Antigo Testamento (23.145 versículos)
    OldTestament,
    /// Somente Novo Testamento (7.957 versículos)
    NewTestament,
    /// Versificação não-padrão ou arquivo parcial aberto em modo degradado
    Degraded { total_verses: usize },
}

/// Leitor de alta performance para Bíblias em texto plano (.ont, .ot, .nt) do theWord.
///
/// Utiliza `memmap2` para mapear o arquivo em memória sem alocar o texto inteiro em RAM,
/// mantendo um índice de offsets de início e fim de cada versículo. A decodificação de cada
/// linha ocorre sob demanda conforme a propriedade `charset` do módulo.
pub struct OntReader {
    mmap: Mmap,
    info: ModuleInfo,
    verse_offsets: Vec<(usize, usize)>,
    properties: HashMap<String, String>,
    encoding: &'static encoding_rs::Encoding,
    scope: BibleScope,
    is_degraded: bool,
}

impl OntReader {
    /// Abre um arquivo de Bíblia (.ont, .ot, .nt) em modo somente leitura.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ModuleError> {
        let path = path.as_ref();
        if !path.exists() {
            return Err(ModuleError::NotFound(path.display().to_string()));
        }

        let file = File::open(path).map_err(|e| ModuleError::Io(e.to_string()))?;
        let metadata = file
            .metadata()
            .map_err(|e| ModuleError::Io(e.to_string()))?;

        if metadata.len() == 0 {
            return Err(ModuleError::Corrupted(
                "Arquivo do módulo está vazio (0 bytes)".to_string(),
            ));
        }

        let mmap = unsafe {
            Mmap::map(&file).map_err(|e| {
                ModuleError::Io(format!("Falha ao mapear arquivo em memória: {}", e))
            })?
        };

        let bytes = &mmap[..];

        // 1. Detecção de Assinatura (DRM / SQLite / etc.)
        let sample_len = bytes.len().min(32);
        detect_signature(&bytes[..sample_len])?;

        // 2. Indexação de Linhas de Ultra-Alta Performance via memchr SIMD
        let mut raw_lines: Vec<(usize, usize)> = Vec::with_capacity(31200);
        let mut start = 0;

        for newline_pos in memchr::memchr_iter(b'\n', bytes) {
            let mut line_end = newline_pos;
            if line_end > start && bytes[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            raw_lines.push((start, line_end));
            start = newline_pos + 1;
        }

        if start < bytes.len() {
            let mut line_end = bytes.len();
            if line_end > start && bytes[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            raw_lines.push((start, line_end));
        }

        if raw_lines.is_empty() {
            return Err(ModuleError::Corrupted(
                "Nenhuma linha de versículo encontrada no módulo".to_string(),
            ));
        }

        // 3. Delimitação entre Versículos e Bloco de Propriedades (ao final do arquivo)
        // Varredura de trás para frente reconhecendo propriedades, comentários (#),
        // linhas de continuação indentadas e separadores em branco.
        let property_start = raw_lines
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, &(line_start, line_end))| {
                is_key_value_property_line(&bytes[line_start..line_end]).then_some(index)
            })
            .map(|mut index| {
                while index > 0 {
                    let (line_start, line_end) = raw_lines[index - 1];
                    let previous_line = &bytes[line_start..line_end];
                    if trim_ascii(previous_line).is_empty() {
                        index -= 1;
                        while index > 0 {
                            let (blank_start, blank_end) = raw_lines[index - 1];
                            if !trim_ascii(&bytes[blank_start..blank_end]).is_empty() {
                                break;
                            }
                            index -= 1;
                        }
                        break;
                    }
                    let continued_from_prev = index >= 2 && {
                        let (p2_start, p2_end) = raw_lines[index - 2];
                        trim_ascii(&bytes[p2_start..p2_end]).ends_with(b"\\")
                    };
                    if !is_property_line(previous_line) && !continued_from_prev {
                        break;
                    }
                    index -= 1;
                }
                index
            });

        let verse_count = if let Some(property_start) = property_start {
            property_start
        } else {
            let mut last_verse_idx = raw_lines.len().saturating_sub(1);
            let mut found_verse_boundary = false;
            for (idx, &(line_start, line_end)) in raw_lines.iter().enumerate().rev() {
                if is_property_line(&bytes[line_start..line_end]) {
                    continue;
                }
                last_verse_idx = idx;
                found_verse_boundary = true;
                break;
            }
            if found_verse_boundary {
                last_verse_idx + 1
            } else {
                raw_lines.len()
            }
        };

        let verse_offsets: Vec<(usize, usize)> = raw_lines[..verse_count].to_vec();
        let prop_lines = &raw_lines[verse_count..];

        // 4. Detecção de Codificação a partir da propriedade charset (ou fallback)
        let raw_props_map = parse_raw_ascii_properties(bytes, prop_lines);
        let verse_bytes_end = verse_offsets.last().map_or(0, |(_, end)| *end);
        let encoding = resolve_encoding(
            &raw_props_map,
            bytes,
            &bytes[..verse_bytes_end],
            &path.display().to_string(),
        );

        // 5. Decodificação Completa das Propriedades
        let properties = decode_properties(bytes, prop_lines, encoding);

        // 6. Determinação de Escopo e Modo Degradado
        let (scope, is_degraded) = match verse_count {
            TOTAL_CANONICAL_VERSES => (BibleScope::Full, false),
            OLD_TESTAMENT_VERSES => (BibleScope::OldTestament, false),
            NEW_TESTAMENT_VERSES => (BibleScope::NewTestament, false),
            other => {
                tracing::warn!(
                    "Módulo {} aberto em modo degradado: {} linhas de versículos (esperado: 31.102, 23.145 ou 7.957)",
                    path.display(),
                    other
                );
                (
                    BibleScope::Degraded {
                        total_verses: other,
                    },
                    true,
                )
            }
        };

        // 7. Construção de ModuleInfo
        let filename = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Bíblia".to_string());

        let title = properties
            .get("title")
            .cloned()
            .or_else(|| properties.get("short.title").cloned())
            .unwrap_or_else(|| filename.clone());

        let abbreviation = properties
            .get("abbrev")
            .cloned()
            .or_else(|| properties.get("short.title").cloned());

        let language = properties.get("lang").cloned();

        let has_strong = properties
            .get("keywords")
            .map(|k| k.to_ascii_lowercase().contains("strong"))
            .unwrap_or(false)
            || properties.get("strong").map(|s| s == "1").unwrap_or(false)
            || properties.contains_key("untranslated.strong.format")
            || properties.contains_key("verse.rule");

        let info = ModuleInfo {
            id: filename,
            path: path.to_path_buf(),
            kind: ModuleKind::Bible,
            title,
            abbreviation,
            language,
            has_strong,
            props: properties.clone(),
        };

        Ok(Self {
            mmap,
            info,
            verse_offsets,
            properties,
            encoding,
            scope,
            is_degraded,
        })
    }

    /// Retorna as informações e metadados do módulo.
    pub fn info(&self) -> &ModuleInfo {
        &self.info
    }

    /// Retorna o escopo do texto bíblico (Completo, AT, NT ou Degradado).
    pub fn scope(&self) -> BibleScope {
        self.scope
    }

    /// Indica se o módulo foi aberto em modo degradado devido a contagem não-canônica.
    pub fn is_degraded(&self) -> bool {
        self.is_degraded
    }

    /// Retorna a quantidade total de versículos indexados.
    pub fn verse_count(&self) -> usize {
        self.verse_offsets.len()
    }

    /// Retorna o mapa de propriedades lidas do final do módulo.
    pub fn properties(&self) -> &HashMap<String, String> {
        &self.properties
    }

    /// Retorna o nome da codificação de caracteres ativa.
    pub fn encoding_name(&self) -> &'static str {
        self.encoding.name()
    }

    /// Obtém o texto bruto de uma linha pelo seu índice sequencial (0-indexed).
    pub fn line_by_index(&self, index: usize) -> Result<String, ModuleError> {
        if index >= self.verse_offsets.len() {
            return Err(ModuleError::Corrupted(format!(
                "Índice de linha fora dos limites: {} (total: {})",
                index,
                self.verse_offsets.len()
            )));
        }

        let (start, end) = self.verse_offsets[index];
        if start > end || end > self.mmap.len() {
            return Err(ModuleError::Corrupted(
                "Offset de versículo corrompido ou inconsistente".to_string(),
            ));
        }

        let line_bytes = &self.mmap[start..end];
        let (decoded, _, _) = self.encoding.decode(line_bytes);
        Ok(decoded.into_owned())
    }

    /// Obtém o texto bruto do versículo especificado por livro, capítulo e versículo.
    pub fn verse(&self, book: Book, chapter: u16, verse: u16) -> Result<String, ModuleError> {
        self.verse_by_ref(VerseRef::new(book, chapter, verse))
    }

    /// Retorna os nós tipados do versículo, preservando marcação desconhecida.
    pub fn verse_nodes(
        &self,
        book: Book,
        chapter: u16,
        verse: u16,
    ) -> Result<Vec<rhema_core::Node>, ModuleError> {
        self.verse(book, chapter, verse)
            .map(|text| tokenize_markup(&text))
    }

    /// Obtém o texto bruto do versículo através de um `VerseRef`.
    pub fn verse_by_ref(&self, r: VerseRef) -> Result<String, ModuleError> {
        if !r.is_valid() {
            return Err(ModuleError::VerseNotFound(r));
        }

        match self.scope {
            BibleScope::Full => {
                let idx = r.cumulative_index().ok_or(ModuleError::VerseNotFound(r))?;
                self.line_by_index(idx)
            }
            BibleScope::OldTestament => {
                if r.book.testament() != Testament::Old {
                    return Err(ModuleError::BookNotInModule(
                        r.book,
                        "Módulo contém apenas o Antigo Testamento".to_string(),
                    ));
                }
                let idx = r.cumulative_index().ok_or(ModuleError::VerseNotFound(r))?;
                self.line_by_index(idx)
            }
            BibleScope::NewTestament => {
                if r.book.testament() != Testament::New {
                    return Err(ModuleError::BookNotInModule(
                        r.book,
                        "Módulo contém apenas o Novo Testamento".to_string(),
                    ));
                }
                let full_idx = r.cumulative_index().ok_or(ModuleError::VerseNotFound(r))?;
                let idx = full_idx.saturating_sub(OLD_TESTAMENT_VERSES);
                self.line_by_index(idx)
            }
            BibleScope::Degraded { total_verses } => {
                if let Some(idx) = r.cumulative_index() {
                    if idx < total_verses {
                        return self.line_by_index(idx);
                    }
                }
                Err(ModuleError::VerseNotFound(r))
            }
        }
    }

    /// Retorna todos os versículos de um capítulo completo como pares `(número_versículo, texto_bruto)`.
    pub fn chapter(&self, book: Book, chapter: u16) -> Result<Vec<(u16, String)>, ModuleError> {
        let max_v = book
            .verses_in_chapter(chapter)
            .ok_or_else(|| ModuleError::VerseNotFound(VerseRef::new(book, chapter, 1)))?;

        let mut verses = Vec::with_capacity(max_v as usize);
        for v in 1..=max_v {
            let text = self.verse(book, chapter, v)?;
            verses.push((v, text));
        }

        Ok(verses)
    }

    /// Retorna os nós tipados de cada versículo do capítulo.
    pub fn chapter_nodes(
        &self,
        book: Book,
        chapter: u16,
    ) -> Result<Vec<(u16, Vec<rhema_core::Node>)>, ModuleError> {
        self.chapter(book, chapter).map(|verses| {
            verses
                .into_iter()
                .map(|(number, text)| (number, tokenize_markup(&text)))
                .collect()
        })
    }

    /// Extrai rapidamente a contagem de versículos por capítulo e marcadores de título sem decodificar o texto inteiro.
    pub fn shape_snapshot(&self) -> OntShapeSnapshot {
        let mut chapters = Vec::with_capacity(66);
        let mut text_before_v1 = Vec::new();
        let mut verse_word_counts = Vec::new();
        let word_probe_refs: &[(u8, u16, u16)] = &[
            (1, 6, 1),
            (1, 6, 2),
            (2, 21, 16),
            (2, 21, 17),
            (66, 12, 17),
            (66, 13, 1),
        ];

        for &book in &Book::ALL {
            let in_scope = match self.scope {
                BibleScope::Full => true,
                BibleScope::OldTestament => book.testament() == Testament::Old,
                BibleScope::NewTestament => book.testament() == Testament::New,
                BibleScope::Degraded { .. } => true,
            };
            if !in_scope {
                chapters.push(Vec::new());
                continue;
            }
            let ch_count = book.chapter_count();
            let mut book_chs = Vec::with_capacity(usize::from(ch_count));
            for ch in 1..=ch_count {
                let max_v = book.verses_in_chapter(ch).unwrap_or(0);
                let mut non_empty = 0u16;
                for v in 1..=max_v {
                    let r = VerseRef::new(book, ch, v);
                    if let Some(full_idx) = r.cumulative_index() {
                        let idx = match self.scope {
                            BibleScope::NewTestament => {
                                full_idx.saturating_sub(OLD_TESTAMENT_VERSES)
                            }
                            _ => full_idx,
                        };
                        if let Some(&(start, end)) = self.verse_offsets.get(idx) {
                            if start <= end && end <= self.mmap.len() {
                                let slice = trim_ascii(&self.mmap[start..end]);
                                if !slice.is_empty() {
                                    non_empty = non_empty.saturating_add(1);
                                    if book == Book::Psalms
                                        && v == 1
                                        && (slice.windows(3).any(|w| w == b"<TS" || w == b"<T>"))
                                    {
                                        text_before_v1.push((book.number(), ch));
                                    }
                                    let key = (book.number(), ch, v);
                                    if word_probe_refs.contains(&key) {
                                        verse_word_counts.push((key, count_words_bytes(slice)));
                                    }
                                }
                            }
                        }
                    }
                }
                book_chs.push(non_empty);
            }
            chapters.push(book_chs);
        }

        OntShapeSnapshot {
            chapters,
            text_before_v1,
            verse_word_counts,
        }
    }
}

fn count_words_bytes(bytes: &[u8]) -> usize {
    let mut in_tag = false;
    let mut in_word = false;
    let mut count = 0usize;
    for &b in bytes {
        if b == b'<' {
            in_tag = true;
            in_word = false;
            continue;
        }
        if b == b'>' {
            in_tag = false;
            continue;
        }
        if in_tag {
            continue;
        }
        if b.is_ascii_whitespace() {
            in_word = false;
        } else if !in_word {
            in_word = true;
            count += 1;
        }
    }
    count
}

/// Identifica se uma linha em bytes corresponde ao início ou continuação de propriedade `chave=valor`
fn is_property_line(bytes: &[u8]) -> bool {
    let trimmed = trim_ascii(bytes);
    if trimmed.is_empty() {
        return true;
    }

    if trimmed.starts_with(b"<") {
        return false;
    }

    // Linha de comentário (#...)
    if trimmed.starts_with(b"#") {
        return true;
    }

    // Linha de continuação com indentação (começa com espaço ou tab)
    if bytes.first().is_some_and(|b| b.is_ascii_whitespace()) {
        return true;
    }

    is_key_value_property_line(trimmed)
}

fn is_key_value_property_line(bytes: &[u8]) -> bool {
    let trimmed = trim_ascii(bytes);
    let Some(eq_pos) = trimmed.iter().position(|&byte| byte == b'=') else {
        return false;
    };
    let left = trim_ascii(&trimmed[..eq_pos]);
    !left.is_empty()
        && left.iter().all(|&byte| {
            byte.is_ascii_alphanumeric()
                || byte == b'.'
                || byte == b'_'
                || byte == b'#'
                || byte == b'-'
                || byte == b' '
        })
}

/// Remove espaços ASCII nas extremidades de uma fatia de bytes
fn trim_ascii(mut b: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = b.split_first() {
        if first.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = b.split_last() {
        if last.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    b
}

/// Extrai preliminarmente chaves e valores ASCII simples das propriedades
fn parse_raw_ascii_properties(
    bytes: &[u8],
    prop_lines: &[(usize, usize)],
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for &(start, end) in prop_lines {
        let line = trim_ascii(&bytes[start..end]);
        if let Some(eq_pos) = line.iter().position(|&b| b == b'=') {
            let k = String::from_utf8_lossy(trim_ascii(&line[..eq_pos]))
                .trim()
                .to_ascii_lowercase();
            let v = String::from_utf8_lossy(trim_ascii(&line[eq_pos + 1..]))
                .trim()
                .to_string();
            if !k.is_empty() {
                map.insert(k, v);
            }
        }
    }
    map
}

/// Determina a codificação a partir da propriedade `charset`
fn resolve_encoding(
    props: &HashMap<String, String>,
    bytes: &[u8],
    verse_bytes: &[u8],
    module_name: &str,
) -> &'static encoding_rs::Encoding {
    if let Some(charset_str) = props.get("charset") {
        let charset = charset_str.trim().to_ascii_lowercase();
        match charset.as_str() {
            "0" | "1252" => {
                if should_use_utf8_for_windows_1252(verse_bytes) {
                    tracing::warn!(
                        module = module_name,
                        charset = %charset,
                        "Versículos UTF-8 detectados apesar do charset declarado; usando UTF-8"
                    );
                    return encoding_rs::UTF_8;
                }
                return encoding_rs::WINDOWS_1252;
            }
            "65001" | "utf-8" | "utf8" => return encoding_rs::UTF_8,
            "1250" => return encoding_rs::WINDOWS_1250,
            "1251" => return encoding_rs::WINDOWS_1251,
            "1253" => return encoding_rs::WINDOWS_1253,
            "1255" => return encoding_rs::WINDOWS_1255,
            _ => {}
        }
    }

    let encoding = if std::str::from_utf8(bytes).is_ok() {
        encoding_rs::UTF_8
    } else {
        encoding_rs::WINDOWS_1252
    };
    let charset = props
        .get("charset")
        .map(String::as_str)
        .unwrap_or("ausente");
    tracing::warn!(
        "Charset '{}' ausente ou desconhecido; fallback selecionado: {}",
        charset,
        encoding.name()
    );
    encoding
}

/// Decodifica completamente o bloco de propriedades com o charset especificado
fn decode_properties(
    bytes: &[u8],
    prop_lines: &[(usize, usize)],
    encoding: &'static encoding_rs::Encoding,
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut current_key: Option<String> = None;
    let mut current_val = String::new();

    for &(start, end) in prop_lines {
        let line_bytes = trim_ascii(&bytes[start..end]);
        if line_bytes.is_empty() {
            continue;
        }

        if let Some(eq_pos) = line_bytes.iter().position(|&b| b == b'=') {
            // Salvar chave anterior se pendente
            if let Some(k) = current_key.take() {
                map.insert(k, current_val.trim().to_string());
                current_val.clear();
            }

            let (k_cow, _, _) = encoding.decode(trim_ascii(&line_bytes[..eq_pos]));
            let (v_cow, _, _) = encoding.decode(trim_ascii(&line_bytes[eq_pos + 1..]));

            let k = k_cow.trim().to_string();
            let mut v = v_cow.trim().to_string();

            // Tratar continuação com barra invertida final
            if v.ends_with('\\') {
                v.pop();
                current_key = Some(k);
                current_val = v;
            } else {
                map.insert(k, v);
            }
        } else if current_key.is_some() {
            // Linha de continuação
            let (cont_cow, _, _) = encoding.decode(line_bytes);
            let cont = cont_cow.trim();
            current_val.push(' ');
            current_val.push_str(cont);
            if !current_val.ends_with('\\') {
                if let Some(k) = current_key.take() {
                    map.insert(k, current_val.trim().to_string());
                    current_val.clear();
                }
            } else {
                current_val.pop();
            }
        }
    }

    if let Some(k) = current_key.take() {
        map.insert(k, current_val.trim().to_string());
    }

    map
}
