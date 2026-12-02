use reqwest::header::{
    CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, HeaderMap, HeaderName, TRANSFER_ENCODING,
};
use reqwest::{Method, StatusCode};
use url::Url;

use crate::error::{AppError, AppResult};
use crate::security::log_redactor::is_sensitive_header_with_extra;
use crate::security::url_validator::{is_same_origin, validate_http_url};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectOutcome {
    Stop,
    Follow {
        next_url: Url,
        next_method: Method,
        drop_body: bool,
        strip_credentials: bool,
    },
}

/// Evaluates an HTTP response status + `Location` header according to RFC 9110 redirect semantics
/// and enforces strict cross-origin credential stripping & scheme validation.
pub fn evaluate_redirect(
    status: StatusCode,
    location_header: Option<&str>,
    current_url: &Url,
    current_method: &Method,
    hops_done: u32,
    max_redirects: u32,
) -> AppResult<RedirectOutcome> {
    if !matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    ) {
        return Ok(RedirectOutcome::Stop);
    }

    let Some(raw_location) = location_header.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(RedirectOutcome::Stop);
    };

    if hops_done >= max_redirects {
        return Err(AppError::Network(format!(
            "Too many redirects (exceeded limit of {max_redirects})"
        )));
    }

    let resolved = current_url.join(raw_location).map_err(|e| {
        AppError::Network(format!(
            "Invalid redirect Location header '{raw_location}': {e}"
        ))
    })?;

    // Re-validate scheme so a redirect can never jump to file:// or custom schemes
    let validated = validate_http_url(resolved.as_str()).map_err(|e| {
        AppError::Network(format!("Blocked unsafe redirect target: {e}"))
    })?;

    let strip_credentials = !is_same_origin(current_url, &validated.url);

    let (next_method, drop_body) = match status {
        StatusCode::SEE_OTHER => {
            if *current_method == Method::HEAD {
                (Method::HEAD, true)
            } else {
                (Method::GET, true)
            }
        }
        StatusCode::MOVED_PERMANENTLY | StatusCode::FOUND => {
            if *current_method == Method::POST {
                (Method::GET, true)
            } else {
                (current_method.clone(), false)
            }
        }
        StatusCode::TEMPORARY_REDIRECT | StatusCode::PERMANENT_REDIRECT => {
            (current_method.clone(), false)
        }
        _ => (current_method.clone(), false),
    };

    Ok(RedirectOutcome::Follow {
        next_url: validated.url,
        next_method,
        drop_body,
        strip_credentials,
    })
}

/// Removes all sensitive credential headers before following a cross-origin redirect.
pub fn strip_sensitive_headers(headers: &mut HeaderMap) {
    strip_sensitive_headers_with_extra(headers, &[]);
}

/// Removes both built-in sensitive headers and custom auth headers before following a cross-origin redirect.
pub fn strip_sensitive_headers_with_extra(headers: &mut HeaderMap, extra_sensitive: &[String]) {
    let to_remove: Vec<HeaderName> = headers
        .keys()
        .filter(|name| is_sensitive_header_with_extra(name.as_str(), extra_sensitive))
        .cloned()
        .collect();

    for name in to_remove {
        headers.remove(&name);
    }
}

/// Removes request body representation headers when a redirect changes the method to `GET`.
pub fn strip_body_headers(headers: &mut HeaderMap) {
    headers.remove(CONTENT_TYPE);
    headers.remove(CONTENT_LENGTH);
    headers.remove(CONTENT_ENCODING);
    headers.remove(TRANSFER_ENCODING);
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn marks_cross_origin_redirect_for_credential_stripping() {
        let current = Url::parse("https://api.origin-a.com/login").unwrap();
        let outcome = evaluate_redirect(
            StatusCode::FOUND,
            Some("https://api.origin-b.com/dashboard"),
            &current,
            &Method::POST,
            0,
            10,
        )
        .expect("redirect eval");

        assert_eq!(
            outcome,
            RedirectOutcome::Follow {
                next_url: Url::parse("https://api.origin-b.com/dashboard").unwrap(),
                next_method: Method::GET,
                drop_body: true,
                strip_credentials: true,
            }
        );
    }

    #[test]
    fn preserves_method_and_credentials_on_same_origin_307() {
        let current = Url::parse("https://api.origin-a.com/v1/items").unwrap();
        let outcome = evaluate_redirect(
            StatusCode::TEMPORARY_REDIRECT,
            Some("/v2/items"),
            &current,
            &Method::POST,
            0,
            10,
        )
        .expect("redirect eval");

        assert_eq!(
            outcome,
            RedirectOutcome::Follow {
                next_url: Url::parse("https://api.origin-a.com/v2/items").unwrap(),
                next_method: Method::POST,
                drop_body: false,
                strip_credentials: false,
            }
        );
    }

    #[test]
    fn blocks_redirect_to_non_http_scheme_and_enforces_hop_limit() {
        let current = Url::parse("https://api.origin-a.com/test").unwrap();

        let scheme_err = evaluate_redirect(
            StatusCode::FOUND,
            Some("file:///etc/passwd"),
            &current,
            &Method::GET,
            0,
            10,
        )
        .unwrap_err();
        assert_eq!(scheme_err.code(), "NETWORK_ERROR");

        let limit_err = evaluate_redirect(
            StatusCode::FOUND,
            Some("/next"),
            &current,
            &Method::GET,
            5,
            5,
        )
        .unwrap_err();
        assert_eq!(limit_err.code(), "NETWORK_ERROR");
    }

    #[test]
    fn strips_sensitive_headers_but_preserves_safe_headers() {
        let mut map = HeaderMap::new();
        map.insert("authorization", HeaderValue::from_static("Bearer secret"));
        map.insert("cookie", HeaderValue::from_static("sid=123"));
        map.insert("x-api-key", HeaderValue::from_static("key-999"));
        map.insert("accept", HeaderValue::from_static("application/json"));

        strip_sensitive_headers(&mut map);

        assert!(!map.contains_key("authorization"));
        assert!(!map.contains_key("cookie"));
        assert!(!map.contains_key("x-api-key"));
        assert_eq!(map.get("accept").unwrap(), "application/json");
    }
}
