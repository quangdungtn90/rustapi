use std::sync::Arc;

use chrono::Utc;
use serde_json::Value;
use sqlx::SqlitePool;
use uuid::Uuid;

use crate::database::pool::begin_write_tx;
use crate::models::http::{
    AssertionOperator, AssertionResult, AssertionTarget, ExtractedVariableResult, ExtractorSource,
    HttpResponseOutput, PostResponseConfig, ResponseAssertion,
};
use crate::security::secret_store::{SecretStore, build_secret_ref, set_secret_async};

const MAX_VALUE_PREVIEW_CHARS: usize = 80;

#[derive(Debug, Clone)]
enum JsonPathToken {
    Prop(String),
    Index(isize),
    Wildcard,
    Recursive(String),
}

fn tokenize_json_path(expr: &str) -> Result<Vec<JsonPathToken>, String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() || trimmed == "$" {
        return Ok(Vec::new());
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = if chars[0] == '$' { 1 } else { 0 };
    let mut tokens = Vec::new();

    while i < chars.len() {
        match chars[i] {
            '.' => {
                if i + 1 < chars.len() && chars[i + 1] == '.' {
                    i += 2;
                    let start = i;
                    while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
                        i += 1;
                    }
                    let name: String = chars[start..i].iter().collect();
                    let name = name.trim().to_string();
                    if name.is_empty() {
                        return Err("Expected property name after '..'".to_string());
                    }
                    tokens.push(JsonPathToken::Recursive(name));
                } else {
                    i += 1;
                    if i < chars.len() && chars[i] == '*' {
                        tokens.push(JsonPathToken::Wildcard);
                        i += 1;
                    } else {
                        let start = i;
                        while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
                            i += 1;
                        }
                        let name: String = chars[start..i].iter().collect();
                        let name = name.trim().to_string();
                        if name.is_empty() {
                            return Err("Expected property name after '.'".to_string());
                        }
                        tokens.push(JsonPathToken::Prop(name));
                    }
                }
            }
            '[' => {
                let mut close = i + 1;
                while close < chars.len() && chars[close] != ']' {
                    close += 1;
                }
                if close >= chars.len() {
                    return Err("Unclosed '[' in JSONPath".to_string());
                }
                let inner: String = chars[i + 1..close].iter().collect();
                let inner = inner.trim();
                i = close + 1;

                if inner == "*" {
                    tokens.push(JsonPathToken::Wildcard);
                } else if (inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2)
                    || (inner.starts_with('\'') && inner.ends_with('\'') && inner.len() >= 2)
                {
                    tokens.push(JsonPathToken::Prop(inner[1..inner.len() - 1].to_string()));
                } else if let Ok(idx) = inner.parse::<isize>() {
                    tokens.push(JsonPathToken::Index(idx));
                } else {
                    return Err(format!("Invalid bracket token '[{inner}]'"));
                }
            }
            _ => {
                let start = i;
                while i < chars.len() && chars[i] != '.' && chars[i] != '[' {
                    i += 1;
                }
                let name: String = chars[start..i].iter().collect();
                let name = name.trim().to_string();
                if !name.is_empty() {
                    tokens.push(JsonPathToken::Prop(name));
                }
            }
        }
    }

    Ok(tokens)
}

fn collect_recursive<'a>(node: &'a Value, prop: &str, out: &mut Vec<&'a Value>) {
    match node {
        Value::Object(map) => {
            if let Some(v) = map.get(prop) {
                out.push(v);
            }
            for v in map.values() {
                collect_recursive(v, prop, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_recursive(item, prop, out);
            }
        }
        _ => {}
    }
}

