//! Simple deterministic token index. No stemming and no external dictionary.

use crate::model::{Document, SearchHit, truncate_chars};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
struct Posting {
    document: usize,
    frequency: u32,
}

/// Inverted index over one library snapshot.
#[derive(Debug, Default)]
pub(crate) struct InvertedIndex {
    postings: HashMap<String, Vec<Posting>>,
}

impl InvertedIndex {
    pub(crate) fn build(documents: &[Document]) -> Self {
        let __trace = stkcraft_trace::begin("standards::index::build", || serde_json::json!({"documents":documents.len(),"content_redacted":true}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            let mut postings: HashMap<String, Vec<Posting>> = HashMap::new();
            for (document, entry) in documents.iter().enumerate() {
                let mut counts: HashMap<String, u32> = HashMap::new();
                for token in tokenize(entry.text()) {
                    counts.entry(token).and_modify(|count| *count = count.saturating_add(1)).or_insert(1);
                }
                for (term, frequency) in counts {
                    postings.entry(term).or_default().push(Posting { document, frequency });
                }
            }
            Self { postings }
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"terms":value.postings.len(),"content_redacted":true})
        });
        __result
    }

    pub(crate) fn term_count(&self) -> usize {
        let __trace = stkcraft_trace::begin("standards::index::term_count", || serde_json::json!({}));
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| self.postings.len())();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"terms":value})
        });
        __result
    }

    pub(crate) fn search(&self, documents: &[Document], query: &str, limit: usize) -> Vec<SearchHit> {
        let __trace = stkcraft_trace::begin(
            "standards::index::search",
            || serde_json::json!({"documents":documents.len(),"limit":limit,"query_redacted":true}),
        );
        #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
        let __result = (|| {
            if limit == 0 {
                return Vec::new();
            }
            let mut terms = tokenize(query);
            terms.sort();
            terms.dedup();
            if terms.is_empty() {
                return Vec::new();
            }

            let mut scores: HashMap<usize, u32> = HashMap::new();
            for term in &terms {
                if let Some(list) = self.postings.get(term) {
                    for posting in list {
                        scores
                            .entry(posting.document)
                            .and_modify(|score| *score = score.saturating_add(posting.frequency))
                            .or_insert(posting.frequency);
                    }
                }
            }

            let mut ranked: Vec<(usize, u32)> = scores.into_iter().collect();
            ranked.sort_by(|left, right| {
                right.1.cmp(&left.1).then_with(|| {
                    let left_path = documents.get(left.0).map(|doc| doc.metadata.relative_path.as_str()).unwrap_or("");
                    let right_path = documents.get(right.0).map(|doc| doc.metadata.relative_path.as_str()).unwrap_or("");
                    left_path.cmp(right_path)
                })
            });

            ranked
                .into_iter()
                .take(limit)
                .filter_map(|(document, score)| {
                    let entry = documents.get(document)?;
                    Some(SearchHit {
                        relative_path: entry.metadata.relative_path.clone(),
                        sha256_hex: entry.metadata.sha256_hex(),
                        title: entry.metadata.title.clone(),
                        score,
                        snippet: snippet(entry.text(), &terms),
                    })
                })
                .collect()
        })();
        stkcraft_trace::finish(__trace, || {
            let value = &__result;
            serde_json::json!({"hits":value.len(),"content_redacted":true})
        });
        __result
    }
}

fn is_cjk(character: char) -> bool {
    let __trace = stkcraft_trace::begin("standards::index::is_cjk", || serde_json::json!({"character_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| matches!(character, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'))();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"cjk":value})
    });
    __result
}

/// Tokenize ASCII/Latin words by runs and CJK text by single characters.
///
/// Tokens longer than 64 characters are dropped so one hostile unbroken line
/// cannot create an unbounded token.
pub(crate) fn tokenize(text: &str) -> Vec<String> {
    let __trace = stkcraft_trace::begin("standards::index::tokenize", || serde_json::json!({"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        const MAX_TOKEN_CHARS: usize = 64;
        let mut tokens = Vec::new();
        let mut word = String::new();
        for character in text.chars() {
            if is_cjk(character) {
                flush_word(&mut tokens, &mut word);
                tokens.push(character.to_string());
            } else if character.is_alphanumeric() {
                if word.chars().count() < MAX_TOKEN_CHARS {
                    for lower in character.to_lowercase() {
                        word.push(lower);
                    }
                }
            } else {
                flush_word(&mut tokens, &mut word);
            }
        }
        flush_word(&mut tokens, &mut word);
        tokens
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"tokens":value.len(),"content_redacted":true})
    });
    __result
}

fn flush_word(tokens: &mut Vec<String>, word: &mut String) {
    let __trace = stkcraft_trace::begin("standards::index::flush_word", || serde_json::json!({"token_count":tokens.len(),"word_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        if !word.is_empty() {
            tokens.push(std::mem::take(word));
        }
    })();
    stkcraft_trace::finish(__trace, || {
        let _value = &__result;
        serde_json::json!({"token_count":tokens.len(),"word_redacted":true})
    });
    __result
}

fn snippet(text: &str, terms: &[String]) -> String {
    let __trace = stkcraft_trace::begin("standards::index::snippet", || serde_json::json!({"term_count":terms.len(),"content_redacted":true}));
    #[allow(clippy::redundant_closure_call, clippy::let_unit_value)]
    let __result = (|| {
        let lowered = text.to_lowercase();
        let found = terms.iter().find_map(|term| lowered.find(term).map(|position| (position, term.len())));
        let (start, end) = match found {
            Some((position, term_len)) => {
                let mut start = position.saturating_sub(60);
                while start > 0 && !lowered.is_char_boundary(start) {
                    start -= 1;
                }
                let mut end = position.saturating_add(term_len).saturating_add(60).min(lowered.len());
                while end < lowered.len() && !lowered.is_char_boundary(end) {
                    end += 1;
                }
                (start, end)
            }
            None => {
                let mut end = lowered.len().min(160);
                while end < lowered.len() && !lowered.is_char_boundary(end) {
                    end += 1;
                }
                (0, end)
            }
        };
        let source = if lowered.len() == text.len() { text } else { lowered.as_str() };
        let slice = source.get(start..end).unwrap_or("");
        let normalized = slice.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut bounded = truncate_chars(&normalized, 160);
        if start > 0 && !bounded.starts_with('…') {
            bounded.insert(0, '…');
        }
        if end < lowered.len() && !bounded.ends_with('…') {
            bounded.push('…');
        }
        bounded
    })();
    stkcraft_trace::finish(__trace, || {
        let value = &__result;
        serde_json::json!({"output_bytes":value.len(),"content_redacted":true})
    });
    __result
}
