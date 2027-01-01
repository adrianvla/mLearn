use crate::Runtime;
use crate::{
    changes::Changes,
    guest::{GuestOutput, GuestWork, Prepared},
    guest_gate::{GuestGate, GuestGuard},
    log::logged,
    operation_leases::{BoundedReadError, OperationLeases},
};
use mlearn_core::{
    Failure as Told, FileProblem, Limit, Reach, Request, Response, SPEECH_MESSAGE_BYTES, Service,
    Setup, SourcePart, Thing,
};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::{
    sync::{Arc, Condvar, Mutex},
    time::Instant,
};

const CALLS_AT_ONCE: usize = 3;

#[derive(Debug, thiserror::Error)]
pub(super) enum Failure {
    /// What somebody can act on. It goes to the screen as it is.
    #[error("{0:?}")]
    Told(mlearn_core::Failure),
    /// A sentence for the log. Nobody can act on it.
    #[error("{0}")]
    Operation(String),
    #[error("Work cancelled; saved progress is unchanged")]
    Cancelled,
    #[error("Native language execution is busy; retry the action")]
    Busy,
    /// The package was asked for more than one call may cost.
    #[error("Plugin exhausted its fuel allowance")]
    Exhausted,
    #[error("{1}")]
    Protocol(&'static str, String),
}
impl From<mlearn_core::Failure> for Failure {
    fn from(told: mlearn_core::Failure) -> Self {
        Self::Told(told)
    }
}
impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self::Operation(message)
    }
}
impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self::Operation(message.into())
    }
}
impl From<serde_json::Error> for Failure {
    fn from(error: serde_json::Error) -> Self {
        Self::Operation(error.to_string())
    }
}
impl From<std::num::TryFromIntError> for Failure {
    fn from(error: std::num::TryFromIntError) -> Self {
        Self::Operation(error.to_string())
    }
}
impl From<mlearn_storage::StorageError> for Failure {
    fn from(error: mlearn_storage::StorageError) -> Self {
        match error {
            mlearn_storage::StorageError::Told(told) => Self::Told(told),
            mlearn_storage::StorageError::Conflict => Self::Told(mlearn_core::Failure::Changed {
                what: mlearn_core::Thing::Saved,
            }),
            error if error.is_disk_full() => Self::Told(mlearn_core::Failure::NoSpace),
            error => Self::Operation(error.to_string()),
        }
    }
}
#[derive(Clone)]
pub(super) struct Cancellation {
    pub(super) value: Arc<AtomicU64>,
    pub epoch: u64,
    pub(super) operation: Option<Arc<AtomicBool>>,
}
impl Cancellation {
    pub fn source(value: Arc<AtomicU64>, epoch: u64) -> Self {
        Self {
            value,
            epoch,
            operation: None,
        }
    }
    pub fn durable() -> Self {
        Self {
            value: Arc::new(AtomicU64::new(0)),
            epoch: 0,
            operation: None,
        }
    }
    pub fn check(&self) -> Result<(), Failure> {
        if self.value.load(Ordering::Relaxed) == self.epoch
            && self
                .operation
                .as_ref()
                .is_none_or(|flag| !flag.load(Ordering::Acquire))
        {
            Ok(())
        } else {
            Err(Failure::Cancelled)
        }
    }
    pub fn invoke(
        &self,
        package: &crate::Installed,
        capability: &str,
        input: serde_json::Value,
    ) -> Result<serde_json::Value, Failure> {
        self.check()?;
        if !package
            .manifest
            .capabilities
            .iter()
            .any(|c| c == capability)
        {
            return Err(Failure::Operation(
                "Selected package does not support this language operation".into(),
            ));
        }
        #[cfg(test)]
        crate::analysis::passage_tests::on_guest_call(capability, &self.value);
        let output = package.compiled.invoke_cancellable_with_operation(
            capability,
            input,
            self.value.clone(),
            self.epoch,
            self.operation.clone(),
        );
        self.check()?;
        output.map_err(|error| {
            if error.is_busy() {
                Failure::Busy
            } else if error.is_exhausted() {
                Failure::Exhausted
            } else {
                Failure::Operation(error.to_string())
            }
        })
    }
}
pub(super) struct CallPermit<'a>(&'a AtomicUsize);
impl<'a> CallPermit<'a> {
    fn of(taken: &'a AtomicUsize) -> Result<Self, Failure> {
        let active = taken.fetch_add(1, Ordering::Relaxed);
        let permit = Self(taken);
        if active >= CALLS_AT_ONCE {
            Err(Failure::Busy)
        } else {
            Ok(permit)
        }
    }
}
impl Drop for CallPermit<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Shared native scheduling boundary. Guest admission stays outside Runtime.
/// Hosts call execute on blocking workers; display coalescing stays in the client.
pub struct RuntimeExecutor {
    pub(super) runtime: Arc<Mutex<Runtime>>,
    conversations: crate::conversation_execution::ConversationOwner,
    collections: crate::collection::CollectionOwner,
    bulk: crate::material_bulk::MaterialBulkOwner,
    speech: crate::speech::SpeechOwner,
    schools: crate::managed::Schools,
    together: crate::watch_together::WatchTogetherOwner,
    devices: crate::devices::Devices,
    exchange: crate::exchange::ExchangeOwner,
    backup: crate::backup::BackupOwner,
    pub(super) guest: Arc<GuestGate>,
    operations: OperationLeases,
    admitted: AtomicUsize,
    /// Analyses of what is on the screen. They have places of their own, so other calls never take
    /// one away; the client asks for one at a time and drops what was overtaken.
    on_screen: AtomicUsize,
    cancellation: Arc<AtomicU64>,
    learner: crate::learner::Learner,
    changes: Changes,
}
impl RuntimeExecutor {
    #[cfg(test)]
    pub(crate) fn observe_material_bulk(
        &self,
    ) -> (
        std::sync::mpsc::Receiver<u32>,
        std::sync::mpsc::SyncSender<()>,
    ) {
        self.bulk.observe()
    }

