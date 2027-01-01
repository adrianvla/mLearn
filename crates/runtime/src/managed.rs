//! A learner supplies an institution-issued access token. UserInfo and both
//! management resources are pinned to that issuer; no policy-supplied redirects.
use crate::{Runtime, execution::Failure, review::storage_failure};
use mlearn_core::{ManagedAction, Response};
use mlearn_storage::managed::{Credentials, Policy};
use reqwest::{Client, Url};
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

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

/// Asks the schools, one at a time. The runtime is held only around the store, so nothing else waits
/// for a school.
#[derive(Default)]
pub(super) struct Schools {
    asking: Mutex<()>,
    #[cfg(test)]
    waiting: Mutex<Option<std::sync::mpsc::SyncSender<()>>>,
}

fn held(runtime: &Mutex<Runtime>) -> Result<MutexGuard<'_, Runtime>, Failure> {
    runtime
        .lock()
        .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
}

impl Schools {
    fn ask(&self) -> Asking<'_> {
        #[cfg(test)]
        if self.asking.try_lock().is_err()
            && let Some(waiting) = self.waiting.lock().unwrap().take()
        {
            waiting.send(()).unwrap();
        }
        let turn = self.asking.lock();
        Asking {
            _turn: turn.unwrap_or_else(PoisonError::into_inner),
        }
    }

    pub(super) fn execute(
        &self,
        runtime: &Mutex<Runtime>,
        install: &dyn Fn(&str) -> Result<(), Failure>,
        action: ManagedAction,
    ) -> Result<Response, Failure> {
        match action {
            ManagedAction::List => (),
            ManagedAction::Disconnect { id } => held(runtime)?
                .store
                .disconnect_managed(&id)
                .map_err(storage_failure)?,
            ManagedAction::Consent { id, detail } => held(runtime)?
                .store
                .managed_consent(&id, detail)
                .map_err(storage_failure)?,
            ManagedAction::Connect { issuer, token } => {
                let service = Service::new(&issuer, token)?;
                self.ask().refresh(runtime, install, &service, None)?;
            }
            ManagedAction::Sync { id } => {
                let asking = self.ask();
                let auth = held(runtime)?
                    .store
                    .managed_credentials(&id)
                    .map_err(storage_failure)?;
                let service = Service::new(&auth.issuer, auth.token)?;
                asking.refresh(runtime, install, &service, Some(&id))?;
            }
        }
        let accounts = held(runtime)?.store.managed_accounts();
        Ok(Response::Managed {
            accounts: accounts.map_err(storage_failure)?,
        })
    }
}

/// The turn to ask a school. Whoever was before may have changed the token, so a kept one is read
/// after this.
struct Asking<'a> {
    _turn: MutexGuard<'a, ()>,
}

impl Asking<'_> {
    fn refresh(
        &self,
        runtime: &Mutex<Runtime>,
        install: &dyn Fn(&str) -> Result<(), Failure>,
        service: &Service,
        connected: Option<&str>,
    ) -> Result<(), Failure> {
        let executor = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(offline)?;
        let identity: Identity = executor.block_on(service.call("userinfo", None))?;
        if identity.role != "learner"
            || identity.sub.is_empty()
            || identity.sub.len() > 256
            || identity.iss != service.base.as_str().trim_end_matches('/')
        {
            return Err(denied());
        }
        let auth = Credentials {
            issuer: identity.iss,
            subject: identity.sub,
            token: service.token.clone(),
        };
        let id = auth.id();
        if connected.is_some_and(|connected| connected != id) {
            return Err(denied());
        }
        let policy: Policy = executor.block_on(service.call("management/policy", None))?;
        policy.validate().map_err(|_| denied())?;
        // The existing trusted catalog, platform origin policy, installer and
        // Wasm limits are authoritative. Never accept code or keys from policy.
        for package_id in &policy.required {
            if !held(runtime)?.installed.contains_key(package_id) {
                install(package_id)?;
            }
        }
        let events = {
            let mut runtime = held(runtime)?;
            let installed = &runtime.installed;
            if !policy.required.iter().all(|id| installed.contains_key(id)) {
                return Err(Failure::Operation("Required package unavailable".into()));
            }
            let accounts = runtime.store.managed_accounts().map_err(storage_failure)?;
            // The learner may have left this school while it answered.
            if connected.is_some() && !accounts.iter().any(|account| account.id == id) {
                return Ok(());
            }
            runtime
                .store
                .apply_managed(&auth, &policy)
                .map_err(storage_failure)?;
            runtime.store.managed_queue(&id).map_err(storage_failure)?
        };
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
            held(runtime)?
                .store
                .acknowledge_managed(&id, &events)
                .map_err(storage_failure)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "managed_tests.rs"]
mod tests;
