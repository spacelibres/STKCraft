//! Read-only standards library commands.

use crate::*;
use stkcraft_trace::function_result;

pub(crate) fn standards_library(engine: &Engine) -> Result<&Library, EngineError> {
    engine.standards.as_ref().ok_or_else(|| invalid_params("standards library is not mounted"))
}

pub(crate) fn citation_json(citation: &Citation) -> Value {
    let result = json!({
        "path": citation.relative_path,
        "sha256": citation.sha256_hex,
        "title": citation.title,
        "version": citation.version,
        "page": citation.page,
        "license": citation.license.as_str(),
    });
    function_result(
        "engine::citation_json",
        || json!({"input":{"source":citation.sha256_hex,"page":citation.page},"output":{"version_known":citation.version.is_some()}}),
    );
    result
}

fn document_json(document: &stkcraft_standards::Document, page: Option<u32>) -> Result<Value, EngineError> {
    let metadata = &document.metadata;
    let result = (|| {
        let invalid = || invalid_params("page: expected a physical PDF page in the indexed document, starting from 1");
        let text = document.text_at(page).ok_or_else(invalid)?;
        let citation = document.citation(page).ok_or_else(invalid)?;
        Ok(json!({
            "path":metadata.relative_path,"sha256":metadata.sha256_hex(),"sizeBytes":metadata.size_bytes,
            "format":metadata.format.as_str(),"title":metadata.title,"version":metadata.version,"pages":metadata.pages,
            "license":metadata.license.as_str(),"citation":citation_json(&citation),
            "textLength":text.chars().count(),"excerpt":text.chars().take(500).collect::<String>(),
        }))
    })();
    function_result(
        "engine::document_json",
        || json!({"input":{"source":metadata.sha256_hex(),"page":page},"output":{"chars":result.as_ref().ok().and_then(|v|v.get("textLength"))},"error":result.as_ref().err().map(error_class)}),
    );
    result
}

pub(crate) fn cmd_standards_mount(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let revision = engine.standards_revision.checked_add(1).ok_or_else(|| invalid_params("standards revision exhausted"))?;
        let path = PathBuf::from(string_param(params, "path")?);
        let mut library = Library::mount(&path)?;
        let declarations = reference_digests(params, "redistributableSha256")?;
        for digest in &declarations {
            if !library.declare_redistributable(digest) {
                return Err(invalid_params("redistributableSha256: missing or restricted document"));
            }
        }
        let stats = library.stats();
        let reply = json!({"mounted":true,"documents":stats.documents,"skipped":stats.skipped,"terms":stats.terms,
            "root":library.root().display().to_string(),"declaredRedistributable":declarations.len()});
        // Detached writers see only the current protected directory, never the index.
        *engine.analysis.standards_root.write().map_err(|_| EngineError::AnalysisWorker)? = Some(library.root().to_path_buf());
        engine.standards = Some(library);
        engine.standards_revision = revision;
        Ok(reply)
    })();
    function_result("engine::cmd_standards_mount", || {
        json!({"input":{"declarations":params.get("redistributableSha256").and_then(Value::as_array).map(Vec::len)},
        "output":result.as_ref().ok().map(|v|json!({"documents":v.get("documents"),"skipped":v.get("skipped")})),"error":result.as_ref().err().map(error_class)})
    });
    result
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

/// A request lists individual content identities. No wildcard, path or implicit selection.
pub(crate) fn reference_digests<'a>(params: &'a Value, key: &'static str) -> Result<Vec<&'a str>, EngineError> {
    let result = (|| {
        let mut ids = Vec::new();
        if let Some(value) = params.get(key) {
            let invalid = || invalid_params(format!("{key}: expected 1 to 5 different SHA-256 digests"));
            for item in value.as_array().filter(|v| (1..=5).contains(&v.len())).ok_or_else(invalid)? {
                let id = item.as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(invalid)?;
                if ids.iter().any(|other: &&str| other.eq_ignore_ascii_case(id)) {
                    return Err(invalid());
                }
                ids.push(id);
            }
        }
        Ok(ids)
    })();
    function_result(
        "engine::reference_digests",
        || json!({"input":{"present":params.get(key).is_some()},"output":{"count":result.as_ref().ok().map(Vec::len)},"error":result.as_ref().err().map(error_class)}),
    );
    result
}

pub(crate) fn cmd_standards_search(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let query = string_param(params, "query")?;
        if query.trim().is_empty() || query.len() > stkcraft_standards::MAX_QUERY_BYTES {
            return Err(invalid_params("query: expected nonempty text up to 4096 UTF-8 bytes"));
        }
        let limit = match params.get("limit") {
            Some(v) => v
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| (1..=100).contains(n))
                .ok_or_else(|| invalid_params("limit: expected an integer in 1..=100"))?,
            None => 8,
        };
        let library = standards_library(engine)?;
        let hits = library
            .search(query, limit)
            .into_iter()
            .map(|hit| {
                let citation = library.citation(&hit.relative_path, hit.page).ok_or_else(|| invalid_params("unavailable reference"))?;
                let mut value = citation_json(&citation);
                value["snippet"] = Value::String(hit.snippet);
                value["score"] = json!(hit.score);
                Ok(value)
            })
            .collect::<Result<Vec<Value>, EngineError>>()?;
        Ok(json!({"query":query,"count":hits.len(),"hits":hits}))
    })();
    function_result(
        "engine::cmd_standards_search",
        || json!({"input":{"query_bytes":params.get("query").and_then(Value::as_str).map(str::len)},"output":{"hits":result.as_ref().ok().and_then(|v|v.get("count"))},"error":result.as_ref().err().map(error_class)}),
    );
    result
}

pub(crate) fn cmd_standards_get(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let result = (|| {
        let library = standards_library(engine)?;
        let page = params
            .get("page")
            .map(|v| v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| invalid_params("page: expected an integer")))
            .transpose()?;
        let pin = params.get("sha256").map(|_| string_param(params, "sha256")).transpose()?;
        let document = if params.get("path").is_some() {
            library.document(string_param(params, "path")?)
        } else {
            pin.and_then(|id| library.document_by_sha256(id))
        }
        .ok_or_else(|| invalid_params("standards.get: expected an indexed path or SHA-256"))?;
        if pin.is_some_and(|hash| !document.metadata.sha256_hex().eq_ignore_ascii_case(hash)) {
            return Err(invalid_params("standards.get: document identity changed"));
        }
        document_json(document, page)
    })();
    function_result(
        "engine::cmd_standards_get",
        || json!({"input":{"pinned":params.get("sha256").is_some(),"page":params.get("page").and_then(Value::as_u64)},"output":{"source":result.as_ref().ok().and_then(|v|v.get("sha256"))},"error":result.as_ref().err().map(error_class)}),
    );
    result
}
