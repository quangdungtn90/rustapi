use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::{Instant, sleep};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::database::repositories::collection_repo;
use crate::error::{AppError, AppResult};
use crate::models::collection::SavedRequest;
use crate::models::http::HttpRequestInput;
use crate::services::request_executor;
use crate::state::AppState;

const MAX_ITERATIONS: u32 = 100;
const MAX_DELAY_MS: u64 = 60_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunCollectionInput {
    #[serde(default)]
    pub run_id: Option<String>,
    pub collection_id: String,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default = "default_iterations")]
    pub iterations: u32,
    #[serde(default)]
    pub delay_ms: u64,
    #[serde(default)]
    pub stop_on_failure: bool,
}

fn default_iterations() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerStepResult {
    pub iteration: u32,
    pub index: usize,
    pub total_steps: usize,
    pub request_id: String,
    pub request_name: String,
    pub method: String,
    pub url: String,
    pub status_code: Option<u16>,
    pub duration_ms: u64,
    pub assertions_passed: usize,
    pub assertions_total: usize,
    pub extracted_count: usize,
    pub passed: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RunnerProgressEvent {
    Started {
        run_id: String,
        total_steps: usize,
        iterations: u32,
    },
    StepCompleted {
        run_id: String,
        step: RunnerStepResult,
    },
    Completed {
        run_id: String,
        summary: RunnerSummary,
    },
    Cancelled {
        run_id: String,
        completed_steps: usize,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerSummary {
    pub run_id: String,
    pub total_steps: usize,
    pub passed_steps: usize,
    pub failed_steps: usize,
    pub total_assertions: usize,
    pub passed_assertions: usize,
    pub total_ms: u64,
    pub cancelled: bool,
    pub steps: Vec<RunnerStepResult>,
}

pub type RunnerProgressSink = Arc<dyn Fn(RunnerProgressEvent) + Send + Sync>;

fn collect_ordered_requests(
    all_requests: Vec<SavedRequest>,
    folder_children: &HashMap<Option<String>, Vec<String>>,
    root_folder_id: Option<&str>,
) -> Vec<SavedRequest> {
    // Collect allowed folder IDs in DFS tree order
    let mut ordered_folders: Vec<Option<String>> = Vec::new();
    let mut allowed_folders: HashSet<Option<String>> = HashSet::new();

    if let Some(fid) = root_folder_id {
        let mut stack = vec![fid.to_string()];
        while let Some(curr) = stack.pop() {
            allowed_folders.insert(Some(curr.clone()));
            ordered_folders.push(Some(curr.clone()));
            if let Some(kids) = folder_children.get(&Some(curr)) {
                for k in kids.iter().rev() {
                    stack.push(k.clone());
                }
            }
        }
    } else {
        ordered_folders.push(None);
        allowed_folders.insert(None);
        if let Some(top_kids) = folder_children.get(&None) {
            let mut stack: Vec<String> = top_kids.iter().rev().cloned().collect();
            while let Some(curr) = stack.pop() {
                allowed_folders.insert(Some(curr.clone()));
                ordered_folders.push(Some(curr.clone()));
                if let Some(kids) = folder_children.get(&Some(curr)) {
                    for k in kids.iter().rev() {
                        stack.push(k.clone());
                    }
                }
            }
        }
    }

    let mut by_folder: HashMap<Option<String>, Vec<SavedRequest>> = HashMap::new();
    for req in all_requests {
        if allowed_folders.contains(&req.folder_id) {
            by_folder.entry(req.folder_id.clone()).or_default().push(req);
        }
    }

    let mut out = Vec::new();
    for fid in ordered_folders {
        if let Some(mut list) = by_folder.remove(&fid) {
            out.append(&mut list);
        }
    }
    out
}

struct RunnerGuard {
    state: AppState,
    run_id: String,
}

impl Drop for RunnerGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.state.runner_tokens.lock() {
            map.remove(&self.run_id);
        }
    }
}

pub fn cancel_run(state: &AppState, run_id: &str) -> bool {
    if let Ok(map) = state.runner_tokens.lock()
        && let Some(token) = map.get(run_id)
    {
        token.cancel();
        return true;
    }
    false
}

pub async fn run_collection_batch(
    state: &AppState,
    input: RunCollectionInput,
    progress_sink: Option<RunnerProgressSink>,
) -> AppResult<RunnerSummary> {
    let iterations = input.iterations.clamp(1, MAX_ITERATIONS);
    let delay_ms = input.delay_ms.min(MAX_DELAY_MS);
    let run_id = input
        .run_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::now_v7().to_string());

    let db = state.db_pool().await;
    let (_, all_folders, _) = collection_repo::list_tree_rows(&db).await?;
    let all_requests = collection_repo::list_requests_in_collection(&db, &input.collection_id).await?;

    let mut folder_children: HashMap<Option<String>, Vec<String>> = HashMap::new();
    for f in all_folders {
        if f.collection_id == input.collection_id {
            folder_children
                .entry(f.parent_folder_id.clone())
                .or_default()
                .push(f.id);
        }
    }

    let ordered = collect_ordered_requests(
        all_requests,
        &folder_children,
        input.folder_id.as_deref(),
    );

    if ordered.is_empty() {
        return Err(AppError::Validation(
            "No saved requests found in the selected Collection or Folder".to_string(),
        ));
    }

    let total_steps = ordered.len() * (iterations as usize);
    let cancel_token = CancellationToken::new();
    {
        let mut map = state
            .runner_tokens
            .lock()
            .map_err(|_| AppError::Internal("Runner state lock poisoned".to_string()))?;
        map.insert(run_id.clone(), cancel_token.clone());
    }
    let _guard = RunnerGuard {
        state: state.clone(),
        run_id: run_id.clone(),
    };

    if let Some(sink) = &progress_sink {
        (sink)(RunnerProgressEvent::Started {
            run_id: run_id.clone(),
            total_steps,
            iterations,
        });
    }

    let started = Instant::now();
    let mut steps = Vec::with_capacity(total_steps);
    let mut passed_steps = 0usize;
    let mut failed_steps = 0usize;
    let mut total_assertions = 0usize;
    let mut passed_assertions = 0usize;
    let mut cancelled = false;
    let mut step_index = 0usize;

    'outer: for iter in 1..=iterations {
        for req in &ordered {
            if cancel_token.is_cancelled() {
                cancelled = true;
                break 'outer;
            }

            step_index += 1;
            let exec_id = Uuid::now_v7().to_string();
            let req_input = HttpRequestInput {
                execution_id: Some(exec_id.clone()),
                request_id: Some(req.id.clone()),
                method: req.method,
                url: req.url.clone(),
                query_params: req.query_params.clone(),
                headers: req.headers.clone(),
                auth: req.auth.clone(),
                body: req.body.clone(),
                settings: req.settings.clone(),
                post_response: req.post_response.clone(),
            };

            let step_start = Instant::now();
            let step_result = tokio::select! {
                biased;
                () = cancel_token.cancelled() => {
                    state.http.cancel(&exec_id);
                    cancelled = true;
                    break 'outer;
                }
                res = request_executor::execute_and_record(state, req_input) => res,
            };

            let step = match step_result {
                Ok(out) => {
                    let a_total = out.assertion_results.len();
                    let a_passed = out.assertion_results.iter().filter(|a| a.passed).count();
                    let ext_ok = out.extracted_variables.iter().filter(|e| e.success).count();
                    let step_ok = if a_total > 0 {
                        a_passed == a_total
                    } else {
                        out.response.status_code < 400
                    };
                    total_assertions += a_total;
                    passed_assertions += a_passed;
                    if step_ok {
                        passed_steps += 1;
                    } else {
                        failed_steps += 1;
                    }

                    RunnerStepResult {
                        iteration: iter,
                        index: step_index,
                        total_steps,
                        request_id: req.id.clone(),
                        request_name: req.name.clone(),
                        method: req.method.as_str().to_string(),
                        url: out.response.final_url,
                        status_code: Some(out.response.status_code),
                        duration_ms: out.response.total_ms,
                        assertions_passed: a_passed,
                        assertions_total: a_total,
                        extracted_count: ext_ok,
                        passed: step_ok,
                        error: None,
                    }
                }
                Err(err) => {
                    failed_steps += 1;
                    RunnerStepResult {
                        iteration: iter,
                        index: step_index,
                        total_steps,
                        request_id: req.id.clone(),
                        request_name: req.name.clone(),
                        method: req.method.as_str().to_string(),
                        url: req.url.clone(),
                        status_code: None,
                        duration_ms: step_start.elapsed().as_millis() as u64,
                        assertions_passed: 0,
                        assertions_total: req.post_response.assertions.iter().filter(|a| a.enabled).count(),
                        extracted_count: 0,
                        passed: false,
                        error: Some(err.to_string()),
                    }
                }
            };

            let failed_now = !step.passed;
            if let Some(sink) = &progress_sink {
                (sink)(RunnerProgressEvent::StepCompleted {
                    run_id: run_id.clone(),
                    step: step.clone(),
                });
            }
            steps.push(step);

            if failed_now && input.stop_on_failure {
                break 'outer;
            }

            if delay_ms > 0 && step_index < total_steps {
                tokio::select! {
                    biased;
                    () = cancel_token.cancelled() => {
                        cancelled = true;
                        break 'outer;
                    }
                    () = sleep(Duration::from_millis(delay_ms)) => {}
                }
            }
        }
    }

    let summary = RunnerSummary {
        run_id: run_id.clone(),
        total_steps,
        passed_steps,
        failed_steps,
        total_assertions,
        passed_assertions,
        total_ms: started.elapsed().as_millis() as u64,
        cancelled,
        steps,
    };

    if let Some(sink) = &progress_sink {
        if cancelled {
            (sink)(RunnerProgressEvent::Cancelled {
                run_id,
                completed_steps: summary.steps.len(),
            });
        } else {
            (sink)(RunnerProgressEvent::Completed {
                run_id,
                summary: summary.clone(),
            });
        }
    }

    Ok(summary)
}
