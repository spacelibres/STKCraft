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

pub(crate) fn cmd_ai_ask(engine: &mut Engine, params: &Value) -> Result<Value, EngineError> {
    let question = string_param(params, "question")?.trim().to_string();
    if question.is_empty() {
        return Err(invalid_params("question: expected a non-empty string"));
    }
    let consent = params.get("consent").and_then(Value::as_bool).unwrap_or(false);
    if !consent {
        return Err(invalid_params("consent: explicit consent=true is required before asking the AI"));
    }
    if !engine.ai_config.enabled {
        return Err(EngineError::Ai(AiError::Disabled));
    }

    let mut config = engine.ai_config.clone();
    let rag = match engine.standards.as_ref() {
        Some(library) => Some(build_rag_context(library, &question, 5)?),
        None => None,
    };
    let citations = ai_citations_json(rag.as_ref());
    if rag.as_ref().is_some_and(|context| !context.hits.is_empty()) {
        config.send_standards_text = true;
    }
    let messages = prepare_messages(&config, &question, rag.as_ref(), None)?;

    match engine.ai_provider {
        AiProvider::Mock => {
            let text = if engine.standards.is_none() {
                "未挂载资料库；没有可引用的依据。".to_string()
            } else if citations.is_empty() {
                "资料库中没有找到依据。".to_string()
            } else {
                format!("本地 mock AI（未联网）：根据资料库检索到 {} 条相关记录。", citations.len())
            };
            let provider = MockProvider { reply: text };
            let reply = provider.chat(&messages)?;
            Ok(json!({
                "question": question,
                "text": reply,
                "citations": citations,
                "provider": "mock",
                "model": config.model,
                "enabled": true,
                "mock": true,
            }))
        }
        AiProvider::Http => {
            let key = match resolve_api_key(&config, None) {
                Ok(key) => key,
                Err(error) => engine.ai_api_key.clone().ok_or(EngineError::Ai(error))?,
            };
            let factory = engine.ai_http_factory.ok_or_else(|| AiError::Provider("HTTP service not installed by the application".into()))?;
            let provider = factory(&config, key, Duration::from_secs(30))?;
            let reply = provider.chat(&messages)?;
            Ok(json!({
                "question": question,
                "text": reply,
                "citations": citations,
                "provider": "http",
                "model": config.model,
                "enabled": true,
                "mock": false,
            }))
        }
    }
}