    #[cfg(test)]
    pub(crate) fn observe_collection(
        &self,
    ) -> (
        std::sync::mpsc::Receiver<u32>,
        std::sync::mpsc::SyncSender<()>,
    ) {
        self.collections.observe()
    }

    #[cfg(test)]
    pub(crate) fn observe_generation(
        &self,
    ) -> (
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Receiver<()>,
    ) {
        self.conversations.observe()
    }

    pub fn new(runtime: Runtime) -> Self {
        let cancellation = runtime.cancellation_handle();
        let changes = runtime.changes();
        let executor = Self {
            learner: runtime.learner.learner.clone(),
            guest: Arc::clone(&runtime.guest),
            runtime: Arc::new(Mutex::new(runtime)),
            conversations: crate::conversation_execution::ConversationOwner::default(),
            collections: crate::collection::CollectionOwner::new(&changes),
            bulk: crate::material_bulk::MaterialBulkOwner::default(),
            speech: crate::speech::SpeechOwner::default(),
            schools: crate::managed::Schools::default(),
            together: crate::watch_together::WatchTogetherOwner::configured(&changes),
            devices: crate::devices::Devices::new(&changes),
            exchange: crate::exchange::ExchangeOwner::new(&changes),
            backup: crate::backup::BackupOwner::default(),
            operations: OperationLeases::default(),
            admitted: AtomicUsize::new(0),
            on_screen: AtomicUsize::new(0),
            changes,
            cancellation,
        };
        executor.exchange.wake(&executor.runtime);
        executor
    }
    pub fn cancellation_handle(&self) -> Arc<AtomicU64> {
        self.cancellation.clone()
    }
    /// The sample letters of every installed package in this writing, for a host that looks for its font.
    ///
    /// # Errors
    /// The runtime stopped in the middle of another request.
    pub fn letters_of(&self, writing: &mlearn_core::history::WritingTag) -> Result<String, String> {
        let runtime = self.runtime.lock().map_err(|_| "The runtime has stopped")?;
        let manifests = runtime.installed.values().map(|package| &package.manifest);
        Ok(manifests
            .filter(|manifest| manifest.writing.as_ref() == Some(writing))
            .filter_map(|manifest| manifest.letters.as_deref())
            .collect())
    }
    /// Canonical source cancellation also wakes queued scoped reads.
    pub fn cancel_source_open(&self) {
        self.cancellation.fetch_add(1, Ordering::Relaxed);
        self.guest.notify_source_change();
    }
    /// Register a fresh native identity without taking a heavy call permit.
    pub fn begin_bounded_read(&self) -> Result<String, BoundedReadError> {
        self.operations.begin(&self.cancellation, Instant::now())
    }
    /// Signal host teardown without claiming drainage; running leases remain charged.
    ///
    /// # Errors
    /// Returns a poisoned operation-registry error.
    pub fn cancel_scoped_operations(&self) -> Result<(), BoundedReadError> {
        for lease in self.operations.cancel_all()?.into_iter().flatten() {
            self.guest.notify_operation(&lease.wake);
        }
        self.changes.release();
        Ok(())
    }
    /// Signal one read and join its real cleanup, independently of heavy permits.
    pub fn cancel_bounded_read(&self, id: &str) -> Result<(), BoundedReadError> {
        let _control = self.operations.control()?;
        if let Some(lease) = self.operations.cancel(id)? {
            self.guest.notify_operation(&lease.wake);
            lease.join()?;
        }
        Ok(())
    }
    pub fn execute_bounded_read(&self, id: &str, request: &str) -> String {
        let claimed = match self
            .operations
            .claim(id, &self.cancellation, Instant::now())
        {
            Ok(claimed) => claimed,
            Err(error) => return encode(Err(error.into())),
        };
        self.execute_claimed(claimed, request, false)
    }

