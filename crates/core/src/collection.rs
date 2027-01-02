//! Bounded management selections. Package catalogs describe targets; they do
//! not contain learner state. Filters and frozen membership are native-owned.
use crate::{
    Failure, InlineLevel, ItemSummary, LinguisticLabel, LinkState, Material, MaterialId,
    history::{KnowledgeState, LinkEnd},
    package::Ability,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionDescription {
    pub abilities: Vec<Ability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub word_sync_abilities: Option<Vec<String>>,
    pub kinds: Vec<LinguisticLabel>,
    pub scopes: Vec<LinguisticLabel>,
    pub levels: Vec<InlineLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub outcomes: Option<Vec<crate::OutcomeDefinition>>,
}

impl CollectionDescription {
    pub fn validate(&self, package: &str) -> Result<(), String> {
        let text = |value: &str, limit: usize| !value.is_empty() && value.len() <= limit;
        let namespace = format!("{package}:");
        let qualified = |id: &str| text(id, 512) && id.starts_with(&namespace);
        if !text(package, 512)
            || self.abilities.is_empty()
            || self.abilities.len() > 32
            || self.kinds.is_empty()
            || self.kinds.len() > 64
            || self.scopes.len() > 128
            || self.levels.len() > 256
        {
            return Err("Catalog metadata exceeds bounds".into());
        }
        let mut abilities = BTreeSet::new();
        for ability in &self.abilities {
            if !qualified(&ability.id)
                || !text(&ability.label, 256)
                || !abilities.insert(&ability.id)
            {
                return Err("Invalid or duplicate catalog ability".into());
            }
        }
        if let Some(selected) = &self.word_sync_abilities {
            let mut seen = BTreeSet::new();
            if selected.len() > 32
                || selected
                    .iter()
                    .any(|id| !abilities.contains(id) || !seen.insert(id))
            {
                return Err("Invalid catalog Word Sync abilities".into());
            }
        }
        for choices in [&self.kinds, &self.scopes] {
            let mut ids = BTreeSet::new();
            for choice in choices {
                if !qualified(&choice.id)
                    || !text(&choice.label, 256)
                    || !text(&choice.attribution, 2048)
                    || choice.color.as_ref().is_some_and(|color| !text(color, 64))
                    || !ids.insert(&choice.id)
                {
                    return Err("Invalid or duplicate catalog choice".into());
                }
            }
        }
        let mut levels = BTreeSet::new();
        for level in &self.levels {
            if !qualified(&level.scale_id)
                || !text(&level.level, 128)
                || !text(&level.label, 256)
                || !text(&level.attribution, 2048)
                || !levels.insert((&level.scale_id, &level.level))
            {
                return Err("Invalid or duplicate catalog level".into());
            }
        }
        let outcomes = self.outcomes.as_deref().unwrap_or_default();
        let mut outcome_ids = BTreeSet::new();
        if outcomes.len() > 16
            || outcomes
                .iter()
                .any(|outcome| !outcome_ids.insert(&outcome.id))
        {
            return Err("Invalid or duplicate catalog outcome".into());
        }
        for outcome in outcomes {
            outcome.validate(package, self)?;
        }
        if serde_json::to_vec(self)
            .map_err(|error| error.to_string())?
            .len()
            > 65536
        {
            return Err("Catalog metadata exceeds byte budget".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionLevelMembership {
    pub scale_id: String,
    pub level: String,
}

/// What a package says about how common an item is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct Commonness {
    pub per_million: Option<f64>,
    /// How many links and meanings it has. Common items have more of both.
    pub links: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ListedItem {
    pub summary: ItemSummary,
    pub kind: String,
    /// The link that stands for each ability the item has.
    pub main: BTreeMap<String, LinkEnd>,
    /// Those of them that cannot be asked.
    #[serde(default)]
    pub unasked: Vec<String>,
    pub scopes: Vec<String>,
    /// Full source memberships, separate from the selected inline display level.
    pub levels: Vec<CollectionLevelMembership>,
    #[serde(default)]
    pub common: Commonness,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(type = "Record<string, unknown>"))]
    pub extensions: BTreeMap<String, serde_json::Value>,
}

/// A package's immutable catalog window, addressed by an opaque package cursor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ItemListPage {
    pub items: Vec<ListedItem>,
    /// How many more the package listed here that are nothing to study.
    pub left_out: u32,
    pub next: Option<String>,
    pub total: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ItemListRequest {
    pub after: Option<String>,
    pub limit: u32,
}
impl ItemListRequest {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=64).contains(&self.limit)
            || self
                .after
                .as_ref()
                .is_some_and(|cursor| cursor.is_empty() || cursor.len() > 4096)
        {
            return Err("Invalid package catalog window".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionList {
    Knowledge,
    Material,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionSort {
    #[default]
    Default,
    LabelAscending,
    LabelDescending,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionMaterialState {
    Assigned,
    Saved,
    Unsaved,
    Excluded,
    NotExcluded,
}

/// Boolean composition preserves the reference filter builder's conjunctions,
/// alternatives and negation. The native boundary bounds depth and node count.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionFilter {
    All {
        filters: Vec<CollectionFilter>,
    },
    Any {
        filters: Vec<CollectionFilter>,
    },
    Not {
        filter: Box<CollectionFilter>,
    },
    Text {
        text: String,
    },
    Scope {
        id: String,
    },
    Level {
        #[serde(rename = "scaleId")]
        scale_id: String,
        level: String,
    },
    Ability {
        ability: String,
        states: Vec<KnowledgeState>,
    },
    Material {
        state: CollectionMaterialState,
    },
    Source {
        #[serde(rename = "sourceId")]
        source_id: String,
    },
    ItemKind {
        id: String,
    },
}

impl CollectionFilter {
    /// Whether it leaves nothing out. An empty search does not, and a screen always sends one.
    #[must_use]
    pub fn is_everything(&self) -> bool {
        match self {
            Self::All { filters } => filters.iter().all(Self::is_everything),
            Self::Text { text } => text.trim().is_empty(),
            Self::Any { .. }
            | Self::Not { .. }
            | Self::Scope { .. }
            | Self::Level { .. }
            | Self::Ability { .. }
            | Self::Material { .. }
            | Self::Source { .. }
            | Self::ItemKind { .. } => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionQuery {
    /// None browses Material across packages; Knowledge requires one package.
    pub package_id: Option<String>,
    pub list: CollectionList,
    pub filter: CollectionFilter,
    pub sort: CollectionSort,
    /// Opaque, query- and revision-bound cursor; never a renderer array offset.
    pub after: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionItem {
    Item {
        item: ListedItem,
        knowledge: Vec<LinkState>,
        #[serde(rename = "materialCount")]
        material_count: u32,
    },
    Material {
        material: Box<Material>,
        item: Option<ListedItem>,
        knowledge: Vec<LinkState>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionPage {
    pub items: Vec<CollectionItem>,
    /// Present on Material pages when any assignments exist, even if this page has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub assignments: Option<Vec<AssignmentBadge>>,
    pub count: u32,
    pub next: Option<String>,
    /// Opaque bookmark for the preceding bounded window in this same order.
    pub previous: Option<String>,
    /// Absent for readable saved Material without an available package catalog.
    pub package_revision: Option<String>,
    pub knowledge_revision: u32,
    pub material_revision: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct AssignmentBadge {
    pub material_id: MaterialId,
    pub institution: String,
    pub title: String,
    pub completed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionResult {
    Ready { page: CollectionPage },
    Preparing { processed: u32, total: u32 },
    Unavailable { failure: Failure },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionPreparationCommand {
    pub command_id: String,
    pub package_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionPreparationPhase {
    Preparing,
    Cancelling,
    Succeeded,
    Cancelled,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionPreparationStatus {
    pub command: CollectionPreparationCommand,
    pub phase: CollectionPreparationPhase,
    pub processed: u32,
    pub total: Option<u32>,
    /// Why it did not get to its end.
    pub failure: Option<Failure>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionSelectionId(pub String);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionItemId {
    Item {
        #[serde(rename = "itemId")]
        item_id: String,
    },
    Material {
        id: MaterialId,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum CollectionSelectionSource {
    Matching {
        query: CollectionQuery,
    },
    Items {
        query: CollectionQuery,
        items: Vec<CollectionItemId>,
    },
    Amend {
        #[serde(rename = "selectionId")]
        selection_id: CollectionSelectionId,
        query: CollectionQuery,
        add: Vec<CollectionItemId>,
        remove: Vec<CollectionItemId>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionSelectionCreate {
    pub command_id: String,
    pub source: CollectionSelectionSource,
}

/// Membership is retained natively until released; refresh does not reselect it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionSelection {
    pub id: CollectionSelectionId,
    pub package_id: Option<String>,
    pub package_revision: Option<String>,
    pub item_count: u32,
    pub material_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "typescript", ts(optional))]
    pub in_use: Option<bool>,
}

/// Frozen identity and edit preconditions, not a live query projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionSelectionEntry {
    pub item: CollectionItemId,
    pub package_id: String,
    pub package_revision: Option<String>,
    pub material_revision: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionSelectionPage {
    pub items: Vec<CollectionSelectionEntry>,
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CollectionSelectionMembership {
    pub item: CollectionItemId,
    pub selected: bool,
}
