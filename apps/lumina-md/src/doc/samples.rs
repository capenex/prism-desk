//! Track A leaf: built-in sample documents (bundled at compile time from `sample_docs/`).

pub struct SampleDocSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub content: &'static str,
}

static SAMPLES: [SampleDocSpec; 3] = [
    SampleDocSpec { id: "prism-tour", title: "Lumina MD · Prism 混搭引擎导览.md", content: include_str!("sample_docs/prism_tour.md") },
    SampleDocSpec { id: "math-code", title: "数学物理公式与代码块压测样张.md", content: include_str!("sample_docs/math_code_stress.md") },
    SampleDocSpec { id: "keys-themes", title: "键盘快捷键与主题美学指南.md", content: include_str!("sample_docs/keys_themes.md") },
];

pub fn builtin_samples() -> &'static [SampleDocSpec] {
    &SAMPLES
}

/// Sample opened on cold start.
pub fn default_sample_doc() -> &'static SampleDocSpec {
    &SAMPLES[0]
}

pub fn find_sample(id: &str) -> Option<&'static SampleDocSpec> {
    SAMPLES.iter().find(|s| s.id == id)
}

/// Sample for an `ACT_OPEN_SAMPLE_BASE + n` action offset.
pub fn sample_by_index(idx: usize) -> Option<&'static SampleDocSpec> {
    SAMPLES.get(idx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::MdBlockKind;
    use crate::doc::md_blocks::parse_document_blocks;
    use crate::doc::toc::extract_toc_from_blocks;

    #[test]
    fn samples_are_unique_and_rich() {
        let samples = builtin_samples();
        assert!((3..=10).contains(&samples.len()));
        for (i, s) in samples.iter().enumerate() {
            assert!(samples.iter().skip(i + 1).all(|o| o.id != s.id));
            assert!(s.title.ends_with(".md"));
            assert!(s.content.lines().count() >= 60, "{} too short", s.id);
            let blocks = parse_document_blocks(s.content, true);
            assert!(extract_toc_from_blocks(&blocks).len() >= 5, "{} lacks outline", s.id);
            assert!(blocks.iter().any(|b| matches!(b.kind, MdBlockKind::Callout { .. })));
            assert!(blocks.iter().any(|b| matches!(b.kind, MdBlockKind::TableRow)));
        }
    }

    #[test]
    fn math_sample_has_fences_and_math() {
        let s = find_sample("math-code").map(|s| s.content).unwrap_or_default();
        let blocks = parse_document_blocks(s, true);
        let langs: Vec<String> = blocks
            .iter()
            .filter_map(|b| match &b.kind { MdBlockKind::CodeFence { lang } => Some(lang.clone()), _ => None })
            .collect();
        for lang in ["rust", "python", "ts"] {
            assert!(langs.iter().any(|l| l == lang), "missing {lang}");
        }
        assert!(blocks.iter().filter(|b| b.kind == MdBlockKind::MathBlock).count() >= 10);
        // Every fence / math region must be closed: the last line is a plain list item.
        assert!(matches!(blocks.last().map(|b| &b.kind), Some(MdBlockKind::ListItem { .. })));
    }

    #[test]
    fn tour_has_frontmatter_and_lookup_works() {
        let tour = default_sample_doc();
        assert_eq!(tour.id, "prism-tour");
        let blocks = parse_document_blocks(tour.content, true);
        assert_eq!(blocks[0].display_text, "[frontmatter]");
        assert!(matches!(&blocks[6].kind, MdBlockKind::Heading { level: 1, .. }));
        assert_eq!(sample_by_index(2).map(|s| s.id), Some("keys-themes"));
        assert!(sample_by_index(9).is_none());
        assert!(find_sample("nope").is_none());
    }
}