    /// Register only this immutable captured response, independently of source epochs.
    ///
    /// # Errors
    /// Rejects invalid commands and exhausted operation reservations.
    pub fn begin_review_validation(&self, request: &str) -> Result<String, BoundedReadError> {
        self.operations.begin_validation(
            Self::validation_identity(request)?,
            &self.cancellation,
            Instant::now(),
        )
    }

    /// Cancels only a validation reservation and acknowledges actual worker drainage.
    ///
    /// # Errors
    /// Rejects a foreign operation scope, invalid handle, or busy control admission.
    pub fn cancel_review_validation(&self, id: &str) -> Result<(), BoundedReadError> {
        let _control = self.operations.control()?;
        if let Some(lease) = self.operations.cancel_validation(id)? {
            self.guest.notify_operation(&lease.wake);
            lease.join()?;
        }
        Ok(())
    }

    pub fn execute_review_validation(&self, id: &str, request: &str) -> String {
        let identity = match Self::validation_identity(request) {
            Ok(identity) => identity,
            Err(error) => return encode(Err(error.into())),
        };
        let claimed =
            match self
                .operations
                .claim_validation(id, identity, &self.cancellation, Instant::now())
            {
                Ok(claimed) => claimed,
                Err(error) => return encode(Err(error.into())),
            };
        self.execute_claimed(claimed, request, true)
    }

    fn validation_identity(request: &str) -> Result<[u8; 32], BoundedReadError> {
        use sha2::{Digest, Sha256};
        let request = parse(request).map_err(|_| BoundedReadError::InvalidValidation)?;
        if !matches!(
            request,
            Request::Review {
                command: mlearn_core::ReviewCommand::CaptureResponse { .. }
            }
        ) {
            return Err(BoundedReadError::InvalidValidation);
        }
        let bytes =
            serde_json::to_vec(&request).map_err(|_| BoundedReadError::InvalidValidation)?;
        Ok(Sha256::digest(bytes).into())
    }

