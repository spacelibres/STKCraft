//! Opt-in AI status and question commands.

use crate::*;

pub(crate) fn ai_key_available(engine: &Engine) -> bool {
    engine.ai_api_key.as_ref().is_some_and(|value| !value.trim().is_empty())
        || std::env::var(&engine.ai_config.api_key_env).map(|value| !value.trim().is_empty()).unwrap_or(false)
}

pub(crate) fn ai_citations_json(context: Option<&RagContext>) -> Vec<Value> {
    context.map(|context| context.citations().into_iter().map(citation_json).collect::<Vec<_>>()).unwrap_or_default()
}

pub(crate) fn cmd_ai_status(engine: &mut Engine, _params: &Value) -> Result<Value, EngineError> {
    let config = &engine.ai_config;
    Ok(json!({
        "enabled": config.enabled,
        "provider": engine.ai_provider.as_str(),
        "model": config.model,
        "endpoint": config.endpoint,
        "keyAvailable": ai_key_available(engine),
        "standardsMounted": engine.standards.is_some(),
        "sendStandardsText": config.send_standards_text,
        "sendScenarioContext": config.send_scenario_context,
        "consentRequired": true,
    }))
}

/// Remote retrieval is by explicitly declared content identity, never by
/// whichever file happened to rank first. All requested identities must match.
fn approved_context(engine: &Engine, question: &str, digests: &[&str]) -> Result<RagContext, EngineError> {
    let result = (|| {
        if !engine.ai_config.send_standards_text {
            return Err(AiError::ConsentRequired("standards text is disabled by the application").into());
        }
        let library = standards_library(engine)?;
        let mut context = RagContext::default();
        for digest in digests {
            let doc = library.document_by_sha256(digest).ok_or_else(|| invalid_params("standardsSha256: document not in current library"))?;
            if !doc.metadata.license.is_redistributable() {
                return Err(AiError::ConsentRequired("document is not approved for redistribution").into());
            }
            let hit = library.search_document(digest, question).ok_or_else(|| invalid_params("standardsSha256: no match for this question"))?;
            let citation = doc.citation(hit.page).ok_or_else(|| invalid_params("reference page unavailable"))?;
            // Even an authorized excerpt may not convey a whole short file.
            if doc.text().split_whitespace().eq(hit.snippet.split_whitespace()) {
                return Err(invalid_params("standardsSha256: excerpt would include the entire document"));
            }
            context.hits.push(stkcraft_ai_api::RagHit { citation, snippet: hit.snippet });
        }
        Ok(context)
    })();
    stkcraft_trace::function_result("engine::approved_context", || {
        json!({
            "input":{"requested":digests.len(),"question_bytes":question.len()},"output":{"hits":result.as_ref().ok().map(|c|c.hits.len())},
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}

pub(crate) fn cmd_ai_ask(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let consent = params.get("consent") == Some(&Value::Bool(true));
    let result = (|| {
        let question = string_param(params, "question")?.trim();
        if question.is_empty() || question.len() > stkcraft_standards::MAX_QUERY_BYTES {
            return Err(invalid_params("question: expected non-empty text up to 4096 UTF-8 bytes"));
        }
        if !consent {
            return Err(invalid_params("consent: explicit consent=true is required before asking the AI"));
        }
        let config = &engine.ai_config;
        if !config.enabled {
            return Err(AiError::Disabled.into());
        }
        let scope = reference_digests(params, "standardsSha256")?;
        let (reply, citations, sent) = match engine.ai_provider {
            AiProvider::Mock => {
                if !scope.is_empty() {
                    return Err(invalid_params("standardsSha256 requires the HTTP provider"));
                }
                // This provider is local. Do not grant permission to send anything.
                let context = engine.standards.as_ref().map(|lib| build_rag_context(lib, question, 5)).transpose()?;
                let citations = ai_citations_json(context.as_ref());
                let text = if engine.standards.is_none() {
                    "未挂载资料库；没有可引用的依据。".to_string()
                } else if citations.is_empty() {
                    "资料库中没有找到依据。".to_string()
                } else {
                    format!("本地 mock AI（未联网）：根据资料库检索到 {} 条相关记录。", citations.len())
                };
                let messages = prepare_messages(config, question, None, None)?;
                (MockProvider { reply: text }.chat(&messages)?, citations, 0)
            }
            AiProvider::Http => {
                let key = resolve_api_key(config, None).or_else(|error| engine.ai_api_key.clone().ok_or(error))?;
                let factory = engine.ai_http_factory.ok_or_else(|| AiError::Provider("HTTP service not installed by the application".into()))?;
                let context = if scope.is_empty() { None } else { Some(approved_context(engine, question, &scope)?) };
                let messages = prepare_messages(config, question, context.as_ref(), None)?;
                let provider = factory(config, key, Duration::from_secs(30))?;
                let text = provider.chat(&messages)?;
                let citations = ai_citations_json(context.as_ref());
                (text, citations, scope.len())
            }
        };
        // The reply remains text, including replies that look like command requests.
        Ok(json!({"question":question,"text":reply,"citations":citations,"standardsSent":sent,
            "provider":engine.ai_provider.as_str(),"model":config.model,"enabled":true,"mock":matches!(engine.ai_provider,AiProvider::Mock)}))
    })();
    stkcraft_trace::function_result("engine::cmd_ai_ask", || {
        json!({
            "input":{"provider":engine.ai_provider.as_str(),"enabled":engine.ai_config.enabled,"consent":consent,
                "question_bytes":params.get("question").and_then(Value::as_str).map(str::len)},
            "output":result.as_ref().ok().map(|v|json!({"sent":v.get("standardsSent"),"citations":v.get("citations").and_then(Value::as_array).map(Vec::len)})),
            "error":result.as_ref().err().map(error_class)
        })
    });
    result
}
