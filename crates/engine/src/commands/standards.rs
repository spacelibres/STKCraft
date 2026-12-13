//! Read-only standards library commands.

use crate::*;

pub(crate) fn standards_library(engine: &Engine) -> Result<&Library, EngineError> {
    engine.standards.as_ref().ok_or_else(|| invalid_params("standards library is not mounted"))
}

pub(crate) fn citation_json(citation: &Citation) -> Value {
    json!({
        "path": citation.relative_path,
        "sha256": citation.sha256_hex,
        "title": citation.title,
        "version": citation.version,
        "page": citation.page,
        "license": citation.license.as_str(),
    })
}

pub(crate) fn citation_from_document(document: &stkcraft_standards::Document, page: Option<u32>) -> Value {
    citation_json(&document.citation(page))
}

pub(crate) fn document_json(document: &stkcraft_standards::Document, page: Option<u32>) -> Value {
    let metadata = &document.metadata;
    let excerpt: String = document.text().chars().take(500).collect();
    json!({
        "path": metadata.relative_path,
        "sha256": metadata.sha256_hex(),
        "sizeBytes": metadata.size_bytes,
        "format": metadata.format.as_str(),
        "title": metadata.title,
        "version": metadata.version,
        "license": metadata.license.as_str(),
        "citation": citation_from_document(document, page),
        "textLength": document.text().chars().count(),
        "excerpt": excerpt,
    })
}

pub(crate) fn cmd_standards_mount(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let path = PathBuf::from(string_param(params, "path")?);
    let library = Library::mount(&path)?;
    let stats = library.stats();
    engine.standards = Some(library);
    Ok(json!({
        "mounted": true,
        "documents": stats.documents,
        "skipped": stats.skipped,
        "terms": stats.terms,
        "root": engine.standards.as_ref().map(|library| library.root().display().to_string()),
    }))
}

pub(crate) fn cmd_standards_status(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    match &engine.standards {
        Some(library) => {
            let stats = library.stats();
            Ok(json!({
                "mounted": true,
                "documents": stats.documents,
                "skipped": stats.skipped,
                "terms": stats.terms,
                "root": library.root().display().to_string(),
            }))
        }
        None => Ok(json!({"mounted": false, "documents": 0, "skipped": 0, "terms": 0})),
    }
}

pub(crate) fn cmd_standards_search(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let query = string_param(params, "query")?;
    let limit = match params.get("limit") {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params("limit: expected an integer in 1..=100"))?;
            if !(1..=100).contains(&number) {
                return Err(invalid_params("limit: expected an integer in 1..=100"));
            }
            usize::try_from(number).map_err(|_| invalid_params("limit: expected an integer in 1..=100"))?
        }
        None => 8,
    };
    let library = standards_library(engine)?;
    let hits = library.search(query, limit);
    let hits = hits
        .iter()
        .map(|hit| {
            json!({
                "path": hit.relative_path,
                "sha256": hit.sha256_hex,
                "title": hit.title,
                "score": hit.score,
                "snippet": hit.snippet,
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"query": query, "count": hits.len(), "hits": hits}))
}

pub(crate) fn cmd_standards_get(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let library = standards_library(engine)?;
    let page = match params.get("page") {
        Some(value) => {
            let number = value.as_u64().ok_or_else(|| invalid_params("page: expected an integer in 0..=4294967295"))?;
            Some(u32::try_from(number).map_err(|_| invalid_params("page: expected an integer in 0..=4294967295"))?)
        }
        None => None,
    };
    let document = if let Some(path) = params.get("path").and_then(Value::as_str) {
        library.document(path).ok_or_else(|| invalid_params(format!("path: unknown standards document: {path}")))?
    } else if let Some(sha256) = params.get("sha256").and_then(Value::as_str) {
        library.document_by_sha256(sha256).ok_or_else(|| invalid_params(format!("sha256: unknown standards document: {sha256}")))?
    } else {
        return Err(invalid_params("standards.get: expected path or sha256"));
    };
    Ok(document_json(document, page))
}
