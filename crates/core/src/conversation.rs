//! Bounded conversation content. Network, credentials, source validation and
//! linguistic analysis belong to the native runtime, not the content store.
use crate::{AnalyzedToken, AuthoredMediaId, MaterialMediaImport, SourceAnchor};
use serde::{Deserialize, Serialize};

pub const CONVERSATION_LIST_LIMIT: usize = 30;
pub const CONVERSATION_MESSAGE_LIMIT: usize = 40;
pub const CONVERSATION_TEXT_BYTES: usize = 8192;
pub const CONVERSATION_CONTEXT_BYTES: usize = 65536;
pub const CONVERSATION_PARTICIPANT_LIMIT: usize = 8;
pub const CHARACTER_PICTURE_BYTES: u64 = 8 * 1024 * 1024;
/// Answers what is no chat. Its name is empty until the learner gives it one: the interface words it, and so does the prompt.
pub const CONVERSATION_EXPLANATION_CHARACTER_ID: &str = "mlearn.software-assistant";
/// What the id of a thread begins with that is no chat. It has no title and no purpose: the id says what it is for.
pub const EXPLANATION_THREAD: &str = "explanation-";
pub const PROPOSALS_THREAD: &str = "material-thread-";
pub const ROOM_CANON_LIMIT: usize = 16;
pub const ROOM_CANON_TEXT_BYTES: usize = 600;
pub const ROOM_SCENARIO_BYTES: usize = 2048;

macro_rules! identity {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
        #[serde(transparent)]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name(pub String);
    };
}
identity!(CharacterId);
identity!(ConversationId);
identity!(MessageId);
identity!(GenerationId);

