use sha2::{Digest, Sha256};

use crate::error::{AppError, AppResult};

/// Maximum accepted size for a single imported CA certificate PEM/CRT bundle (512 KiB).
pub const MAX_CA_CERT_FILE_BYTES: u64 = 512 * 1024;

const CERT_BEGIN: &str = "-----BEGIN CERTIFICATE-----";
const CERT_END: &str = "-----END CERTIFICATE-----";

#[derive(Debug, Clone)]
pub struct ParsedCaBundle {
    pub canonical_pem: String,
    pub cert_count: u32,
    pub fingerprint_sha256: String,
}

/// Splits a PEM string into individual `-----BEGIN CERTIFICATE----- ... -----END CERTIFICATE-----` blocks.
pub fn extract_pem_cert_blocks(raw: &str) -> Vec<String> {
    let normalized = raw.replace("\r\n", "\n");
    let mut blocks = Vec::new();
    let mut cursor = normalized.as_str();

    while let Some(start) = cursor.find(CERT_BEGIN) {
        let rest = &cursor[start..];
        let Some(end_rel) = rest.find(CERT_END) else {
            break;
        };
        let end = end_rel + CERT_END.len();
        blocks.push(rest[..end].trim().to_string());
        cursor = &rest[end..];
    }

    blocks
}

/// Strictly validates a user-selected CA certificate file:
/// - Rejects any file containing private key material (`PRIVATE KEY-----`)
/// - Parses all PEM certificate blocks via both `native_tls` and `reqwest`
/// - Returns canonical PEM text + SHA-256 hex thumbprint (`AA:BB:...`)
pub fn parse_and_validate_pem_bundle(raw_pem: &str) -> AppResult<ParsedCaBundle> {
    let upper = raw_pem.to_ascii_uppercase();
    if upper.contains("PRIVATE KEY-----") {
        return Err(AppError::Validation(
            "Refusing to import a file containing a PRIVATE KEY. Please select only public CA certificate files (.pem, .crt, .cer).".to_string(),
        ));
    }

    let blocks = extract_pem_cert_blocks(raw_pem);
    if blocks.is_empty() {
        return Err(AppError::Validation(
            "No valid PEM CERTIFICATE blocks found. Expected -----BEGIN CERTIFICATE----- / -----END CERTIFICATE-----."
                .to_string(),
        ));
    }

    // Validate every individual certificate block with native-tls (Schannel)
    for (idx, block) in blocks.iter().enumerate() {
        native_tls::Certificate::from_pem(block.as_bytes()).map_err(|e| {
            AppError::Validation(format!(
                "Invalid X.509 certificate in block #{}: {e}",
                idx + 1
            ))
        })?;
    }

    let canonical_pem = blocks.join("\n");
    // Also verify compatibility with reqwest's PEM bundle parser
    let reqwest_certs = reqwest::Certificate::from_pem_bundle(canonical_pem.as_bytes()).map_err(
        |e| AppError::Validation(format!("Invalid CA certificate bundle: {e}")),
    )?;
    if reqwest_certs.is_empty() {
        return Err(AppError::Validation(
            "Certificate bundle did not yield any usable CA certificates".to_string(),
        ));
    }

    let fingerprint_sha256 = compute_sha256_hex(canonical_pem.as_bytes());

    Ok(ParsedCaBundle {
        canonical_pem,
        cert_count: blocks.len() as u32,
        fingerprint_sha256,
    })
}

/// Converts stored PEM bundles into `reqwest::Certificate` entries for merging with OS root CAs.
pub fn build_reqwest_certs(pem_bundles: &[String]) -> AppResult<Vec<reqwest::Certificate>> {
    let mut certs = Vec::new();
    for pem in pem_bundles {
        let parsed = reqwest::Certificate::from_pem_bundle(pem.as_bytes()).map_err(|e| {
            AppError::Internal(format!("Failed to load stored Custom CA certificate: {e}"))
        })?;
        certs.extend(parsed);
    }
    Ok(certs)
}

