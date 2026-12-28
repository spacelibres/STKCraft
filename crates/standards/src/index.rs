//! Deterministic term frequency with an original UTF-8 offset for each document and term.
use crate::{
    LibraryError,
    model::{Document, SearchHit, truncate_chars},
};
use serde_json::json;
use std::collections::HashMap;
use stkcraft_trace::function_result;

#[derive(Clone, Copy, Debug)]
struct Posting {
    document: usize,
    frequency: u32,
    first: usize,
}

#[derive(Debug, Default)]
pub(crate) struct InvertedIndex {
    postings: HashMap<String, Vec<Posting>>,
}

impl InvertedIndex {
    pub(crate) fn build(documents: &[Document]) -> Result<Self, LibraryError> {
        // A byte limit alone does not bound the overhead of many distinct tiny words.
        const MAX_POSTINGS: usize = 1_000_000;
        let mut count = 0usize;
        let mut postings: HashMap<String, Vec<Posting>> = HashMap::new();
        let result = (|| {
            for (document, entry) in documents.iter().enumerate() {
                visit_tokens(entry.text(), |word, first| {
                    let list = postings.entry(word).or_default();
                    if let Some(last) = list.last_mut().filter(|p| p.document == document) {
                        last.frequency = last.frequency.saturating_add(1);
                    } else {
                        if count >= MAX_POSTINGS {
                            return Err(LibraryError::LimitExceeded { what: "postings", limit: MAX_POSTINGS });
                        }
                        count += 1;
                        list.push(Posting { document, frequency: 1, first });
                    }
                    Ok(())
                })?;
            }
            Ok(Self { postings })
        })();
        function_result(
            "standards::InvertedIndex::build",
            || json!({"input":{"documents":documents.len()},"output":{"postings":count},"error":result.is_err().then_some("limit")}),
        );
        result
    }

    pub(crate) fn term_count(&self) -> usize {
        self.postings.len()
    }

    pub(crate) fn search(&self, documents: &[Document], query: &str, limit: usize, only: Option<usize>) -> Vec<SearchHit> {
        let mut terms = Vec::new();
        let hits = (|| {
            if limit == 0 || query.len() > crate::MAX_QUERY_BYTES {
                return Vec::new();
            }
            if visit_tokens(query, |word, _| {
                terms.push(word);
                Ok(())
            })
            .is_err()
            {
                return Vec::new();
            }
            terms.sort();
            terms.dedup();
            let mut scores: HashMap<usize, (u32, usize)> = HashMap::new();
            for term in &terms {
                if let Some(list) = self.postings.get(term) {
                    for p in list {
                        if only.is_some_and(|i| p.document != i) {
                            continue;
                        }
                        let (score, first) = scores.entry(p.document).or_insert((0, p.first));
                        *score = score.saturating_add(p.frequency);
                        *first = (*first).min(p.first);
                    }
                }
            }
            let mut ranked: Vec<_> = scores.into_iter().collect();
            // Documents are sorted by relative path at mount time.
            ranked.sort_by(|(a, (sa, _)), (b, (sb, _))| sb.cmp(sa).then_with(|| a.cmp(b)));
            ranked
                .into_iter()
                .take(limit)
                .filter_map(|(i, (score, first))| {
                    let doc = documents.get(i)?;
                    let (page, snippet) = snippet(doc, first)?;
                    Some(SearchHit {
                        relative_path: doc.metadata.relative_path.clone(),
                        sha256_hex: doc.metadata.sha256_hex(),
                        title: doc.metadata.title.clone(),
                        score,
                        page,
                        snippet,
                    })
                })
                .collect()
        })();
        function_result(
            "standards::InvertedIndex::search",
            || json!({"input":{"query_bytes":query.len(),"limit":limit,"scoped":only.is_some()},"output":{"terms":terms.len(),"hits":hits.len()},"error":(query.len()>crate::MAX_QUERY_BYTES).then_some("query_limit")}),
        );
        hits
    }
}

fn is_cjk(character: char) -> bool {
    matches!(character, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}')
}

/// Stream words into the index instead of allocating a vector per occurrence.
/// Keep offsets in the original text even when Unicode lowercasing changes byte lengths.
fn visit_tokens(text: &str, mut accept: impl FnMut(String, usize) -> Result<(), LibraryError>) -> Result<(), LibraryError> {
    let mut words = 0usize;
    let result = (|| {
        let mut start = None;
        for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
            if c.is_alphanumeric() && !is_cjk(c) {
                start.get_or_insert(i);
                continue;
            }
            if let Some(offset) = start.take()
                && let Some(word) = text.get(offset..i)
                && word.chars().take(65).count() <= 64
            {
                accept(word.to_lowercase(), offset)?;
                words += 1;
            }
            if is_cjk(c) {
                accept(c.to_string(), i)?;
                words += 1;
            }
        }
        Ok(())
    })();
    function_result(
        "standards::index::visit_tokens",
        || json!({"input":{"bytes":text.len()},"output":{"terms":words},"error":result.is_err().then_some("limit")}),
    );
    result
}

fn snippet(doc: &Document, offset: usize) -> Option<(Option<u32>, String)> {
    let result = (|| {
        let (page, start, end) = if doc.metadata.pages.is_some() {
            let i = doc.page_ranges.partition_point(|r| r.end <= offset);
            let r = doc.page_ranges.get(i).filter(|r| r.contains(&offset))?;
            (Some(u32::try_from(i.checked_add(1)?).ok()?), r.start, r.end)
        } else {
            (None, 0, doc.text().len())
        };
        let before = doc.text().get(start..offset)?;
        let after = doc.text().get(offset..end)?;
        let left = before.char_indices().rev().nth(47).map_or(0, |(i, _)| i);
        let right = after.char_indices().nth(112).map_or(after.len(), |(i, _)| i);
        let sample = doc.text().get(start.checked_add(left)?..offset.checked_add(right)?)?;
        let mut bounded = truncate_chars(&sample.split_whitespace().collect::<Vec<_>>().join(" "), 160);
        if left > 0 {
            bounded.insert(0, '…');
        }
        if right < after.len() {
            bounded.push('…');
        }
        Some((page, bounded))
    })();
    function_result(
        "standards::index::snippet",
        || json!({"input":{"source":doc.metadata.sha256_hex(),"offset_bytes":offset},"output":{"page":result.as_ref().and_then(|(p,_)|*p)},"error":result.is_none().then_some("offset")}),
    );
    result
}
