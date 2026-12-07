// src/api/domains.rs — Custom domains API.
//
// Unlike most resources, domains do not live beneath /v1/agents: ownership
// verification is account-scoped, not runtime-scoped. The surface is eleven
// endpoints — five for verification challenges, six for routes.
//
// The wire contract in one paragraph: create returns a challenge carrying
// the exact TXT record to publish; verify checks the authoritative
// nameservers and reports `check_error` distinguishing "the check itself
// failed, retry" from "the token is genuinely absent, fix the DNS"; attach
// binds a hostname at or beneath a verified domain to exactly one target —
// a web service (runtime_id+port) or an agent endpoint (agent_id) — and the
// returned route carries the CNAME instruction that brings it live.

use super::{error::ApiError, types::*, ApiClient};

pub struct DomainsApi<'a> {
    client: &'a ApiClient,
}

impl<'a> DomainsApi<'a> {
    pub(crate) fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    fn domains_url(&self, path: &str) -> String {
        if path.is_empty() {
            self.client.url("v1/domains")
        } else {
            self.client.url(&format!("v1/domains/{path}"))
        }
    }

    // ── verification ───────────────────────────────────────────────────────

    /// `POST /v1/domains` — open a verification challenge. Re-creating a
    /// challenge for the same domain answers the existing one: the token
    /// never rotates out from under a tenant mid-configuration.
    pub async fn create(&self, domain: &str) -> Result<DomainVerification, ApiError> {
        let url = self.domains_url("");
        self.client
            .execute("domains.create", || {
                self.client
                    .post(url.clone())
                    .json(&serde_json::json!({ "domain": domain }))
            })
            .await
    }

    /// `GET /v1/domains`
    pub async fn list(&self) -> Result<Vec<DomainVerification>, ApiError> {
        let url = self.domains_url("");
        let env = self
            .client
            .execute::<DomainListEnvelope>("domains.list", || self.client.get(url.clone()))
            .await?;
        Ok(env.domains)
    }

    /// `GET /v1/domains/<id>`
    pub async fn get(&self, verification_id: &str) -> Result<DomainVerification, ApiError> {
        let url = self.domains_url(verification_id);
        self.client
            .execute("domains.get", || self.client.get(url.clone()))
            .await
    }

    /// `POST /v1/domains/<id>/verify` — one verification attempt against the
    /// authoritative nameservers.
    pub async fn verify(&self, verification_id: &str) -> Result<DomainVerifyResult, ApiError> {
        let url = self.domains_url(&format!("{verification_id}/verify"));
        self.client
            .execute("domains.verify", || {
                self.client.post(url.clone()).json(&serde_json::json!({}))
            })
            .await
    }

    /// `DELETE /v1/domains/<id>` — withdraw a verification. Existing routes
    /// keep serving; no new attaches are admitted.
    pub async fn delete(&self, verification_id: &str) -> Result<(), ApiError> {
        let url = self.domains_url(verification_id);
        let _: serde_json::Value = self
            .client
            .execute("domains.delete", || self.client.delete(url.clone()))
            .await?;
        Ok(())
    }

    // ── routes ─────────────────────────────────────────────────────────────

    /// `POST /v1/domains/routes` — attach a hostname to a target. The
    /// returned route carries its CNAME instructions in `dns`.
    pub async fn attach(&self, req: &DomainRouteTargetRequest) -> Result<DomainRoute, ApiError> {
        let url = self.domains_url("routes");
        self.client
            .execute("domains.route.attach", || {
                self.client.post(url.clone()).json(req)
            })
            .await
    }

    /// `GET /v1/domains/routes`
    pub async fn list_routes(&self) -> Result<Vec<DomainRoute>, ApiError> {
        let url = self.domains_url("routes");
        let env = self
            .client
            .execute::<DomainRouteListEnvelope>("domains.route.list", || {
                self.client.get(url.clone())
            })
            .await?;
        Ok(env.routes)
    }

    /// `GET /v1/domains/routes/<id>`
    pub async fn get_route(&self, route_id: &str) -> Result<DomainRoute, ApiError> {
        let url = self.domains_url(&format!("routes/{route_id}"));
        self.client
            .execute("domains.route.get", || self.client.get(url.clone()))
            .await
    }

    /// `PATCH /v1/domains/routes/<id>` — re-point to a new target with no
    /// re-verification and no certificate re-issuance. The canonical
    /// blue/green lever: deploy the replacement, re-point, traffic moves in
    /// seconds.
    pub async fn repoint(
        &self,
        route_id: &str,
        req: &DomainRouteTargetRequest,
    ) -> Result<DomainRoute, ApiError> {
        let url = self.domains_url(&format!("routes/{route_id}"));
        self.client
            .execute("domains.route.repoint", || {
                self.client.patch(url.clone()).json(req)
            })
            .await
    }

