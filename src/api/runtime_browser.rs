//! Runtime browser + display — computer-use planes.
//!
//! Design note — the `POST .../browser/{bid}/mcp` endpoint is deliberately
//! not exposed here. That route is a protocol adaptation of the browser tool
//! surface for MCP-native clients (agent runtimes speaking JSON-RPC), not a
//! capability: every one of its tools maps 1:1 onto operations this surface
//! already exposes in first-class form. Calling through it would give users
//! strictly less — untyped JSON-RPC envelopes instead of typed methods.
//! Surfaces model capabilities, not protocol bindings. A raw passthrough
//! for users building MCP gateways is a documented deferred decision, not
//! an oversight.

use std::path::Path;

use anyhow::Context;
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::error::ApiError;
use super::ApiClient;

/// Percent-encode one URL path segment — caller-supplied ids (browser,
/// target, download) must never carry `/`, `?` or `#` into a path.
fn seg(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

/// Open-time browser configuration — engine basics plus the bandwidth
/// policy, persona seeding, and request-signing identity.
#[derive(Debug, Default, Clone)]
pub struct BrowserOpenOptions {
    pub engine: String,
    pub headless: bool,
    pub profile_dir: String,
    pub args: Vec<String>,
    pub url: String,
    pub block_resources: Vec<String>,
    pub persona: Option<String>,
    pub sign_agent_url: Option<String>,
    pub sign_key_seed: Option<String>,
    pub captcha_solver_key: Option<String>,
    pub captcha_solver_vendor: Option<String>,
    pub captcha_solver_endpoint: Option<String>,
    pub fingerprint: Option<serde_json::Value>,
    pub stealth: bool,
    pub allowed_domains: Option<String>,
    pub ignore_cert_errors: bool,
    pub metadata: Option<std::collections::BTreeMap<String, String>>,
}

/// Downloads-list tuning — `wait_name` blocks until that file lands
/// (`timeout_ms` bounds the wait), `filter` substring-matches filename/url,
/// `state` selects in_progress|completed|canceled (empty = all),
/// `limit`/`offset` paginate (limit 0 = all).
#[derive(Debug, Default, Clone)]
pub struct BrowserDownloadsOptions {
    pub wait_name: String,
    pub timeout_ms: u64,
    pub filter: String,
    pub state: String,
    pub limit: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserInfo {
    pub browser_id: String,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub headless: bool,
    #[serde(default)]
    pub pid: i64,
    #[serde(default)]
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserListResponse {
    #[serde(default)]
    pub browsers: Vec<BrowserInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserStatusResponse {
    pub browser_id: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub targets: Vec<TargetInfo>,
    /// Live-view takeover mode: shared | human | agent.
    #[serde(default)]
    pub control_mode: String,
    /// Live-view presence roster — viewers plus the agent pointer slot.
    #[serde(default)]
    pub viewers: Vec<Presence>,
}

/// One participant in a live-view presence roster. Identity is
/// self-asserted display metadata — never an auth input.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Presence {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub agent: bool,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub pressed: bool,
}

/// A browser tab. Command verbs (`back`/`forward`/`reload`/`activate`) and
/// `targets` both return this shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetInfo {
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub loading: bool,
}

/// `targets` reply — `target_id` is the newly opened tab when `url` was given.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetsResponse {
    #[serde(default)]
    pub target_id: String,
    #[serde(default)]
    pub targets: Vec<TargetInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigateResponse {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: i64,
    #[serde(default)]
    pub navigated: bool,
    #[serde(default)]
    pub settled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotResponse {
    #[serde(default)]
    pub rev: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub elements: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EvaluateResponse {
    /// The expression's result, already parsed from JSON.
    #[serde(default)]
    pub value: Value,
    #[serde(default)]
    pub error: String,
    /// The expression threw — `error` carries the message.
    #[serde(default)]
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub navigated: bool,
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageResponse {
    /// base64 payload.
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// Applied downscale factor (1 = full resolution).
    #[serde(default)]
    pub scale: Option<f64>,
    /// Frame revision — feed back via `if_rev` to skip unchanged shots.
    #[serde(default)]
    pub rev: u64,
    /// `if_rev` matched the current frame — `data` is empty.
    #[serde(default)]
    pub unchanged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewResponse {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub browser_url: Option<String>,
    #[serde(default)]
    pub port: u32,
    #[serde(default)]
    pub expires_at: Option<String>,
    /// Role-scoped token when `role` was requested — share as `&vt=` on the URL.
    #[serde(default)]
    pub view_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayInfoResponse {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub depth: u32,
    #[serde(default)]
    pub dpi: u32,
    #[serde(default)]
    pub display: String,
    #[serde(default)]
    pub attached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PointerResponse {
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeysResponse {
    #[serde(default)]
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardResponse {
    #[serde(default)]
    pub text: String,
    /// base64 PNG payload when the clipboard holds an image.
    #[serde(default)]
    pub png: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopComponentInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub active: String,
    #[serde(default)]
    pub sub: String,
    #[serde(default)]
    pub result: String,
    #[serde(default)]
    pub restarts: u64,
    #[serde(default)]
    pub started_usec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopStatusResponse {
    #[serde(default)]
    pub present: bool,
    #[serde(default)]
    pub display: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub components: Vec<DesktopComponentInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopLogEntry {
    #[serde(default)]
    pub identifier: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    pub usec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopLogsResponse {
    #[serde(default)]
    pub entries: Vec<DesktopLogEntry>,
    #[serde(default)]
    pub cursor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadsResponse {
    #[serde(default)]
    pub downloads: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadGetResponse {
    #[serde(default)]
    pub entry: Value,
    /// base64 file payload — null for `meta_only`.
    #[serde(default)]
    pub data: Option<String>,
    /// SHA-256 hex digest of the file bytes — present when `want_checksum`.
    #[serde(default)]
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayStatusResponse {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub display: String,
    #[serde(default)]
    pub view_on: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaitStableResponse {
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub waited_ms: u32,
    #[serde(default)]
    pub rev: u64,
}

/// `POST .../display/act` reply — one agent step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActResponse {
    #[serde(default)]
    pub settled: bool,
    #[serde(default)]
    pub rev: u64,
    #[serde(default)]
    pub screenshot: Option<ImageResponse>,
    /// Present when the request carried `a11y` options — the tree digest
    /// fused into the same round trip as the pixels.
    #[serde(default)]
    pub a11y: Option<Value>,
}

/// A top-level window from `GET .../display/windows`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayWindowInfo {
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub window_class: String,
    #[serde(default)]
    pub instance: String,
    #[serde(default)]
    pub desktop: i32,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub states: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowsResponse {
    #[serde(default)]
    pub windows: Vec<DisplayWindowInfo>,
    /// Currently focused window id (0 = none).
    #[serde(default)]
    pub focused: u32,
}

/// An installed application (freedesktop entry).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayAppInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub generic_name: String,
    #[serde(default)]
    pub exec: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub terminal: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppsResponse {
    #[serde(default)]
    pub apps: Vec<DisplayAppInfo>,
}

/// `POST .../display/apps/launch` / `.../display/open` reply.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppLaunchResponse {
    #[serde(default)]
    pub pid: u32,
    #[serde(default)]
    pub window_id: u32,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub mime: String,
}

/// Options for [`RuntimeBrowserApi::snapshot`].
#[derive(Debug, Default)]
pub struct SnapshotOptions<'a> {
    pub target_id: &'a str,
    /// Viewport-only digest (default true in the SDKs); `false` digests
    /// the whole page.
    pub viewport_only: bool,
    /// Diff against this previous snapshot rev.
    pub rev: &'a str,
    /// Keep only elements with this ARIA role.
    pub filter_role: &'a str,
    /// Keep only elements whose name contains this substring.
    pub filter_name: &'a str,
}

/// Options for [`RuntimeBrowserApi::evaluate`].
#[derive(Debug)]
pub struct EvaluateOptions<'a> {
    pub target_id: &'a str,
    pub await_promise: bool,
    /// `isolated` (default) or `main`.
    pub world: &'a str,
    pub timeout_ms: u64,
}

/// Options for [`RuntimeBrowserApi::view`].
#[derive(Debug, Default)]
pub struct ViewOptions<'a> {
    pub target_id: &'a str,
    pub fps: u32,
    pub quality: u32,
    /// Re-mint the auth token (invalidates the prior URL).
    pub rotate_token: bool,
    /// `watch` mints a view-only link.
    pub role: &'a str,
}

/// Browser operations against `/v1/agents/runtime/<id>/browser`.
pub struct RuntimeBrowserApi<'a> {
    client: &'a ApiClient,
}

impl<'a> RuntimeBrowserApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    fn url(&self, runtime_id: &str, tail: &str) -> String {
        self.client
            .agents_url(&format!("runtime/{runtime_id}/browser{tail}"))
    }

    /// `POST .../browser/open` — `engine`/`profile_dir`/`args`/`url` are
    /// optional server-side; empty means defaults and no initial navigation.
    pub async fn open(
        &self,
        runtime_id: &str,
        options: &BrowserOpenOptions,
    ) -> Result<BrowserInfo, ApiError> {
        self.client
            .execute("runtime.browser.open", || {
                let mut body = json!({
                    "engine": if options.engine.is_empty() { "chromium" } else { options.engine.as_str() },
                    "headless": options.headless,
                });
                if !options.profile_dir.is_empty() {
                    body["profile_dir"] = options.profile_dir.clone().into();
                }
                if !options.args.is_empty() {
                    body["args"] = options.args.clone().into();
                }
                if !options.url.is_empty() {
                    body["url"] = options.url.clone().into();
                }
                if !options.block_resources.is_empty() {
                    body["block_resources"] = options.block_resources.clone().into();
                }
                if let Some(persona) = &options.persona {
                    body["persona"] = persona.clone().into();
                }
                if let Some(sign_agent_url) = &options.sign_agent_url {
                    body["sign_agent_url"] = sign_agent_url.clone().into();
                }
                if let Some(sign_key_seed) = &options.sign_key_seed {
                    body["sign_key_seed"] = sign_key_seed.clone().into();
                }
                if let Some(fp) = &options.fingerprint {
                    body["fingerprint"] = fp.clone();
                }
                if options.stealth {
                    body["stealth"] = true.into();
                }
                if let Some(domains) = &options.allowed_domains {
                    body["allowed_domains"] = domains.clone().into();
                }
                if options.ignore_cert_errors {
                    body["ignore_cert_errors"] = true.into();
                }
                if let Some(metadata) = &options.metadata {
                    body["metadata"] = serde_json::to_value(metadata).unwrap_or_else(|_| json!({}));
                }
                if let Some(key) = &options.captcha_solver_key {
                    let mut solver = json!({"key_secret_ref": key});
                    if let Some(vendor) = &options.captcha_solver_vendor {
                        solver["vendor"] = vendor.clone().into();
                    }
                    if let Some(endpoint) = &options.captcha_solver_endpoint {
                        solver["endpoint"] = endpoint.clone().into();
                    }
                    body["captcha_solver"] = solver;
                }
                self.client.post(self.url(runtime_id, "/open")).json(&body)
            })
            .await
    }

    /// `POST .../browser/<bid>/close` — replies `{"ok": true}`.
    pub async fn close(&self, runtime_id: &str, browser_id: &str) -> Result<(), ApiError> {
        self.client
            .execute("runtime.browser.close", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/close", seg(browser_id))))
                    .json(&json!({}))
            })
            .await
            .map(|_: Value| ())
    }

    /// `GET .../browser`
    pub async fn list(&self, runtime_id: &str) -> Result<BrowserListResponse, ApiError> {
        self.client
            .execute("runtime.browser.list", || {
                self.client.get(self.url(runtime_id, ""))
            })
            .await
    }

    /// `GET .../browser/<bid>/status`
    pub async fn status(
        &self,
        runtime_id: &str,
        browser_id: &str,
    ) -> Result<BrowserStatusResponse, ApiError> {
        self.client
            .execute("runtime.browser.status", || {
                self.client
                    .get(self.url(runtime_id, &format!("/{}/status", seg(browser_id))))
            })
            .await
    }

    /// `POST .../browser/<bid>/view/control` — takeover mode
    /// `shared` | `human` | `agent`. Under `human` the browser keeps
    /// answering reads but rejects agent `action` calls until the mode
    /// returns — same contract as the display plane.
    pub async fn view_control(
        &self,
        runtime_id: &str,
        browser_id: &str,
        mode: &str,
    ) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.browser.view.control", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/view/control", seg(browser_id))))
                    .json(&json!({"mode": mode}))
            })
            .await
    }

    /// `POST .../browser/<bid>/navigate`
    pub async fn navigate(
        &self,
        runtime_id: &str,
        browser_id: &str,
        url: &str,
        target_id: &str,
        wait_until: &str,
        timeout_ms: u64,
    ) -> Result<NavigateResponse, ApiError> {
        self.client
            .execute("runtime.browser.navigate", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/navigate", seg(browser_id))))
                    .json(&json!({
                        "target_id": target_id,
                        "url": url,
                        "wait_until": wait_until,
                        "timeout_ms": timeout_ms,
                    }))
            })
            .await
    }

    /// `POST .../browser/<bid>/<verb>` — back / forward / reload / activate.
    pub async fn command(
        &self,
        runtime_id: &str,
        browser_id: &str,
        verb: &str,
        target_id: &str,
    ) -> Result<TargetInfo, ApiError> {
        self.client
            .execute("runtime.browser.command", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/{}", seg(browser_id), seg(verb))))
                    .json(&json!({ "target_id": target_id }))
            })
            .await
    }

    /// `POST .../browser/<bid>/screenshot`
    pub async fn screenshot(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<ImageResponse, ApiError> {
        self.client
            .execute("runtime.browser.screenshot", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/screenshot", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// `POST .../browser/<bid>/snapshot`
    pub async fn snapshot(
        &self,
        runtime_id: &str,
        browser_id: &str,
        options: SnapshotOptions<'_>,
    ) -> Result<SnapshotResponse, ApiError> {
        self.client
            .execute("runtime.browser.snapshot", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/snapshot", seg(browser_id))))
                    .json(&json!({
                        "target_id": options.target_id,
                        "viewport_only": options.viewport_only,
                        "diff": options.rev,
                        "filter_role": options.filter_role,
                        "filter_name": options.filter_name,
                    }))
            })
            .await
    }

    /// `POST .../browser/<bid>/evaluate`
    pub async fn evaluate(
        &self,
        runtime_id: &str,
        browser_id: &str,
        expression: &str,
        options: EvaluateOptions<'_>,
    ) -> Result<EvaluateResponse, ApiError> {
        self.client
            .execute("runtime.browser.evaluate", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/evaluate", seg(browser_id))))
                    .json(&json!({
                        "target_id": options.target_id,
                        "expression": expression,
                        "await_promise": options.await_promise,
                        "timeout_ms": options.timeout_ms,
                        "world": options.world,
                    }))
            })
            .await
    }

    /// `POST .../browser/<bid>/actions/<verb>`
    pub async fn action(
        &self,
        runtime_id: &str,
        browser_id: &str,
        verb: &str,
        body: Value,
    ) -> Result<ActionResponse, ApiError> {
        self.client
            .execute("runtime.browser.action", || {
                self.client
                    .post(self.url(
                        runtime_id,
                        &format!("/{}/actions/{}", seg(browser_id), seg(verb)),
                    ))
                    .json(&body)
            })
            .await
    }

    /// `POST .../browser/<bid>/downloads` — empty body lists; `wait_name`
    /// blocks until a matching download completes.
    pub async fn downloads(
        &self,
        runtime_id: &str,
        browser_id: &str,
        list: &BrowserDownloadsOptions,
    ) -> Result<DownloadsResponse, ApiError> {
        self.client
            .execute("runtime.browser.downloads", || {
                let mut body = json!({});
                if !list.wait_name.is_empty() {
                    body["wait_name"] = list.wait_name.clone().into();
                    body["timeout_ms"] = list.timeout_ms.into();
                }
                if !list.filter.is_empty() {
                    body["filter"] = list.filter.clone().into();
                }
                if !list.state.is_empty() {
                    body["state"] = list.state.clone().into();
                }
                if list.limit != 0 {
                    body["limit"] = list.limit.into();
                }
                if list.offset != 0 {
                    body["offset"] = list.offset.into();
                }
                self.client
                    .post(self.url(runtime_id, &format!("/{}/downloads", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// `GET .../browser/<bid>/downloads/<did>` — JSON `{entry, data:<b64>}`;
    /// the route returns JSON, not raw bytes.
    pub async fn download_get(
        &self,
        runtime_id: &str,
        browser_id: &str,
        download_id: &str,
        meta_only: bool,
        want_checksum: bool,
    ) -> Result<DownloadGetResponse, ApiError> {
        let mut qs: Vec<&str> = Vec::new();
        if meta_only {
            qs.push("meta_only=true");
        }
        if want_checksum {
            qs.push("want_checksum=true");
        }
        let suffix = if qs.is_empty() {
            String::new()
        } else {
            format!("?{}", qs.join("&"))
        };
        let url = self.url(
            runtime_id,
            &format!(
                "/{}/downloads/{}{}",
                seg(browser_id),
                seg(download_id),
                suffix
            ),
        );
        self.client
            .execute("runtime.browser.download_get", || {
                self.client.get(url.clone())
            })
            .await
    }

    /// `POST .../browser/<bid>/targets/<tid>/pdf`
    pub async fn pdf(
        &self,
        runtime_id: &str,
        browser_id: &str,
        target_id: &str,
        body: Value,
    ) -> Result<ImageResponse, ApiError> {
        self.client
            .execute("runtime.browser.pdf", || {
                self.client
                    .post(self.url(
                        runtime_id,
                        &format!("/{}/targets/{}/pdf", seg(browser_id), seg(target_id)),
                    ))
                    .json(&body)
            })
            .await
    }

    /// `POST .../browser/<bid>/dialog`
    pub async fn dialog(
        &self,
        runtime_id: &str,
        browser_id: &str,
        target_id: &str,
        accept: bool,
        prompt_text: &str,
        auto_dismiss: bool,
    ) -> Result<(), ApiError> {
        self.client
            .execute("runtime.browser.dialog", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/dialog", seg(browser_id))))
                    .json(&json!({
                        "target_id": target_id,
                        "accept": accept,
                        "prompt_text": prompt_text,
                        "auto_dismiss": auto_dismiss,
                    }))
            })
            .await
            .map(|_: Value| ())
    }

    /// `POST .../browser/<bid>/targets` — empty `url` lists the tabs; a
    /// non-empty `url` opens a new tab (`activate` brings it to front).
    /// `context_id` opens the tab inside an isolated context.
    pub async fn targets(
        &self,
        runtime_id: &str,
        browser_id: &str,
        url: &str,
        activate: bool,
        context_id: &str,
    ) -> Result<TargetsResponse, ApiError> {
        self.client
            .execute("runtime.browser.targets", || {
                let mut body = json!({ "url": url, "activate": activate });
                if !context_id.is_empty() {
                    body["context_id"] = context_id.into();
                }
                self.client
                    .post(self.url(runtime_id, &format!("/{}/targets", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// `POST .../browser/<bid>/view` — mints a live-watch URL.
    /// `rotate_token` re-mints the auth token (invalidating the prior URL);
    /// `role` `watch` mints a view-only link returned in `view_token`
    /// (share as `&vt=` — those connections see frames, never inject input).
    pub async fn view(
        &self,
        runtime_id: &str,
        browser_id: &str,
        options: ViewOptions<'_>,
    ) -> Result<ViewResponse, ApiError> {
        self.client
            .execute("runtime.browser.view", || {
                let mut body = json!({
                    "target_id": options.target_id,
                    "fps": options.fps,
                    "quality": options.quality,
                    "rotate_token": options.rotate_token,
                });
                if !options.role.is_empty() {
                    body["role"] = options.role.into();
                }
                self.client
                    .post(self.url(runtime_id, &format!("/{}/view", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// `GET .../browser/{bid}/events` — SSE event page. `since` resumes
    /// strictly after that sequence (`Last-Event-ID` + `?since=`); `wait_ms`
    /// bounds the page (server default 25 s, cap 30 s). Caller consumes the
    /// stream and re-pages with the last yielded `seq`. Unbounded transport.
    pub async fn events(
        &self,
        runtime_id: &str,
        browser_id: &str,
        since: u64,
        wait_ms: u64,
    ) -> Result<reqwest::Response, ApiError> {
        let url = self.url(runtime_id, &format!("/{}/events", seg(browser_id)));
        let mut request = self
            .client
            .stream_client()
            .get(url)
            .bearer_auth(self.client.api_key().expose_secret())
            .header(reqwest::header::ACCEPT, "text/event-stream");
        if since != 0 {
            request = request
                .query(&[("since", since)])
                .header("Last-Event-ID", since.to_string());
        }
        if wait_ms != 0 {
            request = request.query(&[("wait_ms", wait_ms)]);
        }
        let resp = tokio::time::timeout(super::REQUEST_TIMEOUT, request.send())
            .await
            .map_err(|_| ApiError::Timeout)?
            .map_err(ApiError::Connection)?;
        if resp.status().is_success() {
            Ok(resp)
        } else {
            Err(ApiError::from_http(resp).await)
        }
    }

    /// `POST .../browser/{bid}/context` — isolated context → `{context_id}`.
    /// `proxy` is a proxy server URL; `storage_state` seeds the jars in the
    /// Playwright-compatible export shape.
    pub async fn context_create(
        &self,
        runtime_id: &str,
        browser_id: &str,
        proxy: &str,
        storage_state: Option<&Value>,
    ) -> Result<Value, ApiError> {
        let mut body = json!({});
        if !proxy.is_empty() {
            body["proxy"] = proxy.into();
        }
        if let Some(state) = storage_state {
            body["storage_state"] = state.clone();
        }
        self.client
            .execute("runtime.browser.context.create", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/context", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// `GET .../browser/{bid}/contexts` — caller-created contexts; the
    /// implicit default context does not list.
    pub async fn contexts(&self, runtime_id: &str, browser_id: &str) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.browser.contexts", || {
                self.client
                    .get(self.url(runtime_id, &format!("/{}/contexts", seg(browser_id))))
            })
            .await
    }

    /// `DELETE .../browser/{bid}/context/{cid}` — removes the context and its
    /// jars. The default context rejects guest-side.
    pub async fn context_delete(
        &self,
        runtime_id: &str,
        browser_id: &str,
        context_id: &str,
    ) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.browser.context.delete", || {
                self.client.delete(self.url(
                    runtime_id,
                    &format!("/{}/context/{}", seg(browser_id), seg(context_id)),
                ))
            })
            .await
    }

    /// `POST .../browser/{bid}/storage/export` — cookies + local storage →
    /// `{storage_state}`. Empty `context_id` addresses the default context.
    pub async fn storage_export(
        &self,
        runtime_id: &str,
        browser_id: &str,
        context_id: &str,
    ) -> Result<Value, ApiError> {
        let body = if context_id.is_empty() {
            json!({})
        } else {
            json!({"context_id": context_id})
        };
        self.client
            .execute("runtime.browser.storage.export", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/storage/export", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// `POST .../browser/{bid}/storage/import` — loads cookies/origins into a
    /// context. `storage_state` is the exported object or a pre-serialized
    /// JSON string.
    pub async fn storage_import(
        &self,
        runtime_id: &str,
        browser_id: &str,
        storage_state: Value,
        context_id: &str,
    ) -> Result<Value, ApiError> {
        let mut body = json!({"storage_state": storage_state});
        if !context_id.is_empty() {
            body["context_id"] = context_id.into();
        }
        self.client
            .execute("runtime.browser.storage.import", || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}/storage/import", seg(browser_id))))
                    .json(&body)
            })
            .await
    }

    /// Thin POST against `/browser/{bid}<tail>` — every wave A–D route is a
    /// body-in/JSON-out call; `op` names the metric/trace label.
    async fn post_op(
        &self,
        op: &'static str,
        runtime_id: &str,
        browser_id: &str,
        tail: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.client
            .execute(op, || {
                self.client
                    .post(self.url(runtime_id, &format!("/{}{}", seg(browser_id), tail)))
                    .json(&body)
            })
            .await
    }

    /// `POST .../browser/{bid}/emulate` — field-scoped overrides; only the
    /// keys carried in `body` change.
    pub async fn emulate(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.emulate",
            runtime_id,
            browser_id,
            "/emulate",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/intercept` — install `{rules:[...]}`.
    pub async fn intercept(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.intercept",
            runtime_id,
            browser_id,
            "/intercept",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/intercept/clear` — `{rule_ids?}`; empty clears all.
    pub async fn intercept_clear(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.intercept.clear",
            runtime_id,
            browser_id,
            "/intercept/clear",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/auth` — `{username, password?|secret_ref?, clear?}`.
    pub async fn auth(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.auth",
            runtime_id,
            browser_id,
            "/auth",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/extensions/load` — `{path}` → `{extension_id}`.
    pub async fn extension_load(
        &self,
        runtime_id: &str,
        browser_id: &str,
        path: &str,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.extension.load",
            runtime_id,
            browser_id,
            "/extensions/load",
            json!({"path": path}),
        )
        .await
    }

    /// `POST .../browser/{bid}/extensions/unload` — `{extension_id}`.
    pub async fn extension_unload(
        &self,
        runtime_id: &str,
        browser_id: &str,
        extension_id: &str,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.extension.unload",
            runtime_id,
            browser_id,
            "/extensions/unload",
            json!({"extension_id": extension_id}),
        )
        .await
    }

    /// `POST .../browser/{bid}/cdp_endpoint` — `{port?, token?}` →
    /// `{port, path, token}`.
    pub async fn cdp_endpoint(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.cdp_endpoint",
            runtime_id,
            browser_id,
            "/cdp_endpoint",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/cdp_endpoint/stop` — tears down the bridge.
    pub async fn cdp_endpoint_stop(
        &self,
        runtime_id: &str,
        browser_id: &str,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.cdp_endpoint.stop",
            runtime_id,
            browser_id,
            "/cdp_endpoint/stop",
            json!({}),
        )
        .await
    }

    /// `POST .../browser/{bid}/bidi_endpoint` — `{port?, token?}` →
    /// `{port, path, token}`; the attach point for BiDi-speaking drivers.
    pub async fn bidi_endpoint(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.bidi_endpoint",
            runtime_id,
            browser_id,
            "/bidi_endpoint",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/bidi_endpoint/stop` — tears down the endpoint.
    pub async fn bidi_endpoint_stop(
        &self,
        runtime_id: &str,
        browser_id: &str,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.bidi_endpoint.stop",
            runtime_id,
            browser_id,
            "/bidi_endpoint/stop",
            json!({}),
        )
        .await
    }

    /// `POST .../browser/{bid}/wait_control` — blocks until the control mode
    /// completes a human handoff; a timeout returns the live mode.
    pub async fn wait_control(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.wait_control",
            runtime_id,
            browser_id,
            "/wait_control",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/captcha_solve` — injects a solver-issued
    /// challenge token into the detected widget.
    pub async fn captcha_solve(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.captcha_solve",
            runtime_id,
            browser_id,
            "/captcha_solve",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/action_status` — polls or long-polls an async
    /// command handle to terminal state.
    pub async fn action_status(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.action_status",
            runtime_id,
            browser_id,
            "/action_status",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/action_cancel` — cooperative cancellation of
    /// a running command; the terminal record reads canceled.
    pub async fn action_cancel(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.action_cancel",
            runtime_id,
            browser_id,
            "/action_cancel",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/fetch` — HTTP GET through the browser's own
    /// network stack.
    pub async fn fetch(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.fetch",
            runtime_id,
            browser_id,
            "/fetch",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/pause_rules` — declarative human-handoff
    /// triggers; replace semantics.
    pub async fn pause_rules(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.pause_rules",
            runtime_id,
            browser_id,
            "/pause_rules",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/approvals` — `{message, timeout_ms?}`; parks
    /// until resolved or the timeout lapses.
    pub async fn approval_request(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.approval.request",
            runtime_id,
            browser_id,
            "/approvals",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/approvals/{aid}/resolve` — `{approved, note?}`.
    pub async fn approval_resolve(
        &self,
        runtime_id: &str,
        browser_id: &str,
        approval_id: &str,
        approved: bool,
        note: &str,
    ) -> Result<Value, ApiError> {
        let mut body = json!({"approved": approved});
        if !note.is_empty() {
            body["note"] = note.into();
        }
        self.post_op(
            "runtime.browser.approval.resolve",
            runtime_id,
            browser_id,
            &format!("/approvals/{}/resolve", seg(approval_id)),
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/content` — `{target_id, format?}`.
    pub async fn content(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.content",
            runtime_id,
            browser_id,
            "/content",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/cookies` — `{op?, context_id?, ...}`; no `op`
    /// lists, `set`/`delete`/`clear` mutate.
    pub async fn cookies(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.cookies",
            runtime_id,
            browser_id,
            "/cookies",
            body,
        )
        .await
    }

    /// `DELETE .../browser/{bid}/downloads/{did}?delete_file=`.
    pub async fn download_delete(
        &self,
        runtime_id: &str,
        browser_id: &str,
        download_id: &str,
        delete_file: bool,
    ) -> Result<Value, ApiError> {
        let suffix = if delete_file { "?delete_file=true" } else { "" };
        self.client
            .execute("runtime.browser.download.delete", || {
                self.client.delete(self.url(
                    runtime_id,
                    &format!(
                        "/{}/downloads/{}{}",
                        seg(browser_id),
                        seg(download_id),
                        suffix
                    ),
                ))
            })
            .await
    }

    /// `POST .../browser/{bid}/targets/{tid}/recording/{verb}` — per-target
    /// screencast start/stop.
    pub async fn target_recording(
        &self,
        runtime_id: &str,
        browser_id: &str,
        target_id: &str,
        verb: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        let op = if verb == "start" {
            "runtime.browser.recording.start"
        } else {
            "runtime.browser.recording.stop"
        };
        self.post_op(
            op,
            runtime_id,
            browser_id,
            &format!("/targets/{}/recording/{}", seg(target_id), verb),
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/recordings/export` — `{recording_id, dest_dir}`.
    pub async fn recording_export(
        &self,
        runtime_id: &str,
        browser_id: &str,
        recording_id: &str,
        dest_dir: &str,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.recording.export",
            runtime_id,
            browser_id,
            "/recordings/export",
            json!({"recording_id": recording_id, "dest_dir": dest_dir}),
        )
        .await
    }

    /// `POST .../browser/{bid}/profile/export` — `{dest_path?}`.
    pub async fn profile_export(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.profile.export",
            runtime_id,
            browser_id,
            "/profile/export",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/profile/import` — `{archive_path}`.
    pub async fn profile_import(
        &self,
        runtime_id: &str,
        browser_id: &str,
        archive_path: &str,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.profile.import",
            runtime_id,
            browser_id,
            "/profile/import",
            json!({"archive_path": archive_path}),
        )
        .await
    }

    /// `POST .../browser/{bid}/replay` — `{steps:[...], stop_on_fail?}`.
    pub async fn replay(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.replay",
            runtime_id,
            browser_id,
            "/replay",
            body,
        )
        .await
    }

    /// `POST .../browser/{bid}/fork` — `{count, url?}`; cohort 1–8.
    pub async fn fork(
        &self,
        runtime_id: &str,
        browser_id: &str,
        body: Value,
    ) -> Result<Value, ApiError> {
        self.post_op(
            "runtime.browser.fork",
            runtime_id,
            browser_id,
            "/fork",
            body,
        )
        .await
    }
}

/// Options for [`RuntimeDesktopApi::enable`].
#[derive(Debug, Default)]
pub struct EnableOptions<'a> {
    pub width: u32,
    pub height: u32,
    pub display: &'a str,
    pub wm: &'a str,
    /// Spawn mode override (`""` = platform default).
    pub mode: &'a str,
    /// Logical density in DPI (`0` = platform default).
    pub dpi: u32,
}

/// Display operations against `/v1/agents/runtime/<id>/display`.
pub struct RuntimeDesktopApi<'a> {
    client: &'a ApiClient,
}

/// Stream a response body to disk in constant memory — recording
/// artifacts run to multiple gigabytes at the bitrate ceiling over the
/// duration cap, so buffering whole would let one download OOM the
/// client. A failed stream removes the partial file: an incomplete
/// artifact must never masquerade as a finished download.
async fn stream_body_to_file(resp: reqwest::Response, local_path: &Path) -> anyhow::Result<()> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    if let Some(parent) = local_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut file = tokio::fs::File::create(local_path)
        .await
        .with_context(|| format!("create {}", local_path.display()))?;
    let mut stream = resp.bytes_stream();
    let result = async {
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.context("read artifact stream")?;
            file.write_all(&chunk)
                .await
                .with_context(|| format!("write {}", local_path.display()))?;
        }
        file.flush()
            .await
            .with_context(|| format!("flush {}", local_path.display()))
    }
    .await;
    if result.is_err() {
        drop(file);
        let _ = tokio::fs::remove_file(local_path).await;
    }
    result
}

impl<'a> RuntimeDesktopApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    fn url(&self, runtime_id: &str, tail: &str) -> String {
        self.client
            .agents_url(&format!("runtime/{runtime_id}/display{tail}"))
    }

    fn desktop_url(&self, runtime_id: &str, tail: &str) -> String {
        self.client
            .agents_url(&format!("runtime/{runtime_id}/desktop{tail}"))
    }

    /// `POST .../display/enable`
    pub async fn enable(
        &self,
        runtime_id: &str,
        options: EnableOptions<'_>,
    ) -> Result<DisplayStatusResponse, ApiError> {
        self.client
            .execute("runtime.display.enable", || {
                let mut body = json!({
                    "width": options.width,
                    "height": options.height,
                    "display": options.display,
                    "wm": options.wm,
                });
                if !options.mode.is_empty() {
                    body["mode"] = options.mode.into();
                }
                if options.dpi != 0 {
                    body["dpi"] = options.dpi.into();
                }
                self.client
                    .post(self.url(runtime_id, "/enable"))
                    .json(&body)
            })
            .await
    }

    /// `POST .../display/disable` — replies `{"ok": true}`.
    pub async fn disable(&self, runtime_id: &str) -> Result<(), ApiError> {
        self.client
            .execute("runtime.display.disable", || {
                self.client
                    .post(self.url(runtime_id, "/disable"))
                    .json(&json!({}))
            })
            .await
            .map(|_: Value| ())
    }

    /// `GET .../display/status`
    pub async fn status(&self, runtime_id: &str) -> Result<DisplayStatusResponse, ApiError> {
        self.client
            .execute("runtime.display.status", || {
                self.client.get(self.url(runtime_id, "/status"))
            })
            .await
    }

    /// `GET .../display/info` — live geometry as the display reports it now.
    pub async fn info(&self, runtime_id: &str) -> Result<DisplayInfoResponse, ApiError> {
        self.client
            .execute("runtime.display.info", || {
                self.client.get(self.url(runtime_id, "/info"))
            })
            .await
    }

    /// `GET .../display/position` — live pointer coordinates.
    pub async fn position(&self, runtime_id: &str) -> Result<PointerResponse, ApiError> {
        self.client
            .execute("runtime.display.position", || {
                self.client.get(self.url(runtime_id, "/position"))
            })
            .await
    }

    /// `GET .../display/keys` — key names press/hotkey accept.
    pub async fn keys(&self, runtime_id: &str) -> Result<KeysResponse, ApiError> {
        self.client
            .execute("runtime.display.keys", || {
                self.client.get(self.url(runtime_id, "/keys"))
            })
            .await
    }

    /// `POST .../display/clipboard` — `op` get|set.
    pub async fn clipboard(
        &self,
        runtime_id: &str,
        op: &str,
        text: &str,
        png_b64: &str,
    ) -> Result<ClipboardResponse, ApiError> {
        self.client
            .execute("runtime.display.clipboard", || {
                self.client
                    .post(self.url(runtime_id, "/clipboard"))
                    .json(&json!({"op": op, "text": text, "png": png_b64}))
            })
            .await
    }

    /// `POST .../display/screenshot` — the caller composes the body
    /// (format, region, fit, quality, cursor, wait-stable).
    pub async fn screenshot(
        &self,
        runtime_id: &str,
        body: Value,
    ) -> Result<ImageResponse, ApiError> {
        self.client
            .execute("runtime.display.screenshot", || {
                self.client
                    .post(self.url(runtime_id, "/screenshot"))
                    .json(&body)
            })
            .await
    }

    /// `POST .../display/mouse|keyboard/...` input ops — one typed entry
    /// point; `kind` selects the verb, `body` carries mouse/key payloads.
    /// Each op replies `{"ok": true}`.
    pub async fn input(&self, runtime_id: &str, path: &str, body: Value) -> Result<(), ApiError> {
        self.client
            .execute("runtime.display.input", || {
                self.client.post(self.url(runtime_id, path)).json(&body)
            })
            .await
            .map(|_: Value| ())
    }

    /// `POST .../display/wait_stable`
    pub async fn wait_stable(
        &self,
        runtime_id: &str,
        stable_ms: u64,
        timeout_ms: u64,
    ) -> Result<WaitStableResponse, ApiError> {
        self.client
            .execute("runtime.display.wait_stable", || {
                self.client
                    .post(self.url(runtime_id, "/wait_stable"))
                    .json(&json!({
                        "stable_ms": stable_ms,
                        "timeout_ms": timeout_ms,
                    }))
            })
            .await
    }

    /// `POST .../display/view` — mints the live-watch URL.
    /// `rotate_token` re-mints the auth token (invalidating the prior URL);
    /// `role` `watch` mints a view-only link returned in `view_token`;
    /// `window_id` streams just that window's pixels.
    pub async fn view(
        &self,
        runtime_id: &str,
        fps: u32,
        quality: u32,
        rotate_token: bool,
        role: &str,
        window_id: u32,
    ) -> Result<ViewResponse, ApiError> {
        self.client
            .execute("runtime.display.view", || {
                let mut body = json!({
                    "fps": fps,
                    "quality": quality,
                    "rotate_token": rotate_token,
                });
                if !role.is_empty() {
                    body["role"] = role.into();
                }
                if window_id != 0 {
                    body["window_id"] = window_id.into();
                }
                self.client.post(self.url(runtime_id, "/view")).json(&body)
            })
            .await
    }

    /// `POST .../display/view/stop` — stops the view server, frees the port.
    pub async fn stop_view(&self, runtime_id: &str) -> Result<(), ApiError> {
        self.client
            .execute("runtime.display.stop_view", || {
                self.client
                    .post(self.url(runtime_id, "/view/stop"))
                    .json(&json!({}))
            })
            .await
            .map(|_: Value| ())
    }

    /// `POST .../display/act` — one agent step: ordered inputs → settle →
    /// observation. `body` carries `actions`/`settle_ms`/`timeout_ms`/`observe`.
    pub async fn act(&self, runtime_id: &str, body: Value) -> Result<ActResponse, ApiError> {
        self.client
            .execute("runtime.display.act", || {
                self.client.post(self.url(runtime_id, "/act")).json(&body)
            })
            .await
    }

    /// `POST .../display/resize` — live display resize; returns live geometry.
    pub async fn resize(
        &self,
        runtime_id: &str,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> Result<DisplayInfoResponse, ApiError> {
        self.client
            .execute("runtime.display.resize", || {
                self.client
                    .post(self.url(runtime_id, "/resize"))
                    .json(&json!({"width": width, "height": height, "dpi": dpi}))
            })
            .await
    }

    /// `GET .../display/windows` — top-level windows; `window_class` filters.
    pub async fn windows(
        &self,
        runtime_id: &str,
        window_class: &str,
    ) -> Result<WindowsResponse, ApiError> {
        self.client
            .execute("runtime.display.windows", || {
                let req = self.client.get(self.url(runtime_id, "/windows"));
                if window_class.is_empty() {
                    req
                } else {
                    req.query(&[("window_class", window_class)])
                }
            })
            .await
    }

    /// `POST .../display/windows/op` — window op; `body` carries
    /// `id`/`op`/`x`/`y`/`w`/`h`. Replies the post-op window record.
    pub async fn window_op(
        &self,
        runtime_id: &str,
        body: Value,
    ) -> Result<DisplayWindowInfo, ApiError> {
        self.client
            .execute("runtime.display.window_op", || {
                self.client
                    .post(self.url(runtime_id, "/windows/op"))
                    .json(&body)
            })
            .await
    }

    /// `GET .../display/apps` — installed applications.
    pub async fn apps(&self, runtime_id: &str) -> Result<AppsResponse, ApiError> {
        self.client
            .execute("runtime.display.apps", || {
                self.client.get(self.url(runtime_id, "/apps"))
            })
            .await
    }

    /// `POST .../display/apps/launch` — launch by app id; `body` carries
    /// `app`/`uri`/`wait_window`/`timeout_ms`.
    pub async fn app_launch(
        &self,
        runtime_id: &str,
        body: Value,
    ) -> Result<AppLaunchResponse, ApiError> {
        self.client
            .execute("runtime.display.app_launch", || {
                self.client
                    .post(self.url(runtime_id, "/apps/launch"))
                    .json(&body)
            })
            .await
    }

    /// `POST .../display/open` — open a path/URL with its handler.
    pub async fn open(&self, runtime_id: &str, body: Value) -> Result<AppLaunchResponse, ApiError> {
        self.client
            .execute("runtime.display.open", || {
                self.client.post(self.url(runtime_id, "/open")).json(&body)
            })
            .await
    }

    /// `POST .../display/a11y/snapshot` — flat accessibility digest.
    /// `body` carries `scope`/`app`/`pid`/`max_depth`/`limit`/`visible_only`/
    /// `roles`/`name`/`diff`/`rev`.
    pub async fn a11y_snapshot(&self, runtime_id: &str, body: Value) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.a11y.snapshot", || {
                self.client
                    .post(self.url(runtime_id, "/a11y/snapshot"))
                    .json(&body)
            })
            .await
    }

    /// `POST .../display/a11y/find` — search the tree by `role`/`name`,
    /// optionally below `ref`, capped by `max`.
    pub async fn a11y_find(&self, runtime_id: &str, body: Value) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.a11y.find", || {
                self.client
                    .post(self.url(runtime_id, "/a11y/find"))
                    .json(&body)
            })
            .await
    }

    /// `POST .../display/a11y/action` — ref-addressed action:
    /// `op`/`ref`/`action`/`action_index`/`text`/`value`/`timeout_ms`.
    pub async fn a11y_action(&self, runtime_id: &str, body: Value) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.a11y.action", || {
                self.client
                    .post(self.url(runtime_id, "/a11y/action"))
                    .json(&body)
            })
            .await
    }

    /// `POST .../display/recordings` — start a recording. `body` carries
    /// `include` (`video`/`input`/`window`/`app`), `label`, `window_id`.
    pub async fn recording_start(&self, runtime_id: &str, body: Value) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recording.start", || {
                self.client
                    .post(self.url(runtime_id, "/recordings"))
                    .json(&body)
            })
            .await
    }

    /// `GET .../display/recordings` — active first, then completed newest-first.
    pub async fn recordings(&self, runtime_id: &str) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recordings", || {
                self.client.get(self.url(runtime_id, "/recordings"))
            })
            .await
    }

    /// `GET .../display/recordings/{rec}` — one recording's metadata with
    /// live progress merged in.
    pub async fn recording(&self, runtime_id: &str, rec_id: &str) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recording", || {
                self.client
                    .get(self.url(runtime_id, &format!("/recordings/{}", seg(rec_id))))
            })
            .await
    }

    /// `POST .../display/recordings/{rec}/stop` — finalizes the MP4 and seals
    /// the trajectory.
    pub async fn recording_stop(&self, runtime_id: &str, rec_id: &str) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recording.stop", || {
                self.client
                    .post(self.url(runtime_id, &format!("/recordings/{}/stop", seg(rec_id))))
            })
            .await
    }

    /// `POST .../display/recordings/{rec}/mark` — stamps a named mark into
    /// the recording's metadata + trajectory.
    pub async fn recording_mark(
        &self,
        runtime_id: &str,
        rec_id: &str,
        label: &str,
    ) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recording.mark", || {
                self.client
                    .post(self.url(runtime_id, &format!("/recordings/{}/mark", seg(rec_id))))
                    .json(&json!({"label": label}))
            })
            .await
    }

    /// `DELETE .../display/recordings/{rec}` — removes the recording's
    /// artifacts (rejects while recording).
    pub async fn recording_delete(
        &self,
        runtime_id: &str,
        rec_id: &str,
    ) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recording.delete", || {
                self.client
                    .delete(self.url(runtime_id, &format!("/recordings/{}", seg(rec_id))))
            })
            .await
    }

    /// `POST .../display/view/control` — takeover mode
    /// `shared` | `human` | `agent`. Under `human` the pixel plane keeps
    /// answering reads but rejects agent input until the mode returns.
    pub async fn view_control(&self, runtime_id: &str, mode: &str) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.view.control", || {
                self.client
                    .post(self.url(runtime_id, "/view/control"))
                    .json(&json!({"mode": mode}))
            })
            .await
    }

    /// `GET .../display/recordings/{rec}/{artifact}` — streams the artifact
    /// (`video` | `trajectory`) to `local_path`, creating parent dirs.
    /// `POST .../display/recordings/{rec}/archive` — copy the recording's
    /// artifacts into durable platform storage: audit evidence that survives
    /// the runtime.
    pub async fn recording_archive(
        &self,
        runtime_id: &str,
        rec_id: &str,
    ) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.display.recording.archive", || {
                self.client
                    .post(self.url(runtime_id, &format!("/recordings/{}/archive", seg(rec_id))))
                    .json(&json!({}))
            })
            .await
    }

    /// `GET /v1/agents/recordings` — the account's archive inventory.
    /// Tenant-scoped, not runtime-scoped: archives outlive their runtimes.
    pub async fn recording_archives(&self) -> Result<Value, ApiError> {
        self.client
            .execute("runtime.recordings.list", || {
                self.client.get(self.client.agents_url("recordings"))
            })
            .await
    }

    /// `GET /v1/agents/recordings/{archive}/{artifact}` — download one
    /// archived artifact (`video` or `trajectory`); works after the runtime
    /// is destroyed.
    pub async fn archive_download(
        &self,
        archive_id: &str,
        artifact: &str,
        local_path: &Path,
    ) -> anyhow::Result<()> {
        let url = self
            .client
            .agents_url(&format!("recordings/{}/{artifact}", seg(archive_id)));
        let resp = self
            .client
            .http_client()
            .get(url)
            .bearer_auth(self.client.api_key_str())
            .send()
            .await
            .context("archive artifact download request")?;
        stream_body_to_file(ApiClient::check_status(resp).await?, local_path).await
    }

    pub async fn recording_download(
        &self,
        runtime_id: &str,
        rec_id: &str,
        artifact: &str,
        local_path: &Path,
    ) -> anyhow::Result<()> {
        let url = self.url(
            runtime_id,
            &format!("/recordings/{}/{artifact}", seg(rec_id)),
        );
        let resp = self
            .client
            .http_client()
            .get(url)
            .bearer_auth(self.client.api_key_str())
            .send()
            .await
            .context("recording artifact download request")?;
        stream_body_to_file(ApiClient::check_status(resp).await?, local_path).await
    }

    /// `GET .../desktop/status` — declared components and live states.
    pub async fn desktop_status(
        &self,
        runtime_id: &str,
    ) -> Result<DesktopStatusResponse, ApiError> {
        self.client
            .execute("runtime.desktop.status", || {
                self.client.get(self.desktop_url(runtime_id, "/status"))
            })
            .await
    }

    /// `POST .../desktop/component` — `op` start|stop|restart.
    pub async fn desktop_component(
        &self,
        runtime_id: &str,
        name: &str,
        op: &str,
    ) -> Result<DesktopComponentInfo, ApiError> {
        self.client
            .execute("runtime.desktop.component", || {
                self.client
                    .post(self.desktop_url(runtime_id, "/component"))
                    .json(&json!({"name": name, "op": op}))
            })
            .await
    }

    /// `POST .../desktop/logs` — journal page; pass `next_cursor` for the next.
    pub async fn desktop_logs(
        &self,
        runtime_id: &str,
        name: &str,
        cursor: &str,
        max: u32,
        priority: &str,
    ) -> Result<DesktopLogsResponse, ApiError> {
        self.client
            .execute("runtime.desktop.logs", || {
                self.client
                    .post(self.desktop_url(runtime_id, "/logs"))
                    .json(&json!({
                        "name": name,
                        "cursor": cursor,
                        "max": max,
                        "priority": priority,
                    }))
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use httpmock::prelude::*;
    use secrecy::SecretString;
    use serde_json::json;

    use super::{ApiClient, BrowserDownloadsOptions, BrowserOpenOptions};

    const RT: &str = "11111111-2222-3333-4444-555555555555";

    fn client(server: &MockServer) -> ApiClient {
        ApiClient::new(SecretString::from("test-key"), Some(server.base_url())).unwrap()
    }

    fn path(tail: &str) -> String {
        format!("/v1/agents/runtime/{RT}/{tail}")
    }

    #[tokio::test]
    async fn snapshot_parses_the_api_reply() {
        // The API reply carries no snapshot id — only url/title/viewport/rev/elements.
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(POST).path(path("browser/b1/snapshot"));
                then.status(200).json_body(json!({
                    "url": "https://example.com/", "title": "Example Domain",
                    "viewport": {"width": 1440, "height": 900}, "rev": "3",
                    "elements": [{"ref": "e1", "tag": "a", "role": "link", "name": "Learn more"}],
                }));
            })
            .await;
        let api = client(&server);
        let r = api
            .runtime_browser()
            .snapshot(
                RT,
                "b1",
                super::SnapshotOptions {
                    viewport_only: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(r.rev, "3");
        assert_eq!(r.elements[0]["ref"], "e1");
    }

    #[tokio::test]
    async fn ok_replies_are_success_for_unit_ops() {
        // close, display disable, and display input all reply `{"ok": true}`.
        let server = MockServer::start_async().await;
        for tail in [
            "browser/b1/close",
            "display/disable",
            "display/mouse/click",
            "display/keyboard/type",
        ] {
            server
                .mock_async(|when, then| {
                    when.method(POST).path(path(tail));
                    then.status(200).json_body(json!({"ok": true}));
                })
                .await;
        }
        let api = client(&server);
        api.runtime_browser().close(RT, "b1").await.unwrap();
        let display = api.runtime_desktop();
        display.disable(RT).await.unwrap();
        display
            .input(
                RT,
                "/mouse/click",
                json!({"x": 1, "y": 2, "button": "left"}),
            )
            .await
            .unwrap();
        display
            .input(RT, "/keyboard/type", json!({"text": "hi"}))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn targets_lists_with_a_post() {
        // The route is POST-only; an empty body lists the tabs.
        let server = MockServer::start_async().await;
        let listed = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/targets"))
                    .json_body(json!({"url": "", "activate": true}));
                then.status(200).json_body(json!({
                    "target_id": "",
                    "targets": [{"target_id": "A1B2", "url": "https://example.com/"}],
                }));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .targets(RT, "b1", "", true, "")
            .await
            .unwrap();
        listed.assert_async().await;
        assert_eq!(r.targets[0].target_id, "A1B2");
    }

    #[tokio::test]
    async fn evaluate_reads_value_and_error() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(POST).path(path("browser/b1/evaluate"));
                then.status(200)
                    .json_body(json!({"value": {"n": 1}, "error": "", "is_error": false}));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .evaluate(
                RT,
                "b1",
                "({n: 1})",
                super::EvaluateOptions {
                    target_id: "",
                    await_promise: true,
                    world: "isolated",
                    timeout_ms: 30_000,
                },
            )
            .await
            .unwrap();
        assert_eq!(r.value, json!({"n": 1}));
        assert!(!r.is_error);

        let threw: super::EvaluateResponse = serde_json::from_value(json!({
            "value": null, "error": "ReferenceError: x is not defined", "is_error": true,
        }))
        .unwrap();
        assert!(threw.is_error);
        assert!(threw.error.starts_with("ReferenceError"));
    }

    #[tokio::test]
    async fn view_sends_rotate_token() {
        // `rotate_token` re-mints the watch URL's auth token server-side.
        let server = MockServer::start_async().await;
        let svc = json!({
            "url": "https://x.service.example", "service_url": "https://x.service.example/",
            "browser_url": "https://x.service.example/_ws/auth?token=t",
            "port": 9871, "expires_at": "2099-01-01T00:00:00Z",
        });
        let display_view = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("display/view"))
                    .json_body(json!({"fps": 0, "quality": 0, "rotate_token": true}));
                then.status(201).json_body(svc.clone());
            })
            .await;
        let browser_view = server
            .mock_async(|when, then| {
                when.method(POST).path(path("browser/b1/view")).json_body(
                    json!({"target_id": "", "fps": 0, "quality": 0, "rotate_token": true, "role": "watch"}),
                );
                then.status(201).json_body(svc);
            })
            .await;
        let api = client(&server);
        api.runtime_desktop()
            .view(RT, 0, 0, true, "", 0)
            .await
            .unwrap();
        api.runtime_browser()
            .view(
                RT,
                "b1",
                super::ViewOptions {
                    rotate_token: true,
                    role: "watch",
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        display_view.assert_async().await;
        browser_view.assert_async().await;
    }

    #[tokio::test]
    async fn navigate_forwards_target_wait_and_timeout() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/navigate"))
                    .json_body(json!({
                        "target_id": "T1",
                        "url": "https://example.com/",
                        "wait_until": "networkidle",
                        "timeout_ms": 12_000,
                    }));
                then.status(200).json_body(json!({
                    "url": "https://example.com/", "title": "Example",
                    "status": 200, "navigated": true, "settled": true,
                }));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .navigate(
                RT,
                "b1",
                "https://example.com/",
                "T1",
                "networkidle",
                12_000,
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert!(r.navigated);
        assert_eq!(r.status, 200);
    }

    #[tokio::test]
    async fn command_uses_the_verb_path_and_returns_target_info() {
        // The wire reply is a TargetInfo — url/title/active/loading, not a
        // navigate record.
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/back"))
                    .json_body(json!({"target_id": "T7"}));
                then.status(200).json_body(json!({
                    "target_id": "T7", "url": "https://prev.example/",
                    "title": "Prev", "type": "page",
                    "active": true, "loading": false,
                }));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .command(RT, "b1", "back", "T7")
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r.target_id, "T7");
        assert!(r.active);
        assert_eq!(r.url, "https://prev.example/");
    }

    #[tokio::test]
    async fn open_forwards_engine_profile_args_and_url() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/open"))
                    .json_body(json!({
                        "engine": "chromium",
                        "headless": true,
                        "profile_dir": "/tmp/prof",
                        "args": ["--window-size=800,600"],
                        "url": "https://example.com/",
                    }));
                then.status(200).json_body(json!({
                    "browser_id": "b9", "engine": "chromium", "headless": true,
                }));
            })
            .await;
        let b = client(&server)
            .runtime_browser()
            .open(
                RT,
                &BrowserOpenOptions {
                    engine: "chromium".into(),
                    headless: true,
                    profile_dir: "/tmp/prof".into(),
                    args: vec!["--window-size=800,600".to_string()],
                    url: "https://example.com/".into(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(b.browser_id, "b9");
    }

    #[tokio::test]
    async fn open_serializes_extras_and_omits_defaults() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST).path(path("browser/open")).json_body(json!({
                    "engine": "chromium", "headless": false,
                    "block_resources": ["image", "media"],
                    "persona": "sess-42",
                    "sign_agent_url": "https://keys.example.com/.well-known/http-message-signatures-directory",
                }));
                then.status(200).json_body(json!({
                    "browser_id": "b9", "engine": "chromium", "headless": false,
                }));
            })
            .await;
        let extras = BrowserOpenOptions {
            block_resources: vec!["image".into(), "media".into()],
            persona: Some("sess-42".into()),
            sign_agent_url: Some(
                "https://keys.example.com/.well-known/http-message-signatures-directory".into(),
            ),
            // Absent fields must not serialize — the wire shape stays
            // minimal when they are unset.
            ..Default::default()
        };
        client(&server)
            .runtime_browser()
            .open(RT, &extras)
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn standalone_endpoints_hit_their_routes() {
        let server = MockServer::start_async().await;
        let body = json!({"mode": "agent", "timeout_ms": 30000});
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/wait_control"))
                    .json_body(body.clone());
                then.status(200).json_body(json!({"mode": "agent"}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .wait_control(RT, "b1", body)
            .await
            .unwrap();
        m.assert_async().await;

        for (suffix, op_body) in [
            ("/bidi_endpoint", json!({"port": 9333})),
            ("/bidi_endpoint/stop", json!({})),
            ("/captcha_solve", json!({"token": "tok", "target_id": ""})),
            (
                "/action_status",
                json!({"command_id": "k1", "wait_ms": 5000}),
            ),
        ] {
            let m = server
                .mock_async(|when, then| {
                    when.method(POST)
                        .path(path(&format!("browser/b1{suffix}")))
                        .json_body(op_body.clone());
                    then.status(200).json_body(json!({"ok": true}));
                })
                .await;
            let c = client(&server);
            let api = c.runtime_browser();
            match suffix {
                "/bidi_endpoint" => api.bidi_endpoint(RT, "b1", op_body).await.unwrap(),
                "/bidi_endpoint/stop" => api.bidi_endpoint_stop(RT, "b1").await.unwrap(),
                "/captcha_solve" => api.captcha_solve(RT, "b1", op_body).await.unwrap(),
                _ => api.action_status(RT, "b1", op_body).await.unwrap(),
            };
            m.assert_async().await;
        }
    }

    #[tokio::test]
    async fn snapshot_forwards_all_filters_and_the_diff_rev() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/snapshot"))
                    .json_body(json!({
                        "target_id": "T1",
                        "viewport_only": false,
                        "diff": "2",
                        "filter_role": "link",
                        "filter_name": "next",
                    }));
                then.status(200).json_body(json!({
                    "url": "u", "title": "t", "rev": "3", "elements": [],
                }));
            })
            .await;
        client(&server)
            .runtime_browser()
            .snapshot(
                RT,
                "b1",
                super::SnapshotOptions {
                    target_id: "T1",
                    viewport_only: false,
                    rev: "2",
                    filter_role: "link",
                    filter_name: "next",
                },
            )
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn evaluate_forwards_target_world_and_timeout() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/evaluate"))
                    .json_body(json!({
                        "target_id": "T2",
                        "expression": "document.title",
                        "await_promise": true,
                        "timeout_ms": 5_000,
                        "world": "main",
                    }));
                then.status(200).json_body(json!({
                    "value": "Example", "error": "", "is_error": false,
                }));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .evaluate(
                RT,
                "b1",
                "document.title",
                super::EvaluateOptions {
                    target_id: "T2",
                    await_promise: true,
                    world: "main",
                    timeout_ms: 5_000,
                },
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r.value, "Example");
    }

    #[tokio::test]
    async fn action_posts_the_body_verbatim_to_the_verb_route() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/actions/fill"))
                    .json_body(json!({
                        "target_id": "T1", "selector": "#q", "text": "hi",
                        "secret_ref": "", "force": false,
                        "settle_timeout_ms": 0, "target_timeout_ms": 0,
                    }));
                then.status(200)
                    .json_body(json!({"settled": true, "url": "https://x/"}));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .action(
                RT,
                "b1",
                "fill",
                json!({
                    "target_id": "T1", "selector": "#q", "text": "hi",
                    "secret_ref": "", "force": false,
                    "settle_timeout_ms": 0, "target_timeout_ms": 0,
                }),
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert!(r.settled);
        assert_eq!(r.url, "https://x/");
    }

    #[tokio::test]
    async fn targets_with_a_url_opens_and_activates() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/targets"))
                    .json_body(json!({"url": "https://new.example/", "activate": true}));
                then.status(200).json_body(json!({
                    "target_id": "T9",
                    "targets": [{"target_id": "T9", "url": "https://new.example/", "type": "page"}],
                }));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .targets(RT, "b1", "https://new.example/", true, "")
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r.target_id, "T9");
        assert_eq!(r.targets[0].r#type, "page");
    }

    #[tokio::test]
    async fn downloads_waits_only_when_asked() {
        // With a wait_name the wait fields go on the wire; without it the
        // body stays empty so the server returns the current list.
        let server = MockServer::start_async().await;
        let listed = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/downloads"))
                    .json_body(json!({}));
                then.status(200).json_body(json!({"downloads": []}));
            })
            .await;
        let waited = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/downloads"))
                    .json_body(json!({"wait_name": "report", "timeout_ms": 60_000}));
                then.status(200).json_body(json!({
                    "downloads": [{"download_id": "d1", "filename": "report.csv"}],
                }));
            })
            .await;
        let api = client(&server);
        api.runtime_browser()
            .downloads(RT, "b1", &BrowserDownloadsOptions::default())
            .await
            .unwrap();
        let r = api
            .runtime_browser()
            .downloads(
                RT,
                "b1",
                &BrowserDownloadsOptions {
                    wait_name: "report".to_string(),
                    timeout_ms: 60_000,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        listed.assert_async().await;
        waited.assert_async().await;
        assert_eq!(r.downloads.len(), 1);
    }

    #[tokio::test]
    async fn dialog_forwards_every_flag() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/dialog"))
                    .json_body(json!({
                        "target_id": "T3", "accept": true,
                        "prompt_text": "answer", "auto_dismiss": true,
                    }));
                then.status(200).json_body(json!({"ok": true}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .dialog(RT, "b1", "T3", true, "answer", true)
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn pdf_uses_the_target_scoped_route() {
        // Target ids with path-unsafe bytes must stay inside one segment.
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/targets/T%2F1/pdf"))
                    .json_body(json!({"landscape": true}));
                then.status(200)
                    .json_body(json!({"data": "aGk=", "format": "pdf"}));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .pdf(RT, "b1", "T/1", json!({"landscape": true}))
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r.data, "aGk=");
    }

    #[tokio::test]
    async fn ids_with_path_unsafe_bytes_stay_in_one_segment() {
        // `/`, `?`, `#` in a browser or download id must not inject routes.
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(GET).path(path("browser/b%3F1/downloads/d%23x"));
                then.status(200).json_body(json!({
                    "entry": {"download_id": "d#x"}, "data": null,
                }));
            })
            .await;
        client(&server)
            .runtime_browser()
            .download_get(RT, "b?1", "d#x", false, false)
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn view_omits_an_empty_role() {
        // `role` is conditional — absent means a full-control watch link.
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/view"))
                    .json_body(json!({
                        "target_id": "T1", "fps": 15, "quality": 70,
                        "rotate_token": false,
                    }));
                then.status(201).json_body(json!({
                    "url": "https://x.service.example", "service_url": "",
                    "browser_url": "", "port": 0, "expires_at": "",
                }));
            })
            .await;
        client(&server)
            .runtime_browser()
            .view(
                RT,
                "b1",
                super::ViewOptions {
                    target_id: "T1",
                    fps: 15,
                    quality: 70,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn a11y_snapshot_posts_scope_filters_and_diff() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("display/a11y/snapshot"))
                    .json_body(json!({
                        "scope": "app", "app": "gimp", "limit": 40,
                        "diff": true, "rev": 3,
                    }));
                then.status(200)
                    .json_body(json!({"rev": "4", "elements": [], "truncated": false}));
            })
            .await;
        let r = client(&server)
            .runtime_desktop()
            .a11y_snapshot(
                RT,
                json!({"scope": "app", "app": "gimp", "limit": 40, "diff": true, "rev": 3}),
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r["rev"], "4");
    }

    #[tokio::test]
    async fn a11y_find_posts_role_name_and_ref() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST).path(path("display/a11y/find")).json_body(
                    json!({"role": "push button", "name": "save", "ref": "d7", "max": 5}),
                );
                then.status(200)
                    .json_body(json!({"rev": "2", "elements": [{"ref": "d9"}]}));
            })
            .await;
        let r = client(&server)
            .runtime_desktop()
            .a11y_find(
                RT,
                json!({"role": "push button", "name": "save", "ref": "d7", "max": 5}),
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r["elements"][0]["ref"], "d9");
    }

    #[tokio::test]
    async fn a11y_action_posts_op_ref_and_text() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("display/a11y/action"))
                    .json_body(
                        json!({"op": "type", "ref": "d3", "text": "hello", "timeout_ms": 2000}),
                    );
                then.status(200)
                    .json_body(json!({"ok": true, "settled": true, "rev": "5"}));
            })
            .await;
        let r = client(&server)
            .runtime_desktop()
            .a11y_action(
                RT,
                json!({"op": "type", "ref": "d3", "text": "hello", "timeout_ms": 2000}),
            )
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r["ok"], true);
    }

    #[tokio::test]
    async fn recordings_lists_and_recording_gets_one() {
        let server = MockServer::start_async().await;
        let list = server
            .mock_async(|when, then| {
                when.method(GET).path(path("display/recordings"));
                then.status(200).json_body(json!({
                    "recordings": [{"rec_id": "r1", "status": "recording", "label": "run"}]
                }));
            })
            .await;
        let get = server
            .mock_async(|when, then| {
                when.method(GET).path(path("display/recordings/r1"));
                then.status(200)
                    .json_body(json!({"rec_id": "r1", "status": "recording", "frames": 12}));
            })
            .await;
        let api = client(&server);
        let list_r = api.runtime_desktop().recordings(RT).await.unwrap();
        let get_r = api.runtime_desktop().recording(RT, "r1").await.unwrap();
        list.assert_async().await;
        get.assert_async().await;
        assert_eq!(list_r["recordings"][0]["rec_id"], "r1");
        assert_eq!(get_r["frames"], 12);
    }

    #[tokio::test]
    async fn recording_lifecycle_posts_to_the_right_subroutes() {
        let server = MockServer::start_async().await;
        let start = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("display/recordings"))
                    .json_body(
                        json!({"include": ["video", "input"], "label": "ep", "window_id": 7}),
                    );
                then.status(201)
                    .json_body(json!({"rec_id": "r9", "status": "recording"}));
            })
            .await;
        let mark = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("display/recordings/r9/mark"))
                    .json_body(json!({"label": "clicked"}));
                then.status(200).json_body(json!({"ok": true}));
            })
            .await;
        let stop = server
            .mock_async(|when, then| {
                when.method(POST).path(path("display/recordings/r9/stop"));
                then.status(200).json_body(json!({"status": "stopped"}));
            })
            .await;
        let delete = server
            .mock_async(|when, then| {
                when.method(DELETE).path(path("display/recordings/r9"));
                then.status(200).json_body(json!({"deleted": true}));
            })
            .await;
        let api = client(&server);
        let started = api
            .runtime_desktop()
            .recording_start(
                RT,
                json!({"include": ["video", "input"], "label": "ep", "window_id": 7}),
            )
            .await
            .unwrap();
        assert_eq!(started["rec_id"], "r9");
        api.runtime_desktop()
            .recording_mark(RT, "r9", "clicked")
            .await
            .unwrap();
        api.runtime_desktop()
            .recording_stop(RT, "r9")
            .await
            .unwrap();
        api.runtime_desktop()
            .recording_delete(RT, "r9")
            .await
            .unwrap();
        for m in [start, mark, stop, delete] {
            m.assert_async().await;
        }
    }

    #[tokio::test]
    async fn recording_ids_are_path_encoded() {
        // A hostile or malformed id must never escape the recordings path.
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(DELETE).path(path("display/recordings/a%2Fb"));
                then.status(200).json_body(json!({"deleted": true}));
            })
            .await;
        client(&server)
            .runtime_desktop()
            .recording_delete(RT, "a/b")
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn view_control_posts_the_mode() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("display/view/control"))
                    .json_body(json!({"mode": "human"}));
                then.status(200).json_body(json!({"mode": "human"}));
            })
            .await;
        let r = client(&server)
            .runtime_desktop()
            .view_control(RT, "human")
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r["mode"], "human");
    }

    #[tokio::test]
    async fn browser_view_control_posts_the_mode() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b9/view/control"))
                    .json_body(json!({"mode": "agent"}));
                then.status(200).json_body(json!({"mode": "agent"}));
            })
            .await;
        let r = client(&server)
            .runtime_browser()
            .view_control(RT, "b9", "agent")
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(r["mode"], "agent");
    }

    #[tokio::test]
    async fn context_lifecycle_hits_context_subroutes() {
        let server = MockServer::start_async().await;
        let create = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/context"))
                    .json_body(json!({"proxy": "http://p:3128", "storage_state": {"cookies": []}}));
                then.status(201).json_body(json!({"context_id": "c2"}));
            })
            .await;
        let list = server
            .mock_async(|when, then| {
                when.method(GET).path(path("browser/b1/contexts"));
                then.status(200)
                    .json_body(json!({"contexts": [{"context_id": "c2"}]}));
            })
            .await;
        let delete = server
            .mock_async(|when, then| {
                when.method(DELETE).path(path("browser/b1/context/c2"));
                then.status(200).json_body(json!({"deleted": true}));
            })
            .await;
        let api = client(&server);
        let created = api
            .runtime_browser()
            .context_create(RT, "b1", "http://p:3128", Some(&json!({"cookies": []})))
            .await
            .unwrap();
        assert_eq!(created["context_id"], "c2");
        api.runtime_browser().contexts(RT, "b1").await.unwrap();
        api.runtime_browser()
            .context_delete(RT, "b1", "c2")
            .await
            .unwrap();
        for m in [create, list, delete] {
            m.assert_async().await;
        }
    }

    #[tokio::test]
    async fn context_create_omits_empty_fields() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/context"))
                    .json_body(json!({}));
                then.status(201).json_body(json!({"context_id": "c3"}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .context_create(RT, "b1", "", None)
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn storage_export_import_round_trip() {
        let server = MockServer::start_async().await;
        let export = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/storage/export"))
                    .json_body(json!({"context_id": "c2"}));
                then.status(200).json_body(json!({
                    "storage_state": {"cookies": [{"name": "s"}], "origins": []}
                }));
            })
            .await;
        let import = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/storage/import"))
                    .json_body(json!({
                        "storage_state": {"cookies": [{"name": "s"}], "origins": []},
                        "context_id": "c3",
                    }));
                then.status(200).json_body(json!({"ok": true}));
            })
            .await;
        let api = client(&server);
        let exported = api
            .runtime_browser()
            .storage_export(RT, "b1", "c2")
            .await
            .unwrap();
        api.runtime_browser()
            .storage_import(RT, "b1", exported["storage_state"].clone(), "c3")
            .await
            .unwrap();
        export.assert_async().await;
        import.assert_async().await;
    }

    #[tokio::test]
    async fn storage_export_omits_empty_context_id() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/storage/export"))
                    .json_body(json!({}));
                then.status(200)
                    .json_body(json!({"storage_state": {"cookies": [], "origins": []}}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .storage_export(RT, "b1", "")
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn targets_sends_context_id_only_when_set() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/targets"))
                    .json_body(json!({
                        "url": "https://x.example/", "activate": true, "context_id": "c2",
                    }));
                then.status(200)
                    .json_body(json!({"targets": [], "target_id": "T9"}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .targets(RT, "b1", "https://x.example/", true, "c2")
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn events_resume_sends_since_and_last_event_id() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(GET)
                    .path(path("browser/b1/events"))
                    .query_param("since", "41")
                    .query_param("wait_ms", "10000")
                    .header("Last-Event-ID", "41")
                    .header("Accept", "text/event-stream");
                then.status(200)
                    .header("Content-Type", "text/event-stream")
                    .body("data: {\"seq\":42,\"kind\":\"nav\",\"data\":{}}\n\n");
            })
            .await;
        let resp = client(&server)
            .runtime_browser()
            .events(RT, "b1", 41, 10_000)
            .await
            .unwrap();
        assert!(resp.status().is_success());
        m.assert_async().await;
    }

    #[tokio::test]
    async fn wave_ad_routes_hit_their_paths() {
        // Every wave A-D op posts to the documented subroute with its body.
        let server = MockServer::start_async().await;
        for (method, tail) in [
            ("POST", "browser/b1/emulate"),
            ("POST", "browser/b1/intercept"),
            ("POST", "browser/b1/intercept/clear"),
            ("POST", "browser/b1/auth"),
            ("POST", "browser/b1/extensions/load"),
            ("POST", "browser/b1/extensions/unload"),
            ("POST", "browser/b1/cdp_endpoint"),
            ("POST", "browser/b1/cdp_endpoint/stop"),
            ("POST", "browser/b1/approvals"),
            ("POST", "browser/b1/approvals/a1/resolve"),
            ("POST", "browser/b1/content"),
            ("POST", "browser/b1/cookies"),
            ("POST", "browser/b1/targets/t9/recording/start"),
            ("POST", "browser/b1/targets/t9/recording/stop"),
            ("POST", "browser/b1/recordings/export"),
            ("POST", "browser/b1/profile/export"),
            ("POST", "browser/b1/profile/import"),
            ("POST", "browser/b1/replay"),
            ("POST", "browser/b1/fork"),
        ] {
            server
                .mock_async(|when, then| {
                    when.method(httpmock::Method::POST).path(path(tail));
                    then.status(200).json_body(json!({"ok": true}));
                })
                .await;
            let _ = method;
        }
        let api = client(&server);
        let b = api.runtime_browser();
        b.emulate(RT, "b1", json!({"timezone": "UTC"}))
            .await
            .unwrap();
        b.intercept(RT, "b1", json!({"rules": []})).await.unwrap();
        b.intercept_clear(RT, "b1", json!({})).await.unwrap();
        b.auth(RT, "b1", json!({"username": "u"})).await.unwrap();
        b.extension_load(RT, "b1", "/workspace/ext").await.unwrap();
        b.extension_unload(RT, "b1", "x1").await.unwrap();
        b.cdp_endpoint(RT, "b1", json!({})).await.unwrap();
        b.cdp_endpoint_stop(RT, "b1").await.unwrap();
        b.approval_request(RT, "b1", json!({"message": "ok?"}))
            .await
            .unwrap();
        b.approval_resolve(RT, "b1", "a1", true, "").await.unwrap();
        b.content(RT, "b1", json!({"target_id": "t1"}))
            .await
            .unwrap();
        b.cookies(RT, "b1", json!({})).await.unwrap();
        b.target_recording(RT, "b1", "t9", "start", json!({"fps": 8}))
            .await
            .unwrap();
        b.target_recording(RT, "b1", "t9", "stop", json!({}))
            .await
            .unwrap();
        b.recording_export(RT, "b1", "rec1", "/workspace/out")
            .await
            .unwrap();
        b.profile_export(RT, "b1", json!({"dest_path": "/p.tar"}))
            .await
            .unwrap();
        b.profile_import(RT, "b1", "/p.tar").await.unwrap();
        b.replay(RT, "b1", json!({"steps": []})).await.unwrap();
        b.fork(RT, "b1", json!({"count": 2})).await.unwrap();
    }

    #[tokio::test]
    async fn download_delete_uses_delete_verb_with_flag() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(httpmock::Method::DELETE)
                    .path(path("browser/b1/downloads/d7"))
                    .query_param("delete_file", "true");
                then.status(200).json_body(json!({"ok": true}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .download_delete(RT, "b1", "d7", true)
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn extension_unload_sends_the_extension_id() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(httpmock::Method::POST)
                    .path(path("browser/b1/extensions/unload"))
                    .json_body(json!({"extension_id": "x1"}));
                then.status(200).json_body(json!({"ok": true}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .extension_unload(RT, "b1", "x1")
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn open_sends_hardening_fields_when_set() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/open"))
                    .json_body(json!({
                        "engine": "chromium",
                        "headless": false,
                        "stealth": true,
                        "allowed_domains": "example.com,cdn.example.com",
                        "ignore_cert_errors": true,
                        "metadata": {"team": "qa"},
                    }));
                then.status(200).json_body(json!({"browser_id": "b1"}));
            })
            .await;
        let mut metadata = std::collections::BTreeMap::new();
        metadata.insert("team".to_string(), "qa".to_string());
        client(&server)
            .runtime_browser()
            .open(
                RT,
                &BrowserOpenOptions {
                    stealth: true,
                    allowed_domains: Some("example.com,cdn.example.com".to_string()),
                    ignore_cert_errors: true,
                    metadata: Some(metadata),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn open_omits_absent_hardening_fields() {
        // Absent stays absent — the server's defaults apply, never a
        // client-invented false.
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/open"))
                    .json_body(json!({"engine": "chromium", "headless": false}));
                then.status(200).json_body(json!({"browser_id": "b1"}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .open(RT, &BrowserOpenOptions::default())
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn downloads_send_filter_state_limit_offset() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/downloads"))
                    .json_body(json!({
                        "filter": "report",
                        "state": "completed",
                        "limit": 10,
                        "offset": 20,
                    }));
                then.status(200).json_body(json!({"downloads": []}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .downloads(
                RT,
                "b1",
                &BrowserDownloadsOptions {
                    filter: "report".to_string(),
                    state: "completed".to_string(),
                    limit: 10,
                    offset: 20,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn action_cancel_posts_command_id_and_grace() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/action_cancel"))
                    .json_body(json!({"command_id": "op-9", "grace_ms": 1500}));
                then.status(200)
                    .json_body(json!({"ok": true, "canceled": true}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .action_cancel(RT, "b1", json!({"command_id": "op-9", "grace_ms": 1500}))
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn fetch_posts_the_url() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/fetch"))
                    .json_body(json!({"url": "https://example.com/api"}));
                then.status(200)
                    .json_body(json!({"status": 200, "body": "OK"}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .fetch(RT, "b1", json!({"url": "https://example.com/api"}))
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn pause_rules_roundtrip_verbatim() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(path("browser/b1/pause_rules"))
                    .json_body(json!({"rules": [{"kind": "url", "pattern": "checkout"}]}));
                then.status(200).json_body(json!({"ok": true}));
            })
            .await;
        client(&server)
            .runtime_browser()
            .pause_rules(
                RT,
                "b1",
                json!({"rules": [{"kind": "url", "pattern": "checkout"}]}),
            )
            .await
            .unwrap();
        m.assert_async().await;
    }

    #[tokio::test]
    async fn download_get_threads_want_checksum() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(httpmock::Method::GET)
                    .path(path("browser/b1/downloads/d1"))
                    .query_param("want_checksum", "true");
                then.status(200).json_body(json!({
                    "entry": {"download_id": "d1"}, "data": "", "sha256": "abc",
                }));
            })
            .await;
        client(&server)
            .runtime_browser()
            .download_get(RT, "b1", "d1", false, true)
            .await
            .unwrap();
        m.assert_async().await;
    }

    // ── streaming artifact downloads ────────────────────────────────────
    //
    // The download paths move multi-gigabyte artifacts; the tests pin the
    // properties that make that safe: exact bytes across a chunked body,
    // parent-directory creation, error statuses leaving no file behind,
    // and a mid-stream truncation deleting the partial — an incomplete
    // artifact must never masquerade as a finished download.

    fn tempdir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[tokio::test]
    async fn recording_download_writes_exact_bytes_across_a_large_body() {
        // 3 MiB+ of patterned bytes — large enough that the body arrives in
        // many transport chunks, exercising the write loop end to end.
        let server = MockServer::start_async().await;
        let body: Vec<u8> = (0..(3 * 1024 * 1024 + 7))
            .map(|i| (i % 251) as u8)
            .collect();
        server
            .mock_async(|when, then| {
                when.method(httpmock::Method::GET)
                    .path(path("display/recordings/r1/video"));
                then.status(200).body(&body);
            })
            .await;
        let dir = tempdir();
        let out = dir.path().join("video.mp4");
        client(&server)
            .runtime_desktop()
            .recording_download(RT, "r1", "video", &out)
            .await
            .unwrap();
        assert_eq!(tokio::fs::read(&out).await.unwrap(), body);
    }

    #[tokio::test]
    async fn archive_download_creates_missing_parent_directories() {
        let server = MockServer::start_async().await;
        let m = server
            .mock_async(|when, then| {
                when.method(httpmock::Method::GET)
                    .path("/v1/agents/recordings/arch-9/trajectory");
                then.status(200).body("{}\n");
            })
            .await;
        let dir = tempdir();
        let out = dir.path().join("deep/nested/dir/traj.jsonl");
        client(&server)
            .runtime_desktop()
            .archive_download("arch-9", "trajectory", &out)
            .await
            .unwrap();
        m.assert_async().await;
        assert_eq!(tokio::fs::read_to_string(&out).await.unwrap(), "{}\n");
    }

    #[tokio::test]
    async fn download_error_status_leaves_no_file() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(httpmock::Method::GET)
                    .path("/v1/agents/recordings/gone/video");
                then.status(404)
                    .json_body(json!({"error": "archive not found"}));
            })
            .await;
        let dir = tempdir();
        let out = dir.path().join("video.mp4");
        let r = client(&server)
            .runtime_desktop()
            .archive_download("gone", "video", &out)
            .await;
        assert!(r.is_err());
        assert!(!out.exists());
    }

    #[tokio::test]
    async fn truncated_stream_removes_the_partial_file() {
        // A raw TCP server that promises 1 MiB, delivers a fraction, then
        // closes: the honest truncated-download shape. The client must
        // error and remove the partial — never leave it behind.
        use tokio::io::AsyncWriteExt as _;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let serve = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 1024];
            let _ = tokio::io::AsyncReadExt::read(&mut sock, &mut buf).await;
            let promised = 1024 * 1024usize;
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {promised}\r\nconnection: close\r\n\r\n"
            );
            sock.write_all(head.as_bytes()).await.unwrap();
            sock.write_all(&vec![7u8; 4096]).await.unwrap();
            // close with the body short — drop the socket
        });
        let key = secrecy::SecretString::from("test-key");
        let api = ApiClient::new(key, Some(format!("http://127.0.0.1:{port}"))).unwrap();
        let dir = tempdir();
        let out = dir.path().join("video.mp4");
        let r = api
            .runtime_desktop()
            .recording_download(RT, "r1", "video", &out)
            .await;
        serve.await.unwrap();
        assert!(r.is_err(), "a short body must error, not complete");
        assert!(!out.exists(), "the partial file must be removed");
    }
}