pub fn evaluate_json_path(root: &Value, expr: &str) -> Result<Option<Value>, String> {
    let tokens = tokenize_json_path(expr)?;
    if tokens.is_empty() {
        return Ok(Some(root.clone()));
    }

    let mut current: Vec<&Value> = vec![root];
    let mut used_fanout = false;

    for token in tokens {
        let mut next: Vec<&Value> = Vec::new();
        for node in current {
            match &token {
                JsonPathToken::Prop(name) => {
                    if let Value::Object(map) = node
                        && let Some(v) = map.get(name)
                    {
                        next.push(v);
                    }
                }
                JsonPathToken::Index(idx) => {
                    if let Value::Array(arr) = node {
                        let resolved = if *idx < 0 {
                            arr.len().checked_sub(idx.unsigned_abs())
                        } else {
                            Some(*idx as usize)
                        };
                        if let Some(pos) = resolved
                            && let Some(v) = arr.get(pos)
                        {
                            next.push(v);
                        }
                    }
                }
                JsonPathToken::Wildcard => {
                    used_fanout = true;
                    match node {
                        Value::Array(arr) => next.extend(arr.iter()),
                        Value::Object(map) => next.extend(map.values()),
                        _ => {}
                    }
                }
                JsonPathToken::Recursive(name) => {
                    used_fanout = true;
                    collect_recursive(node, name, &mut next);
                }
            }
        }
        current = next;
        if current.is_empty() {
            return Ok(None);
        }
    }

    if used_fanout {
        Ok(Some(Value::Array(
            current.into_iter().cloned().collect(),
        )))
    } else {
        Ok(current.first().map(|v| (*v).clone()))
    }
}

fn json_value_to_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => serde_json::to_string(other).unwrap_or_default(),
    }
}

fn truncate_preview(val: &str) -> String {
    if val.chars().count() <= MAX_VALUE_PREVIEW_CHARS {
        val.to_string()
    } else {
        let prefix: String = val.chars().take(MAX_VALUE_PREVIEW_CHARS).collect();
        format!("{prefix}…")
    }
}

async fn upsert_active_env_variable(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    env_id: &str,
    var_name: &str,
    value: &str,
    force_secret: bool,
) -> Result<bool, String> {
    let existing: Option<(String, i64, Option<String>)> = sqlx::query_as(
        "SELECT id, is_secret, secret_ref FROM environment_variables WHERE environment_id = ? AND key = ?",
    )
    .bind(env_id)
    .bind(var_name)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("DB lookup failed: {e}"))?;

    let is_secret = force_secret || existing.as_ref().is_some_and(|(_, sec, _)| *sec != 0);
    let now = Utc::now().to_rfc3339();
    let var_id = existing
        .as_ref()
        .map(|(id, _, _)| id.clone())
        .unwrap_or_else(|| Uuid::now_v7().to_string());

    let secret_ref = if is_secret {
        let sref = existing
            .as_ref()
            .and_then(|(_, _, sr)| sr.clone())
            .unwrap_or_else(|| build_secret_ref(env_id, &var_id));
        set_secret_async(secrets.clone(), sref.clone(), value.to_string())
            .await
            .map_err(|e| format!("OS Secret Vault write failed: {e}"))?;
        Some(sref)
    } else {
        None
    };

    let stored_value = if is_secret { "" } else { value };
    let is_secret_int: i64 = if is_secret { 1 } else { 0 };
    let mut tx = begin_write_tx(pool)
        .await
        .map_err(|e| format!("DB tx begin failed: {e}"))?;

    if existing.is_some() {
        sqlx::query(
            "UPDATE environment_variables
             SET value = ?, is_secret = ?, secret_ref = ?, enabled = 1, updated_at = ?
             WHERE id = ?",
        )
        .bind(stored_value)
        .bind(is_secret_int)
        .bind(&secret_ref)
        .bind(&now)
        .bind(&var_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("DB update failed: {e}"))?;
    } else {
        sqlx::query(
            "INSERT INTO environment_variables (id, environment_id, key, value, is_secret, secret_ref, enabled, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, 1, ?, ?)",
        )
        .bind(&var_id)
        .bind(env_id)
        .bind(var_name)
        .bind(stored_value)
        .bind(is_secret_int)
        .bind(&secret_ref)
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("DB insert failed: {e}"))?;
    }

    sqlx::query("UPDATE environments SET updated_at = ? WHERE id = ?")
        .bind(&now)
        .bind(env_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| format!("Env timestamp update failed: {e}"))?;

    tx.commit()
        .await
        .map_err(|e| format!("DB commit failed: {e}"))?;

    Ok(is_secret)
}