/// Converts stored PEM bundles into `native_tls::Certificate` entries for `tokio-tungstenite` WSS.
pub fn build_native_tls_certs(pem_bundles: &[String]) -> AppResult<Vec<native_tls::Certificate>> {
    let mut certs = Vec::new();
    for pem in pem_bundles {
        for block in extract_pem_cert_blocks(pem) {
            let cert = native_tls::Certificate::from_pem(block.as_bytes()).map_err(|e| {
                AppError::Internal(format!(
                    "Failed to load stored Custom CA certificate for TLS: {e}"
                ))
            })?;
            certs.push(cert);
        }
    }
    Ok(certs)
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 3);
    for (idx, byte) in digest.iter().enumerate() {
        if idx > 0 {
            out.push(':');
        }
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02X}");
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Throwaway self-signed public X.509 test certificate (`CN=RustAPI Test CA`, no private key).
    pub const SAMPLE_TEST_CA_PEM: &str = "\
-----BEGIN CERTIFICATE-----\n\
MIICtDCCAZygAwIBAgIIIT7YlNx3184wDQYJKoZIhvcNAQELBQAwGjEYMBYGA1UEAxMPUnVzdEFQ\n\
SSBUZXN0IENBMB4XDTI2MTEzMDA5MjQxMVoXDTM2MTIwMTA5MjQxMVowGjEYMBYGA1UEAxMPUnVz\n\
dEFQSSBUZXN0IENBMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAyyq8FOTOkWqgeqj+\n\
xmC8oI7BnE0rfDwupu+tqo4PMjywy197A6girUapQHqALAj80XXbKatuPXmtj3iiKl96YjPI0G7K\n\
4mWLCuq6d7L4+VgCUtAcrS2TEXmPfyjVZpwgB4IbS4954nv3SO1UOgNPhLmYMiAzNT1tR0j0chc5\n\
RkaBwde2pD8WnARmXO5v8/eLjhrS1Ugcb43e2wliduFqa3dtBQVTkQdzPMH3qJp/Kk0vKzH6cnfu\n\
dhOS1T9OHX04sYFkrLHpkKMxUrQs7gyK5M7Ed8fib7r8nRjXP7wwF+MQ2YqNvP2GNM6GP0dm82kx\n\
cd3Upf0FDkSvAQ68p76POQIDAQABMA0GCSqGSIb3DQEBCwUAA4IBAQCVYBP+ZTZ9IqZnzT9D+B3A\n\
s6DQp/RpxOtC9Qs/Lcz7YlSL0Y06xy32u1pheIdnNNOu7fIiXhP0Jz0y2uP3BujxYJEqdBylyZkc\n\
Sr0TjNjq4veVwoSkWFFm6xWLA+9Hqbxy793fd6mnJJD1TqUBqknKb7LiIiCEaLWMrHZPI9bmS4b6\n\
Q4ag8QmvuqBk4ryDcLaL1XHd4ympJENMmG36X62thJpz+qSGzU3iWZlSJ9tXmu6cH47zqvtPEmBZ\n\
n0anc+ynGIIngCCzS3U/dMWoCwVD6XwdsYSdvr0C4wo9Q2j3/UVsJHEaDorSiRGc1JoEyYcQGF6g\n\
WpHdGYemewtenlJW\n\
-----END CERTIFICATE-----";

    #[test]
    fn validates_single_and_multi_cert_pem_bundles_and_builds_tls_certs() {
        let parsed = parse_and_validate_pem_bundle(SAMPLE_TEST_CA_PEM).expect("valid single cert");
        assert_eq!(parsed.cert_count, 1);
        assert_eq!(parsed.fingerprint_sha256.split(':').count(), 32);

        let bundle = format!("{SAMPLE_TEST_CA_PEM}\n\n{SAMPLE_TEST_CA_PEM}");
        let parsed_multi = parse_and_validate_pem_bundle(&bundle).expect("valid bundle");
        assert_eq!(parsed_multi.cert_count, 2);

        let req_certs =
            build_reqwest_certs(std::slice::from_ref(&parsed_multi.canonical_pem)).expect("reqwest");
        assert_eq!(req_certs.len(), 2);

        let native_certs =
            build_native_tls_certs(std::slice::from_ref(&parsed_multi.canonical_pem))
                .expect("native_tls");
        assert_eq!(native_certs.len(), 2);
    }

    #[test]
    fn rejects_private_keys_and_invalid_pem_input() {
        let with_key = format!(
            "{SAMPLE_TEST_CA_PEM}\n-----BEGIN PRIVATE KEY-----\nFAKE\n-----END PRIVATE KEY-----"
        );
        let err = parse_and_validate_pem_bundle(&with_key).unwrap_err();
        assert_eq!(err.code(), "VALIDATION_ERROR");
        assert!(err.to_string().contains("PRIVATE KEY"));

        let garbage = parse_and_validate_pem_bundle("not a certificate").unwrap_err();
        assert_eq!(garbage.code(), "VALIDATION_ERROR");
    }
}
