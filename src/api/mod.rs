// src/api/mod.rs — HTTP client for the GravixLayer API.
//
// `ApiClient` wraps a `reqwest::Client` (with rustls, no OpenSSL) and exposes
// typed sub-resource handles.  Every request goes through `execute_request`
// which handles:
//   • Authentication via `Authorization: Bearer` header
//   • Content-Type and Accept headers
//   • Automatic retry with exponential back-off (see retry.rs)
//   • Typed error mapping (see error.rs)
//
// Connection pooling is handled by `reqwest::Client` internally (idle timeout
// 90s, max idle per host 10) — matching the Python SDK's httpx pool settings.

pub mod agent;
pub mod billing;
pub mod domains;
pub mod error;
pub mod network_policy;
pub mod provider;
pub mod retry;
pub mod runtime;
pub mod runtime_browser;
pub mod runtime_files;
pub mod runtime_git;
pub mod runtime_pty;
pub mod runtime_service;
pub mod snapshot;
pub mod storage;
pub mod template;
pub mod types;

use std::time::Duration;

use reqwest::{header, Client, RequestBuilder, Response};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use tracing::{debug, instrument};

use error::ApiError;
use retry::retry;

const DEFAULT_BASE_URL: &str = "https://api.gravixlayer.ai";

/// Plaintext HTTP is only acceptable against a loopback API — a local
/// `gravix-api` dev process has no TLS. Every non-loopback base URL keeps
/// `https_only` enforcement so credentials never ride cleartext off-box.
pub(crate) fn is_http_loopback(base_url: &str) -> bool {
    let Ok(u) = url::Url::parse(base_url) else {
        return false;
    };
    if u.scheme() != "http" {
        return false;
    }
    match u.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

/// Whether the request `build_request` produces uses a verb that is safe to
/// replay after a response may already have committed server-side
/// (GET/HEAD/PUT/DELETE/OPTIONS — the same replayable set the SDK transports
/// use). A failed build counts as non-replayable: the attempt then surfaces
/// the same build error and simply does not retry.
fn replayable_verb(build_request: &impl Fn() -> RequestBuilder) -> bool {
    build_request()
        .build()
        .map(|req| {
            matches!(
                *req.method(),
                reqwest::Method::GET
                    | reqwest::Method::HEAD
                    | reqwest::Method::PUT
                    | reqwest::Method::DELETE
                    | reqwest::Method::OPTIONS
            )
        })
        .unwrap_or(false)
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Default request timeout.  Raised to 300s to accommodate large archive
/// uploads (e.g. `agent build`) which can easily exceed 60s on slow networks.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// Budget for coordination-plane ops that can take minutes server-side
/// (snapshot captures, fork fan-out) — matches both SDKs' 600s.
pub(crate) const LONG_OP_TIMEOUT: Duration = Duration::from_secs(600);
/// Margin added to a guest-side execution deadline so the HTTP call always
/// outlives the command it carries — matches the SDKs' +30s.
const GUEST_DEADLINE_MARGIN_SECS: u64 = 30;
/// Per-read deadline for SSE consumers — must outlast the server's 15 s
/// keepalive pings (three strikes at 45 s), matching the SDK stream budget.
pub(crate) const STREAM_READ_GRACE: Duration = Duration::from_secs(45);
const USER_AGENT: &str = concat!("gravixlayer-cli/", env!("CARGO_PKG_VERSION"));

/// HTTP budget for a call carrying a guest-side deadline. `0`/absent means
/// the server's own default, so the call keeps the client default — same
/// rule the SDKs apply.
pub(crate) fn guest_deadline_budget(timeout_secs: u64) -> Duration {
    if timeout_secs == 0 {
        REQUEST_TIMEOUT
    } else {
        Duration::from_secs(timeout_secs.saturating_add(GUEST_DEADLINE_MARGIN_SECS))
    }
}

// ---------------------------------------------------------------------------
// ApiClient
// ---------------------------------------------------------------------------

/// HTTP client for GravixLayer REST API.
///
/// Clone is cheap — the underlying `reqwest::Client` uses an `Arc` internally.
#[derive(Clone, Debug)]
pub struct ApiClient {
    http: Client,
    /// Identical transport minus the total-request timeout — SSE streams
    /// are unbounded by design; each read carries `STREAM_READ_GRACE`.
    http_stream: Client,
    api_key: SecretString,
    base_url: String,
}

impl ApiClient {
    /// Construct a new `ApiClient`.
    ///
    /// `base_url` defaults to `https://api.gravixlayer.ai` if `None`.
    pub fn new(api_key: SecretString, base_url: Option<String>) -> Result<Self, ApiError> {
        let mut default_headers = header::HeaderMap::new();
        default_headers.insert(
            header::ACCEPT,
            header::HeaderValue::from_static("application/json"),
        );
        default_headers.insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/json"),
        );

        let base_url = base_url.unwrap_or_else(|| DEFAULT_BASE_URL.to_string());
        let https_only = !is_http_loopback(&base_url);
        let shared = move || {
            Client::builder()
                .use_rustls_tls()
                .https_only(https_only)
                .user_agent(USER_AGENT)
                .default_headers(default_headers.clone())
                .connect_timeout(CONNECT_TIMEOUT)
                .pool_idle_timeout(Duration::from_secs(90))
                .pool_max_idle_per_host(10)
                .tcp_keepalive(Duration::from_secs(30))
        };

        let http = shared()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(ApiError::Connection)?;
        let http_stream = shared().build().map_err(ApiError::Connection)?;

        Ok(Self {
            http,
            http_stream,
            api_key,
            base_url,
        })
    }

    /// Build the full URL for a path relative to `/v1/agents/`.
    ///
    /// Example: `self.agents_url("runtime/abc")` → `https://api.gravixlayer.ai/v1/agents/runtime/abc`
    pub fn agents_url(&self, path: &str) -> String {
        format!("{}/v1/agents/{}", self.base_url, path)
    }

    /// Build the full URL for a path relative to the base (non-agents endpoints).
    pub fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base_url, path.trim_start_matches('/'))
    }

    /// Build a WebSocket URL for the runtime terminal.
    ///
    /// The terminal endpoint is at `/v1/runtime/<id>/terminal` (no `/agents/` prefix).
    /// Token is passed via the `Authorization` header in the WebSocket upgrade request,
    /// not as a query param (that is the browser-only path).
    pub fn terminal_ws_url(
        &self,
        runtime_id: &str,
        shell: &str,
        project_id: Option<&str>,
    ) -> String {
        // Replace https:// with wss:// (or http:// with ws://)
        let ws_base = self
            .base_url
            .replace("https://", "wss://")
            .replace("http://", "ws://");
        let encoded_shell =
            url::form_urlencoded::byte_serialize(shell.as_bytes()).collect::<String>();
        let mut url = format!(
            "{}/v1/runtime/{}/terminal?shell={}",
            ws_base, runtime_id, encoded_shell
        );
        if let Some(pid) = project_id {
            // URL-encode the project_id to prevent query-string injection.
            let encoded_pid =
                url::form_urlencoded::byte_serialize(pid.as_bytes()).collect::<String>();
            url.push_str("&project_id=");
            url.push_str(&encoded_pid);
        }
        url
    }

    /// Inject the `Authorization` header onto a request builder.
    fn authorize(&self, builder: RequestBuilder) -> RequestBuilder {
        builder.bearer_auth(self.api_key.expose_secret())
    }

    /// The unbounded transport — stream calls only. Sends are bounded by the
    /// handshake deadline the caller applies; after headers, reads are the
    /// consumer's job (`STREAM_READ_GRACE` per read).
    pub fn stream_client(&self) -> &Client {
        &self.http_stream
    }

    /// Execute an HTTP request with retry on transient errors.
    ///
    /// `T` is the expected response body type.  The status code is checked and
    /// converted to an `ApiError` before attempting deserialization.
    #[instrument(skip(self, build_request), fields(method, url))]
    pub async fn execute<T>(
        &self,
        operation: &str,
        build_request: impl Fn() -> RequestBuilder,
    ) -> Result<T, ApiError>
    where
        T: DeserializeOwned,
    {
        self.execute_with_timeout(operation, REQUEST_TIMEOUT, build_request)
            .await
    }

    /// `execute` with an explicit per-request budget — for calls carrying a
    /// guest-side deadline or a long server-side operation.
    #[instrument(skip(self, build_request), fields(method, url))]
    pub async fn execute_with_timeout<T>(
        &self,
        operation: &str,
        timeout: Duration,
        build_request: impl Fn() -> RequestBuilder,
    ) -> Result<T, ApiError>
    where
        T: DeserializeOwned,
    {
        let replayable = replayable_verb(&build_request);
        retry(operation, replayable, |attempt| {
            let builder = self.authorize(build_request()).timeout(timeout);
            async move {
                debug!(attempt, "sending request");
                let resp: Response = builder.send().await.map_err(ApiError::Connection)?;
                Self::parse_response(resp).await
            }
        })
        .await
    }

    /// Execute an HTTP request that returns 204 No Content (no body).
    #[allow(dead_code)]
    pub async fn execute_empty(
        &self,
        operation: &str,
        build_request: impl Fn() -> RequestBuilder,
    ) -> Result<(), ApiError> {
        let replayable = replayable_verb(&build_request);
        retry(operation, replayable, |attempt| {
            let builder = self.authorize(build_request());
            async move {
                debug!(attempt, "sending request (empty response expected)");
                let resp: Response = builder.send().await.map_err(ApiError::Connection)?;
                if resp.status().is_success() {
                    return Ok(());
                }
                Err(ApiError::from_http(resp).await)
            }
        })
        .await
    }

    /// Parse an HTTP response into `T`, mapping non-success status codes to `ApiError`.
    async fn parse_response<T: DeserializeOwned>(resp: Response) -> Result<T, ApiError> {
        if resp.status().is_success() {
            resp.json::<T>().await.map_err(ApiError::Deserialization)
        } else {
            Err(ApiError::from_http(resp).await)
        }
    }

    // ------------------------------------------------------------------
    // Convenience builders
    // ------------------------------------------------------------------

    pub fn get(&self, url: String) -> RequestBuilder {
        self.http.get(url)
    }

    pub fn post(&self, url: String) -> RequestBuilder {
        self.http.post(url)
    }

    #[allow(dead_code)]
    pub fn put(&self, url: String) -> RequestBuilder {
        self.http.put(url)
    }

    pub fn patch(&self, url: String) -> RequestBuilder {
        self.http.patch(url)
    }

    pub fn delete(&self, url: String) -> RequestBuilder {
        self.http.delete(url)
    }

    // ------------------------------------------------------------------
    // Sub-resource accessors
    // ------------------------------------------------------------------

    pub fn runtime(&self) -> runtime::RuntimeApi<'_> {
        runtime::RuntimeApi::new(self)
    }

    pub fn template(&self) -> template::TemplateApi<'_> {
        template::TemplateApi::new(self)
    }

    pub fn snapshot(&self) -> snapshot::SnapshotApi<'_> {
        snapshot::SnapshotApi::new(self)
    }

    pub fn agent(&self) -> agent::AgentApi<'_> {
        agent::AgentApi::new(self)
    }

    pub fn billing(&self) -> billing::BillingApi<'_> {
        billing::BillingApi::new(self)
    }

    pub fn provider(&self) -> provider::ProviderApi<'_> {
        provider::ProviderApi::new(self)
    }

    pub fn network_policy(&self) -> network_policy::NetworkPolicyApi<'_> {
        network_policy::NetworkPolicyApi::new(self)
    }

    /// Storage mounts: buckets and runtime mounts.
    pub fn storage(&self) -> storage::StorageApi<'_> {
        storage::StorageApi::new(self)
    }

    /// Custom domains: ownership verification and hostname routes.
    pub fn domains(&self) -> domains::DomainsApi<'_> {
        domains::DomainsApi::new(self)
    }

    pub fn runtime_files(&self) -> runtime_files::RuntimeFilesApi<'_> {
        runtime_files::RuntimeFilesApi::new(self)
    }

    pub fn runtime_git(&self) -> runtime_git::RuntimeGitApi<'_> {
        runtime_git::RuntimeGitApi::new(self)
    }

    pub fn runtime_pty(&self) -> runtime_pty::RuntimePtyApi<'_> {
        runtime_pty::RuntimePtyApi::new(self)
    }

    pub fn runtime_service(&self) -> runtime_service::RuntimeServiceApi<'_> {
        runtime_service::RuntimeServiceApi::new(self)
    }

    pub fn runtime_browser(&self) -> runtime_browser::RuntimeBrowserApi<'_> {
        runtime_browser::RuntimeBrowserApi::new(self)
    }

    pub fn runtime_desktop(&self) -> runtime_browser::RuntimeDesktopApi<'_> {
        runtime_browser::RuntimeDesktopApi::new(self)
    }

    /// Expose the underlying reqwest `Client` for WebSocket upgrades.
    ///
    /// The WS upgrade requires the same TLS stack and connection pool.
    pub fn http_client(&self) -> &Client {
        &self.http
    }

    /// Expose the API key for use in WebSocket upgrade requests.
    pub fn api_key(&self) -> &SecretString {
        &self.api_key
    }

    /// Expose the API key as a plain string reference (for building auth headers directly).
    pub fn api_key_str(&self) -> &str {
        self.api_key.expose_secret()
    }

    /// Check an HTTP response status and return an error for non-2xx responses.
    /// Returns the response on success so callers can continue parsing.
    pub async fn check_status(resp: reqwest::Response) -> anyhow::Result<reqwest::Response> {
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        // Limit error body to 1 MB to protect against pathological server responses.
        let body = resp
            .bytes()
            .await
            .map(|b| {
                let truncated = b.slice(..b.len().min(1024 * 1024));
                String::from_utf8_lossy(&truncated).into_owned()
            })
            .unwrap_or_default();
        anyhow::bail!("API error {}: {}", status.as_u16(), body);
    }

    /// Base URL accessor.
    #[allow(dead_code)]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_loopback_detection() {
        for ok in [
            "http://localhost:8000",
            "http://127.0.0.1:8000",
            "http://[::1]:8000",
            "http://127.34.56.78:9",
        ] {
            assert!(is_http_loopback(ok), "{ok}");
        }
        for bad in [
            "https://localhost:8000",
            "http://api.gravixlayer.ai",
            "http://192.168.1.15:8000",
            "http://localhost.evil.com",
            "localhost:8000",
        ] {
            assert!(!is_http_loopback(bad), "{bad}");
        }
    }

    #[tokio::test]
    async fn client_permits_cleartext_only_on_loopback() {
        let key = SecretString::from("test-key");
        // Loopback http: scheme allowed — failure is the refused connection.
        let local = ApiClient::new(key.clone(), Some("http://127.0.0.1:1".into())).unwrap();
        let err = local
            .http_client()
            .get("http://127.0.0.1:1/v1/x")
            .send()
            .await
            .unwrap_err();
        assert!(err.is_connect(), "expected connect error, got {err}");
        // Non-loopback http: rejected by https_only before any I/O.
        let remote = ApiClient::new(key, Some("http://203.0.113.9".into())).unwrap();
        let err = remote
            .http_client()
            .get("http://203.0.113.9/v1/x")
            .send()
            .await
            .unwrap_err();
        assert!(err.is_builder(), "expected scheme rejection, got {err}");
    }

    #[test]
    fn guest_deadline_budget_mirrors_sdk_derivation() {
        // 0/absent keeps the client default — the server default is in play.
        assert_eq!(guest_deadline_budget(0), REQUEST_TIMEOUT);
        // Positive deadlines get the +30s transport margin, saturating.
        assert_eq!(guest_deadline_budget(300), Duration::from_secs(330));
        assert_eq!(
            guest_deadline_budget(u64::MAX),
            Duration::from_secs(u64::MAX)
        );
    }

    #[test]
    fn replayable_verb_matches_sdk_method_set() {
        let http = reqwest::Client::new();
        let url = "https://api.gravixlayer.ai/v1/x";
        for (method, build, expect) in [
            ("GET", http.get(url), true),
            ("HEAD", http.head(url), true),
            ("PUT", http.put(url), true),
            ("DELETE", http.delete(url), true),
            ("OPTIONS", http.request(reqwest::Method::OPTIONS, url), true),
            ("POST", http.post(url), false),
            ("PATCH", http.patch(url), false),
        ] {
            assert_eq!(
                replayable_verb(&|| build.try_clone().unwrap()),
                expect,
                "{method}"
            );
        }
    }
}