fn evaluate_assertion(
    assertion: &ResponseAssertion,
    response: &HttpResponseOutput,
    parsed_json: Option<&Value>,
) -> AssertionResult {
    let actual: Option<String> = match assertion.target {
        AssertionTarget::Status => Some(response.status_code.to_string()),
        AssertionTarget::LatencyMs => Some(response.total_ms.to_string()),
        AssertionTarget::Body => Some(response.body.clone()),
        AssertionTarget::Header => {
            let key_lower = assertion.expression.trim().to_ascii_lowercase();
            response
                .headers
                .iter()
                .find(|h| h.key.to_ascii_lowercase() == key_lower)
                .map(|h| h.value.clone())
        }
        AssertionTarget::JsonPath => {
            let Some(root) = parsed_json else {
                return AssertionResult {
                    assertion_id: assertion.id.clone(),
                    passed: false,
                    target: assertion.target,
                    expression: assertion.expression.clone(),
                    operator: assertion.operator,
                    expected: assertion.expected.clone(),
                    actual: None,
                    message: "Response body is not valid JSON".to_string(),
                };
            };
            match evaluate_json_path(root, &assertion.expression) {
                Ok(Some(v)) => Some(json_value_to_string(&v)),
                Ok(None) => None,
                Err(err) => {
                    return AssertionResult {
                        assertion_id: assertion.id.clone(),
                        passed: false,
                        target: assertion.target,
                        expression: assertion.expression.clone(),
                        operator: assertion.operator,
                        expected: assertion.expected.clone(),
                        actual: None,
                        message: format!("Invalid JSONPath: {err}"),
                    };
                }
            }
        }
    };

    let (passed, message) = match assertion.operator {
        AssertionOperator::Exists => {
            let ok = actual.is_some();
            (
                ok,
                if ok {
                    "Value exists".to_string()
                } else {
                    "Value not found".to_string()
                },
            )
        }
        AssertionOperator::Eq => {
            let ok = actual.as_deref() == Some(assertion.expected.as_str());
            (
                ok,
                if ok {
                    format!("Equals '{}'", assertion.expected)
                } else {
                    format!(
                        "Expected '{}', got {}",
                        assertion.expected,
                        actual
                            .as_deref()
                            .map(|a| format!("'{}'", truncate_preview(a)))
                            .unwrap_or_else(|| "<missing>".to_string())
                    )
                },
            )
        }
        AssertionOperator::Neq => {
            let ok = actual.as_deref() != Some(assertion.expected.as_str());
            (
                ok,
                if ok {
                    format!("Not equal to '{}'", assertion.expected)
                } else {
                    format!("Unexpectedly equal to '{}'", assertion.expected)
                },
            )
        }
        AssertionOperator::Contains => {
            let ok = actual
                .as_deref()
                .is_some_and(|a| a.contains(&assertion.expected));
            (
                ok,
                if ok {
                    format!("Contains '{}'", assertion.expected)
                } else {
                    format!("Does not contain '{}'", assertion.expected)
                },
            )
        }
        AssertionOperator::NotContains => {
            let ok = actual
                .as_deref()
                .is_none_or(|a| !a.contains(&assertion.expected));
            (
                ok,
                if ok {
                    format!("Does not contain '{}'", assertion.expected)
                } else {
                    format!("Unexpectedly contains '{}'", assertion.expected)
                },
            )
        }
        AssertionOperator::Lt
        | AssertionOperator::Lte
        | AssertionOperator::Gt
        | AssertionOperator::Gte => {
            let actual_num = actual.as_deref().and_then(|s| s.trim().parse::<f64>().ok());
            let expected_num = assertion.expected.trim().parse::<f64>().ok();
            match (actual_num, expected_num) {
                (Some(a), Some(e)) => {
                    let ok = match assertion.operator {
                        AssertionOperator::Lt => a < e,
                        AssertionOperator::Lte => a <= e,
                        AssertionOperator::Gt => a > e,
                        AssertionOperator::Gte => a >= e,
                        _ => false,
                    };
                    let sym = match assertion.operator {
                        AssertionOperator::Lt => "<",
                        AssertionOperator::Lte => "<=",
                        AssertionOperator::Gt => ">",
                        AssertionOperator::Gte => ">=",
                        _ => "?",
                    };
                    (
                        ok,
                        if ok {
                            format!("{a} {sym} {e}")
                        } else {
                            format!("Expected {a} {sym} {e}")
                        },
                    )
                }
                _ => (
                    false,
                    "Numeric comparison requires numeric actual and expected values".to_string(),
                ),
            }
        }
    };

    AssertionResult {
        assertion_id: assertion.id.clone(),
        passed,
        target: assertion.target,
        expression: assertion.expression.clone(),
        operator: assertion.operator,
        expected: assertion.expected.clone(),
        actual: actual.map(|a| truncate_preview(&a)),
        message,
    }
}

