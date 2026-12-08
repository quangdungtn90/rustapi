use crate::models::http::HttpRequestInput;
pub use crate::security::auth_helper::{InjectedAuthMeta, apply_auth_to_parts};

/// Applies `request.auth` onto `request.headers` / `request.query_params` after variable resolution.
/// Explicit enabled headers already set by the user in the Headers tab take precedence so duplicate
/// headers are never emitted.
pub fn apply_auth(request: &mut HttpRequestInput) -> InjectedAuthMeta {
    apply_auth_to_parts(&request.auth, &mut request.headers, &mut request.query_params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::http::{
        ApiKeyLocation, AuthConfig, HttpMethod, KeyValueItem, RequestBody, RequestSettings,
    };

    fn base_request(auth: AuthConfig) -> HttpRequestInput {
        HttpRequestInput {
            execution_id: None,
            request_id: None,
            method: HttpMethod::Get,
            url: "https://api.example.com/v1/test".to_string(),
            query_params: vec![],
            headers: vec![],
            auth,
            body: RequestBody::None,
            settings: RequestSettings::default(),
            post_response: Default::default(),
        }
    }

    #[test]
    fn injects_bearer_token_and_respects_explicit_header_override() {
        let mut req = base_request(AuthConfig::Bearer {
            token: "jwt-123".to_string(),
        });
        let meta = apply_auth(&mut req);
        assert_eq!(req.headers.len(), 1);
        assert_eq!(req.headers[0].key, "Authorization");
        assert_eq!(req.headers[0].value, "Bearer jwt-123");
        assert_eq!(meta.sensitive_headers, vec!["authorization".to_string()]);

        // Explicit Authorization header should not be duplicated
        let mut overridden = base_request(AuthConfig::Bearer {
            token: "jwt-123".to_string(),
        });
        overridden.headers.push(KeyValueItem {
            key: "Authorization".to_string(),
            value: "Bearer manual-override".to_string(),
            enabled: true,
        });
        apply_auth(&mut overridden);
        assert_eq!(overridden.headers.len(), 1);
        assert_eq!(overridden.headers[0].value, "Bearer manual-override");
    }

    #[test]
    fn encodes_basic_auth_in_standard_base64() {
        let mut req = base_request(AuthConfig::Basic {
            username: "alice".to_string(),
            password: "s3cr3t!".to_string(),
        });
        let meta = apply_auth(&mut req);
        assert_eq!(req.headers.len(), 1);
        // base64("alice:s3cr3t!") == "YWxpY2U6czNjcjN0IQ=="
        assert_eq!(req.headers[0].value, "Basic YWxpY2U6czNjcjN0IQ==");
        assert_eq!(meta.sensitive_headers, vec!["authorization".to_string()]);
    }

    #[test]
    fn injects_api_key_in_header_or_query_and_tracks_sensitivity() {
        let mut hdr_req = base_request(AuthConfig::ApiKey {
            key: "X-Tenant-Key".to_string(),
            value: "tk-999".to_string(),
            add_to: ApiKeyLocation::Header,
        });
        let hdr_meta = apply_auth(&mut hdr_req);
        assert_eq!(hdr_req.headers.len(), 1);
        assert_eq!(hdr_req.headers[0].key, "X-Tenant-Key");
        assert_eq!(hdr_req.headers[0].value, "tk-999");
        assert_eq!(hdr_meta.sensitive_headers, vec!["X-Tenant-Key".to_string()]);

        let mut qry_req = base_request(AuthConfig::ApiKey {
            key: "api_key".to_string(),
            value: "qk-777".to_string(),
            add_to: ApiKeyLocation::Query,
        });
        let qry_meta = apply_auth(&mut qry_req);
        assert!(qry_req.headers.is_empty());
        assert_eq!(qry_req.query_params.len(), 1);
        assert_eq!(qry_req.query_params[0].key, "api_key");
        assert_eq!(qry_req.query_params[0].value, "qk-777");
        assert_eq!(qry_meta.sensitive_values, vec!["qk-777".to_string()]);
    }

    #[test]
    fn injects_enabled_custom_headers_only() {
        let mut req = base_request(AuthConfig::CustomHeaders {
            headers: vec![
                KeyValueItem {
                    key: "X-Client-Secret".to_string(),
                    value: "cs-1".to_string(),
                    enabled: true,
                },
                KeyValueItem {
                    key: "X-Disabled-Auth".to_string(),
                    value: "ignored".to_string(),
                    enabled: false,
                },
            ],
        });
        let meta = apply_auth(&mut req);
        assert_eq!(req.headers.len(), 1);
        assert_eq!(req.headers[0].key, "X-Client-Secret");
        assert_eq!(meta.sensitive_headers, vec!["X-Client-Secret".to_string()]);
    }
}
