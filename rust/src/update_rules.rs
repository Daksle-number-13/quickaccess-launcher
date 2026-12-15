//! Best-effort, origin-pinned release checks.
//!
//! URLs from the API are surfaced only when they point back to this repository
//! on GitHub. Failures are returned as data rather than raised.

use serde_json::Value;

use crate::url;

pub const DEFAULT_REPO: &str = "Daksle-number-13/quickaccess-launcher";
const MAX_VERSION_LENGTH: usize = 64;
pub const MAX_RESPONSE_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    Http,
    Offline,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub available: bool,
    pub latest_version: Option<String>,
    pub release_url: Option<String>,
}

pub fn releases_api_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let text = text.trim();
    if text.len() > MAX_VERSION_LENGTH {
        return None;
    }
    let digits = text.strip_prefix(['v', 'V']).unwrap_or(text);
    let mut parts = digits.split('.');
    let mut number = || {
        let part = parts.next()?;
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u64>().ok())
            .flatten()
    };
    let version = (number()?, number()?, number()?);
    parts.next().is_none().then_some(version)
}

fn valid_repository(repo: &str) -> bool {
    let valid_part = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    };
    matches!(repo.split_once('/'), Some((owner, name)) if valid_part(owner) && valid_part(name))
}

/// Accept only `https://github.com/<repo>/releases/tag/<tag>` with no extras.
fn safe_release_url(candidate: Option<&Value>, repo: &str, tag: &str) -> Option<String> {
    let text = candidate?.as_str().filter(|text| !text.is_empty())?;
    let parts = url::split(text).ok()?;
    let port_ok = matches!(parts.port(), Ok(None | Some(443)));
    if parts.scheme != "https"
        || parts.hostname() != "github.com"
        || !port_ok
        || parts.has_credentials()
        || !parts.query.is_empty()
        || !parts.fragment.is_empty()
    {
        return None;
    }
    let decoded = url::unquote(&parts.path);
    let decoded = decoded.trim_end_matches('/');
    let prefix = format!("/{repo}/releases/tag/");
    if decoded.len() < prefix.len() || !decoded.is_char_boundary(prefix.len()) {
        return None;
    }
    let (head, suffix) = decoded.split_at(prefix.len());
    (head.eq_ignore_ascii_case(&prefix) && suffix == tag).then(|| text.to_string())
}

/// The executable each release publishes and the manifest that describes it.
pub const RELEASE_ASSET: &str = "QuickAccess.exe";
pub const MANIFEST_ASSET: &str = "latest.json";
/// Upper bound for a downloaded executable.
pub const MAX_DOWNLOAD_BYTES: usize = 64 * 1024 * 1024;

pub fn asset_url(repo: &str, tag: &str, name: &str) -> String {
    format!("https://github.com/{repo}/releases/download/{tag}/{name}")
}

/// What `latest.json` promises about the release executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    /// Absolute download URL, pinned to this repository's release assets.
    pub url: String,
    /// Lowercase hex SHA-256 of the executable.
    pub sha256: String,
}

/// Parse `latest.json` from the release tagged `tag`.
///
/// `url` may be relative to the release (the normal case) or an absolute
/// asset URL of the same repository and tag; anything else is refused.
pub fn parse_manifest(payload: &[u8], repo: &str, tag: &str) -> Result<Manifest, String> {
    if payload.len() > MAX_RESPONSE_BYTES {
        return Err("업데이트 정보가 너무 큽니다".to_string());
    }
    let Ok(Value::Object(data)) = serde_json::from_slice::<Value>(payload) else {
        return Err("업데이트 정보를 읽을 수 없습니다".to_string());
    };
    let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let version = text("version");
    let expected = parse_version(tag).ok_or("잘못된 릴리스 태그입니다")?;
    if parse_version(&version) != Some(expected) {
        return Err(format!("업데이트 정보의 버전({version})이 릴리스({tag})와 다릅니다"));
    }
    let sha256 = text("sha256").to_ascii_lowercase();
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("업데이트 정보에 올바른 SHA-256 값이 없습니다".to_string());
    }
    let raw_url = text("url");
    let base = asset_url(repo, tag, "");
    let url = if raw_url.is_empty() {
        asset_url(repo, tag, RELEASE_ASSET)
    } else if raw_url.starts_with("https://") {
        raw_url
    } else {
        format!("{base}{raw_url}")
    };
    let name = url.strip_prefix(&base).unwrap_or("");
    if name.is_empty() || name.contains(['/', '\\', '?', '#', '%']) || name.contains("..") || !name.ends_with(".exe") {
        return Err("업데이트 파일 주소가 이 저장소의 릴리스가 아닙니다".to_string());
    }
    Ok(Manifest { version, url, sha256 })
}