    fn execute_claimed(
        &self,
        claimed: crate::operation_leases::Claimed<'_>,
        request: &str,
        validation: bool,
    ) -> String {
        let cancellation = claimed.lease.cancellation(Arc::clone(&self.cancellation));
        // This inner scope drops the heavy permit and every execution owner
        // before Claimed removes the lease and acknowledges its cancellation.
        let result = (|| {
            let _permit = self.admit()?;
            #[cfg(test)]
            bounded_read_tests::hold(bounded_read_tests::Point::Claimed);
            cancellation.check()?;
            let request = parse(request)?;
            if !validation
                && !matches!(
                    request,
                    Request::Related { .. }
                        | Request::PrepareSourcePractice { .. }
                        | Request::PreviewMaterialPractice { .. }
                        | Request::PrepareWordSync { .. }
                        | Request::Evidence { .. }
                        | Request::Progress { .. }
                        | Request::StorageUsage
                        | Request::SearchDocument { .. }
                )
            {
                return Err(Failure::Protocol(
                    "invalid_bounded_read",
                    "Request is not an operation-scoped bounded read".into(),
                ));
            }
            self.execute_request_scoped(request, Some((&cancellation, &claimed.lease.wake)))
        })();
        let response = encode(result);
        drop(claimed);
        response
    }
    pub(super) fn admit(&self) -> Result<CallPermit<'_>, Failure> {
        CallPermit::of(&self.admitted)
    }
    pub fn execute(&self, request: &str) -> String {
        let request = parse(request);
        if matches!(request, Ok(Request::LearnerReady)) {
            // It only waits, for seconds at times, so it takes the place of no other call.
            let ready = self.learner.is_ready();
            return encode(Ok(Response::LearnerReady { ready }));
        }
        if let Ok(Request::NextChange { topic, after }) = request {
            let count = self.changes.next(topic, after);
            return encode(Ok(Response::Change { topic, count }));
        }
        // A school may take long to answer, and the state of a room is in memory, so they take the
        // place of no other call either.
        let _permit = match request {
            Ok(
                Request::Managed { .. }
                | Request::WatchTogether {
                    command: mlearn_core::WatchTogetherCommand::State,
                },
            ) => None,
            _ => {
                let is_seen = request.as_ref().is_ok_and(is_on_screen);
                let places = if is_seen { &self.on_screen } else { &self.admitted };
                match CallPermit::of(places) {
                    Ok(permit) => Some(permit),
                    Err(error) => return encode(Err(error)),
                }
            }
        };
        let result = request.and_then(|request| self.execute_request(request));
        if matches!(result, Ok(Response::PackageRemoved { .. })) {
            self.exchange.wake(&self.runtime);
        }
        let response = encode(result);
        self.learner.wake(None);
        response
    }
    fn execute_request(&self, request: Request) -> Result<Response, Failure> {
        self.execute_request_scoped(request, None)
    }
    fn execute_request_scoped(
        &self,
        request: Request,
        scoped: Option<(&Cancellation, &Arc<Condvar>)>,
    ) -> Result<Response, Failure> {
        if let Some((cancellation, _)) = scoped {
            cancellation.check()?;
        }
        let request = match request {
            Request::MaterialBulk { command } => {
                return self.bulk.execute(&self.runtime, &self.guest, command);
            }
            Request::PrepareCollection { command } => {
                return self
                    .collections
                    .prepare(&self.runtime, &self.guest, command);
            }
            Request::CollectionPreparationStatus { command_id } => {
                return self.collections.status(command_id.as_deref(), false);
            }
            Request::CancelCollectionPreparation { command_id } => {
                return self.collections.status(Some(&command_id), true);
            }
            Request::Speech { command } => {
                return self.speech.execute(&self.runtime, command);
            }
            Request::Managed { action } => {
                let install = |plugin_id: &str| self.install_own(plugin_id);
                return self.schools.execute(&self.runtime, &install, action);
            }
            Request::Devices { command } => {
                let result = self.devices.execute(&self.runtime, command);
                // A setup or an answer from another device may have arrived.
                self.exchange.wake(&self.runtime);
                return result;
            }
            Request::WatchTogether { command } => {
                return self.together.execute(command, &|id| {
                    self.runtime
                        .lock()
                        .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?
                        .store
                        .find_source(id)
                        .map_err(|error| Failure::Operation(error.to_string()))
                });
            }
            Request::Backup { command } => {
                return self.backup.execute(&self.runtime, &self.exchange, command);
            }
            Request::WhatIs { paths } => {
                return Ok(Response::FileKind {
                    kind: crate::files::what_is(&paths),
                });
            }
            Request::Exchange { command } => {
                let result = self.exchange.execute(&self.runtime, &self.guest, command);
                self.exchange.wake(&self.runtime);
                return result;
            }
            Request::Conversation { command } => match command {
                command @ (mlearn_core::ConversationCommand::AnalyzeVisibleMessages { .. }
                | mlearn_core::ConversationCommand::AnalyzeMessageSource { .. }) => {
                    Request::Conversation { command }
                }
                command => return self.conversations.execute(self.runtime.clone(), command),
            },
            request => request,
        };
        let started = std::env::var_os("MLEARN_PLUGIN_METRICS")
            .is_some()
            .then(Instant::now);
        let epoch = scoped.map_or_else(
            || self.cancellation.load(Ordering::Relaxed),
            |(cancellation, _)| cancellation.epoch,
        );
        let admission = if guest_bearing(&request) {
            // Background refresh must not queue behind a user action. Foreground
            // lookup/claims wait for current analysis without owning Runtime;
            // the shared three-call permit still bounds all waiting workers.
            Some(if let Some((cancellation, wake)) = scoped {
                self.guest.lock_cancellable(cancellation, wake)?
            } else if is_on_screen(&request) {
                let cancellation = Cancellation::source(Arc::clone(&self.cancellation), epoch);
                self.guest.lock_cancellable(&cancellation, &Arc::default())?
            } else if matches!(
                request,
                Request::InspectItems { .. } | Request::ItemSummaries { .. }
            ) {
                self.guest.try_lock()?
            } else {
                self.guest.lock().map_err(|_| {
                    Failure::Operation("Native guest admission lock poisoned".into())
                })?
            })
        } else {
            None
        };
        let admitted_at = started.map(|start| start.elapsed()).unwrap_or_default();
        if let Some((cancellation, _)) = scoped {
            cancellation.check()?;
        }
        let prepared = {
            let mut runtime = self
                .runtime
                .lock()
                .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?;
            match scoped {
                Some((cancellation, _)) => {
                    cancellation.check()?;
                    runtime.prepare_cancellable(request, cancellation.clone())?
                }
                None => runtime.prepare(request, epoch)?,
            }
        };
        if let Some(started) = started {
            let capability = match &prepared {
                Prepared::Immediate(_) => "metadata",
                Prepared::Work(work) => work.capability(),
            };
            eprintln!(
                "runtime-work owner=executor capability={capability:?} phase=prepare admission_us={} preparation_us={}",
                admitted_at.as_micros(),
                started.elapsed().saturating_sub(admitted_at).as_micros()
            );
        }
        match prepared {
            Prepared::Immediate(response) => {
                #[cfg(test)]
                if scoped.is_some() {
                    bounded_read_tests::hold(bounded_read_tests::Point::Immediate);
                }
                if let Some((cancellation, _)) = scoped {
                    cancellation.check()?;
                }
                Ok(*response)
            }
            Prepared::Work(work) => self.run(&work, admission),
        }
    }
    /// A package that the app needs without anybody having asked for it.
    fn install_own(&self, plugin_id: &str) -> Result<(), Failure> {
        let prepared = {
            let runtime = self
                .runtime
                .lock()
                .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?;
            runtime.prepare_install(runtime.installs.own_command(plugin_id.into()))?
        };
        match prepared {
            Prepared::Immediate(_) => Ok(()),
            Prepared::Work(work) => self.run(&work, None).map(|_| ()),
        }
    }
    fn run(&self, work: &GuestWork, admission: Option<GuestGuard<'_>>) -> Result<Response, Failure> {
        let started = std::env::var_os("MLEARN_PLUGIN_METRICS")
            .is_some()
            .then(Instant::now);
        let output = work.run();
        if let Some(started) = started {
            eprintln!(
                "runtime-work owner=executor capability={:?} phase=guest elapsed_us={} success={}",
                work.capability(),
                started.elapsed().as_micros(),
                output.is_ok()
            );
        }
        drop(admission);
        let completion_started = started.map(|_| Instant::now());
        let result = (|| {
            let mut output = output?;
            // Real guest results and their Arc owners remain outside the Runtime guard.
            #[cfg(test)]
            crate::watch::source_execution_tests::hold_guest_result(work.capability());
            self.publish(work, &mut output)
        })();
        let result = self
            .runtime
            .lock()
            .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))
            .and_then(|mut runtime| runtime.finish_work(work, result));
        if matches!(work, GuestWork::Install { .. }) {
            self.exchange.wake(&self.runtime);
        }
        if let Some(completion_started) = completion_started {
            // Includes authoritative Knowledge projection and durable completion.
            eprintln!(
                "runtime-work owner=executor capability={:?} phase=completion elapsed_us={} success={}",
                work.capability(),
                completion_started.elapsed().as_micros(),
                result.is_ok()
            );
        }
        result
    }
    fn publish(&self, work: &GuestWork, output: &mut GuestOutput) -> Result<Response, Failure> {
        let completion = {
            let mut runtime = self
                .runtime
                .lock()
                .map_err(|_| Failure::Operation("Native runtime lock poisoned".into()))?;
            runtime.complete(work, output)
        };
        let (response, retired) = completion?;
        // The last compiled owner may wait for the global guest slot in Drop.
        drop(retired);
        Ok(response)
    }
}
/// The words of what the learner looks at. This waits for its turn and is not refused.
fn is_on_screen(request: &Request) -> bool {
    matches!(
        request,
        Request::AnalyzeSource { .. }
            | Request::AnalyzeTranscript { .. }
            | Request::AnalyzeDocument { .. }
            | Request::AnalyzeOcr { .. }
            | Request::Conversation {
                command: mlearn_core::ConversationCommand::AnalyzeVisibleMessages { .. }
                    | mlearn_core::ConversationCommand::AnalyzeMessageSource { .. }
            }
    )
}
fn guest_bearing(request: &Request) -> bool {
    match request {
        // An installation takes the guest by itself, once the package has arrived.
        Request::InstallPackage { .. }
        | Request::Managed { .. }
        | Request::Devices { .. }
        | Request::Speech { .. }
        | Request::WatchTogether { .. }
        | Request::Exchange { .. }
        | Request::WhatIs { .. }
        | Request::Backup { .. } => false,
        Request::Conversation { command } => matches!(
            command,
            mlearn_core::ConversationCommand::AnalyzeVisibleMessages { .. }
                | mlearn_core::ConversationCommand::AnalyzeMessageSource { .. }
        ),
        Request::Review { command } => {
            matches!(command, mlearn_core::ReviewCommand::CaptureResponse { .. })
        }
        Request::OpenSource { .. }
        | Request::ImportImageCollection { .. }
        | Request::AnalyzeOcr { .. }
        | Request::PostprocessOcr { .. }
        | Request::OpenDocument { .. }
        | Request::SetDocumentLanguage { .. }
        | Request::AnalyzeDocument { .. }
        | Request::CreateMaterial { .. }
        | Request::CaptureMaterials { .. }
        | Request::SetSourceLanguage { .. }
        | Request::AnalyzeSource { .. }
        | Request::AnalyzeTranscript { .. }
        | Request::DescribeLanguage { .. }
        | Request::LookUp { .. }
        | Request::Tap { .. }
        | Request::PrepareSourcePractice { .. }
        | Request::PreviewMaterialPractice { .. }
        | Request::Related { .. }
        | Request::InspectItems { .. }
        | Request::ItemSummaries { .. }
        | Request::InvokePlugin { .. } => true,
        Request::Collection { .. }
        | Request::PrepareWordSync { .. }
        | Request::PlanGoals
        | Request::StorageUsage
        | Request::Progress { .. }
        | Request::LearnerReady
        | Request::NextChange { .. }
        | Request::LinkChances { .. }
        | Request::Learning
        | Request::LearningDecision { .. }
        | Request::SavePlanGoal { .. }
        | Request::RemovePlanGoal { .. }
        | Request::PlanCoverage { .. }
        | Request::PrepareAssessment { .. }
        | Request::AssessmentResult { .. }
        | Request::RefreshMaterialCollection { .. }
        | Request::CreateCollectionSelection { .. }
        | Request::CollectionSelection { .. }
        | Request::CollectionSelections
        | Request::CollectionSelectionMembership { .. }
        | Request::CollectionSelectionPage { .. }
        | Request::ReleaseCollectionSelection { .. }
        | Request::PrepareCollection { .. }
        | Request::CollectionPreparationStatus { .. }
        | Request::CancelCollectionPreparation { .. }
        | Request::Snapshot
        | Request::ImagePage { .. }
        | Request::ImageReaderSettings { .. }
        | Request::SaveImageReaderSettings { .. }
        | Request::ImagePageLocation { .. }
        | Request::PlanOcr { .. }
        | Request::OcrRecovery { .. }
        | Request::CompleteOcr { .. }
        | Request::CancelOcr { .. }
        | Request::ReadOcr { .. }
        | Request::OcrEvidence { .. }
        | Request::CorrectOcr { .. }
        | Request::ResumeDocument { .. }
        | Request::RecentDocuments
        | Request::DocumentWindow { .. }
        | Request::DocumentPassages { .. }
        | Request::DocumentContents { .. }
        | Request::SearchDocument { .. }
        | Request::ReturnSourceAnchor { .. }
        | Request::CheckpointDocument { .. }
        | Request::DocumentResource { .. }
        | Request::ReviewSession { .. }
        | Request::ReviewSessions
        | Request::ReturnReviewSource { .. }
        | Request::PlanMaterialMedia { .. }
        | Request::MaterialMedia { .. }
        | Request::Materials { .. }
        | Request::Material { .. }
        | Request::MaterialProposals { .. }
        | Request::MaterialGeneration { .. }
        | Request::MaterialGenerations { .. }
        | Request::CollectMaterialGeneration { .. }
        | Request::MaterialProposal { .. }
        | Request::SuggestMaterial { .. }
        | Request::ReviewMaterialProposal { .. }
        | Request::ReturnMaterialProposalSource { .. }
        | Request::RemoveMaterial { .. }
        | Request::MaterialBulk { .. }
        | Request::MaterialEligibility { .. }
        | Request::SetCaptureExclusion { .. }
        | Request::ReturnMaterialSource { .. }
        | Request::RecentSources
        | Request::AvailablePackages
        | Request::ResumeSource { .. }
        | Request::AttachSubtitles { .. }
        | Request::AttachEmbeddedSubtitles { .. }
        | Request::SourceWindow { .. }
        | Request::SavePosition { .. }
        | Request::Transcript { .. }
        | Request::CuePosition { .. }
        | Request::SetSubtitleOffset { .. }
        | Request::AlignSubtitleOffset { .. }
        | Request::SetPlaybackRate { .. }
        | Request::SourceTracks { .. }
        | Request::SetAudioTrack { .. }
        | Request::SetInspectionTrigger { .. }
        | Request::Meet { .. }
        | Request::KeepMeeting { .. }
        | Request::SaveKeptMeetings
        | Request::Evidence { .. }
        | Request::SaveTheme { .. }
        | Request::SaveInlineLevelScale { .. }
        | Request::SaveStarCollapse { .. }
        | Request::ChooseLearningLanguage { .. }
        | Request::ChooseInterfaceLanguage { .. }
        | Request::ShowPageRail { .. }
        | Request::PackageInstallStatus { .. }
        | Request::CurrentPackageInstall
        | Request::RemovePackage { .. }
        | Request::CancelPackageInstall { .. } => false,
        Request::UpdateMaterial { command } => command.content.item_id.is_some(),
    }
}
pub(super) fn parse(request: &str) -> Result<Request, Failure> {
    let too_large = |limit: usize| {
        let message = format!("Request exceeds {} KiB", limit / 1024);
        Failure::Protocol("request_too_large", message)
    };
    if request.len() > SPEECH_MESSAGE_BYTES {
        return Err(too_large(SPEECH_MESSAGE_BYTES));
    }
    let parsed: Request = serde_json::from_str(request)
        .map_err(|e| Failure::Protocol("invalid_request", e.to_string()))?;
    if request.len() > parsed.byte_limit() {
        return Err(too_large(parsed.byte_limit()));
    }
    Ok(parsed)
}
pub(super) fn encode(result: Result<Response, Failure>) -> String {
    let response = result.unwrap_or_else(|error| error_response(&error));
    let encoded =
        serde_json::to_string(&response).expect("Runtime response types are JSON serializable");
    if encoded.len() > response.byte_limit() {
        let too_large = Failure::Protocol("response_too_large", "The answer is too large".into());
        return serde_json::to_string(&error_response(&too_large))
            .expect("Runtime response types are JSON serializable");
    }
    encoded
}
/// Every failure leaves through here. Only what somebody can act on goes to the screen with its values;
/// the sentence of anything else stays in the log.
pub(super) fn error_response(error: &Failure) -> Response {
    let failure = match error {
        Failure::Told(told) => told.clone(),
        Failure::Cancelled => Told::Cancelled,
        Failure::Busy => Told::Busy,
        Failure::Protocol(code, message) => {
            // Also of what the learner can act on, the log knows more than the screen says.
            let bug = logged(code, message);
            coded(code).unwrap_or(bug)
        }
        Failure::Operation(sentence) => logged("operation", sentence),
        Failure::Exhausted => logged("exhausted", &error.to_string()),
    };
    let code = match error {
        Failure::Protocol(code, _) => code,
        _ => named(&failure),
    };
    Response::Error {
        code: code.into(),
        failure,
    }
}