    /// `DELETE /v1/domains/routes/<id>` — detach. Reverse-order idempotent:
    /// a repeated detach converges rather than erroring.
    pub async fn detach(&self, route_id: &str) -> Result<(), ApiError> {
        let url = self.domains_url(&format!("routes/{route_id}"));
        let _: serde_json::Value = self
            .client
            .execute("domains.route.detach", || self.client.delete(url.clone()))
            .await?;
        Ok(())
    }

    /// `POST /v1/domains/routes/<id>/refresh` — nudge a route whose DNS the
    /// tenant has just configured, or recover a row in error: activation is
    /// re-attempted immediately rather than on the periodic schedule.
    pub async fn refresh(&self, route_id: &str) -> Result<DomainRoute, ApiError> {
        let url = self.domains_url(&format!("routes/{route_id}/refresh"));
        self.client
            .execute("domains.route.refresh", || {
                self.client.post(url.clone()).json(&serde_json::json!({}))
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use httpmock::prelude::*;
    use secrecy::SecretString;
    use serde_json::json;

    use super::super::types::DomainRouteTargetRequest;
    use super::super::ApiClient;

    const VID: &str = "a1b2c3d4-0000-4000-8000-000000000001";
    const RID: &str = "a1b2c3d4-0000-4000-8000-000000000002";

    fn client(server: &MockServer) -> ApiClient {
        ApiClient::new(SecretString::from("test-key"), Some(server.base_url())).unwrap()
    }

    fn verification_json() -> serde_json::Value {
        json!({
            "id": VID,
            "domain": "example.com",
            "state": "pending",
            "verification": {
                "type": "txt",
                "name": "_gravixlayer-verify.example.com",
                "value": "deadbeef0123456789abcdef01234567",
            },
            "created_at": "2026-12-07T00:00:00Z",
        })
    }

    fn route_json() -> serde_json::Value {
        json!({
            "id": RID,
            "hostname": "app.example.com",
            "state": "attaching",
            "target": {"kind": "web_service", "runtime_id": "rt-1", "port": 8080},
            "region": "us-central-1",
            "dns": {"type": "cname", "name": "app.example.com", "value": "customers.gravixlayer.app"},
            "created_at": "2026-12-07T00:00:00Z",
        })
    }

    #[tokio::test]
    async fn create_posts_the_domain_and_parses_the_challenge() {
        let server = MockServer::start_async().await;
        let mock = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path("/v1/domains")
                    .json_body(json!({"domain": "example.com"}));
                then.status(201).json_body(verification_json());
            })
            .await;
        let v = client(&server)
            .domains()
            .create("example.com")
            .await
            .unwrap();
        mock.assert_async().await;
        assert_eq!(v.id, VID);
        let dns = v.verification.expect("challenge carries instructions");
        assert_eq!(dns.name, "_gravixlayer-verify.example.com");
        assert!(!dns.value.is_empty(), "the token is the DNS instruction");
    }

    #[tokio::test]
    async fn list_unwraps_the_domains_envelope() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(GET).path("/v1/domains");
                then.status(200)
                    .json_body(json!({"domains": [verification_json()]}));
            })
            .await;
        let list = client(&server).domains().list().await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].domain, "example.com");
    }

    #[tokio::test]
    async fn get_reads_one_verification() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(GET).path(format!("/v1/domains/{VID}"));
                then.status(200).json_body(verification_json());
            })
            .await;
        let v = client(&server).domains().get(VID).await.unwrap();
        assert_eq!(v.state, "pending");
    }

    #[tokio::test]
    async fn verify_parses_check_error_in_the_incomplete_branch() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(POST).path(format!("/v1/domains/{VID}/verify"));
                let mut body = verification_json();
                body["completed"] = json!(false);
                body["records_seen"] = json!(["wrong-token"]);
                body["check_error"] = json!(false);
                then.status(200).json_body(body);
            })
            .await;
        let r = client(&server).domains().verify(VID).await.unwrap();
        assert!(!r.completed);
        assert_eq!(r.check_error, Some(false), "clean miss must surface");
        assert_eq!(r.records_seen, vec!["wrong-token"]);
        assert_eq!(r.verification.id, VID, "flattened verification fields");
    }

    #[tokio::test]
    async fn verify_inconclusive_carries_check_error_true() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(POST).path(format!("/v1/domains/{VID}/verify"));
                let mut body = verification_json();
                body["completed"] = json!(false);
                body["check_error"] = json!(true);
                then.status(200).json_body(body);
            })
            .await;
        let r = client(&server).domains().verify(VID).await.unwrap();
        assert_eq!(
            r.check_error,
            Some(true),
            "retry-vs-fix distinction is the contract"
        );
        assert!(
            r.records_seen.is_empty(),
            "nothing was read on an errored check"
        );
    }

    #[tokio::test]
    async fn verify_completed_omits_check_error() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(POST).path(format!("/v1/domains/{VID}/verify"));
                let mut body = verification_json();
                body["completed"] = json!(true);
                body["state"] = json!("verified");
                then.status(200).json_body(body);
            })
            .await;
        let r = client(&server).domains().verify(VID).await.unwrap();
        assert!(r.completed);
        assert_eq!(r.check_error, None);
    }

    #[tokio::test]
    async fn delete_withdraws_the_verification() {
        let server = MockServer::start_async().await;
        let mock = server
            .mock_async(|when, then| {
                when.method(DELETE).path(format!("/v1/domains/{VID}"));
                then.status(200).json_body(json!({"deleted": true}));
            })
            .await;
        client(&server).domains().delete(VID).await.unwrap();
        mock.assert_async().await;
    }

    #[tokio::test]
    async fn attach_posts_exactly_one_target() {
        let server = MockServer::start_async().await;
        let mock = server
            .mock_async(|when, then| {
                when.method(POST)
                    .path("/v1/domains/routes")
                    .json_body(json!({
                        "hostname": "app.example.com",
                        "runtime_id": "rt-1",
                        "port": 8080,
                        "project_id": "proj-1",
                    }));
                then.status(201).json_body(route_json());
            })
            .await;
        let req = DomainRouteTargetRequest {
            hostname: Some("app.example.com".into()),
            runtime_id: Some("rt-1".into()),
            port: Some(8080),
            agent_id: None,
            project_id: Some("proj-1".into()),
        };
        let route = client(&server).domains().attach(&req).await.unwrap();
        mock.assert_async().await;
        assert_eq!(route.state, "attaching");
        let dns = route.dns.expect("route carries CNAME instructions");
        assert_eq!(dns.value, "customers.gravixlayer.app");
        let target = route.target.expect("route carries its target");
        assert_eq!(target.runtime_id.as_deref(), Some("rt-1"));
        assert_eq!(target.port, Some(8080));
    }

    #[tokio::test]
    async fn absent_target_fields_are_not_serialised() {
        // skip_serializing_if is the wire-contract guard: a repoint carrying
        // nulls would read as "both targets present" server-side.
        let req = DomainRouteTargetRequest {
            hostname: None,
            runtime_id: None,
            port: None,
            agent_id: Some("agent-9".into()),
            project_id: None,
        };
        let v = serde_json::to_value(&req).unwrap();
        assert_eq!(v, json!({"agent_id": "agent-9"}));
    }

    #[tokio::test]
    async fn list_routes_unwraps_the_envelope() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(GET).path("/v1/domains/routes");
                then.status(200)
                    .json_body(json!({"routes": [route_json()]}));
            })
            .await;
        let routes = client(&server).domains().list_routes().await.unwrap();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].hostname, "app.example.com");
    }

    #[tokio::test]
    async fn get_repoint_detach_refresh_hit_their_paths() {
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(GET).path(format!("/v1/domains/routes/{RID}"));
                then.status(200).json_body(route_json());
            })
            .await;
        server
            .mock_async(|when, then| {
                when.method("PATCH")
                    .path(format!("/v1/domains/routes/{RID}"))
                    .json_body(json!({"agent_id": "agent-9"}));
                then.status(200).json_body(route_json());
            })
            .await;
        server
            .mock_async(|when, then| {
                when.method(POST)
                    .path(format!("/v1/domains/routes/{RID}/refresh"));
                then.status(200).json_body(route_json());
            })
            .await;
        server
            .mock_async(|when, then| {
                when.method(DELETE)
                    .path(format!("/v1/domains/routes/{RID}"));
                then.status(200).json_body(json!({"detached": true}));
            })
            .await;
        let api = client(&server);
        let got = api.domains().get_route(RID).await.unwrap();
        assert_eq!(got.id, RID);
        let req = DomainRouteTargetRequest {
            hostname: None,
            runtime_id: None,
            port: None,
            agent_id: Some("agent-9".into()),
            project_id: None,
        };
        api.domains().repoint(RID, &req).await.unwrap();
        api.domains().refresh(RID).await.unwrap();
        api.domains().detach(RID).await.unwrap();
    }

    #[tokio::test]
    async fn unbound_route_parses_empty_target() {
        // The unbound resting state is first-class: all target variants empty.
        let server = MockServer::start_async().await;
        server
            .mock_async(|when, then| {
                when.method(GET).path(format!("/v1/domains/routes/{RID}"));
                let mut body = route_json();
                body["state"] = json!("unbound");
                body["target"] = json!({"kind": "web_service"});
                then.status(200).json_body(body);
            })
            .await;
        let route = client(&server).domains().get_route(RID).await.unwrap();
        assert_eq!(route.state, "unbound");
        let target = route.target.unwrap();
        assert!(target.runtime_id.is_none() && target.agent_id.is_none() && target.port.is_none());
    }
}
