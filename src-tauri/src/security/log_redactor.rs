/// Placeholder emitted in place of sensitive values in logs and redacted snapshots.
pub const REDACTED_VALUE: &str = "[REDACTED]";

/// HTTP headers that must never be logged in plaintext.
const SENSITIVE_HEADERS: &[&str] = &[
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-auth-token",
    "api-key",
];

/// Returns `true` when the header name is classified as sensitive (case-insensitive).
pub fn is_sensitive_header(name: &str) -> bool {
    let trimmed = name.trim();
    SENSITIVE_HEADERS
        .iter()
        .any(|sensitive| trimmed.eq_ignore_ascii_case(sensitive))
}

/// Returns `true` when the header name is classified as sensitive (case-insensitive),
/// checking both built-in credential headers and any caller-supplied custom auth header names.
pub fn is_sensitive_header_with_extra(name: &str, extra_sensitive: &[String]) -> bool {
    is_sensitive_header(name)
        || extra_sensitive
            .iter()
            .any(|custom| name.trim().eq_ignore_ascii_case(custom.trim()))
}

/// Returns `[REDACTED]` for sensitive headers, or the original value otherwise.
pub fn redact_header_value<'a>(name: &str, value: &'a str) -> &'a str {
    if is_sensitive_header(name) {
        REDACTED_VALUE
    } else {
        value
    }
}

/// Produces a redacted copy of `(name, value)` header pairs safe for structured logging.
pub fn redact_headers<'a, I>(headers: I) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    redact_headers_with_extra(headers, &[])
}

/// Produces a redacted copy of `(name, value)` header pairs using both built-in and custom auth headers.
pub fn redact_headers_with_extra<'a, I>(
    headers: I,
    extra_sensitive: &[String],
) -> Vec<(String, String)>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    headers
        .into_iter()
        .map(|(k, v)| {
            let val = if is_sensitive_header_with_extra(k, extra_sensitive) {
                REDACTED_VALUE
            } else {
                v
            };
            (k.to_string(), val.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_sensitive_headers_case_insensitively() {
        assert!(is_sensitive_header("Authorization"));
        assert!(is_sensitive_header("AUTHORIZATION"));
        assert!(is_sensitive_header("  X-Api-Key "));
        assert!(is_sensitive_header("Cookie"));
        assert!(is_sensitive_header("Set-Cookie"));
        assert!(is_sensitive_header("Proxy-Authorization"));
        assert!(!is_sensitive_header("Content-Type"));
        assert!(!is_sensitive_header("Accept"));
    }

    #[test]
    fn redacts_only_sensitive_values() {
        let input = [
            ("Authorization", "Bearer super-secret-token"),
            ("Content-Type", "application/json"),
            ("X-API-Key", "sk-12345"),
            ("User-Agent", "RustAPI/0.1"),
        ];

        let redacted = redact_headers(input);
        assert_eq!(
            redacted,
            vec![
                ("Authorization".to_string(), REDACTED_VALUE.to_string()),
                ("Content-Type".to_string(), "application/json".to_string()),
                ("X-API-Key".to_string(), REDACTED_VALUE.to_string()),
                ("User-Agent".to_string(), "RustAPI/0.1".to_string()),
            ]
        );
    }
}