/// The codes that are not kinds yet. Each family takes its own out of here.
fn coded(code: &str) -> Option<Told> {
    Some(match code {
        "conflict" => Told::Changed { what: Thing::Saved },
        "stale_authored_preview" => Told::Changed {
            what: Thing::Preview,
        },
        "exchange_stale" => Told::Changed { what: Thing::File },
        "not_found" => Told::Missing {
            what: Thing::Package,
        },
        "party_not_found" => Told::Missing {
            what: Thing::WatchParty,
        },
        "not_in_session" => Told::Missing {
            what: Thing::Session,
        },
        "source_missing" => Told::SourceMissing {
            part: SourcePart::Original,
        },
        "getting_ready" => Told::NotReady,
        "speech_unavailable" => Told::NeedsSetup { what: Setup::Voice },
        "anki_unconfigured" => Told::NeedsSetup {
            what: Setup::AnkiTarget,
        },
        "anki_no_setup" => Told::NeedsSetup {
            what: Setup::AnkiNotes,
        },
        "exchange_package" => Told::NeedsSetup {
            what: Setup::Language,
        },
        "provider_unavailable" => unreachable(Service::Provider, Reach::Silent),
        "watch_together_unavailable" => unreachable(Service::WatchTogether, Reach::NotHere),
        "watch_together_unreachable" => unreachable(Service::WatchTogether, Reach::Silent),
        "rate_limited" => unreachable(Service::WatchTogether, Reach::TooFast),
        "party_full" => Told::TooMuch {
            what: Limit::WatchParty,
        },
        "request_too_large" | "response_too_large" => Told::TooMuch {
            what: Limit::Message,
        },
        "exchange_rejected" => refused(FileProblem::NotImportable),
        "exchange_newer_anki" => refused(FileProblem::NewerAnki),
        "backup_newer" => refused(FileProblem::Newer),
        "backup_older" => refused(FileProblem::Older),
        "backup_damaged" => refused(FileProblem::Damaged),
        "backup_unsupported" => refused(FileProblem::NoBackup),
        "cancelled" => Told::Cancelled,
        "busy" => Told::Busy,
        _ => return None,
    })
}

const fn unreachable(service: Service, why: Reach) -> Told {
    Told::Unreachable { service, why }
}

const fn refused(why: FileProblem) -> Told {
    Told::Refused { why }
}

/// What the screens that still ask for a code call a kind.
const fn named(failure: &Told) -> &'static str {
    match failure {
        Told::Busy => "busy",
        Told::Cancelled => "cancelled",
        Told::Changed { .. } => "conflict",
        Told::Missing { .. } => "not_found",
        Told::SourceMissing { .. } => "source_missing",
        Told::NotReady => "getting_ready",
        Told::NeedsSetup { .. } => "needs_setup",
        Told::Unreachable { .. } => "unreachable",
        Told::TooMuch { .. } | Told::TooLarge { .. } | Told::TooMany { .. } => "too_much",
        Told::NoSpace => "no_space",
        Told::NoPermission => "no_permission",
        Told::Refused { .. } => "refused",
        Told::Bug { .. } => "operation_failed",
    }
}

#[cfg(test)]
#[path = "bounded_read_tests.rs"]
pub(crate) mod bounded_read_tests;
