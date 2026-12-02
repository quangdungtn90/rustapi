use std::net::IpAddr;

use url::Url;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone)]
pub struct ValidatedUrl {
    pub url: Url,
    pub is_insecure_http: bool,
    pub security_warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ValidatedWsUrl {
    pub url: Url,
    pub is_insecure_ws: bool,
    pub security_warning: Option<String>,
}

/// Validates that a URL uses `http` or `https`, has a valid host, and classifies plaintext HTTP risks.
pub fn validate_http_url(raw: &str) -> AppResult<ValidatedUrl> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Request URL cannot be empty".to_string()));
    }

    let parsed = Url::parse(trimmed)
        .map_err(|e| AppError::Validation(format!("Invalid URL '{trimmed}': {e}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::Validation(format!(
                "Unsupported URL scheme '{other}'. Only http:// and https:// are allowed"
            )));
        }
    }

    if parsed.host_str().is_none() {
        return Err(AppError::Validation(format!(
            "URL '{trimmed}' is missing a valid host"
        )));
    }

    let is_insecure_http = parsed.scheme() == "http" && !is_loopback_host(&parsed);
    let security_warning = if is_insecure_http {
        Some(
            "Unencrypted HTTP request to a remote host — traffic and credentials may be exposed in transit."
                .to_string(),
        )
    } else {
        None
    };

    Ok(ValidatedUrl {
        url: parsed,
        is_insecure_http,
        security_warning,
    })
}

/// Validates that a WebSocket URL uses `ws://` or `wss://`, has a valid host,
/// and warns on unencrypted remote `ws://` connections.
pub fn validate_ws_url(raw: &str) -> AppResult<ValidatedWsUrl> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "WebSocket URL cannot be empty".to_string(),
        ));
    }

    let parsed = Url::parse(trimmed)
        .map_err(|e| AppError::Validation(format!("Invalid WebSocket URL '{trimmed}': {e}")))?;

    match parsed.scheme() {
        "ws" | "wss" => {}
        other => {
            return Err(AppError::Validation(format!(
                "Unsupported WebSocket scheme '{other}'. Only ws:// and wss:// are allowed"
            )));
        }
    }

    if parsed.host_str().is_none() {
        return Err(AppError::Validation(format!(
            "WebSocket URL '{trimmed}' is missing a valid host"
        )));
    }

    let is_insecure_ws = parsed.scheme() == "ws" && !is_loopback_host(&parsed);
    let security_warning = if is_insecure_ws {
        Some(
            "Unencrypted ws:// connection to a remote host — messages and handshake credentials may be exposed in transit."
                .to_string(),
        )
    } else {
        None
    };

    Ok(ValidatedWsUrl {
        url: parsed,
        is_insecure_ws,
        security_warning,
    })
}

/// Returns `true` if the URL targets localhost / loopback (`localhost`, `*.localhost`, `127.0.0.1`, `::1`).
pub fn is_loopback_host(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") {
        return true;
    }

    let stripped = lower.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = stripped.parse::<IpAddr>() {
        return ip.is_loopback();
    }

    false
}

/// Strict same-origin check comparing `(scheme, host, effective_port)`.
pub fn is_same_origin(a: &Url, b: &Url) -> bool {
    a.scheme().eq_ignore_ascii_case(b.scheme())
        && a.host_str()
            .zip(b.host_str())
            .is_some_and(|(ha, hb)| ha.eq_ignore_ascii_case(hb))
        && a.port_or_known_default() == b.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_https_without_warning() {
        let validated = validate_http_url("https://api.example.com/v1/users").expect("valid https");
        assert!(!validated.is_insecure_http);
        assert!(validated.security_warning.is_none());
    }

    #[test]
    fn flags_remote_http_as_insecure_but_allows_loopback() {
        let remote = validate_http_url("http://api.example.com/v1/users").expect("valid http");
        assert!(remote.is_insecure_http);
        assert!(remote.security_warning.is_some());

        for local in [
            "http://localhost:8080/health",
            "http://127.0.0.1:3000/api",
            "http://[::1]:4000/test",
            "http://app.localhost:5173/",
        ] {
            let v = validate_http_url(local).expect("valid local http");
            assert!(!v.is_insecure_http, "expected loopback for {local}");
            assert!(v.security_warning.is_none());
        }
    }

    #[test]
    fn rejects_non_http_schemes_and_empty_urls() {
        assert_eq!(validate_http_url("").unwrap_err().code(), "VALIDATION_ERROR");
        assert_eq!(
            validate_http_url("file:///C:/Windows/win.ini").unwrap_err().code(),
            "VALIDATION_ERROR"
        );
        assert_eq!(
            validate_http_url("javascript:alert(1)").unwrap_err().code(),
            "VALIDATION_ERROR"
        );
    }

    #[test]
    fn compares_origins_including_scheme_host_and_port() {
        let a = Url::parse("https://example.com:443/a").unwrap();
        let b = Url::parse("https://EXAMPLE.COM/b").unwrap();
        let c = Url::parse("http://example.com/b").unwrap();
        let d = Url::parse("https://example.com:8443/b").unwrap();
        let e = Url::parse("https://sub.example.com/b").unwrap();

        assert!(is_same_origin(&a, &b));
        assert!(!is_same_origin(&a, &c));
        assert!(!is_same_origin(&a, &d));
        assert!(!is_same_origin(&a, &e));
    }

    #[test]
    fn validates_ws_and_wss_urls_and_flags_remote_ws() {
        let secure = validate_ws_url("wss://stream.example.com/v1/feed").expect("valid wss");
        assert!(!secure.is_insecure_ws);
        assert!(secure.security_warning.is_none());

        let local = validate_ws_url("ws://127.0.0.1:9001/ws").expect("valid local ws");
        assert!(!local.is_insecure_ws);
        assert!(local.security_warning.is_none());

        let remote_plain = validate_ws_url("ws://echo.example.com/ws").expect("valid remote ws");
        assert!(remote_plain.is_insecure_ws);
        assert!(remote_plain.security_warning.is_some());

        assert_eq!(
            validate_ws_url("https://example.com").unwrap_err().code(),
            "VALIDATION_ERROR"
        );
        assert_eq!(
            validate_ws_url("file:///C:/test").unwrap_err().code(),
            "VALIDATION_ERROR"
        );
        assert_eq!(validate_ws_url("   ").unwrap_err().code(), "VALIDATION_ERROR");
    }
}
