//! Collection preparation uses the host's existing blocking call and admission.
//! Only one command is active; each page releases guest and Runtime ownership.
use crate::{Installed, Runtime};
use crate::{
    changes::{Changes, Held, Watched, is_step},
    execution::{Cancellation, Failure},
    guest::{LanguageAction, LanguageWork},
    guest_gate::GuestGate,
};
use mlearn_core::{
    ItemListPage, CollectionPreparationCommand, CollectionPreparationPhase,
    CollectionPreparationStatus, ListedItem, ItemSummary, Response, Topic,
    package::LinksRequest,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub(super) struct CollectionOwner {
    current: Watched<Option<Arc<Entry>>>,
    changes: Changes,
    #[cfg(test)]
    observation: Mutex<Option<TestObservation>>,
}

#[cfg(test)]
struct TestObservation {
    committed: std::sync::mpsc::SyncSender<u32>,
    resume: std::sync::mpsc::Receiver<()>,
}

struct Entry {
    status: Watched<CollectionPreparationStatus>,
    epoch: Arc<AtomicU64>,
}

struct Transfer {
    entry: Arc<Entry>,
    #[cfg(test)]
    observation: Mutex<Option<TestObservation>>,
}

fn active(phase: CollectionPreparationPhase) -> bool {
    match phase {
        CollectionPreparationPhase::Preparing | CollectionPreparationPhase::Cancelling => true,
        CollectionPreparationPhase::Succeeded
        | CollectionPreparationPhase::Cancelled
        | CollectionPreparationPhase::Failed => false,
    }
}

fn poisoned() -> Failure {
    Failure::Operation("Collection preparation lock poisoned".into())
}

impl CollectionOwner {
    pub(super) fn new(changes: &Changes) -> Self {
        Self {
            current: Watched::new(changes, Topic::WordList, None),
            changes: changes.clone(),
            #[cfg(test)]
            observation: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn observe(
        &self,
    ) -> (
        std::sync::mpsc::Receiver<u32>,
        std::sync::mpsc::SyncSender<()>,
    ) {
        let (committed, ready) = std::sync::mpsc::sync_channel(1);
        let (release, resume) = std::sync::mpsc::sync_channel(1);
        *self.observation.lock().unwrap() = Some(TestObservation { committed, resume });
        (ready, release)
    }

    pub(super) fn status(
        &self,
        command_id: Option<&str>,
        cancel: bool,
    ) -> Result<Response, Failure> {
        let entry = self.current.lock().clone();
        let status = match entry {
            Some(entry) => {
                let mut status = entry.status.lock();
                if command_id.is_some_and(|id| id != status.command.command_id) {
                    None
                } else {
                    if cancel && active(status.phase) {
                        entry.epoch.store(1, Ordering::Relaxed);
                        status.phase = CollectionPreparationPhase::Cancelling;
                    }
                    Some(status.clone())
                }
            }
            None => None,
        };
        Ok(Response::CollectionPreparation { status })
    }

    pub(super) fn prepare(
        &self,
        runtime: &Mutex<Runtime>,
        guest: &GuestGate,
        command: CollectionPreparationCommand,
    ) -> Result<Response, Failure> {
        if command.command_id.is_empty()
            || command.command_id.len() > 128
            || command.package_id.is_empty()
            || command.package_id.len() > 128
        {
            return Err(Failure::Operation(
                "Invalid collection preparation identity".into(),
            ));
        }
        let transfer = {
            let mut current = self.current.lock();
            if let Some(entry) = current.as_ref() {
                let status = entry.status.lock();
                if status.command.command_id == command.command_id {
                    if status.command != command {
                        return Err(Failure::Operation(
                            "Command identity reused for different contents".into(),
                        ));
                    }
                    return Ok(Response::CollectionPreparation {
                        status: Some(status.clone()),
                    });
                }
                if active(status.phase) {
                    return Err(Failure::Busy);
                }
            }
            let entry = Arc::new(Entry {
                status: Watched::new(
                    &self.changes,
                    Topic::WordList,
                    CollectionPreparationStatus {
                        command,
                        phase: CollectionPreparationPhase::Preparing,
                        processed: 0,
                        total: None,
                        message: None,
                    },
                ),
                epoch: Arc::new(AtomicU64::new(0)),
            });
            *current = Some(entry.clone());
            Transfer {
                entry,
                #[cfg(test)]
                observation: Mutex::new(self.observation.lock().map_err(|_| poisoned())?.take()),
            }
        };
        let result = transfer.run(runtime, guest);
        transfer.finish(result)
    }
}

impl Transfer {
    fn cancellation(&self) -> Cancellation {
        Cancellation::source(self.entry.epoch.clone(), 0)
    }

    fn publish<T>(
        &self,
        runtime: &Mutex<Runtime>,
        package: &Installed,
        revision: &str,
        commit: impl FnOnce(
            &mut Runtime,
            &mut Held<'_, CollectionPreparationStatus>,
        ) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        // A cancellation acknowledged first cannot publish a later cache page.
        let mut status = self.entry.status.lock();
        self.cancellation().check()?;
        let mut runtime = runtime.lock().map_err(|_| poisoned())?;
        let current = runtime
            .installed
            .get(&package.manifest.id)
            .ok_or_else(|| Failure::Operation("Language package is no longer installed".into()))?;
        if current.revision()? != revision {
            return Err(Failure::Operation(
                "Language package changed during collection preparation".into(),
            ));
        }
        runtime.learn_names()?;
        commit(&mut runtime, &mut status)
    }

    fn page(
        &self,
        package: &Installed,
        guest: &GuestGate,
        after: Option<String>,
    ) -> Result<ItemListPage, Failure> {
        let _admission = guest.lock().map_err(|_| poisoned())?;
        catalog_page(&self.work(package), after)
    }

    fn work(&self, package: &Installed) -> LanguageWork {
        LanguageWork {
            package: package.clone(),
            cancellation: self.cancellation(),
            action: LanguageAction::Describe,
        }
    }

    fn run(&self, runtime: &Mutex<Runtime>, guest: &GuestGate) -> Result<(), Failure> {
        let command = self
            .entry
            .status.lock()
            .command
            .clone();
        let package = runtime
            .lock()
            .map_err(|_| poisoned())?
            .installed
            .get(&command.package_id)
            .cloned()
            .ok_or_else(|| Failure::Operation("Install the selected language package".into()))?;
        let description = {
            let _admission = guest.lock().map_err(|_| poisoned())?;
            self.work(&package).language()?
        };
        let metadata = description.catalog.clone().ok_or_else(|| {
            Failure::Operation(
                "Selected language package does not provide a collection catalog".into(),
            )
        })?;
        let first = self.page(&package, guest, None)?;
        let total = first.total;
        let revision = package.revision()?;
        let (mut offset, mut cursor) =
            self.publish(runtime, &package, &revision, |runtime, status| {
                runtime
                    .store
                    .keep_abilities(&command.package_id, &description.abilities)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                let progress = runtime
                    .store
                    .begin_item_list(&command.package_id, &revision, &metadata, total)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                status.processed = progress.0;
                status.total = Some(total);
                if progress.0 == total {
                    status.phase = CollectionPreparationPhase::Succeeded;
                }
                Ok(progress)
            })?;
        let mut pending = (offset == 0).then_some(first);
        while offset < total {
            let page = match pending.take() {
                Some(page) => page,
                None => self.page(&package, guest, cursor.clone())?,
            };
            let count = u32::try_from(page.items.len())
                .map_err(|error| Failure::Operation(error.to_string()))?;
            let next = offset
                .checked_add(count)
                .and_then(|next| next.checked_add(page.left_out))
                .ok_or_else(|| Failure::Operation("Catalog progress overflow".into()))?;
            self.publish(runtime, &package, &revision, |runtime, status| {
                runtime
                    .store
                    .put_item_list_page(
                        &command.package_id,
                        &revision,
                        offset,
                        cursor.as_deref(),
                        &page,
                    )
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                if is_step(offset, next, total) {
                    status.processed = next;
                } else {
                    status.quietly().processed = next;
                }
                if next == total {
                    status.phase = CollectionPreparationPhase::Succeeded;
                }
                Ok(())
            })?;
            #[cfg(test)]
            if let Some(observation) = self.observation.lock().map_err(|_| poisoned())?.take() {
                // Subscribe before starting preparation. Hold no native owner while
                // the test acknowledges this actual committed page.
                observation
                    .committed
                    .send(next)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
                observation
                    .resume
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .map_err(|error| Failure::Operation(error.to_string()))?;
            }
            offset = next;
            cursor = page.next;
        }
        Ok(())
    }

    fn finish(&self, result: Result<(), Failure>) -> Result<Response, Failure> {
        let mut status = self.entry.status.lock();
        if active(status.phase) {
            match result {
                Ok(()) => status.phase = CollectionPreparationPhase::Succeeded,
                Err(error) => {
                    status.phase = if self.cancellation().check().is_err() {
                        CollectionPreparationPhase::Cancelled
                    } else {
                        CollectionPreparationPhase::Failed
                    };
                    status.message = Some(error.to_string().chars().take(2048).collect());
                }
            }
        }
        Ok(Response::CollectionPreparation {
            status: Some(status.clone()),
        })
    }
}

impl Drop for Transfer {
    fn drop(&mut self) {
        let mut status = self.entry.status.lock();
        if active(status.phase) {
            status.phase = if self.cancellation().check().is_err() {
                CollectionPreparationPhase::Cancelled
            } else {
                CollectionPreparationPhase::Failed
            };
            status.message = Some("Collection preparation interrupted".into());
        }
    }
}

impl Runtime {
    pub(super) fn create_collection_selection(
        &mut self,
        command: mlearn_core::CollectionSelectionCreate,
    ) -> Result<Response, Failure> {
        if let Some(selection) = self
            .store
            .collection_selection_receipt(&command)
            .map_err(|error| Failure::Operation(error.to_string()))?
        {
            return Ok(Response::CollectionSelection { selection });
        }
        let query = match &command.source {
            mlearn_core::CollectionSelectionSource::Matching { query }
            | mlearn_core::CollectionSelectionSource::Items { query, .. } => Some(query),
            mlearn_core::CollectionSelectionSource::Amend { query, add, .. } => {
                (!add.is_empty()).then_some(query)
            }
        };
        // Apply the same installed-package/revision authority as normal browsing.
        // Removing frozen keys does not need an installed or rebuilt catalog.
        if let Some(query) = query {
            match self.collection_query(query.clone(), false)? {
                Response::Collection {
                    result: mlearn_core::CollectionResult::Ready { .. },
                } => {}
                Response::Collection {
                    result: mlearn_core::CollectionResult::Unavailable { message },
                } => {
                    return Err(Failure::Operation(message));
                }
                Response::Collection {
                    result: mlearn_core::CollectionResult::Preparing { .. },
                } => {
                    return Err(Failure::Operation("Collection is still preparing".into()));
                }
                _ => return Err(Failure::Operation("Unexpected collection response".into())),
            }
        }
        let selection = self
            .store
            .create_collection_selection(&command)
            .map_err(Failure::from)?;
        Ok(Response::CollectionSelection { selection })
    }

    pub(super) fn collection_query(
        &mut self,
        query: mlearn_core::CollectionQuery,
        refresh_material: bool,
    ) -> Result<Response, Failure> {
        if refresh_material && query.list != mlearn_core::CollectionList::Material {
            return Err(Failure::Protocol(
                "invalid_request",
                "Only Material bookmarks support explicit refresh".into(),
            ));
        }
        if query.list == mlearn_core::CollectionList::Knowledge
            && query
                .package_id
                .as_ref()
                .is_some_and(|id| !self.installed.contains_key(id))
        {
            return Ok(Response::Collection {
                result: mlearn_core::CollectionResult::Unavailable {
                    message: "Install the selected language package".into(),
                },
            });
        }
        self.refresh_item_lists(&query)?;
        let result = if refresh_material {
            self.store.refresh_material_collection(&query)
        } else {
            self.store.collection(&query)
        }
        .map_err(Failure::from)?;
        Ok(Response::Collection { result })
    }

    pub(super) fn refresh_item_lists(
        &mut self,
        query: &mlearn_core::CollectionQuery,
    ) -> Result<(), Failure> {
        for (id, package) in &self.installed {
            if query
                .package_id
                .as_ref()
                .is_some_and(|selected| selected != id)
            {
                continue;
            }
            let current_revision = package.revision()?;
            if self
                .store
                .item_list_revision(id)
                .map_err(|error| Failure::Operation(error.to_string()))?
                .is_some_and(|revision| revision != current_revision)
            {
                // All-language Material also projects cached target metadata.
                // Evict only rebuildable data; authored content and claims survive.
                self.store
                    .evict_item_list(id)
                    .map_err(|error| Failure::Operation(error.to_string()))?;
            }
        }
        Ok(())
    }
}

/// One page of the package's list, as storage keeps it.
fn catalog_page(
    work: &LanguageWork,
    after: Option<String>,
) -> Result<ItemListPage, Failure> {
    let request = LinksRequest::Page { after, limit: 64 };
    let language = work.language()?;
    let page = work.links(&language, &request)?;
    let total = page.total.ok_or_else(|| {
        Failure::Operation("The language package does not say how long its list is".into())
    })?;
    if total == 0 && (!page.items.is_empty() || page.next.is_some()) {
        return Err(Failure::Operation("Invalid package catalog window".into()));
    }
    let studied = page.items.iter().filter(|item| !item.not_studied);
    let listed = studied.map(|item| {
        let listed = item
            .listed
            .clone()
            .ok_or_else(|| Failure::Operation("A listed item has no place in the list".into()))?;
        Ok(ListedItem {
            summary: ItemSummary::new(item, &language),
            kind: listed.kind,
            main: item.main.clone(),
            unasked: listed.unasked,
            scopes: listed.scopes,
            levels: listed.levels,
            extensions: std::collections::BTreeMap::new(),
        })
    });
    let items = listed.collect::<Result<Vec<_>, Failure>>()?;
    let left_out = u32::try_from(page.items.len() - items.len())
        .map_err(|error| Failure::Operation(error.to_string()))?;
    Ok(ItemListPage {
        items,
        left_out,
        next: page.next,
        total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Manifest;
    use crate::native_test_profile::NativeTestProfile;
    use crate::{BundledPackage, RuntimeExecutor};
    use mlearn_core::{
        CollectionFilter, CollectionQuery, CollectionResult, CollectionSort, CollectionList,
        Request,
    };
    use mlearn_language_host::CodePolicy;
    use std::{path::Path, time::Duration};

    fn open(profile: &Path) -> RuntimeExecutor {
        open_version(profile, None)
    }

    fn open_version(profile: &Path, version: Option<&str>) -> RuntimeExecutor {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/plugin-cdn");
        let manifests: Vec<Manifest> =
            serde_json::from_slice(&std::fs::read(root.join("bundle.json")).unwrap()).unwrap();
        let mut manifest = manifests
            .into_iter()
            .find(|manifest| manifest.id == "org.mlearn.english")
            .unwrap();
        if let Some(version) = version {
            manifest.version = version.into();
        }
        let code = std::fs::read(root.join(&manifest.code.path)).unwrap();
        let assets = manifest
            .assets
            .iter()
            .map(|(key, artifact)| {
                (
                    key.clone(),
                    std::fs::read(root.join(&artifact.path)).unwrap().into(),
                )
            })
            .collect();
        RuntimeExecutor::new(
            Runtime::open(
                profile,
                CodePolicy::MobileBundled,
                None,
                vec![BundledPackage {
                    manifest,
                    code,
                    assets,
                }],
            )
            .unwrap(),
        )
    }

    fn first_page(executor: &RuntimeExecutor, package: &str) -> mlearn_core::ItemListPage {
        let package = executor.runtime.lock().unwrap().installed[package].clone();
        let work = LanguageWork {
            package,
            cancellation: Cancellation::durable(),
            action: LanguageAction::Describe,
        };
        catalog_page(&work, None).unwrap()
    }

    fn call(executor: &RuntimeExecutor, request: Request) -> Response {
        serde_json::from_str(&executor.execute(&serde_json::to_string(&request).unwrap())).unwrap()
    }

    fn status(response: Response) -> Option<CollectionPreparationStatus> {
        match response {
            Response::CollectionPreparation { status } => status,
            other => panic!("Expected native preparation status, got {other:?}"),
        }
    }

    /// Only this tells the screen to offer that a kept selection goes first.
    #[test]
    fn one_selection_too_many_is_told_as_that() {
        let directory = NativeTestProfile::new();
        let profile = directory.path().join("profile");
        let runtime = Runtime::open(&profile, CodePolicy::MobileBundled, None, vec![]);
        let executor = RuntimeExecutor::new(runtime.unwrap());
        let query = CollectionQuery {
            package_id: None,
            list: CollectionList::Material,
            filter: CollectionFilter::All { filters: vec![] },
            sort: CollectionSort::Default,
            after: None,
        };
        let choose = |at: usize| {
            let command = mlearn_core::CollectionSelectionCreate {
                command_id: format!("selection-{at}"),
                source: mlearn_core::CollectionSelectionSource::Matching {
                    query: query.clone(),
                },
            };
            call(&executor, Request::CreateCollectionSelection { command })
        };
        for at in 0..8 {
            assert!(matches!(choose(at), Response::CollectionSelection { .. }));
        }
        let full = mlearn_core::Failure::TooMuch {
            what: mlearn_core::Limit::Selections,
        };
        assert!(matches!(choose(8), Response::Error { failure, .. } if failure == full));
    }

    #[test]
    fn material_bookmark_refresh_is_a_material_only_metadata_read() {
        let directory = NativeTestProfile::new();
        let executor = RuntimeExecutor::new(
            Runtime::open(
                &directory.path().join("profile"),
                CodePolicy::MobileBundled,
                None,
                vec![],
            )
            .unwrap(),
        );
        let mut query = CollectionQuery {
            package_id: None,
            list: CollectionList::Material,
            filter: CollectionFilter::All { filters: vec![] },
            sort: CollectionSort::Default,
            after: None,
        };
        assert!(matches!(
            call(&executor, Request::RefreshMaterialCollection { query: query.clone() }),
            Response::Collection { result: CollectionResult::Ready { page } }
                if page.items.is_empty() && page.count == 0
        ));
        query.list = CollectionList::Knowledge;
        query.package_id = Some("not-installed".into());
        assert!(matches!(
            call(&executor, Request::RefreshMaterialCollection { query }),
            Response::Error { code, .. } if code == "invalid_request"
        ));
    }

    #[test]
    fn empty_word_sync_checks_catalog_revision_before_returning_no_candidates() {
        use mlearn_core::WordSyncQuery;
        // Given an explicitly empty catalog under a real installed package.
        let directory = NativeTestProfile::new();
        let executor = open(&directory.path().join("profile"));
        let package_id = "org.mlearn.english";
        let Response::Language { description } = call(
            &executor,
            Request::DescribeLanguage {
                package_id: package_id.into(),
            },
        ) else {
            panic!("Expected actual package metadata");
        };
        let mut metadata = description.catalog.unwrap();
        let ability = metadata.abilities[0].id.clone();
        metadata.word_sync_abilities = Some(vec![ability.clone()]);
        let query = WordSyncQuery {
            package_id: package_id.into(),
            ability,
            filter: CollectionFilter::All { filters: vec![] },
            limit: 1,
        };
        let revision = {
            let mut runtime = executor.runtime.lock().unwrap();
            let revision = runtime.installed[package_id].revision().unwrap();
            runtime
                .store
                .begin_item_list(package_id, "stale", &metadata, 0)
                .unwrap();
            // Storage selection is genuinely empty, not an item-level conflict.
            assert!(
                runtime
                    .store
                    .word_sync_candidates(&query)
                    .unwrap()
                    .is_empty()
            );
            revision
        };
        // When preparation checks the package identity, zero items cannot hide staleness.
        assert!(matches!(
            call(
                &executor,
                Request::PrepareWordSync {
                    query: query.clone()
                }
            ),
            Response::Error { .. }
        ));
        executor
            .runtime
            .lock()
            .unwrap()
            .store
            .begin_item_list(package_id, &revision, &metadata, 0)
            .unwrap();
        // Then a current empty catalog remains an honest empty result.
        assert!(matches!(
            call(&executor, Request::PrepareWordSync { query }),
            Response::WordSync { items } if items.is_empty()
        ));
    }

    #[test]
    fn all_language_material_browsing_rejects_catalog_from_previous_package_revision() {
        use mlearn_core::*;
        // Given real package metadata cached with a linked authored Material
        // and an independent learner claim under the original package revision.
        let directory = NativeTestProfile::new();
        let profile = directory.path().join("profile");
        let executor = open(&profile);
        let package_id = "org.mlearn.english";
        let Response::Language { description } = call(
            &executor,
            Request::DescribeLanguage {
                package_id: package_id.into(),
            },
        ) else {
            panic!("Expected actual package metadata");
        };
        let page = first_page(&executor, package_id);
        let target = page.items[0].clone();
        let entry = target.summary.clone();
        let Response::Item { item } = call(
            &executor,
            Request::LookUp {
                met: MetItem {
                    package_id: package_id.into(),
                    expected_revision: None,
                    item: history::Dot::parse(&entry.item_id).unwrap(),
                    seen: vec![],
                    hints: vec![],
                },
            },
        ) else {
            panic!("Expected actual target");
        };
        let package_revision = item.package_revision.clone();
        {
            let mut runtime = executor.runtime.lock().unwrap();
            runtime
                .store
                .begin_item_list(
                    package_id,
                    &package_revision,
                    &description.catalog.unwrap(),
                    1,
                )
                .unwrap();
            runtime
                .store
                .put_item_list_page(
                    package_id,
                    &package_revision,
                    0,
                    None,
                    &ItemListPage {
                        left_out: 0,
                        items: vec![target.clone()],
                        next: None,
                        total: 1,
                    },
                )
                .unwrap();
        }
        let link = target.main.values().next().unwrap().clone();
        let tap = serde_json::json!({"type": "tap", "tap": {
            "commandId": "known-before", "link": link, "said": "known", "environment": "knowledge",
            "cue": [], "minutesEast": 0,
            "thing": {"place": [0, 0], "candidates": [], "scaffolds": []},
            "met": {"packageId": package_id, "expectedRevision": null, "item": entry.item_id, "seen": []},
        }});
        let tapped = call(&executor, serde_json::from_value(tap).unwrap());
        assert!(matches!(tapped, Response::Item { .. }));
        let Response::MaterialWritten {
            outcome: MaterialWriteResult::Saved { material, .. },
        } = call(
            &executor,
            Request::CreateMaterial {
                command: MaterialCreate {
                    command_id: "catalog-replacement-material".into(),
                    distinct: false,
                    media_imports: vec![],
                    content: MaterialContent {
                        package_id: package_id.into(),
                        item_id: Some(entry.item_id),
                        package_revision: Some(package_revision),
                        sense: None,
                        phrase: entry.title,
                        sound: entry.sound.unwrap_or_default(),
                        meaning: entry.summary,
                        context: String::new(),
                        notes: "Authored content survives metadata eviction".into(),
                        examples: vec![],
                        source: None,
                        attachments: vec![],
                    },
                },
            },
        )
        else {
            panic!("Expected linked Material");
        };
        let query = CollectionQuery {
            package_id: None,
            list: CollectionList::Material,
            filter: CollectionFilter::All { filters: vec![] },
            sort: CollectionSort::Default,
            after: None,
        };
        assert!(matches!(
            call(&executor, Request::Collection { query: query.clone() }),
            Response::Collection { result: CollectionResult::Ready { page } }
                if matches!(&page.items[0], CollectionItem::Material { item: Some(_), .. })
        ));
        drop(executor);

        // When the bundled package is replaced before any package-scoped query.
        let executor = open_version(&profile, Some("catalog-replacement-2"));
        let Response::Collection {
            result: CollectionResult::Ready { page },
        } = call(&executor, Request::Collection { query })
        else {
            panic!("Expected saved Material without requiring a rebuilt catalog");
        };

        // Then all-language browsing keeps authored content and learner state,
        // but never publishes the previous package's metadata/ability list.
        assert_eq!(page.count, 1);
        let CollectionItem::Material {
            material: reopened,
            item,
            knowledge,
        } = &page.items[0]
        else {
            panic!("Expected Material");
        };
        assert_eq!(reopened, &material);
        assert!(item.is_none());
        assert!(knowledge.is_empty());
        let runtime = executor.runtime.lock().unwrap();
        let states = runtime.store.link_states(&[link]).unwrap();
        assert_eq!(states, [history::KnowledgeState::Known]);
    }

    #[test]
    fn bulk_add_uses_the_actual_package_and_retries_an_unavailable_package_after_reopen() {
        use mlearn_core::*;
        // Given one authentic package-produced target as a bounded test fixture.
        // This does not stand in for full-corpus preparation or real management QA.
        let directory = NativeTestProfile::new();
        let profile = directory.path().join("profile");
        let executor = open(&profile);
        let package_id = "org.mlearn.english";
        let Response::Language { description } = call(
            &executor,
            Request::DescribeLanguage {
                package_id: package_id.into(),
            },
        ) else {
            panic!("Expected actual package metadata");
        };
        let page = first_page(&executor, package_id);
        let target = page.items[0].clone();
        let entry = target.summary.clone();
        let Response::Item { item: known } = call(
            &executor,
            Request::LookUp {
                met: MetItem {
                    package_id: package_id.into(),
                    expected_revision: None,
                    item: history::Dot::parse(&entry.item_id).unwrap(),
                    seen: vec![],
                    hints: vec![],
                },
            },
        ) else {
            panic!("Expected actual dictionary content");
        };
        let package_revision = known.package_revision.clone();
        {
            let mut runtime = executor.runtime.lock().unwrap();
            runtime
                .store
                .begin_item_list(
                    package_id,
                    &package_revision,
                    &description.catalog.unwrap(),
                    1,
                )
                .unwrap();
            runtime
                .store
                .put_item_list_page(
                    package_id,
                    &package_revision,
                    0,
                    None,
                    &ItemListPage {
                        left_out: 0,
                        items: vec![target],
                        next: None,
                        total: 1,
                    },
                )
                .unwrap();
        }
        let Response::CollectionSelection { selection } = call(
            &executor,
            Request::CreateCollectionSelection {
                command: CollectionSelectionCreate {
                    command_id: "select-package-target".into(),
                    source: CollectionSelectionSource::Matching {
                        query: CollectionQuery {
                            package_id: Some(package_id.into()),
                            list: CollectionList::Knowledge,
                            filter: CollectionFilter::All { filters: vec![] },
                            sort: CollectionSort::Default,
                            after: None,
                        },
                    },
                },
            },
        ) else {
            panic!("Expected native frozen target identity");
        };
        let retired = executor
            .runtime
            .lock()
            .unwrap()
            .installed
            .remove(package_id)
            .unwrap();
        drop(retired);
        let scope = CollectionQuery {
            package_id: Some(package_id.into()),
            list: CollectionList::Knowledge,
            filter: CollectionFilter::All { filters: vec![] },
            sort: CollectionSort::Default,
            after: None,
        };
        let item = CollectionItemId::Item {
            item_id: entry.item_id.clone(),
        };
        let Response::CollectionSelectionMembership { id, items } = call(
            &executor,
            Request::CollectionSelectionMembership {
                id: selection.id.clone(),
                package_id: scope.package_id.clone(),
                list: scope.list,
                items: vec![item.clone()],
            },
        ) else {
            panic!("Expected bounded native membership without a live package");
        };
        assert_eq!(id, selection.id);
        assert_eq!(
            items,
            vec![CollectionSelectionMembership {
                item: item.clone(),
                selected: true
            }]
        );
        let Response::CollectionSelection { selection: empty } = call(
            &executor,
            Request::CreateCollectionSelection {
                command: CollectionSelectionCreate {
                    command_id: "remove-unavailable-target".into(),
                    source: CollectionSelectionSource::Amend {
                        selection_id: selection.id.clone(),
                        query: scope.clone(),
                        add: vec![],
                        remove: vec![item.clone()],
                    },
                },
            },
        ) else {
            panic!("Expected removal-only amendment without a live package");
        };
        assert_eq!(empty.item_count, 0);
        assert!(matches!(
            call(
                &executor,
                Request::CreateCollectionSelection {
                    command: CollectionSelectionCreate {
                        command_id: "refuse-unavailable-target".into(),
                        source: CollectionSelectionSource::Amend {
                            selection_id: empty.id,
                            query: scope,
                            add: vec![item],
                            remove: vec![],
                        },
                    },
                }
            ),
            Response::Error { .. }
        ));
        let command = MaterialBulkStart {
            command_id: "add-package-target".into(),
            selection_id: selection.id,
            action: MaterialBulkAction::Add { distinct: false },
        };

        // When the package is unavailable, then restored by a normal native reopen.
        let Response::MaterialBulkStatus { status } = call(
            &executor,
            Request::MaterialBulk {
                command: MaterialBulkCommand::Start {
                    command: command.clone(),
                },
            },
        ) else {
            panic!("Expected recoverable native bulk status");
        };
        assert_eq!(status.phase, MaterialBulkPhase::Failed);
        assert_eq!((status.succeeded, status.failed), (0, 1));
        drop(executor);
        let executor = open(&profile);
        let Response::MaterialBulkStatus { status } = call(
            &executor,
            Request::MaterialBulk {
                command: MaterialBulkCommand::Retry {
                    command_id: command.command_id.clone(),
                },
            },
        ) else {
            panic!("Expected a native retry receipt");
        };

        // Then the package's real dictionary snapshot is saved with no invented source.
        assert_eq!(status.phase, MaterialBulkPhase::Completed);
        assert_eq!((status.succeeded, status.failed), (1, 0));
        let Response::MaterialBulkPage { page, .. } = call(
            &executor,
            Request::MaterialBulk {
                command: MaterialBulkCommand::Results {
                    command_id: command.command_id,
                    after: None,
                },
            },
        ) else {
            panic!("Expected bounded native results");
        };
        let Some(MaterialBulkOutcome::Saved { material_id, .. }) = &page.items[0].outcome else {
            panic!("Expected a saved dictionary Material");
        };
        let Response::Material { material } = call(
            &executor,
            Request::Material {
                id: material_id.clone(),
            },
        ) else {
            panic!("Expected readable authored Material");
        };
        assert_eq!(material.content.package_id, package_id);
        assert_eq!(material.content.package_revision, Some(package_revision));
        assert_eq!(
            material.content.item_id.as_deref(),
            Some(entry.item_id.as_str())
        );
        assert_eq!(material.content.phrase, entry.title);
        assert_eq!(material.content.sense, known.item.senses.first().cloned());
        assert!(material.content.source.is_none());
        assert!(material.content.attachments.is_empty());
    }

    #[test]
    fn frozen_selection_transport_retains_receipts_and_releases_after_reopen() {
        use mlearn_core::{CollectionSelectionCreate, CollectionSelectionSource};
        // Given the real metadata transport without an installed language package.
        let directory = NativeTestProfile::new();
        let profile = directory.path().join("profile");
        let open_empty = || {
            RuntimeExecutor::new(
                Runtime::open(&profile, CodePolicy::MobileBundled, None, vec![]).unwrap(),
            )
        };
        let executor = open_empty();
        let command = CollectionSelectionCreate {
            command_id: "transport-selection".into(),
            source: CollectionSelectionSource::Matching {
                query: CollectionQuery {
                    package_id: None,
                    list: CollectionList::Material,
                    filter: CollectionFilter::All { filters: vec![] },
                    sort: CollectionSort::Default,
                    after: None,
                },
            },
        };
        let selected = match call(
            &executor,
            Request::CreateCollectionSelection {
                command: command.clone(),
            },
        ) {
            Response::CollectionSelection { selection } => selection,
            other => panic!("Expected a native selection receipt: {other:?}"),
        };
        drop(executor);

        // When the native owner restarts and receives the original command again.
        let executor = open_empty();
        let replay = call(
            &executor,
            Request::CreateCollectionSelection {
                command: command.clone(),
            },
        );

        // Then the frozen handle persists, bounded reads work, and release is final.
        assert!(
            matches!(replay, Response::CollectionSelection { selection } if selection == selected)
        );
        assert!(matches!(
            call(&executor, Request::CollectionSelections),
            Response::CollectionSelections { selections } if selections == vec![selected.clone()]
        ));
        assert!(matches!(
            call(&executor, Request::CollectionSelectionPage { id: selected.id.clone(), after: None }),
            Response::CollectionSelectionPage { id, page } if id == selected.id && page.items.is_empty() && page.next.is_none()
        ));
        assert!(matches!(
            call(&executor, Request::ReleaseCollectionSelection { id: selected.id.clone() }),
            Response::CollectionSelectionReleased { id } if id == selected.id
        ));
        assert!(matches!(
            call(&executor, Request::CreateCollectionSelection { command }),
            Response::Error { .. }
        ));
        assert!(matches!(
            call(&executor, Request::CollectionSelections),
            Response::CollectionSelections { selections } if selections.is_empty()
        ));
        assert!(matches!(
            call(
                &executor,
                Request::CreateCollectionSelection {
                    command: CollectionSelectionCreate {
                        command_id: "uninstalled-targets".into(),
                        source: CollectionSelectionSource::Matching {
                            query: CollectionQuery {
                                package_id: Some("org.missing".into()),
                                list: CollectionList::Knowledge,
                                filter: CollectionFilter::All { filters: vec![] },
                                sort: CollectionSort::Default,
                                after: None,
                            }
                        },
                    },
                }
            ),
            Response::Error { .. }
        ));
    }

    #[test]
    fn native_preparation_cancels_and_resumes_its_committed_package_cursor() {
        // Given the actual compiled package and a subscription to a committed
        // native page, not a timer or a mocked SQLite transition.
        let directory = NativeTestProfile::new();
        let profile = directory.path().join("profile");
        let executor = open(&profile);
        let command = CollectionPreparationCommand {
            command_id: "prepare-first".into(),
            package_id: "org.mlearn.english".into(),
        };
        let first = std::thread::scope(|scope| {
            let (committed, release) = executor.observe_collection();
            let worker = scope.spawn(|| {
                call(
                    &executor,
                    Request::PrepareCollection {
                        command: command.clone(),
                    },
                )
            });
            let first = committed.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(first > 0);

            // When cancellation is acknowledged while the task is between pages.
            let replay = status(call(
                &executor,
                Request::PrepareCollection {
                    command: command.clone(),
                },
            ))
            .unwrap();
            assert_eq!(replay.processed, first);
            assert_eq!(replay.phase, CollectionPreparationPhase::Preparing);
            let cancelled = status(call(
                &executor,
                Request::CancelCollectionPreparation {
                    command_id: command.command_id.clone(),
                },
            ))
            .unwrap();
            assert_eq!(cancelled.phase, CollectionPreparationPhase::Cancelling);
            release.send(()).unwrap();
            let finished = status(worker.join().unwrap()).unwrap();

            // Then no next page publishes after that acknowledgement.
            assert_eq!(finished.phase, CollectionPreparationPhase::Cancelled);
            assert_eq!(finished.processed, first);
            first
        });
        drop(executor);

        // Given the same persisted cache reopened in a new native owner.
        let executor = open(&profile);
        let query = CollectionQuery {
            package_id: Some(command.package_id.clone()),
            list: CollectionList::Knowledge,
            filter: CollectionFilter::All { filters: vec![] },
            sort: CollectionSort::Default,
            after: None,
        };
        match call(&executor, Request::Collection { query }) {
            Response::Collection {
                result: CollectionResult::Preparing { processed, .. },
            } => {
                assert_eq!(processed, first);
            }
            other => panic!("Expected the persisted preparation, got {other:?}"),
        }
        let resumed = CollectionPreparationCommand {
            command_id: "prepare-resumed".into(),
            package_id: command.package_id.clone(),
        };
        std::thread::scope(|scope| {
            let (committed, release) = executor.observe_collection();
            let worker = scope.spawn(|| {
                call(
                    &executor,
                    Request::PrepareCollection {
                        command: resumed.clone(),
                    },
                )
            });

            // When resumed, the next committed page starts at the saved cursor.
            let second = committed.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(second > first);
            assert!(
                status(call(
                    &executor,
                    Request::CancelCollectionPreparation {
                        command_id: command.command_id.clone()
                    },
                ))
                .is_none(),
                "Cancelled preparation must no longer own an active page"
            );
            call(
                &executor,
                Request::CancelCollectionPreparation {
                    command_id: resumed.command_id.clone(),
                },
            );
            release.send(()).unwrap();

            // Then an old command cannot cancel the new one or replay its first page.
            let finished = status(worker.join().unwrap()).unwrap();
            assert_eq!(finished.phase, CollectionPreparationPhase::Cancelled);
            assert_eq!(finished.processed, second);
        });
    }
}