macro_rules! record {
    ($name:ident { $($field:ident : $ty:ty),* $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        #[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
        pub struct $name { $(pub $field: $ty),* }
    };
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ConversationKind {
    Direct,
    #[default]
    Thread,
    /// Lasting history, for everyone who is in it. Threads remain disposable.
    Room,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ConversationRole {
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ConversationContentStatus {
    Pending,
    Partial,
    Complete,
    Failed,
    Cancelled,
    Interrupted,
    Invalidated,
    Deleted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum GenerationStatus {
    Pending,
    Streaming,
    Complete,
    Failed,
    Cancelled,
    Interrupted,
    Invalidated,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ConversationTraceKind {
    Prompt,
    Request,
    Delta,
    Response,
    ToolCall,
    ToolResult,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct Character {
    pub id: CharacterId,
    pub revision: u32,
    pub name: String,
    pub description: String,
    pub archived: bool,
    /// Persistent speaking voice for this person; empty uses the provider default.
    #[serde(default)]
    pub voice: String,
    #[serde(default)]
    pub picture: Option<AuthoredMediaId>,
}
record!(CharacterPage { items: Vec<Character>, next: Option<CharacterId> });
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct Conversation {
    pub id: ConversationId,
    pub revision: u32,
    pub kind: ConversationKind,
    pub title: String,
    pub purpose: String,
    pub package_id: String,
    pub participants: Vec<CharacterId>,
    pub discarded: bool,
    /// Members who are away: they neither speak nor witness what happens meanwhile.
    #[serde(default)]
    pub absent: Vec<CharacterId>,
}
record!(ConversationPreview {
    conversation_id: ConversationId,
    message_id: MessageId,
    text: String,
    created_at_ms: f64,
    status: ConversationContentStatus,
});
record!(CharacterPicture {
    character_id: CharacterId,
    picture: AuthoredMediaId,
});
record!(ConversationPage {
    items: Vec<Conversation>,
    previews: Vec<ConversationPreview>,
    pictures: Vec<CharacterPicture>,
    next: Option<ConversationId>,
});
record!(ConversationDraft {
    conversation_id: ConversationId,
    revision: u32,
    text: String,
    reply_to: Option<MessageReference>,
});
record!(MessageReference {
    id: MessageId,
    revision: u32
});
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct ConversationMessage {
    pub id: MessageId,
    pub conversation_id: ConversationId,
    pub sequence: u32,
    pub revision: u32,
    pub role: ConversationRole,
    pub participant_id: Option<CharacterId>,
    pub reply_to: Option<MessageReference>,
    pub text: String,
    pub content_revision: String,
    pub created_at_ms: f64,
    pub status: ConversationContentStatus,
    pub generation_id: Option<GenerationId>,
    pub sources: Vec<SourceAnchor>,
    /// Participants present when this happened. Empty only for records written before
    /// witnesses were recorded, which every participant of that conversation saw.
    #[serde(default)]
    pub witnesses: Vec<CharacterId>,
    /// The Thread message this Room event was deliberately integrated from.
    #[serde(default)]
    pub integrated_from: Option<MessageReference>,
    /// How much of a spoken reply was actually heard.
    #[serde(default)]
    pub delivery: Option<crate::SpeechDelivery>,
}
record!(CanonEntry {
    position: u32,
    text: String
});
// Scenario direction and source canon for one conversation. Canon past the
// learner's progress is withheld from generation (spoiler boundary).
record!(RoomScene {
    conversation_id: ConversationId,
    revision: u32,
    scenario: String,
    canon: Vec<CanonEntry>,
    progress: u32,
});
// Sequence is a stable per-conversation key. Pages run newest to oldest;
// `before` is exclusive, including when a literal substring search is active.
record!(ConversationMessagePage { items: Vec<ConversationMessage>, next: Option<u32> });
record!(ConversationGeneration {
    id: GenerationId,
    conversation_id: ConversationId,
    conversation_revision: u32,
    user_message_id: MessageId,
    assistant_message_id: MessageId,
    retry_of: Option<GenerationId>,
    status: GenerationStatus,
    started_at_ms: Option<f64>,
    finished_at_ms: Option<f64>,
    failure: Option<crate::Failure>,
});
record!(GenerationContext {
    generation: ConversationGeneration,
    conversation: Conversation,
    participants: Vec<Character>,
    messages: Vec<ConversationMessage>,
    truncated: bool,
});
record!(ConversationTraceRow {
    sequence: u32,
    kind: ConversationTraceKind,
    content: String,
    at_ms: f64,
});
record!(ConversationTracePage {
    generation: ConversationGeneration,
    inputs: Vec<MessageReference>,
    items: Vec<ConversationTraceRow>,
    next: Option<u32>,
});
record!(MessageAnalysis {
    message_id: MessageId,
    message_revision: u32,
    content_revision: String,
    text: String,
    tokens: Vec<AnalyzedToken>,
});
record!(MessageOccurrenceKnowledge {
    message_id: MessageId,
    token_start: u32,
    status: String,
});
record!(ConversationAnalysisBatch {
    conversation_id: ConversationId,
    package_id: String,
    package_version: String,
    package_revision: String,
    messages: Vec<MessageAnalysis>,
    annotations: Vec<MessageOccurrenceKnowledge>,
});
// Never contains a token. Runtime supplies the readiness bit for this session.
record!(ConversationProviderSettings {
    revision: u32,
    endpoint: String,
    model: String,
    session_credential_ready: bool,
});
record!(ConversationTurn {
    command_id: String,
    conversation_id: ConversationId,
    expected_revision: u32,
    user_message_id: MessageId,
    assistant_message_id: MessageId,
    generation_id: GenerationId,
    participant_id: CharacterId,
    text: String,
    reply_to: Option<MessageReference>,
    sources: Vec<SourceAnchor>,
});
record!(ConversationRetry {
    command_id: String,
    generation_id: GenerationId,
    previous_generation_id: GenerationId,
    assistant_message_id: MessageId,
    expected_revision: u32,
});

// Runtime-only boundary. Content must be actual credential-free prompt/body,
// never headers. Each field is chunked into bounded inspectable trace rows.
record!(GenerationRequestRecord {
    command_id: String,
    generation_id: GenerationId,
    prompt: String,
    request: String,
    started_at_ms: f64,
});
record!(GenerationDelta {
    command_id: String,
    generation_id: GenerationId,
    sequence: u32,
    text: String,
    at_ms: f64,
});
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum GenerationOutcome {
    Complete { response: String },
    Failed { failure: crate::Failure },
    Cancelled,
}
record!(GenerationFinish {
    command_id: String,
    generation_id: GenerationId,
    outcome: GenerationOutcome,
    finished_at_ms: f64,
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ConversationCommand {
    ListCharacters {
        after: Option<CharacterId>,
        query: String,
        archived: Option<bool>,
    },
    GetCharacter {
        id: CharacterId,
    },
    SaveCharacter {
        command_id: String,
        character: Character,
        expected_revision: u32,
        /// A picked file that becomes the character's picture with this save.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        picture: Option<MaterialMediaImport>,
    },
    ListConversations {
        after: Option<ConversationId>,
        query: String,
    },
    /// The chat that was used last, as a page of one, or an empty page.
    LatestConversation,
    GetConversation {
        id: ConversationId,
    },
    CreateConversation {
        command_id: String,
        conversation: Conversation,
    },
    UpdateConversation {
        command_id: String,
        conversation: Conversation,
        expected_revision: u32,
    },
    DiscardConversation {
        command_id: String,
        id: ConversationId,
        expected_revision: u32,
    },
    ReadMessages {
        conversation_id: ConversationId,
        before: Option<u32>,
        query: String,
    },
    ReadDraft {
        conversation_id: ConversationId,
    },
    SaveDraft {
        command_id: String,
        draft: ConversationDraft,
        expected_revision: u32,
    },
    EditMessage {
        command_id: String,
        message: MessageReference,
        text: String,
    },
    DeleteMessage {
        command_id: String,
        message: MessageReference,
    },
    PrepareTurn {
        conversation_id: ConversationId,
        expected_revision: u32,
    },
    SendTurn {
        turn: ConversationTurn,
    },
    RetryGeneration {
        retry: ConversationRetry,
    },
    CancelGeneration {
        command_id: String,
        id: GenerationId,
    },
    ReadGeneration {
        id: GenerationId,
    },
    ReadTrace {
        id: GenerationId,
        after: Option<u32>,
    },
    ReadProviderSettings,
    SaveProviderSettings {
        command_id: String,
        expected_revision: u32,
        endpoint: String,
        model: String,
    },
    /// These actions are runtime-owned; storage rejects dispatch explicitly.
    SetSessionCredential {
        credential: Option<String>,
    },
    AnalyzeVisibleMessages {
        conversation_id: ConversationId,
        messages: Vec<MessageReference>,
    },
    AnalyzeMessageSource {
        source: SourceAnchor,
    },
    Explain {
        command_id: String,
        source: SourceAnchor,
        instruction: String,
    },
    GenerateMaterial {
        command: crate::MaterialGenerationStart,
    },
    ReadScene {
        conversation_id: ConversationId,
    },
    SaveScene {
        command_id: String,
        scene: RoomScene,
        expected_revision: u32,
    },
    /// Deliberately copy selected Thread messages into a Room's shared history.
    IntegrateThread {
        command_id: String,
        thread_id: ConversationId,
        room_id: ConversationId,
        expected_room_revision: u32,
        messages: Vec<MessageReference>,
    },
    /// What one participant witnessed, newest first.
    ReadMemory {
        conversation_id: ConversationId,
        character_id: CharacterId,
        before: Option<u32>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ConversationResult {
    Characters {
        page: CharacterPage,
    },
    Character {
        character: Character,
    },
    Conversations {
        page: ConversationPage,
    },
    Conversation {
        conversation: Conversation,
    },
    Messages {
        page: ConversationMessagePage,
    },
    Message {
        message: ConversationMessage,
    },
    Draft {
        draft: ConversationDraft,
    },
    Prepared {
        conversation: Conversation,
        participants: Vec<Character>,
        messages: Vec<ConversationMessage>,
        truncated: bool,
        /// Who answers next; None when nobody is present.
        next_speaker: Option<CharacterId>,
    },
    Scene {
        scene: RoomScene,
    },
    Generation {
        generation: ConversationGeneration,
    },
    Trace {
        page: ConversationTracePage,
    },
    ProviderSettings {
        settings: ConversationProviderSettings,
    },
    CredentialReady {
        ready: bool,
    },
    Analysis {
        batch: ConversationAnalysisBatch,
    },
}
