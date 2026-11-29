use std::time::Instant;

use rhema_core::{Book, VerseRef};
use rhema_versification::{
    builtin_table, detect_tradition, map_ref, BibleShape, MappedTarget, TestCondition, Tradition,
};

fn set_chapter_verses(shape: &mut BibleShape, book: Book, chapter: u16, count: u16) {
    let b_idx = usize::from(book.number() - 1);
    let c_idx = usize::from(chapter - 1);
    if let Some(chs) = shape.chapters.get_mut(b_idx) {
        if let Some(slot) = chs.get_mut(c_idx) {
            *slot = count;
        }
    }
}

fn synthetic_shape_for(target: &Tradition) -> BibleShape {
    let mut shape = BibleShape::canonical_english();
    for section in &builtin_table().sections {
        for col in &section.columns {
            if &col.tradition != target {
                continue;
            }
            for cond in &col.conditions {
                match *cond {
                    TestCondition::Last { b, c, v } => {
                        if let Some(book) = Book::from_number(b) {
                            set_chapter_verses(&mut shape, book, c, v);
                        }
                    }
                    TestCondition::TextBeforeV1 { b, c } => {
                        shape.text_before_v1.insert((b, c));
                    }
                    TestCondition::MoreWords { a, b } => {
                        shape.verse_word_counts.insert((a.b, a.c, a.v), 50);
                        shape.verse_word_counts.insert((b.b, b.c, b.v), 10);
                    }
                    TestCondition::FewerWords { a, b } => {
                        shape.verse_word_counts.insert((a.b, a.c, a.v), 10);
                        shape.verse_word_counts.insert((b.b, b.c, b.v), 50);
                    }
                    _ => {}
                }
            }
        }
    }
    if *target == Tradition::Hebrew {
        for b in 40..=66u8 {
            shape.chapters[usize::from(b - 1)].clear();
        }
    }
    shape
}

#[test]
fn detects_english_canonical_with_high_confidence() {
    let shape = BibleShape::canonical_english();
    let res = detect_tradition(&shape);
    assert_eq!(res.tradition, Tradition::English);
    assert!(
        res.confidence > 0.7,
        "confiança esperada > 0.7, foi {}",
        res.confidence
    );
    assert!(!res.decisive_chapters.is_empty());
}

#[test]
fn detects_hebrew_latin_and_greek_synthetics() {
    let heb = detect_tradition(&synthetic_shape_for(&Tradition::Hebrew));
    assert_eq!(heb.tradition, Tradition::Hebrew);
    assert!(heb.confidence > 0.7, "hebrew confidence={}", heb.confidence);

    let lat = detect_tradition(&synthetic_shape_for(&Tradition::Latin));
    assert_eq!(lat.tradition, Tradition::Latin);
    assert!(lat.confidence > 0.7, "latin confidence={}", lat.confidence);

    let grk = detect_tradition(&synthetic_shape_for(&Tradition::Greek));
    assert_eq!(grk.tradition, Tradition::Greek);
    assert!(grk.confidence > 0.7, "greek confidence={}", grk.confidence);
}

#[test]
fn maps_one_to_one_interval_and_absent() {
    // 1:1 (Gn 31:55 English -> Gn 32:1 Hebrew)
    let gn_en = VerseRef::new(Book::Genesis, 31, 55);
    let mapped_heb = map_ref(gn_en, &Tradition::English, &Tradition::Hebrew);
    assert_eq!(
        mapped_heb,
        vec![MappedTarget::Verse(VerseRef::new(Book::Genesis, 32, 1))]
    );

    // 1:1 (Jl 2:28 English -> Jl 3:1 Hebrew)
    let jl_en = VerseRef::new(Book::Joel, 2, 28);
    let mapped_jl = map_ref(jl_en, &Tradition::English, &Tradition::Hebrew);
    assert_eq!(
        mapped_jl,
        vec![MappedTarget::Verse(VerseRef::new(Book::Joel, 3, 1))]
    );

    // Intervalo (1Sm 20:42 English -> 1Sm 20:42-43 Latin)
    let sm_en = VerseRef::new(Book::FirstSamuel, 20, 42);
    let mapped_lat = map_ref(sm_en, &Tradition::English, &Tradition::Latin);
    assert_eq!(
        mapped_lat,
        vec![MappedTarget::Range {
            start: VerseRef::new(Book::FirstSamuel, 20, 42),
            end: VerseRef::new(Book::FirstSamuel, 20, 43),
        }]
    );

    // Um-para-muitos (1Sm 20:42 English -> 1Sm 20:42 e 21:1 Hebrew)
    let mapped_sm_heb = map_ref(sm_en, &Tradition::English, &Tradition::Hebrew);
    assert_eq!(
        mapped_sm_heb,
        vec![
            MappedTarget::Verse(VerseRef::new(Book::FirstSamuel, 20, 42)),
            MappedTarget::Verse(VerseRef::new(Book::FirstSamuel, 21, 1)),
        ]
    );

    // Fusão / ausente com merged_into (2Co 13:13 English -> NRSV)
    let nrsv = Tradition::Other("NRSV".to_string());
    let co_en = VerseRef::new(Book::SecondCorinthians, 13, 13);
    let mapped_nrsv = map_ref(co_en, &Tradition::English, &nrsv);
    assert_eq!(
        mapped_nrsv,
        vec![MappedTarget::Absent {
            merged_into: Some(VerseRef::new(Book::SecondCorinthians, 13, 12))
        }]
    );

    // Realmente ausente (Gn 49:32 English -> Latin)
    let gn49 = VerseRef::new(Book::Genesis, 49, 32);
    let mapped_gn49 = map_ref(gn49, &Tradition::English, &Tradition::Latin);
    assert_eq!(
        mapped_gn49,
        vec![MappedTarget::Absent { merged_into: None }]
    );

    // Ap 12:18 NRSV/Greek -> Ap 13:1 English
    let rev12_18 = VerseRef::new(Book::Revelation, 12, 18);
    let mapped_rev = map_ref(rev12_18, &Tradition::Greek, &Tradition::English);
    assert_eq!(
        mapped_rev,
        vec![MappedTarget::Verse(VerseRef::new(Book::Revelation, 13, 1))]
    );
}

#[test]
fn map_ref_latency_under_1ms() {
    let _ = map_ref(
        VerseRef::new(Book::Genesis, 31, 55),
        &Tradition::English,
        &Tradition::Hebrew,
    );

    let start = Instant::now();
    for _ in 0..1000 {
        let _ = map_ref(
            VerseRef::new(Book::Joel, 2, 28),
            &Tradition::English,
            &Tradition::Hebrew,
        );
    }
    let avg = start.elapsed() / 1000;
    assert!(
        avg.as_micros() < 1000,
        "latência média esperada < 1 ms, foi {:?}",
        avg
    );
}