/// SHA-256 (FIPS 180-4) as lowercase hex.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut message = data.to_vec();
    let bit_length = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut w = [0_u32; 64];
        for (index, word) in block.chunks_exact(4).enumerate() {
            w[index] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7) ^ w[index - 15].rotate_right(18) ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17) ^ w[index - 2].rotate_right(19) ^ (w[index - 2] >> 10);
            w[index] = w[index - 16].wrapping_add(s0).wrapping_add(w[index - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let t1 = h.wrapping_add(s1).wrapping_add(choice).wrapping_add(K[index]).wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

/// Compare `current` against the repository's latest release.
pub fn check_for_update(
    current: &str,
    repo: &str,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, FetchError>,
) -> UpdateCheckResult {
    let unavailable = UpdateCheckResult::default;
    let Some(current) = parse_version(current).filter(|_| valid_repository(repo)) else {
        return unavailable();
    };
    let Ok(payload) = fetch(&releases_api_url(repo)) else {
        return unavailable();
    };
    if payload.len() > MAX_RESPONSE_BYTES {
        return unavailable();
    }
    let Ok(Value::Object(data)) = serde_json::from_slice::<Value>(&payload) else {
        return unavailable();
    };
    let tag = data
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let Some(latest) = parse_version(&tag) else {
        return UpdateCheckResult {
            latest_version: (!tag.is_empty()).then_some(tag),
            ..unavailable()
        };
    };
    UpdateCheckResult {
        available: latest > current,
        release_url: safe_release_url(data.get("html_url"), repo, &tag),
        latest_version: Some(tag),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn respond(body: Value) -> impl Fn(&str) -> Result<Vec<u8>, FetchError> {
        move |url: &str| {
            assert_eq!(url, releases_api_url(DEFAULT_REPO));
            Ok(body.to_string().into_bytes())
        }
    }

    fn tag_url(tag: &str) -> String {
        format!("https://github.com/{DEFAULT_REPO}/releases/tag/{tag}")
    }

    #[test]
    fn parses_versions_strictly() {
        assert_eq!(parse_version(" v1.2.3 "), Some((1, 2, 3)));
        assert_eq!(parse_version("V10.0.1"), Some((10, 0, 1)));
        for bad in ["1.2", "1.2.3.4", "1.2.x", "", "v", "1..3", &"9".repeat(65)] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn reports_a_newer_release() {
        let fetch = respond(json!({"tag_name": "v3.1.0", "html_url": tag_url("v3.1.0")}));
        let result = check_for_update("3.0.0", DEFAULT_REPO, &fetch);
        assert!(result.available);
        assert_eq!(result.latest_version.as_deref(), Some("v3.1.0"));
        assert_eq!(result.release_url, Some(tag_url("v3.1.0")));
    }

    #[test]
    fn compares_numerically_not_lexically() {
        let fetch = respond(json!({"tag_name": "v3.10.0"}));
        assert!(check_for_update("3.9.0", DEFAULT_REPO, &fetch).available);
        let fetch = respond(json!({"tag_name": "v3.0.0"}));
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &fetch).available);
        let fetch = respond(json!({"tag_name": "v2.9.9"}));
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &fetch).available);
    }

    #[test]
    fn drops_urls_outside_the_repository() {
        for bad in [
            "https://evil.example/x".to_string(),
            "http://github.com/x".to_string(),
            format!("https://github.com/other/repo/releases/tag/v9.0.0"),
            format!("https://github.com/{DEFAULT_REPO}/releases/tag/v8.0.0"),
            format!("{}?x=1", tag_url("v9.0.0")),
            format!("{}#f", tag_url("v9.0.0")),
            format!("https://u@github.com/{DEFAULT_REPO}/releases/tag/v9.0.0"),
            format!("https://github.com:8443/{DEFAULT_REPO}/releases/tag/v9.0.0"),
        ] {
            let fetch = respond(json!({"tag_name": "v9.0.0", "html_url": bad}));
            let result = check_for_update("3.0.0", DEFAULT_REPO, &fetch);
            assert!(result.available);
            assert_eq!(result.release_url, None);
        }
    }

    #[test]
    fn failures_never_report_an_update() {
        let offline = |_: &str| Err(FetchError::Offline);
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &offline).available);
        let http = |_: &str| Err(FetchError::Http);
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &http).available);
        let garbage = |_: &str| Ok(b"<html>".to_vec());
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &garbage).available);
        let huge = |_: &str| Ok(vec![b' '; MAX_RESPONSE_BYTES + 1]);
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &huge).available);
        let not_object = respond(json!([1]));
        assert!(!check_for_update("3.0.0", DEFAULT_REPO, &not_object).available);
        let bad_tag = respond(json!({"tag_name": "latest"}));
        let result = check_for_update("3.0.0", DEFAULT_REPO, &bad_tag);
        assert!(!result.available);
        assert_eq!(result.latest_version.as_deref(), Some("latest"));
    }

    #[test]
    fn rejects_invalid_requests_without_fetching() {
        let never = |_: &str| -> Result<Vec<u8>, FetchError> { panic!("must not fetch") };
        assert!(!check_for_update("dev", DEFAULT_REPO, &never).available);
        assert!(!check_for_update("3.0.0", "a/b/c", &never).available);
        assert!(!check_for_update("3.0.0", "no-slash", &never).available);
    }

    #[test]
    fn hashes_fips_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn reads_a_relative_manifest() {
        let hash = "A".repeat(64);
        let body = json!({"version": "3.2.0", "url": "QuickAccess.exe", "sha256": hash, "notes": "x"});
        let manifest = parse_manifest(body.to_string().as_bytes(), DEFAULT_REPO, "v3.2.0").unwrap();
        assert_eq!(manifest.url, asset_url(DEFAULT_REPO, "v3.2.0", "QuickAccess.exe"));
        assert_eq!(manifest.sha256, "a".repeat(64));
        let missing_url = json!({"version": "v3.2.0", "sha256": "b".repeat(64)});
        assert!(parse_manifest(missing_url.to_string().as_bytes(), DEFAULT_REPO, "v3.2.0").is_ok());
    }

    #[test]
    fn refuses_untrusted_manifests() {
        let hash = "c".repeat(64);
        for (version, url, sha) in [
            ("3.2.1", "QuickAccess.exe", hash.as_str()),
            ("3.2.0", "QuickAccess.exe", "zz"),
            ("3.2.0", "https://evil.example/QuickAccess.exe", hash.as_str()),
            ("3.2.0", "https://github.com/other/repo/releases/download/v3.2.0/QuickAccess.exe", hash.as_str()),
            ("3.2.0", "../v9.0.0/QuickAccess.exe", hash.as_str()),
            ("3.2.0", "sub/QuickAccess.exe", hash.as_str()),
            ("3.2.0", "QuickAccess.zip", hash.as_str()),
        ] {
            let body = json!({"version": version, "url": url, "sha256": sha});
            assert!(parse_manifest(body.to_string().as_bytes(), DEFAULT_REPO, "v3.2.0").is_err(), "{url} {sha}");
        }
        assert!(parse_manifest(b"[]", DEFAULT_REPO, "v3.2.0").is_err());
    }
}