/// Executes all enabled declarative extractors (updating the Active Environment / OS Secret Vault)
/// and assertions against `response`.
pub async fn run_post_response(
    pool: &SqlitePool,
    secrets: &Arc<dyn SecretStore>,
    config: &PostResponseConfig,
    response: &HttpResponseOutput,
) -> (Vec<ExtractedVariableResult>, Vec<AssertionResult>) {
    let active_extractors: Vec<_> = config.extractors.iter().filter(|e| e.enabled).collect();
    let active_assertions: Vec<_> = config.assertions.iter().filter(|a| a.enabled).collect();

    if active_extractors.is_empty() && active_assertions.is_empty() {
        return (Vec::new(), Vec::new());
    }

    // Parse JSON once if any extractor or assertion needs it
    let needs_json = active_extractors
        .iter()
        .any(|e| e.source == ExtractorSource::JsonPath)
        || active_assertions
            .iter()
            .any(|a| a.target == AssertionTarget::JsonPath);

    let parsed_json: Option<Value> = if needs_json && !response.is_binary && !response.body.is_empty() {
        serde_json::from_str::<Value>(&response.body).ok()
    } else {
        None
    };

    // 1. Run Extractors
    let mut extracted_results = Vec::with_capacity(active_extractors.len());
    if !active_extractors.is_empty() {
        let active_env: Option<(String, String)> = sqlx::query_as(
            "SELECT id, name FROM environments WHERE is_active = 1 LIMIT 1",
        )
        .fetch_optional(pool)
        .await
        .ok()
        .flatten();

        for ext in active_extractors {
            let var_name = ext.target_variable.trim();
            if var_name.is_empty() {
                continue;
            }

            let extracted: Result<Option<String>, String> = match ext.source {
                ExtractorSource::JsonPath => match parsed_json.as_ref() {
                    Some(root) => evaluate_json_path(root, &ext.expression)
                        .map(|opt| opt.map(|v| json_value_to_string(&v))),
                    None => Err("Response body is not valid JSON".to_string()),
                },
                ExtractorSource::Header => {
                    let key_lower = ext.expression.trim().to_ascii_lowercase();
                    Ok(response
                        .headers
                        .iter()
                        .find(|h| h.key.to_ascii_lowercase() == key_lower)
                        .map(|h| h.value.clone()))
                }
                ExtractorSource::Cookie => {
                    let name = ext.expression.trim();
                    Ok(response
                        .cookies
                        .iter()
                        .find(|c| c.name == name)
                        .map(|c| c.value.clone()))
                }
            };

            match extracted {
                Ok(Some(val)) => {
                    if let Some((ref env_id, ref env_name)) = active_env {
                        match upsert_active_env_variable(
                            pool,
                            secrets,
                            env_id,
                            var_name,
                            &val,
                            ext.is_secret,
                        )
                        .await
                        {
                            Ok(effective_secret) => {
                                extracted_results.push(ExtractedVariableResult {
                                    extractor_id: ext.id.clone(),
                                    variable_name: var_name.to_string(),
                                    source: ext.source,
                                    expression: ext.expression.clone(),
                                    is_secret: effective_secret,
                                    value_preview: if effective_secret {
                                        "[SECRET]".to_string()
                                    } else {
                                        truncate_preview(&val)
                                    },
                                    updated_env_name: Some(env_name.clone()),
                                    success: true,
                                    message: None,
                                });
                            }
                            Err(err) => {
                                extracted_results.push(ExtractedVariableResult {
                                    extractor_id: ext.id.clone(),
                                    variable_name: var_name.to_string(),
                                    source: ext.source,
                                    expression: ext.expression.clone(),
                                    is_secret: ext.is_secret,
                                    value_preview: String::new(),
                                    updated_env_name: Some(env_name.clone()),
                                    success: false,
                                    message: Some(err),
                                });
                            }
                        }
                    } else {
                        extracted_results.push(ExtractedVariableResult {
                            extractor_id: ext.id.clone(),
                            variable_name: var_name.to_string(),
                            source: ext.source,
                            expression: ext.expression.clone(),
                            is_secret: ext.is_secret,
                            value_preview: String::new(),
                            updated_env_name: None,
                            success: false,
                            message: Some(
                                "No active Environment selected — select an Environment to store extracted variables".to_string(),
                            ),
                        });
                    }
                }
                Ok(None) => {
                    extracted_results.push(ExtractedVariableResult {
                        extractor_id: ext.id.clone(),
                        variable_name: var_name.to_string(),
                        source: ext.source,
                        expression: ext.expression.clone(),
                        is_secret: ext.is_secret,
                        value_preview: String::new(),
                        updated_env_name: active_env.as_ref().map(|(_, n)| n.clone()),
                        success: false,
                        message: Some(format!("No value found for '{}'", ext.expression)),
                    });
                }
                Err(err) => {
                    extracted_results.push(ExtractedVariableResult {
                        extractor_id: ext.id.clone(),
                        variable_name: var_name.to_string(),
                        source: ext.source,
                        expression: ext.expression.clone(),
                        is_secret: ext.is_secret,
                        value_preview: String::new(),
                        updated_env_name: active_env.as_ref().map(|(_, n)| n.clone()),
                        success: false,
                        message: Some(err),
                    });
                }
            }
        }
    }

    // 2. Run Assertions
    let assertion_results: Vec<AssertionResult> = active_assertions
        .iter()
        .map(|a| evaluate_assertion(a, response, parsed_json.as_ref()))
        .collect();

    (extracted_results, assertion_results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::pool::init_in_memory_pool;
    use crate::models::http::{
        ResponseBodyKind, ResponseCookie, ResponseExtractor, ResponseHeader,
    };
    use crate::security::secret_store::MemorySecretStore;

    fn sample_response() -> HttpResponseOutput {
        HttpResponseOutput {
            execution_id: "exec-1".to_string(),
            status_code: 200,
            status_text: "OK".to_string(),
            http_version: "HTTP/1.1".to_string(),
            final_url: "https://api.example.com/login".to_string(),
            redirect_chain: vec![],
            headers: vec![ResponseHeader {
                key: "X-Request-Id".to_string(),
                value: "req-999".to_string(),
            }],
            cookies: vec![ResponseCookie {
                name: "csrf".to_string(),
                value: "tok-abc".to_string(),
                domain: None,
                path: None,
                expires: None,
                max_age: None,
                http_only: false,
                secure: true,
                same_site: None,
            }],
            body: r#"{"ok":true,"data":{"token":"eyJ.secret.jwt","items":[{"id":10},{"id":20}]}}"#
                .to_string(),
            binary_preview_data_url: None,
            body_kind: ResponseBodyKind::Json,
            content_type: Some("application/json".to_string()),
            suggested_filename: None,
            size_bytes: 72,
            preview_bytes: 72,
            is_truncated: false,
            is_binary: false,
            is_insecure_http: false,
            security_warning: None,
            ttfb_ms: 12,
            total_ms: 45,
        }
    }

    #[tokio::test]
    async fn extracts_variables_including_vault_secrets_and_evaluates_assertions() {
        let pool = init_in_memory_pool().await.expect("pool init");
        let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::default());

        let env = crate::database::repositories::environment_repo::create_environment(&pool, "Dev")
            .await
            .expect("create env");
        crate::database::repositories::environment_repo::set_active_environment(
            &pool,
            Some(&env.id),
        )
        .await
        .expect("activate env");

        let config = PostResponseConfig {
            extractors: vec![
                ResponseExtractor {
                    id: "ext-1".to_string(),
                    enabled: true,
                    source: ExtractorSource::JsonPath,
                    expression: "$.data.token".to_string(),
                    target_variable: "auth_token".to_string(),
                    is_secret: true,
                },
                ResponseExtractor {
                    id: "ext-2".to_string(),
                    enabled: true,
                    source: ExtractorSource::Header,
                    expression: "x-request-id".to_string(),
                    target_variable: "last_req_id".to_string(),
                    is_secret: false,
                },
                ResponseExtractor {
                    id: "ext-3".to_string(),
                    enabled: true,
                    source: ExtractorSource::Cookie,
                    expression: "csrf".to_string(),
                    target_variable: "csrf_tok".to_string(),
                    is_secret: false,
                },
            ],
            assertions: vec![
                ResponseAssertion {
                    id: "a-1".to_string(),
                    enabled: true,
                    target: AssertionTarget::Status,
                    expression: String::new(),
                    operator: AssertionOperator::Eq,
                    expected: "200".to_string(),
                },
                ResponseAssertion {
                    id: "a-2".to_string(),
                    enabled: true,
                    target: AssertionTarget::LatencyMs,
                    expression: String::new(),
                    operator: AssertionOperator::Lt,
                    expected: "100".to_string(),
                },
                ResponseAssertion {
                    id: "a-3".to_string(),
                    enabled: true,
                    target: AssertionTarget::JsonPath,
                    expression: "$.data.items[1].id".to_string(),
                    operator: AssertionOperator::Eq,
                    expected: "20".to_string(),
                },
            ],
        };

        let resp = sample_response();
        let (extracted, assertions) = run_post_response(&pool, &secrets, &config, &resp).await;

        assert_eq!(extracted.len(), 3);
        assert!(extracted.iter().all(|e| e.success));
        assert_eq!(extracted[0].value_preview, "[SECRET]");
        assert_eq!(extracted[1].value_preview, "req-999");
        assert_eq!(extracted[2].value_preview, "tok-abc");

        // Secret MUST be in SecretStore and NEVER plaintext in SQLite
        let (sqlite_val, secret_ref): (String, Option<String>) = sqlx::query_as(
            "SELECT value, secret_ref FROM environment_variables WHERE environment_id = ? AND key = 'auth_token'",
        )
        .bind(&env.id)
        .fetch_one(&pool)
        .await
        .expect("sqlite read");
        assert_eq!(sqlite_val, "");
        let sref = secret_ref.expect("secret_ref present");
        let vault_val =
            crate::security::secret_store::get_secret_async(secrets.clone(), sref)
                .await
                .expect("vault read");
        assert_eq!(vault_val.as_deref(), Some("eyJ.secret.jwt"));

        assert_eq!(assertions.len(), 3);
        assert!(assertions.iter().all(|a| a.passed));
    }
}
