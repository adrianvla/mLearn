//! A learner supplies an institution-issued access token. UserInfo and both
//! management resources are pinned to that issuer; no policy-supplied redirects.
use crate::{Runtime, execution::Failure, guest::Prepared, review::storage_failure};
use mlearn_core::{ManagedAction, Response};
use mlearn_storage::managed::{Credentials, Policy};
use reqwest::{Client, Url};
use std::time::Duration;

fn denied() -> Failure {
    Failure::Protocol("invalid_request", "Managed access denied".into())
}

fn offline(_: impl std::fmt::Display) -> Failure {
    Failure::Operation("Institution unavailable".into())
}

struct Service {
    client: Client,
    base: Url,
    token: String,
}

impl Service {
    fn new(issuer: &str, token: String) -> Result<Self, Failure> {
        let base = Url::parse(issuer).map_err(|_| denied())?;
        if issuer.len() > 1024
            || token.is_empty()
            || token.len() > 4096
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
            || base.path() != "/"
            || !(base.scheme() == "https"
                || (base.scheme() == "http" && base.host_str() == Some("127.0.0.1")))
        {
            return Err(denied());
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(offline)?;
        Ok(Self {
            client,
            base,
            token,
        })
    }

    async fn call<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: Option<String>,
    ) -> Result<T, Failure> {
        let url = self.base.join(path).map_err(|_| denied())?;
        let request = match body {
            None => self.client.get(url),
            Some(json) => self
                .client
                .post(url)
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(json),
        };
        let mut response = request
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(offline)?;
        if !response.status().is_success() {
            return Err(if response.status().is_client_error() {
                denied()
            } else {
                offline(response.status())
            });
        }
        let mut bytes = vec![];
        while let Some(chunk) = response.chunk().await.map_err(offline)? {
            if bytes.len() + chunk.len() > 512 * 1024 {
                return Err(denied());
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| denied())
    }
}

#[derive(serde::Deserialize)]
struct Identity {
    sub: String,
    iss: String,
    role: String,
}

impl Runtime {
    pub(super) fn managed(&mut self, action: ManagedAction) -> Result<Response, Failure> {
        match action {
            ManagedAction::List => (),
            ManagedAction::Disconnect { id } => self
                .store
                .disconnect_managed(&id)
                .map_err(storage_failure)?,
            ManagedAction::Consent { id, detail } => self
                .store
                .managed_consent(&id, detail)
                .map_err(storage_failure)?,
            ManagedAction::Connect { issuer, token } => {
                self.refresh_managed(Service::new(&issuer, token)?, None)?
            }
            ManagedAction::Sync { id } => {
                let auth = self
                    .store
                    .managed_credentials(&id)
                    .map_err(storage_failure)?;
                self.refresh_managed(Service::new(&auth.issuer, auth.token)?, Some(&auth.subject))?;
            }
        }
        Ok(Response::Managed {
            accounts: self.store.managed_accounts().map_err(storage_failure)?,
        })
    }

    fn refresh_managed(&mut self, service: Service, expected: Option<&str>) -> Result<(), Failure> {
        let executor = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(offline)?;
        let identity: Identity = executor.block_on(service.call("userinfo", None))?;
        if identity.role != "learner"
            || identity.sub.is_empty()
            || identity.sub.len() > 256
            || expected.is_some_and(|s| s != identity.sub)
            || identity.iss != service.base.as_str().trim_end_matches('/')
        {
            return Err(denied());
        }
        let policy: Policy = executor.block_on(service.call("management/policy", None))?;
        policy.validate().map_err(|_| denied())?;
        let auth = Credentials {
            issuer: identity.iss,
            subject: identity.sub,
            token: service.token.clone(),
        };
        // The existing trusted catalog, platform origin policy, installer and
        // Wasm limits are authoritative. Never accept code or keys from policy.
        for plugin_id in &policy.required {
            if self.installed.contains_key(plugin_id) {
                continue;
            }
            let command = self.installs.own_command(plugin_id.clone());
            if let Prepared::Work(work) = self.prepare_install(command)? {
                let result = work.run().and_then(|mut output| {
                    self.complete(&work, &mut output)
                        .map(|(response, _)| response)
                });
                self.finish_work(&work, result)?;
            }
            if !self.installed.contains_key(plugin_id) {
                return Err(Failure::Operation("Required package unavailable".into()));
            }
        }
        self.store
            .apply_managed(&auth, &policy)
            .map_err(storage_failure)?;
        let id = auth.id();
        let events = self.store.managed_queue(&id).map_err(storage_failure)?;
        if !events.is_empty() {
            let body = serde_json::to_string(&events).map_err(|_| denied())?;
            let accepted: Vec<String> =
                executor.block_on(service.call("management/evidence", Some(body)))?;
            if !accepted
                .iter()
                .map(String::as_str)
                .eq(events.iter().filter_map(|e| e["commandId"].as_str()))
            {
                return Err(denied());
            }
            self.store
                .acknowledge_managed(&id, &events)
                .map_err(storage_failure)?;
        }
        Ok(())
    }
}
