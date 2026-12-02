use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentSummary {
    pub id: String,
    pub name: String,
    pub is_active: bool,
    pub variable_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// DTO sent to the Frontend for each environment variable.
/// When `is_secret == true`, `value` is ALWAYS empty (`""`); `has_secret` indicates
/// whether a value is stored in Windows Credential Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentVariableDto {
    pub id: String,
    pub environment_id: String,
    pub key: String,
    pub value: String,
    pub is_secret: bool,
    pub has_secret: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDetail {
    pub id: String,
    pub name: String,
    pub is_active: bool,
    pub variables: Vec<EnvironmentVariableDto>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateEnvironmentInput {
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameEnvironmentInput {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertVariableInput {
    #[serde(default)]
    pub id: Option<String>,
    pub key: String,
    /// When `is_secret == true` and `value == None`, the existing credential in Windows
    /// Credential Manager is preserved untouched.
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub is_secret: bool,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveEnvironmentVariablesInput {
    pub environment_id: String,
    pub variables: Vec<UpsertVariableInput>,
}

/// Internal runtime representation of an enabled variable resolved for request execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedEnvVar {
    pub key: String,
    pub value: String,
    pub is_secret: bool,
}

fn default_true() -> bool {
    true
}
