// Generated from mlearn-core. Run npm run codegen; do not edit.

export const RESPONSE_BYTES = 524288;
export const SPEECH_AUDIO_BASE64_BYTES = 2796204;
export const SPEECH_MESSAGE_BYTES = 2804396;
export const PLAYBACK_RATES = { least: 0.5, most: 2 } as const;

export type JsonValue = number | string | boolean | Array<JsonValue> | { [key in string]?: JsonValue } | null;

export type CharacterId = string;

export type ConversationId = string;

export type MessageId = string;

export type GenerationId = string;

export type ConversationKind = "direct" | "thread" | "room";

export type ConversationRole = "user" | "assistant";

export type ConversationContentStatus = "pending" | "partial" | "complete" | "failed" | "cancelled" | "interrupted" | "invalidated" | "deleted";

export type GenerationStatus = "pending" | "streaming" | "complete" | "failed" | "cancelled" | "interrupted" | "invalidated";

export type ConversationTraceKind = "prompt" | "request" | "delta" | "response" | "tool_call" | "tool_result" | "error";

export type Character = { id: CharacterId, revision: number, name: string, description: string, archived: boolean,
/**
 * Persistent speaking voice for this person; empty uses the provider default.
 */
voice: string, picture: AuthoredMediaId | null, };

export type CharacterPage = { items: Array<Character>, next: CharacterId | null, };

export type Conversation = { id: ConversationId, revision: number, kind: ConversationKind, title: string, purpose: string, packageId: string, participants: Array<CharacterId>, discarded: boolean,
/**
 * Members who are away: they neither speak nor witness what happens meanwhile.
 */
absent: Array<CharacterId>, };

export type ConversationPreview = { conversationId: ConversationId, messageId: MessageId, text: string, createdAtMs: number, status: ConversationContentStatus, };

export type CharacterPicture = { characterId: CharacterId, picture: AuthoredMediaId, };

export type ConversationPage = { items: Array<Conversation>, previews: Array<ConversationPreview>, pictures: Array<CharacterPicture>, next: ConversationId | null, };

export type ConversationDraft = { conversationId: ConversationId, revision: number, text: string, replyTo: MessageReference | null, };

export type MessageReference = { id: MessageId, revision: number, };

export type ConversationMessage = { id: MessageId, conversationId: ConversationId, sequence: number, revision: number, role: ConversationRole, participantId: CharacterId | null, replyTo: MessageReference | null, text: string, contentRevision: string, createdAtMs: number, status: ConversationContentStatus, generationId: GenerationId | null, sources: Array<SourceAnchor>,
/**
 * Participants present when this happened. Empty only for records written before
 * witnesses were recorded, which every participant of that conversation saw.
 */
witnesses: Array<CharacterId>,
/**
 * The Thread message this Room event was deliberately integrated from.
 */
integratedFrom: MessageReference | null,
/**
 * How much of a spoken reply was actually heard.
 */
delivery: SpeechDelivery | null, };

export type ConversationMessagePage = { items: Array<ConversationMessage>, next: number | null, };

export type ConversationGeneration = { id: GenerationId, conversationId: ConversationId, conversationRevision: number, userMessageId: MessageId, assistantMessageId: MessageId, retryOf: GenerationId | null, status: GenerationStatus, startedAtMs: number | null, finishedAtMs: number | null, failure: Failure | null, };

export type GenerationContext = { generation: ConversationGeneration, conversation: Conversation, participants: Array<Character>, messages: Array<ConversationMessage>, truncated: boolean, };

export type ConversationTraceRow = { sequence: number, kind: ConversationTraceKind, content: string, atMs: number, };

export type ConversationTracePage = { generation: ConversationGeneration, inputs: Array<MessageReference>, items: Array<ConversationTraceRow>, next: number | null, };

export type MessageAnalysis = { messageId: MessageId, messageRevision: number, contentRevision: string, text: string, tokens: Array<AnalyzedToken>, };

export type MessageOccurrenceKnowledge = { messageId: MessageId, tokenStart: number, status: string, };

export type ConversationAnalysisBatch = { conversationId: ConversationId, packageId: string, packageVersion: string, packageRevision: string, messages: Array<MessageAnalysis>, annotations: Array<MessageOccurrenceKnowledge>, };

export type ConversationProviderSettings = { revision: number, endpoint: string, model: string, sessionCredentialReady: boolean, };

export type CanonEntry = { position: number, text: string, };

export type RoomScene = { conversationId: ConversationId, revision: number, scenario: string, canon: Array<CanonEntry>, progress: number, };

export type SpeechSettings = { revision: number,
/**
 * OpenAI-compatible base URL (for example a local speech server).
 */
endpoint: string, synthesisModel: string, transcriptionModel: string, voice: string, sessionCredentialReady: boolean, };

export type SpeechDelivery = { deliveredChars: number, interrupted: boolean, };

export type SpeechCommand = { "action": "read_settings" } | { "action": "save_settings", commandId: string, expectedRevision: number, endpoint: string, synthesisModel: string, transcriptionModel: string, voice: string, } | { "action": "set_session_credential", credential: string | null, } | { "action": "synthesize", text: string, voice: string | null, } | { "action": "transcribe",
/**
 * Base64 audio of one utterance.
 */
audio: string, mime: string, } | { "action": "record_delivery", commandId: string, message: MessageReference, delivery: SpeechDelivery, };

export type SpeechResult = { "kind": "settings", settings: SpeechSettings, } | { "kind": "audio", audio: string, mime: string, model: string, voice: string,
/**
 * The end of the text that is not in this audio, to be asked for next. Empty when all is said.
 */
rest: string, } | { "kind": "transcript", text: string, model: string, } | { "kind": "delivery", message: ConversationMessage, };

export type WatchTogetherCommand = { "action": "create", sourceId: string, } | { "action": "join", inviteCode: string, } | { "action": "publish", playing: boolean, positionMs: number, playbackRate: number, } | { "action": "state" } | { "action": "leave" };

export type DeviceCommand = { "kind": "status" } | { "kind": "discover" } | { "kind": "receive", peer: string | null, } | { "kind": "connect", address: string, peer: string | null, pin: string | null, } | { "kind": "cancel" } | { "kind": "unpair", peer: string, } | { "kind": "set_relay", address: string | null, } | { "kind": "relay_sync" };

export type DevicePeer = { id: string,
/**
 * What the other device called itself when the two last spoke directly since the app started.
 */
name: string | null,
/**
 * Everything here up to then has reached the other device.
 */
lastSync: string | null,
/**
 * Changes were left with the relay, and the other device has not confirmed them.
 */
unconfirmed: boolean,
/**
 * How far its clock was ahead of this one, in minutes; None while they agree. Between
 * answers given apart, the clocks decide which one counts.
 */
clockAhead: number | null, };

export type DeviceStatus = {
/**
 * What the system calls this device.
 */
name: string, peers: Array<DevicePeer>, conflicts: Array<DeviceConflict>, nearby: Array<string>, port: number | null, address: string | null, relay: string | null, pin: string | null, failed: boolean,
/**
 * It failed because the other device speaks another version of the exchange.
 */
otherVersion: boolean, warnLimit: boolean, };

export type DeviceConflictKind = "knowledge" | "material" | "review" | "other";

export type DeviceConflictReason = "superseded" | "diverged" | "unavailable" | "newer";

export type DeviceConflict = { kind: DeviceConflictKind, reason: DeviceConflictReason, at: string, };

export type WatchTogetherConnection = "connected" | "reconnecting" | "lost";

export type WatchTogetherSource = { contentRevision: string, title: string, durationMs: number, };

export type SharedPlayback = {
/**
 * Party order assigned by the relay; a later change always has a higher revision.
 */
revision: number, playing: boolean, positionMs: number, playbackRate: number,
/**
 * This learner made the latest change, so their own player already shows it.
 */
own: boolean, };

export type WatchTogetherSession = { inviteCode: string, hosting: boolean, connection: WatchTogetherConnection,
/**
 * Learners currently in the party, this one included.
 */
participants: number, source: WatchTogetherSource,
/**
 * This learner's own copy of the party's source; absent when it is not in their library.
 */
localSourceId: string | null, playback: SharedPlayback | null, };

export type ExchangeFormat = "mlearn_archive" | "anki";

export type ExchangeExportFormat = "mlearn_archive" | "anki_package" | "anki_collection";

export type ExchangeIssueReason = "unmapped" | "missing_media" | "invalid" | "conflict" | "rejected" | "missing_field";

export type ExchangeIssue = { reason: ExchangeIssueReason,
/**
 * The source's own name for the field, record kind or item.
 */
subject: string, count: number, };

export type ExchangeGroup = {
/**
 * The language package the source itself named; such a group imports only into it.
 */
packageId: string | null, items: number, imported: number, };

export type ExchangePreview = {
/**
 * Identifies the validated, staged source; imports name it so a changed file is never used.
 */
source: string, format: ExchangeFormat, title: string, groups: Array<ExchangeGroup>, media: number, reviews: number, issues: Array<ExchangeIssue>, };

export type ExchangeTally = { created: number, reused: number, updated: number, reviews: number, issues: Array<ExchangeIssue>, };

export type ExchangeProgress = { processed: number, total: number,
/**
 * The offset to continue from; None once the group is complete.
 */
next: number | null,
/**
 * Names the staged notes once all of them were read.
 */
source: string | null, tally: ExchangeTally, };

export type ExchangeExported = { items: number, media: number, reviews: number, };

export type ImportedReview = { answeredAtMs: number,
/**
 * The source scheduler's own button (Anki: 1 again .. 4 easy).
 */
rating: number, intervalDays: number, durationMs: number,
/**
 * The card of the note that was asked.
 */
card?: number,
/**
 * What its front showed. Missing if nobody knows.
 */
front?: Array<Shown>, };

export type MaterialOrigin = { format: ExchangeFormat, originId: string, importedAtMs: number, reviews: Array<ImportedReview>,
/**
 * Source fields kept with the origin because v3 has no owner for them.
 */
unmapped: Array<string>,
/**
 * The same fields under learner-facing names ("schedule", "dates"), each once, in source order.
 */
kept: Array<string>, };

export type AnkiSettings = { revision: number,
/**
 * Empty until the learner connects a peer.
 */
endpoint: string,
/**
 * Where new notes go. Both are empty until the learner chooses them.
 */
deck: string, noteType: string, };

export type AnkiPeer = { "state": "not_configured" } | { "state": "unavailable", why: Reach, } | { "state": "connected", decks: Array<string>, noteTypes: Array<string>, };

export type AnkiStatus = { peer: AnkiPeer,
/**
 * Material already linked with the peer, available while it is away.
 */
linked: number, };

export type AnkiSent = { sent: number, issues: Array<ExchangeIssue>, };

export type ExchangeCommand = { "action": "inspect", path: string, } | { "action": "staged", source: string, } | { "action": "import", source: string, packageId: string, offset: number, } | { "action": "release", source: string, } | { "action": "export", path: string, format: ExchangeExportFormat, } | { "action": "origins", materialId: MaterialId, } | { "action": "read_anki" } | { "action": "save_anki", commandId: string, expectedRevision: number, endpoint: string, deck: string, noteType: string, } | { "action": "check_anki" } | { "action": "pull_anki", offset: number, } | { "action": "imported_sets", source: string | null, } | { "action": "set_up_imported", source: string | null, kind: string, groups: Array<string>, setup: ImportSetup, } | { "action": "answer_imported", source: string, kind: string, groups: Array<string>, part: ColumnPart, right: boolean, } | { "action": "split_imported", source: string | null, kind: string, groups: Array<string>, } | { "action": "import_rows", source: string, offset: number, } | { "action": "send_to_anki", after: MaterialId | null, };

export type CardSource = "anki";

export type ImportColumns = { word: string | null, reading: string | null, meaning: string | null, sound: string | null, sentence: string | null, picture: string | null, };

export type ImportLanguage = {
/**
 * Its package. Missing: nobody made one yet, and the rows wait under the name.
 */
packageId: string | null, name: string, };

export type ImportSetup = { language: ImportLanguage | null, columns: ImportColumns, leftOut: boolean, };

export type ColumnPart = "language" | "word" | "reading" | "meaning" | "sound" | "sentence" | "picture";

export type ColumnReason = "chosen" | "own" | "read" | "agrees" | "holds_word" | "recordings" | "pictures" | "holds_more" | "nothing_left" | "only_one_left" | "close" | "partly" | "unread" | "unexplained" | "few";

export type ColumnFinding = { part: ColumnPart, sure: boolean, reason: ColumnReason, };

export type ImportedSetState = "unsure" | "ready" | "waiting" | "left_out";

export type ImportedGroup = {
/**
 * What its source calls it by.
 */
id: string, name: string, };

export type ImportedSet = { from: CardSource,
/**
 * What its source calls the kind by.
 */
kind: string, name: string,
/**
 * Where the rows lie in their source, such as decks.
 */
groups: Array<ImportedGroup>, columnNames: Array<string>, rows: number, setup: ImportSetup,
/**
 * One for each part, in the order of the parts.
 */
findings: Array<ColumnFinding>, state: ImportedSetState,
/**
 * Whether its rows are taken in as it is now.
 */
importable: boolean,
/**
 * A few of its rows as plain text, in the order of the names.
 */
examples: Array<Array<string>>, };

export type ImportQuestion = { kind: string, groups: Array<string>,
/**
 * How many rows the answer is about.
 */
rows: number, part: ColumnPart, reason: ColumnReason, language: ImportLanguage | null,
/**
 * What the row says there. For a language it is the text that is learned.
 */
value: string,
/**
 * The word of the row, if the question is about something beside it.
 */
word: string | null,
/**
 * Everything that the row says, in its order.
 */
card: Array<string>, };

export type ImportedSets = {
/**
 * The staged rows they are about. Missing: the rows that are already here.
 */
source: string | null,
/**
 * Empty until all of them are read. Asking again goes on.
 */
sets: Array<ImportedSet>,
/**
 * What to ask next about staged rows, if anything.
 */
question: ImportQuestion | null,
/**
 * How many questions are open now. An answer can settle several, or open one.
 */
questions: number,
/**
 * How many kinds are read, of how many there are.
 */
read: number, total: number,
/**
 * Rows that are here and still wait to be worked out in the background, or whose answers do not
 * count yet.
 */
left: number, };

export type FileKind = "video" | "subtitles" | "document" | "images" | "cards" | "archive" | "backup" | "several" | "unknown";

export type Failure = { "kind": "busy" } | { "kind": "cancelled" } | { "kind": "changed", what: Thing, } | { "kind": "missing", what: Thing, } | { "kind": "source_missing", part: SourcePart, } | { "kind": "not_ready" } | { "kind": "needs_setup", what: Setup, } | { "kind": "unreachable", service: Service, why: Reach, } | { "kind": "too_much", what: Limit, } | { "kind": "too_large", megabytes: number, } | { "kind": "too_many", most: number, } | { "kind": "other_language", language: string, } | { "kind": "no_space" } | { "kind": "no_permission" } | { "kind": "refused", why: FileProblem, } | { "kind": "declined", number: number, } | { "kind": "bug", number: number, };

export type Thing = "saved" | "preview" | "file" | "package" | "word" | "watch_party" | "session" | "line_before" | "line_after";

export type SourcePart = "original" | "subtitles";

export type Setup = "voice" | "anki_target" | "anki_notes" | "language" | "clips" | "words";

export type Service = "provider" | "anki" | "watch_together" | "voice";

export type Reach = "no_address" | "this_device" | "silent" | "refuses" | "too_fast" | "not_here";

export type Limit = "watch_party" | "message" | "selections";

export type FileProblem = "unknown_kind" | "unreadable" | "not_text" | "locked" | "too_long" | "no_lines" | "empty" | "not_importable" | "newer_anki" | "newer" | "older" | "damaged" | "no_backup" | "unheard" | "no_place";

export type ExchangeResult = { "kind": "preview", preview: ExchangePreview, } | { "kind": "progress", progress: ExchangeProgress, } | { "kind": "released" } | { "kind": "exported", exported: ExchangeExported, } | { "kind": "origins", origins: Array<MaterialOrigin>, } | { "kind": "anki_settings", settings: AnkiSettings, } | { "kind": "anki_status", status: AnkiStatus, } | { "kind": "imported_sets", sets: ImportedSets, } | { "kind": "anki_sent", sent: AnkiSent, next: MaterialId | null, };

export type BackupCommand = { "kind": "status" } | { "kind": "create", path: string, } | { "kind": "check", path: string, } | { "kind": "restore", path: string | null, };

export type BackupCounts = { items: number, answers: number,
/**
 * Links the learner marked Known or Unknown.
 */
links: number, documents: number, media: number, };

export type BackupResult = { "kind": "status",
/**
 * When the last restore replaced a profile that can still be put back.
 */
previousAtMs: number | null, } | { "kind": "created", counts: BackupCounts,
/**
 * Media this profile names whose files were already gone.
 */
missing: number, } | { "kind": "checked", counts: BackupCounts, createdAtMs: number, } | { "kind": "restored", counts: BackupCounts, };

export type ConversationTurn = { commandId: string, conversationId: ConversationId, expectedRevision: number, userMessageId: MessageId, assistantMessageId: MessageId, generationId: GenerationId, participantId: CharacterId, text: string, replyTo: MessageReference | null, sources: Array<SourceAnchor>, };

export type ConversationRetry = { commandId: string, generationId: GenerationId, previousGenerationId: GenerationId, assistantMessageId: MessageId, expectedRevision: number, };

export type GenerationRequestRecord = { commandId: string, generationId: GenerationId, prompt: string, request: string, startedAtMs: number, };

export type GenerationDelta = { commandId: string, generationId: GenerationId, sequence: number, text: string, atMs: number, };

export type GenerationOutcome = { "kind": "complete", response: string, } | { "kind": "failed", failure: Failure, } | { "kind": "cancelled" };

export type GenerationFinish = { commandId: string, generationId: GenerationId, outcome: GenerationOutcome, finishedAtMs: number, };

export type ConversationCommand = { "action": "list_characters", after: CharacterId | null, query: string, archived: boolean | null, } | { "action": "get_character", id: CharacterId, } | { "action": "save_character", commandId: string, character: Character, expectedRevision: number,
/**
 * A picked file that becomes the character's picture with this save.
 */
picture?: MaterialMediaImport | null, } | { "action": "list_conversations", after: ConversationId | null, query: string, } | { "action": "latest_conversation" } | { "action": "get_conversation", id: ConversationId, } | { "action": "create_conversation", commandId: string, conversation: Conversation, } | { "action": "update_conversation", commandId: string, conversation: Conversation, expectedRevision: number, } | { "action": "discard_conversation", commandId: string, id: ConversationId, expectedRevision: number, } | { "action": "read_messages", conversationId: ConversationId, before: number | null, query: string, } | { "action": "read_draft", conversationId: ConversationId, } | { "action": "save_draft", commandId: string, draft: ConversationDraft, expectedRevision: number, } | { "action": "edit_message", commandId: string, message: MessageReference, text: string, } | { "action": "delete_message", commandId: string, message: MessageReference, } | { "action": "prepare_turn", conversationId: ConversationId, expectedRevision: number, } | { "action": "send_turn", turn: ConversationTurn, } | { "action": "retry_generation", retry: ConversationRetry, } | { "action": "cancel_generation", commandId: string, id: GenerationId, } | { "action": "read_generation", id: GenerationId, } | { "action": "read_trace", id: GenerationId, after: number | null, } | { "action": "read_provider_settings" } | { "action": "save_provider_settings", commandId: string, expectedRevision: number, endpoint: string, model: string, } | { "action": "set_session_credential", credential: string | null, } | { "action": "analyze_visible_messages", conversationId: ConversationId, messages: Array<MessageReference>, } | { "action": "analyze_message_source", source: SourceAnchor, } | { "action": "explain", commandId: string, source: SourceAnchor, instruction: string, } | { "action": "generate_material", command: MaterialGenerationStart, } | { "action": "read_scene", conversationId: ConversationId, } | { "action": "save_scene", commandId: string, scene: RoomScene, expectedRevision: number, } | { "action": "integrate_thread", commandId: string, threadId: ConversationId, roomId: ConversationId, expectedRoomRevision: number, messages: Array<MessageReference>, } | { "action": "read_memory", conversationId: ConversationId, characterId: CharacterId, before: number | null, };

export type ConversationResult = { "kind": "characters", page: CharacterPage, } | { "kind": "character", character: Character, } | { "kind": "conversations", page: ConversationPage, } | { "kind": "conversation", conversation: Conversation, } | { "kind": "messages", page: ConversationMessagePage, } | { "kind": "message", message: ConversationMessage, } | { "kind": "draft", draft: ConversationDraft, } | { "kind": "prepared", conversation: Conversation, participants: Array<Character>, messages: Array<ConversationMessage>, truncated: boolean,
/**
 * Who answers next; None when nobody is present.
 */
nextSpeaker: CharacterId | null, } | { "kind": "scene", scene: RoomScene, } | { "kind": "generation", generation: ConversationGeneration, } | { "kind": "trace", page: ConversationTracePage, } | { "kind": "provider_settings", settings: ConversationProviderSettings, } | { "kind": "credential_ready", ready: boolean, } | { "kind": "analysis", batch: ConversationAnalysisBatch, };

export type ImageFit = "contain" | "width" | "height";

export type ImageDirection = "ltr" | "rtl";

export type ImageReaderSettings = { paged: boolean, fit: ImageFit, paired: boolean, firstPageSingle: boolean, collate: boolean, direction: ImageDirection, showOverlay: boolean, showAnnotations: boolean, };

export type ImagePageDescriptor = { sourceId: string, contentRevision: string, pageIndex: number, resourceId: string, position: DocumentPosition, };

export type OcrPoint = { x: number, y: number, };

export type OcrQuad = { topLeft: OcrPoint, topRight: OcrPoint, bottomRight: OcrPoint, bottomLeft: OcrPoint, };

export type OcrRect = { x: number, y: number, width: number, height: number, };

export type OcrCandidate = { text: string, confidence: number | null, };

export type OcrAvailability = "ready" | "unavailable";

export type OcrProvider = { id: string, label: string, revision: string, availability: OcrAvailability, languages: Array<string>, scripts: Array<string>, packageId?: string, };

export type OcrRegion = { id: string, text: string, quad: OcrQuad, candidates: Array<OcrCandidate>, language: string | null, orientation: string | null, readingOf: string | null, contextRegionIds?: Array<string> | null, };

export type OcrRequest = { requestId: string, sourceId: string, contentRevision: string, resourceId: string, providerId: string, recognitionLanguages: Array<string>, crop: OcrRect | null, };

export type OcrPlan = { requestId: string, sourceId: string, contentRevision: string, resourceId: string, path: string, mimeType: string, pageIndex: number | null, crop: OcrRect | null, providerId: string, recognitionLanguages: Array<string>, };

export type OcrStageEvidence = { profileRevision: string, packageRevision: string, detections: Array<OcrQuad>, groups: Array<Array<number>>, rawRecognition: Array<string>, };

export type OcrNativeResult = { requestId: string, provider: OcrProvider, width: number, height: number, crop: OcrRect | null, regions: Array<OcrRegion>, stageEvidence?: OcrStageEvidence | null, };

export type OcrPage = { sourceId: string, contentRevision: string, resourceId: string, ocrRevision: number, provider: OcrProvider, width: number, height: number, crop: OcrRect | null, regions: Array<OcrRegion>, };

export type OcrRecovery = { "state": "unknown" } | { "state": "pending" } | { "state": "cancelled" } | { "state": "completed", page: OcrPage, };

export type ImagePageLocation = { sourceId: string, contentRevision: string, resourceId: string, path: string, mimeType: string, pageIndex: number | null, };

export type OcrCorrection = { commandId: string, sourceId: string, contentRevision: string, resourceId: string, expectedRevision: number, region: OcrRegion, };

export type OcrPackageProjection = { packageId: string, packageVersion: string, packageRevision: string, };

export type OcrEvidence = { sourceId: string, resourceId: string, ocrRevision: number, parentRevision: number | null, request: OcrRequest | null, result: OcrNativeResult | null, correction: OcrCorrection | null, package: OcrPackageProjection | null, };

export type OcrAnalyzedRegion = { regionId: string, text: string, tokens: Array<AnalyzedToken>, };

export type OcrOccurrenceKnowledge = { regionId: string, tokenStart: number, status: string, };

export type OcrAnalysisBatch = { sourceId: string, contentRevision: string, resourceId: string, ocrRevision: number, packageId: string, packageVersion: string, packageRevision: string, regions: Array<OcrAnalyzedRegion>, annotations: Array<OcrOccurrenceKnowledge>, };

export type DocumentFormat = "text" | "epub" | "pdf" | "images";

export type DocumentWritingMode = "auto" | "horizontal" | "vertical";

export type DocumentFlow = "horizontal-tb" | "vertical-rl" | "vertical-lr";

export type DocumentFont = "source" | "serif" | "sans";

export type DocumentAppearance = { writingMode: DocumentWritingMode, font: DocumentFont, fontSize: number, lineHeight: number, letterSpacing: number, };

export type DocumentPosition = { parserRevision: string, resource: string, blockId: string, offset: number, };

export type SourceReading = { start: number, end: number, text: string, };

export type DocumentImage = { resourceId: string, alt: string, };

export type DocumentBlock = { resource: string, id: string, kind: string, text: string, readings: Array<SourceReading>, image: DocumentImage | null, page: number | null, writingMode: DocumentFlow | null, };

export type DocumentRecord = { id: string, title: string, documentPath: string, contentRevision: string, parserRevision: string, format: DocumentFormat, packageId: string, packageVersion: string, position: DocumentPosition | null, appearance: DocumentAppearance, progression: string | null, totalBlocks: number, totalPages: number, fidelity: Array<string>, };

export type PlaceName = { "kind": "text", text: string, } | { "kind": "page", number: number, } | { "kind": "empty" };

export type DocumentNavigation = { name: PlaceName, position: DocumentPosition, };

export type DocumentWindow = { source: DocumentRecord, firstOrdinal: number, blocks: Array<DocumentBlock>, previous: DocumentPosition | null, next: DocumentPosition | null, };

export type DocumentContentsPage = { sourceId: string, parserRevision: string, items: Array<DocumentNavigation>, nextOffset: number | null, };

export type DocumentSearchScope = "text" | "recognized_pages";

export type DocumentSearchCursor = { identity: string, index: number, region: number, offset: number, unavailable: number, };

export type DocumentSearchQuery = { sourceId: string, contentRevision: string, parserRevision: string, scope: DocumentSearchScope, text: string, after: DocumentSearchCursor | null, };

export type DocumentSearchHit = { position: DocumentPosition, anchor: SourceAnchor, };

export type DocumentSearchPage = { sourceId: string, contentRevision: string, parserRevision: string, scope: DocumentSearchScope, text: string, hits: Array<DocumentSearchHit>, next: DocumentSearchCursor | null, scanned: number, total: number, unavailable: number, };

export type DocumentCheckpoint = { sourceId: string, contentRevision: string, position: DocumentPosition, appearance: DocumentAppearance, };

export type DocumentResourceLocation = { sourceId: string, resourceId: string, path: string, mimeType: string, byteLength: number, };

export type DocumentAnalyzedBlock = { resource: string, blockId: string, start: number, text: string, tokens: Array<AnalyzedToken>, };

export type DocumentOccurrenceKnowledge = { resource: string, blockId: string, tokenStart: number, status: string, };

export type DocumentAnalysisBatch = { sourceId: string, contentRevision: string, parserRevision: string, packageId: string, packageVersion: string, packageRevision: string, blocks: Array<DocumentAnalyzedBlock>, annotations: Array<DocumentOccurrenceKnowledge>, };

export type ReviewSessionId = string;

export type ReviewEncounterId = string;

export type ReviewWorkId = string;

export type ReviewCaptureId = string;

export type AttemptQuality = "missed" | "struggled" | "fluent";

export type ReviewDirection = "written" | "focused" | "audio";

export type AskedPart = { id: string, label: string, mnemonic: string | null,
/**
 * What this part tests, and the ability that link stands for, if it stands for one.
 */
link: LinkEnd, ability: string | null, };

export type Written = { from: number, to: number, writing: WritingTag, };

export type ReviewQuestion = { id: string, contractVersion: number, direction: ReviewDirection, cue: string,
/**
 * The writing of the cue. Missing: nobody claims any.
 */
cueWriting?: WritingTag, answer: string,
/**
 * The parts of the answer in a named writing. The rest, such as a meaning, claims none.
 */
answerWriting?: Array<Written>, parts: Array<AskedPart>, givenAway: Array<LinkEnd>, requiredMedia: AuthoredMediaId | null, };

export type MaterialPracticePreview = { materialId: MaterialId, materialRevision: number, packageRevision: string, fingerprint: string, questions: Array<ReviewQuestion>, };

export type ChoiceOption = { id: string, label: string,
/**
 * The writing of the label. Missing: the package claims none.
 */
writing?: WritingTag, };

export type ChoiceRequest = { seed: number, distractors: Array<string>, };

export type ResponseSpec = { "kind": "self_report" } | { "kind": "typed_text", maxBytes: number, } | { "kind": "choice_id", options: Array<ChoiceOption>, };

export type TaskResponse = { "kind": "typed_text", text: string, } | { "kind": "choice_id", id: string, };

export type TaskContract = { responseSpec: ResponseSpec,
/**
 * The package's own name for the question. Its check takes it back.
 */
question: string,
/**
 * Knowledge disclosed by revealing the answer, including related task directions.
 */
solutionGivesAway: Array<LinkEnd>, attribution: string, limit: QuestionLimit, };

export type ReviewSubject = { materialId: MaterialId, materialRevision: number, } | { itemId: string, };

export type ReviewTask = { responseSpec: ResponseSpec, attribution: string, limit: QuestionLimit, };

export type ReviewCapture = { id: ReviewCaptureId, response: TaskResponse, conditions: ReviewConditions, feedback: CheckResult | null, };

export type Got = "wrong" | "part" | "shaky" | "right" | "skip" | "unjudged";

export type Judge = "check" | "self" | "outside";

export type Environment = "review" | "practice" | "assessment" | "word_sync" | "reader" | "watch" | "messenger" | "knowledge" | "outside";

export type WordMark = "level" | "reading";

export type WordMarks = { environment: Environment, level: boolean, reading: boolean,
/**
 * What the learner can turn on and off there. Settings has a switch for each.
 */
choices: Array<WordMark>, };

export type Way = "remembered" | "worked_out" | "lucky";

export type QuestionLimit = "dictionary_facts" | "few_options" | "one_example";

export type CheckedPart = { id: string, got: Got, };

export type CheckResult = { parts: Array<CheckedPart>, };

export type PracticeItem = { materialId: MaterialId, source: SourceAnchor | null, };

export type ItemPracticeItem = { packageId: string, packageRevision: string, itemId: string, abilities: Array<string>, source: SourceAnchor | null,
/**
 * The link that stands for its one ability, if another meaning than the first is meant.
 */
link?: LinkEnd, };

export type SourceItem = { itemId: string, source: SourceAnchor, };

export type WordSyncQuery = { packageId: string, ability: string, filter: CollectionFilter, limit: number, };

export type SessionMode = { "kind": "continuous",
/**
 * Only what belongs to this language. Missing: everything the learner has.
 */
packageId?: string, } | { "kind": "finite", limit: number, packageId?: string, } | { "kind": "practice", items: Array<PracticeItem>, } | { "kind": "item_practice", items: Array<ItemPracticeItem>, scaffolds?: Array<ScaffoldKind>, } | { "kind": "collection_practice", selectionId: CollectionSelectionId, abilities: Array<string>, } | { "kind": "word_sync", query: WordSyncQuery, items: Array<ItemPracticeItem>, } | { "kind": "assessment", query: AssessmentQuery, sections: Array<AssessmentDraw>, } | { "kind": "material_practice", materialId: MaterialId, materialRevision: number, packageRevision: string, fingerprint: string, };

export type ReviewSessionState = "active" | "paused" | "complete" | "unavailable" | "stopped";

export type ReviewDelivery = "not_required" | "pending" | "started" | "completed" | "interrupted" | "failed";

export type ScaffoldKind = "cue" | "solution" | "solution_before" | "inspector" | "source" | "shown_again" | "sound_above" | "meaning_beside" | "source_sound" | "card_front" | { "package": string };

export type ReviewConditions = { revealed: boolean, timesShown: number, scaffolds: Array<ScaffoldKind>, delivery: ReviewDelivery, };

export type ReviewEncounter = { id: ReviewEncounterId, workId: ReviewWorkId, packageId: string, packageVersion: string, packageRevision: string, questionId: string, questionContractVersion: number, direction: ReviewDirection, cue: string, cueWriting?: WritingTag, answer: string | null, answerWriting?: Array<Written>, parts: Array<AskedPart>, givenAway: Array<LinkEnd>, requiredMedia: AuthoredMediaId | null, source: SourceAnchor | null, conditions: ReviewConditions, correction: boolean, task?: ReviewTask, capture?: ReviewCapture,
/**
 * While an answer is corrected: what it counts as now. It is read from the history for
 * every reply and never stored with the question.
 */
kept?: Array<ReviewGrade>, } & ({ materialId: MaterialId, materialRevision: number, } | { itemId: string, });

export type ReviewSession = { id: ReviewSessionId, revision: number, mode: SessionMode, state: ReviewSessionState, completed: number, total: number | null, encounter: ReviewEncounter | null, canUndo: boolean,
/**
 * Asked beside the next question, and gone once it is answered or passed over.
 */
mixUp?: MixUpQuestion,
/**
 * Missing while it goes on, and if the learner ended it.
 */
end?: ReviewEnd, };

export type ReviewStart = { commandId: string, sessionId: ReviewSessionId, mode: SessionMode, };

export type ReviewMutation = { commandId: string, sessionId: ReviewSessionId, expectedRevision: number, };

export type ReviewGrade = { partId: string, quality: AttemptQuality | null, way: Way, easy: boolean, };

export type ReviewResponse = { encounterId: ReviewEncounterId, grades: Array<ReviewGrade>, captureId?: ReviewCaptureId,
/**
 * Missing if nobody saw how long it took.
 */
ms?: Timing,
/**
 * The writings this device drew in their own letter shapes. One it has no font for is not here,
 * and the history claims nothing about it.
 */
drawn?: Array<WritingTag>, };

export type ReviewCommand = { "kind": "start", start: ReviewStart, } | { "kind": "next", mutation: ReviewMutation, } | { "kind": "stop", mutation: ReviewMutation, } | { "kind": "reveal", mutation: ReviewMutation, encounterId: ReviewEncounterId,
/**
 * As in an answer, for what the solution shows.
 */
drawn?: Array<WritingTag>, } | { "kind": "delivery", mutation: ReviewMutation, encounterId: ReviewEncounterId, delivery: ReviewDelivery, } | { "kind": "scaffold", mutation: ReviewMutation, encounterId: ReviewEncounterId, scaffold: ScaffoldKind, } | { "kind": "capture_response", mutation: ReviewMutation, encounterId: ReviewEncounterId, response: TaskResponse, } | { "kind": "submit", mutation: ReviewMutation, response: ReviewResponse, } | { "kind": "undo", mutation: ReviewMutation, } | { "kind": "correct", mutation: ReviewMutation, response: ReviewResponse, } | { "kind": "mix_up", mutation: ReviewMutation, answer: MixUpAnswer, } | { "kind": "pause", mutation: ReviewMutation, } | { "kind": "resume", mutation: ReviewMutation, };

export type ReviewCommit = { commandId: string, committedRevision: number, session: ReviewSession, };

export type SourceLocator = { "kind": "message", conversationId: ConversationId, messageId: MessageId, messageRevision: number, contextStart: number, selectionStart: number, selectionEnd: number, } | { "kind": "image", resourceId: string, pageIndex: number | null, ocrRevision: number, regionId: string, contextStart: number, selectionStart: number, selectionEnd: number, } | { "kind": "document", parserRevision: string, resource: string, blockId: string,
/**
 * Byte offset of SourceAnchor.text in the original canonical block.
 */
contextStart: number,
/**
 * UTF-8 selection offsets into SourceAnchor.text, not display geometry.
 */
selectionStart: number, selectionEnd: number, } | { "kind": "video", subtitleRevision: string | null, cueIndex: number | null, selectionStart: number, selectionEnd: number, positionMs: number, subtitleOffsetMs: number, playbackRate: number, };

export type SourceAnchor = { sourceId: string, contentRevision: string, packageId: string, packageVersion: string,
/**
 * Untouched source text; authored context edits do not rewrite coordinates.
 */
text: string, locator: SourceLocator, };

export type MaterialId = string;

export type AuthoredMediaId = string;

export type MaterialMediaKind = "image" | "audio" | "video";

export type MediaSegment = { sourceId: string, contentRevision: string, startMs: number, endMs: number, };

export type AuthoredMedia = { id: AuthoredMediaId, kind: MaterialMediaKind, name: string, mimeType: string, byteLength: number, };

export type MaterialAudioBinding = { packageId: string, itemId: string | null, phrase: string, };

export type MaterialAttachment = { mediaId: AuthoredMediaId,
/**
 * Origin belongs to this use of the bytes, not the shared asset.
 */
segment: MediaSegment | null,
/**
 * An explicit authored assertion, valid only for this exact target/phrase.
 */
audioBinding?: MaterialAudioBinding | null, };

export type MediaCaptureSelection = { "kind": "frame", positionMs: number, } | { "kind": "audio", startMs: number, endMs: number, } | { "kind": "video", startMs: number, endMs: number, } | { "kind": "cue", subtitleRevision: string, cueIndex: number, mediaKind: MaterialMediaKind, };

export type MediaCaptureRequest = { sourceId: string, contentRevision: string, selection: MediaCaptureSelection, };

export type MediaCapturePlan = { sourceId: string, contentRevision: string, path: string, kind: MaterialMediaKind, startMs: number, endMs: number, };

export type CapturedMediaFile = { path: string, kind: MaterialMediaKind, name: string, segment: MediaSegment, };

export type MaterialMediaImport = { path: string, kind: MaterialMediaKind, name: string, segment: MediaSegment | null, audioBinding?: MaterialAudioBinding | null, };

export type MaterialMediaLocation = { media: AuthoredMedia, path: string, };

export type PackageItem = { packageId: string, itemId: string, };

export type MaterialContent = { packageId: string, itemId: string | null, packageRevision: string | null,
/**
 * The selected package-produced snapshot, not a positional linguistic ID.
 */
sense: Meaning | null, phrase: string, sound: string, meaning: string, context: string, notes: string, examples: Array<string>, source: SourceAnchor | null, attachments: Array<MaterialAttachment>, };

export type Material = { id: MaterialId, revision: number, excluded: boolean, content: MaterialContent, media: Array<AuthoredMedia>,
/**
 * Those of `media` whose files another device still has to send.
 */
awaited?: Array<AuthoredMediaId>, };

export type MaterialCreate = { commandId: string, content: MaterialContent, distinct: boolean, mediaImports?: Array<MaterialMediaImport>, };

export type MaterialEdit = { commandId: string, id: MaterialId, expectedRevision: number, content: MaterialContent, excluded: boolean, mediaImports?: Array<MaterialMediaImport>, };

export type MaterialRemove = { commandId: string, id: MaterialId, expectedRevision: number, };

export type MaterialRemoval = { id: MaterialId, committedRevision: number, };

export type MaterialProposalId = string;

export type MaterialReference = { id: MaterialId, revision: number, };

export type MaterialProposalAcceptance = { "state": "saved", materialId: MaterialId, committedRevision: number, reused: boolean, } | { "state": "duplicate", materialIds: Array<MaterialId>, };

export type MaterialProposalState = { "state": "pending" } | { "state": "accepted", materialId: MaterialId, committedRevision: number, } | { "state": "rejected" };

export type MaterialProposal = { id: MaterialProposalId, revision: number,
/**
 * Text-only draft. Existing authored media is preserved by the replacement owner.
 */
content: MaterialContent, replaces: MaterialReference | null, generationId: GenerationId | null, state: MaterialProposalState, };

export type MaterialSuggestion = { commandId: string, content: MaterialContent, replaces: MaterialReference | null, };

export type MaterialProposalDecision = { "kind": "edit", patch: MaterialBulkPatch, } | { "kind": "accept", distinct: boolean, } | { "kind": "reject" };

export type MaterialProposalReview = { commandId: string, id: MaterialProposalId, expectedRevision: number, decision: MaterialProposalDecision, };

export type MaterialProposalReceipt = { commandId: string, proposal: MaterialProposal, committedRevision: number, acceptance: MaterialProposalAcceptance | null, };

export type MaterialProposalQuery = { after: MaterialProposalId | null, packageId: string | null, pendingOnly: boolean, };

export type MaterialProposalPage = { items: Array<MaterialProposal>, next: MaterialProposalId | null, };

export type MaterialGenerationBasis = { "kind": "source", source: SourceAnchor, } | { "kind": "material", material: MaterialReference, };

export type MaterialGenerationStart = { commandId: string, basis: MaterialGenerationBasis, instruction: string, maximum: number, };

export type MaterialGenerationReport = { commandId: string, generation: ConversationGeneration, label: string, maximum: number,
/**
 * Collection is an explicit, atomic review admission, never learner evidence.
 */
collected: boolean, proposalIds: Array<MaterialProposalId>,
/**
 * How many of what came back could not be used. The trace of the reply has all of it.
 */
unusable: number, };

export type MaterialGenerationPage = { items: Array<MaterialGenerationReport>, next: GenerationId | null, };

export type MaterialBulkPatch = { phrase: string | null, sound: string | null, meaning: string | null, context: string | null, notes: string | null, examples: Array<string> | null, };

export type MaterialBulkAction = { "kind": "add", distinct: boolean, } | { "kind": "edit", patch: MaterialBulkPatch, } | { "kind": "exclude", excluded: boolean, } | { "kind": "remove" };

export type MaterialBulkStart = { commandId: string, selectionId: CollectionSelectionId, action: MaterialBulkAction, };

export type MaterialBulkPhase = "running" | "completed" | "failed" | "cancelled" | "interrupted";

export type MaterialBulkStatus = { command: MaterialBulkStart, phase: MaterialBulkPhase, total: number, processed: number, succeeded: number, duplicates: number, failed: number,
/**
 * Of a removal: how many items were brought back.
 */
restored: number, resultsAvailable: boolean,
/**
 * Why it did not get to its end.
 */
failure: Failure | null, };

export type MaterialBulkOutcome = { "state": "saved", materialId: MaterialId, committedRevision: number, reused: boolean, } | { "state": "removed", materialId: MaterialId, committedRevision: number, } | { "state": "restored", materialId: MaterialId, committedRevision: number, } | { "state": "duplicate", materialIds: Array<MaterialId>, } | { "state": "failed", failure: Failure, };

export type MaterialBulkItem = { entry: CollectionSelectionEntry, label: string, outcome: MaterialBulkOutcome | null, };

export type MaterialBulkPage = { items: Array<MaterialBulkItem>, next: string | null, };

export type MaterialBulkCommand = { "kind": "start", command: MaterialBulkStart, } | { "kind": "retry", commandId: string, } | { "kind": "status", commandId: string, } | { "kind": "jobs" } | { "kind": "cancel", commandId: string, } | { "kind": "results", commandId: string, after: string | null, } | { "kind": "release", commandId: string, } | { "kind": "undo", commandId: string, };

export type MaterialQuery = { after: MaterialId | null, query: string, sourceId: string | null, includeExcluded: boolean, };

export type MaterialPage = { items: Array<Material>, next: MaterialId | null, };

export type MaterialWriteResult = { "status": "saved", material: Material, reused: boolean, committedRevision: number, } | { "status": "duplicate", items: Array<Material>, };

export type CaptureAvailability = { "state": "eligible" } | { "state": "existing", materialId: MaterialId, excluded: boolean, } | { "state": "excluded" };

export type MaterialEligibility = { item: PackageItem, availability: CaptureAvailability,
/**
 * External flashcard stores that already hold this item, whatever its local state.
 */
externalStorage: Array<ExternalStorageRef>, };

export type ExternalStorageRef = { providerId: string, label: string, };

export type CaptureExclusion = { commandId: string, item: PackageItem, excluded: boolean, };

export type MaterialCaptureBatch = { packageId: string, commands: Array<MaterialCreate>, };

export type MaterialCaptureResult = { "state": "saved", commandId: string, materialId: MaterialId, committedRevision: number, reused: boolean, } | { "state": "duplicate", commandId: string, materialIds: Array<MaterialId>, } | { "state": "failed", commandId: string, failure: Failure, };

export type ReadingSpan = { start: number, end: number, text: string, attribution: string, base?: string, };

export type LinguisticLabel = { id: string, label: string, color: string | null, attribution: string, };

export type LevelScale = { id: string, label: string, attribution: string, };

export type TextColorLayer = { property: string, weight: number, };

export type TextColoring = { layers: Array<TextColorLayer>, knownFade: number, ink: number, };

export type InlineLevel = { scaleId: string, level: string, label: string, rank: number, attribution: string, };

export type ContourUnit = { text: string, height: number, };

export type PronunciationContour = { id: string, reading: string, units: Array<ContourUnit>, followingHeight: number | null, label: string, color: string | null, attribution: string, };

export type LinguisticPresentation = { readings: Array<ReadingSpan>, labels: Array<LinguisticLabel>, contours: Array<PronunciationContour>, levels?: Array<InlineLevel>, properties?: Array<LinguisticLabel>, };

export type ItemSummary = { itemId: string, title: string, sound: string | null, reading: string | null, meaning: Array<string>, presentation: LinguisticPresentation | null, };

export type DictionaryResult = { "state": "available", summary: ItemSummary, } | { "state": "unavailable", itemId: string, failure: Failure, };

export type DictionaryBatch = { sourceId: string, subtitleRevision: string, packageId: string, packageVersion: string, packageRevision: string, items: Array<DictionaryResult>, };

export type SubtitleDirection = "previous" | "next";

export type OccurrenceKnowledge = { cueIndex: number, tokenStart: number, status: string, };

export type InspectionTrigger = "click" | "immediate" | "delayed" | "modifier";

export type SubtitleLimitation = "styling" | "positioning" | "effects";

export type MediaTrackKind = "audio" | "subtitles";

export type TrackAvailability = "available" | "image_subtitles" | "unsupported_codec";

export type MediaTrack = { kind: MediaTrackKind, ordinal: number, number: number, language: string | null, name: string | null, default: boolean, availability: TrackAvailability, };

export type SourceRecord = { id: string, title: string, mediaPath: string, mediaRevision: string, subtitlePath: string | null, subtitleRevision: string | null, packageId: string, packageVersion: string, positionMs: number, durationMs: number, subtitleOffsetMs: number, subtitleOffsetRevision: number, playbackRate: number, inspectionTrigger: InspectionTrigger, subtitleLimitations: Array<SubtitleLimitation>, audioTrack: number | null, };

export type Cue = { index: number, startMs: number, endMs: number, text: string, };

export type SourceWindow = { source: SourceRecord, cues: Array<Cue>, totalCues: number, };

export type CuePosition = { sourceId: string, subtitleRevision: string, cueIndex: number, positionMs: number, };

export type TranscriptPage = { sourceId: string, subtitleRevision: string, cues: Array<Cue>, nextIndex: number | null, };

export type CollectionDescription = { abilities: Array<Ability>, wordSyncAbilities?: Array<string>, kinds: Array<LinguisticLabel>, scopes: Array<LinguisticLabel>, levels: Array<InlineLevel>, outcomes?: Array<OutcomeDefinition>, };

export type OutcomeProvenance = "community_list" | "authored_curriculum" | "assessment_mapping";

export type OutcomeMember = { "kind": "level", scaleId: string, level: string, } | { "kind": "scope", id: string, } | { "kind": "unsupplied" };

export type OutcomeGroup = { id: string, label: string, member: OutcomeMember, };

export type OutcomeRequirement = { id: string, label: string, groups: Array<string>, ability: string, };

export type AssessmentGrading = "self_graded" | "validated";

export type AssessmentFeedback = "answer_after_each_response" | "after_completion";

export type AssessmentSection = { id: string, label: string, group: string, ability: string, items: number,
/**
 * A pass mark only where the source defines one; absent means none exists.
 */
minimumCorrect: number | null, };

export type AssessmentChoice = { options: number, };

export type AssessmentBlueprint = { id: string, label: string, sections: Array<AssessmentSection>,
/**
 * Active time; pauses are recorded and excluded. Absent means untimed.
 */
timeLimitSeconds: number | null, grading: AssessmentGrading, choice: AssessmentChoice | null, feedback: AssessmentFeedback, attribution: string, };

export type OutcomeDefinition = { id: string, label: string, provenance: OutcomeProvenance, attribution: string, groups: Array<OutcomeGroup>, requirements: Array<OutcomeRequirement>, assessments: Array<AssessmentBlueprint>, };

export type ManagedAction = { "kind": "list" } | { "kind": "connect", issuer: string, token: string, } | { "kind": "sync", id: string, } | { "kind": "consent", id: string, detail: boolean, } | { "kind": "disconnect", id: string, };

export type ManagedAssignment = { title: string, materialId: MaterialId, completed: boolean, };

export type AssignmentBadge = { materialId: MaterialId, institution: string, title: string, completed: boolean, };

export type ManagedAccount = { id: string, issuer: string, institution: string, role: string, required: Array<string>, completion: boolean, performance: boolean, detail: boolean, pending: number, assignments: Array<ManagedAssignment>, };

export type PlanGoal = { packageId: string, outcomeId: string, groups: Array<string>,
/**
 * Calendar date `YYYY-MM-DD`; it changes action selection, not evidence.
 */
deadline: string | null, dailyMinutes: number | null, revision: number, };

export type LearningAction = { "kind": "resume", sessionId: ReviewSessionId, } | { "kind": "review" } | { "kind": "read", sourceId: string, title: string, } | { "kind": "watch", sourceId: string, title: string, } | { "kind": "conversation", conversationId: ConversationId, title: string, } | { "kind": "defer" };

export type LearningDecision = { action: LearningAction,
/**
 * What else is possible.
 */
others: Array<LearningAction>,
/**
 * mLearn is still working out what is worth asking. Ask again in a moment.
 */
gettingReady: boolean, dailyMinutes: number | null, deadline: string | null, goalLabel: string | null, learningAvailable: boolean, };

export type StorageCategory = "presentation" | "traces" | "learner" | "material" | "documents" | "conversations" | "catalogs" | "packages" | "other";

export type StorageUsage = { category: StorageCategory, bytes: number,
/**
 * A maintenance threshold, never a quota on protected content.
 */
budgetBytes: number | null, overBudget: boolean, };

export type ProgressQuery = { scope: CollectionQuery | null, ability: string | null, after: string | null, };

export type ProgressObservation = {
/**
 * The package's name for the ability, if it lists the ability.
 */
label: string | null, got: Got,
/**
 * The solution was there, or had been a moment ago, so it is not in the totals.
 */
helped: boolean, };

export type AnsweredWord = { "kind": "listed", packageId: string, summary: ItemSummary, } | { "kind": "saved", packageId: string, phrase: string, };

export type HistoryEntry = { id: string, at: number,
/**
 * Missing: a newer version of mLearn saved it somewhere this one does not know.
 */
environment: Environment | null, materialId: MaterialId | null,
/**
 * Missing: its language is gone, or never had a list with it.
 */
word: AnsweredWord | null, observations: Array<ProgressObservation>, };

export type ProgressPage = { attempts: number,
/**
 * Results without help, how many of them were right, and how many almost.
 */
assessed: number, fluent: number, almost: number, items: Array<HistoryEntry>, next: string | null, };

export type ChanceBasis = "answers" | "usual" | "worked_out" | "unproven";

export type LinkAsked = { link: LinkEnd,
/**
 * The kind of the link, as its item names it.
 */
kind: string, };

export type LinkChanceQuery = { packageId: string, links: Array<LinkAsked>, };

export type LastAnswer = {
/**
 * In milliseconds since 1970.
 */
at: number,
/**
 * What was said to be known is right, and what was said to be unknown is wrong.
 */
got: Got,
/**
 * Nobody asked: the learner said so.
 */
said: boolean, };

export type LinkChance = { link: LinkEnd, manages: number,
/**
 * Where the chance lies two times out of three.
 */
between: [number, number], basis: ChanceBasis,
/**
 * How many whole answers, and how many misses among them.
 */
answers: number, misses: number,
/**
 * Missing: it was never answered here without help.
 */
last?: LastAnswer,
/**
 * How likely it could be worked out from `through`. Neither is part of the chance.
 * Missing: nobody looked for a way, because nothing asks it or because that takes a
 * moment longer.
 */
worksOut?: number, through: Array<LinkEnd>, };

export type LearningTrait = "known_before" | "order_matters" | "holds" | "own_rating_weaker" | "haste_weaker" | "rates_high" | "part_help_enough" | "works_out";

export type LearningValue = { value: number, error: number, };

export type LearningPoint = { at: number, value: number, error: number, };

export type LearningLine = { about: LearningTrait,
/**
 * The language it is about. Missing: all of them together.
 */
packageId: string | null,
/**
 * The kind of link in the package's own words. Missing: all kinds together.
 */
label: string | null, now: LearningValue,
/**
 * Every four weeks, oldest first.
 */
before: Array<LearningPoint>,
/**
 * Too little data: the number is hardly surer than before the first answer.
 */
tooLittle: boolean, };

export type LearningPause = { began: number, days: number, forgottenDays: number, };

export type LearningReport = { lines: Array<LearningLine>, pause: LearningPause | null, };

export type MixUpGuess = { link: LinkEnd, shown: string,
/**
 * How it sounds and what it means, where words that are written the same have to be told
 * apart.
 */
sound?: string, meaning?: string, };

export type TypedGuess = { "kind": "taken", text: string, guess: MixUpGuess, } | { "kind": "offered", text: string, guesses: Array<MixUpGuess>, };

export type ReviewEnd = "nothing_helps" | "missed_rests" | "missed_waits";

export type MixUpQuestion = { encounterId: ReviewEncounterId, link: LinkEnd,
/**
 * What its question showed.
 */
cue: string,
/**
 * What was shown as the answer, which stays in view beside the guesses.
 */
answer?: string, answerWriting?: Array<Written>,
/**
 * The writing of the cue and of every guess, which are of the same kind.
 */
writing?: WritingTag,
/**
 * At most four, the likeliest mix-up first.
 */
guesses: Array<MixUpGuess>,
/**
 * The language has a text that something else could be typed in.
 */
takesText: boolean, typed?: TypedGuess, };

export type MixUpAnswer = { "kind": "guess", link: LinkEnd, } | { "kind": "text", text: string, } | { "kind": "as_written" } | { "kind": "skip" };

export type PlanGoalSave = { commandId: string,
/**
 * `goal.revision` is the expected stored revision; 0 creates the goal.
 */
goal: PlanGoal, };

export type GroupAvailability = { "state": "available" } | { "state": "unavailable", reason: GroupUnavailable, };

export type GroupUnavailable = { "kind": "unsupplied" } | { "kind": "not_in_catalog" };

export type AssessmentGap = { "kind": "outside_goal" } | { "kind": "no_group" } | { "kind": "too_few", section: string, };

export type GroupCoverage = { group: string, label: string, availability: GroupAvailability, items: number,
/**
 * Members also in another selected group, counted once in the distinct total.
 */
shared: number, };

export type CoverageCounts = { known: number, inferredKnown: number, inferredUnknown: number, unknown: number, untracked: number, };

export type RequirementCoverage = { requirement: string, label: string, ability: string, counts: CoverageCounts, unavailableGroups: Array<string>, };

export type AssessmentAvailability = { assessment: string, label: string, timeLimitSeconds: number | null, grading: AssessmentGrading,
/**
 * Options per item of the package's checked choice form, where it offers one.
 */
checkedOptions: number | null, items: number, unavailable: AssessmentGap | null, };

export type EvidenceLimit = { "kind": "not_official", provenance: OutcomeProvenance, } | { "kind": "no_success_condition" } | { "kind": "unavailable_group", group: string, label: string, } | { "kind": "claims_are_not_measurements", count: number, } | { "kind": "untracked", count: number, } | { "kind": "self_graded" } | { "kind": "sample", drawn: number, pool: number, section: string, } | { "kind": "no_pass_mark", section: string, } | { "kind": "late_not_scored", count: number, } | { "kind": "unanswered", count: number, } | { "kind": "practice_only" };

export type ScopeCoverage = { packageId: string, packageRevision: string, outcomeId: string, groups: Array<GroupCoverage>, distinctItems: number, overlappingItems: number, requirements: Array<RequirementCoverage>, assessments: Array<AssessmentAvailability>, limits: Array<EvidenceLimit>, };

export type AssessmentQuery = { packageId: string, outcomeId: string, assessmentId: string,
/**
 * The package's checked choice form instead of the self-graded one.
 */
checked: boolean, };

export type AssessmentDraw = { section: string, items: Array<ItemPracticeItem>, choices: Array<ChoiceRequest>, };

export type AssessmentItemOutcome = "correct" | "incorrect" | "late" | "unanswered";

export type AssessmentItemResult = { itemId: string, label: string, outcome: AssessmentItemOutcome, };

export type AssessmentSectionResult = { section: string, label: string, ability: string, pool: number, minimumCorrect: number | null,
/**
 * Present only where a pass mark exists and the section is finished.
 */
met: boolean | null, items: Array<AssessmentItemResult>, };

export type AssessmentProgress = "in_progress" | "finished" | "ended";

export type AssessmentResult = { sessionId: ReviewSessionId, query: AssessmentQuery, label: string, packageRevision: string, grading: AssessmentGrading, feedback: AssessmentFeedback, timeLimitSeconds: number | null, elapsedSeconds: number, pausedSeconds: number, progress: AssessmentProgress, sections: Array<AssessmentSectionResult>, limits: Array<EvidenceLimit>, };

export type CollectionLevelMembership = { scaleId: string, level: string, };

export type Commonness = { perMillion: number | null,
/**
 * How many links and meanings it has. Common items have more of both.
 */
links: number, };

export type ListedItem = { summary: ItemSummary, kind: string,
/**
 * The link that stands for each ability the item has.
 */
main: { [key in string]?: LinkEnd },
/**
 * Those of them that cannot be asked.
 */
unasked: Array<string>, scopes: Array<string>,
/**
 * Full source memberships, separate from the selected inline display level.
 */
levels: Array<CollectionLevelMembership>, common: Commonness, extensions: Record<string, unknown>, };

export type CollectionList = "knowledge" | "material";

export type CollectionSort = "default" | "label_ascending" | "label_descending";

export type CollectionMaterialState = "assigned" | "saved" | "unsaved" | "excluded" | "not_excluded";

export type CollectionFilter = { "kind": "all", filters: Array<CollectionFilter>, } | { "kind": "any", filters: Array<CollectionFilter>, } | { "kind": "not", filter: CollectionFilter, } | { "kind": "text", text: string, } | { "kind": "scope", id: string, } | { "kind": "level", scaleId: string, level: string, } | { "kind": "ability", ability: string, states: Array<KnowledgeState>, } | { "kind": "material", state: CollectionMaterialState, } | { "kind": "source", sourceId: string, } | { "kind": "item_kind", id: string, };

export type CollectionQuery = {
/**
 * None browses Material across packages; Knowledge requires one package.
 */
packageId: string | null, list: CollectionList, filter: CollectionFilter, sort: CollectionSort,
/**
 * Opaque, query- and revision-bound cursor; never a renderer array offset.
 */
after: string | null, };

export type CollectionItem = { "kind": "item", item: ListedItem, knowledge: Array<LinkState>, materialCount: number, } | { "kind": "material", material: Material, item: ListedItem | null, knowledge: Array<LinkState>, };

export type CollectionPage = { items: Array<CollectionItem>,
/**
 * Present on Material pages when any assignments exist, even if this page has none.
 */
assignments?: Array<AssignmentBadge>, count: number, next: string | null,
/**
 * Opaque bookmark for the preceding bounded window in this same order.
 */
previous: string | null,
/**
 * Absent for readable saved Material without an available package catalog.
 */
packageRevision: string | null, knowledgeRevision: number, materialRevision: number, };

export type CollectionResult = { "state": "ready", page: CollectionPage, } | { "state": "preparing", processed: number, total: number, } | { "state": "unavailable", failure: Failure, };

export type CollectionPreparationCommand = { commandId: string, packageId: string, };

export type CollectionPreparationPhase = "preparing" | "cancelling" | "succeeded" | "cancelled" | "failed";

export type CollectionPreparationStatus = { command: CollectionPreparationCommand, phase: CollectionPreparationPhase, processed: number, total: number | null,
/**
 * Why it did not get to its end.
 */
failure: Failure | null, };

export type CollectionSelectionId = string;

export type CollectionItemId = { "kind": "item", itemId: string, } | { "kind": "material", id: MaterialId, };

export type CollectionSelectionSource = { "kind": "matching", query: CollectionQuery, } | { "kind": "items", query: CollectionQuery, items: Array<CollectionItemId>, } | { "kind": "amend", selectionId: CollectionSelectionId, query: CollectionQuery, add: Array<CollectionItemId>, remove: Array<CollectionItemId>, };

export type CollectionSelectionCreate = { commandId: string, source: CollectionSelectionSource, };

export type CollectionSelection = { id: CollectionSelectionId, packageId: string | null, packageRevision: string | null, itemCount: number, materialCount: number, inUse?: boolean, };

export type CollectionSelectionEntry = { item: CollectionItemId, packageId: string, packageRevision: string | null, materialRevision: number | null, };

export type CollectionSelectionPage = { items: Array<CollectionSelectionEntry>, next: string | null, };

export type CollectionSelectionMembership = { item: CollectionItemId, selected: boolean, };

export type Candidate = { item: Dot, seen: Array<Dot>, hints?: Array<string>, link: LinkEnd | null, };

export type TokenContent = { "kind": "text" } | { "kind": "word", candidates: Array<Candidate>, } | { "kind": "no_entry" };

export type AnalyzedToken = { start: number, end: number, text: string, content: TokenContent, displayText?: string, presentation?: LinguisticPresentation, nearbyMeaning?: boolean, notStudied?: boolean, };

export type CueAnalysis = { cue: Cue, tokens: Array<AnalyzedToken>, };

export type AnalysisBatch = { sourceId: string, subtitleRevision: string, packageId: string, packageVersion: string, packageRevision: string, cues: Array<CueAnalysis>, annotations: Array<OccurrenceKnowledge>, };

export type Meaning = { dot: Dot, heading: string, labels: Array<string>, texts: Array<string>, examples: Array<Example>, notes: Array<string>, language: string, from: string | null, };

export type Example = { text: string, word: Array<[number, number]>, means: string | null, by: string | null, };

export type Dot = string;

export type Link = string;

export type End = string;

export type LinkEnd = string;

export type WritingTag = string;

export type Shown = { ch: string, v: string,
/**
 * A stretch of the source, or the time it was there.
 */
span?: [number, number],
/**
 * In which letter shapes. Missing: nobody claims any, as for a sound or a page image.
 */
writing?: WritingTag, };

export type Timing = { answered: number, submitted?: number, };

export type EndMeaning = { dot: Dot, shown: Array<Shown>, };

export type KnowledgeState = "untracked" | "known" | "unknown" | "inferred_known" | "inferred_unknown";

export type Unit = "text" | "time";

export type Heard = "written" | "reading" | "notation" | "sound";

export type Channel = { id: string, label: string, unit: Unit,
/**
 * Missing: it says nothing about how an item sounds, no voice is given it, and a film that
 * plays gives nothing of it away.
 */
heard?: Heard, };

export type Sounds = {
/**
 * For the eye, where the title does not say it.
 */
shown: string | null,
/**
 * The same, only if a voice can read it aloud. A saved word keeps it.
 */
reading: string | null,
/**
 * What a voice reads aloud. Missing: nothing here can be said.
 */
spoken: string | null, };

export type EndKind = { end: End, label: string, };

export type LinkKind = { id: string, label: string, ends: Array<EndKind>, };

export type Ability = { id: string, label: string, kind: string, end: End, };

export type Situation = { id: string, label: string, ways: Array<Array<string>>, };

export type Description = { language: string, label: string, attribution: string,
/**
 * The writing of its texts, so that they are drawn in the right letter shapes. Missing: it
 * claims none.
 */
writing?: WritingTag, channels: Array<Channel>, kinds: Array<LinkKind>,
/**
 * The first one colours content.
 */
abilities: Array<Ability>, situations: Array<Situation>, bridges?: Array<BridgeKind>, levelScales?: Array<LevelScale> | null, textColoring?: TextColoring | null, catalog?: CollectionDescription | null, };

export type Listed = { kind: string, scopes: Array<string>, levels: Array<CollectionLevelMembership>,
/**
 * Abilities it has that can never be asked fairly, such as a word that stands in its meaning.
 */
unasked?: Array<string>, };

export type ItemLink = { link: Link, kind: string, ends: { [key in End]?: EndMeaning },
/**
 * The display group its meaning belongs to.
 */
group?: string | null,
/**
 * Where it holds, if that is limited: a region, a politeness, a period.
 */
place?: string | null,
/**
 * Older names with exactly the same meaning. The history under them counts fully.
 */
sameAs?: Array<Link>,
/**
 * The link this one was split from. That one keeps its own state; this one starts
 * untracked.
 */
splitFrom?: Array<Link>, };

export type Fact = { label: string, values: Array<string>, attribution: string, };

export type BridgeKind = { id: string, label: string, };

export type Item = { item: Dot,
/**
 * What sort of thing it is, in the package's own words.
 */
label: string,
/**
 * Its title, and after it how it sounds if the title does not say so. What a voice can read
 * aloud follows from the channel of each.
 */
shown: Array<Shown>, links: Array<ItemLink>,
/**
 * Where lists put it, in the names of the catalog.
 */
listed?: Listed | null,
/**
 * The link that stands for each ability in lists and colours.
 */
main: { [key in string]?: LinkEnd },
/**
 * Some links were left out, such as rare forms. They come when `seen` names them.
 */
more?: boolean, senses?: Array<Meaning>, presentation?: LinguisticPresentation | null, facts?: Array<Fact>,
/**
 * It is nothing to study by itself, such as an ending. A text still shows it and it can be
 * looked up, but no list, count, goal or question is about it.
 */
notStudied?: boolean,
/**
 * How often it is met: times per million words of running text. Missing: not known, and no
 * guess belongs here. Word Sync then asks what the learner met, saved or has on a goal
 * first, after that items with more links and meanings before those with fewer, and mixes
 * what is equal, the same way each time for the same learner.
 */
perMillion?: number | null, attribution: string, };

export type MetItem = { packageId: string,
/**
 * Set if the item was found by this revision of the package.
 */
expectedRevision: string | null, item: Dot, seen: Array<Dot>,
/**
 * The package's own hints, as they came with the item.
 */
hints?: Array<string>, };

export type LinkState = { link: LinkEnd, state: KnowledgeState, };

export type KnownItem = { packageId: string, packageVersion: string, packageRevision: string, item: Item, sounds: Sounds,
/**
 * Every end of every link that is not untracked.
 */
states: Array<LinkState>,
/**
 * Those whose state is what the learner said. Only that can be taken back.
 */
said: Array<LinkEnd>,
/**
 * For each of its meanings, the link that stands for each ability if that one is meant.
 */
meant: Array<{ [key in string]?: LinkEnd }>, };

export type RelatedQuery = { met: MetItem, after: string | null, };

export type RelatedBridge = {
/**
 * In the package's own words.
 */
label: string, from: LinkEnd, to: LinkEnd, };

export type RelatedPage = { center: KnownItem, related: Array<KnownItem>, bridges: Array<RelatedBridge>, next: string | null, };

export type EvidenceQuery = { link: LinkEnd, after: string | null, };

export type EvidenceKind = { "kind": "said", said: TapKind, } | { "kind": "answered", got: Got, judge: Judge,
/**
 * Something gave a part of it away, or nobody knows whether there was help.
 */
helped: boolean,
/**
 * Worked out or lucky, not remembered.
 */
worked: boolean,
/**
 * What the learner typed or chose.
 */
response: string | null, } | { "kind": "given" };

export type Evidence = { id: string,
/**
 * When it happened.
 */
t: number,
/**
 * Missing: a newer version of mLearn saved it somewhere this one does not know.
 */
environment: Environment | null, imported: boolean, what: EvidenceKind, undone: boolean, corrected: boolean,
/**
 * The state rests on it.
 */
now: boolean, };

export type EvidencePage = { link: LinkEnd, state: KnowledgeState, items: Array<Evidence>, next: string | null, };

export type TapKind = "known" | "unknown" | "withdraw" | "wrong";

export type Tap = {
/**
 * A repeated command is the same tap.
 */
commandId: string, met: MetItem, link: LinkEnd, said: TapKind,
/**
 * Where the word was opened.
 */
environment: Environment, cue: Array<Shown>,
/**
 * The word it was opened from, with the help that stood around it.
 */
thing: MetThing, minutesEast: number, };

export type MetThing = {
/**
 * Its place in the text, in bytes.
 */
place: [number, number],
/**
 * Several if the package was unsure, the likeliest first.
 */
candidates: Array<Candidate>,
/**
 * What stood around it: how it sounds, what it means.
 */
scaffolds: Array<ScaffoldKind>, };

export type MeetingReport = {
/**
 * A repeated command is the same meeting.
 */
commandId: string, packageId: string, environment: Environment, source: Source,
/**
 * The letter shapes its text was really drawn in. Missing: this device claims none, as for
 * the print of a page image.
 */
writing?: WritingTag,
/**
 * In milliseconds since 1970.
 */
began: number, minutesEast: number, shownMs: number,
/**
 * The stretch of a film or recording it belongs to, in milliseconds.
 */
played: [number, number] | null, things: Array<MetThing>,
/**
 * What the learner did meanwhile. An entry is a place in `things`.
 */
acts: Array<Act>, };

export type Source = { id: string, revision: string, };

export type Act = { "open": { ms: number, entry: number, } } | { "hover": { ms: number, entry: number, lasted: number, } } | { "replay": { ms: number, source: [number, number], } };

export type KnowledgeKey = { packageId: string, itemId: string, ability: string, };

export type ThemeColors = { background: string, surface: string, text: string, muted: string, accent: string, onAccent: string, border: string, };

export type ThemeDocument = { schemaVersion: number, id: string, name: string, colors: ThemeColors, radius: number, textScale: number, spacingScale: number, extensions: Record<string, unknown>, };

export type ViewPreferences = { revision: number, inlineLevelScale: string | null,
/**
 * False until the learner picks marks: the active language's own scale applies.
 * True with no scale is an explicit "no level marks".
 */
inlineLevelScaleChosen: boolean, starCollapse: StarCollapse,
/**
 * The package of the language being learned. It stays when that package is removed, so nothing
 * takes its place unasked. `None` until a language was installed.
 */
learningLanguage: string | null,
/**
 * Whether a wide Reader shows its pages beside the source.
 */
pageRail: boolean,
/**
 * The language of the interface, as its tag. `None` follows the system. It belongs to this device.
 */
interfaceLanguage: string | null,
/**
 * What every environment draws around words.
 */
marks: Array<WordMarks>, };

export type StarCollapse = "auto" | "always" | "never";

export type PackageSummary = { id: string, displayName?: string | null,
/**
 * The writing its name quotes.
 */
writing?: WritingTag, version: string, capabilities: Array<string>, };

export type PackageIssue = { packageId: string,
/**
 * What it was called when it was installed, if that can still be read.
 */
name: string | null, failure: Failure, };

export type PackageInstallCommand = { packageId: string, commandId: string, };

export type PackageInstallPhase = "downloading" | "validating" | "succeeded" | "failed" | "cancelled";

export type PackageInstallStatus = { command: PackageInstallCommand, phase: PackageInstallPhase, downloadedBytes: number, totalBytes: number | null,
/**
 * Why it did not get to its end.
 */
failure: Failure | null, };

export type Topic = "answers" | "anki_notes" | "word_list" | "devices" | "files" | "recognition_models" | "package_install" | "watch_together";

export type Snapshot = { protocolVersion: number, revision: number, theme: ThemeDocument, viewPreferences?: ViewPreferences, codePolicy: string, catalogConfigured: boolean, installedPackages: Array<PackageSummary>, packageIssues?: Array<PackageIssue>, };

export type Request = { "type": "devices", command: DeviceCommand, } | { "type": "conversation", command: ConversationCommand, } | { "type": "watch_together", command: WatchTogetherCommand, } | { "type": "speech", command: SpeechCommand, } | { "type": "exchange", command: ExchangeCommand, } | { "type": "backup", command: BackupCommand, } | { "type": "image_page", sourceId: string, pageIndex: number, } | { "type": "image_reader_settings", sourceId: string, } | { "type": "save_image_reader_settings", sourceId: string, settings: ImageReaderSettings, } | { "type": "import_image_collection", paths: Array<string>, title: string, packageId: string, } | { "type": "image_page_location", sourceId: string, resourceId: string, } | { "type": "plan_ocr", request: OcrRequest, } | { "type": "ocr_recovery", request: OcrRequest, } | { "type": "complete_ocr", result: OcrNativeResult, } | { "type": "cancel_ocr", requestId: string, } | { "type": "read_ocr", sourceId: string, resourceId: string, ocrRevision: number | null, } | { "type": "ocr_evidence", sourceId: string, resourceId: string, ocrRevision: number, } | { "type": "correct_ocr", correction: OcrCorrection, } | { "type": "analyze_ocr", sourceId: string, resourceId: string, ocrRevision: number, regionIds: Array<string>, } | { "type": "postprocess_ocr", sourceId: string, resourceId: string, ocrRevision: number, } | { "type": "what_is", paths: Array<string>, } | { "type": "open_document", path: string, packageId: string, } | { "type": "resume_document", sourceId: string, } | { "type": "recent_documents" } | { "type": "document_window", sourceId: string, position: DocumentPosition | null, } | { "type": "document_passages", sourceId: string, position: DocumentPosition, before: boolean, } | { "type": "document_contents", sourceId: string, after: number | null, } | { "type": "search_document", query: DocumentSearchQuery, } | { "type": "return_source_anchor", anchor: SourceAnchor, } | { "type": "checkpoint_document", checkpoint: DocumentCheckpoint, } | { "type": "set_document_language", sourceId: string, packageId: string, } | { "type": "analyze_document", sourceId: string, position: DocumentPosition | null, } | { "type": "document_resource", sourceId: string, resourceId: string, } | { "type": "review", command: ReviewCommand, } | { "type": "review_session", sessionId: ReviewSessionId, } | { "type": "review_sessions" } | { "type": "return_review_source", sessionId: ReviewSessionId, encounterId: ReviewEncounterId, } | { "type": "snapshot" } | { "type": "recent_sources" } | { "type": "available_packages" } | { "type": "plan_material_media", request: MediaCaptureRequest, } | { "type": "material_media", id: AuthoredMediaId, } | { "type": "materials", query: MaterialQuery, } | { "type": "material", id: MaterialId, } | { "type": "material_proposals", query: MaterialProposalQuery, } | { "type": "material_generation", id: GenerationId, } | { "type": "material_generations", after: GenerationId | null, } | { "type": "collect_material_generation", id: GenerationId, } | { "type": "material_proposal", id: MaterialProposalId, } | { "type": "suggest_material", command: MaterialSuggestion, } | { "type": "review_material_proposal", command: MaterialProposalReview, } | { "type": "return_material_proposal_source", id: MaterialProposalId, } | { "type": "create_material", command: MaterialCreate, } | { "type": "update_material", command: MaterialEdit, } | { "type": "remove_material", command: MaterialRemove, } | { "type": "material_bulk", command: MaterialBulkCommand, } | { "type": "capture_materials", batch: MaterialCaptureBatch, } | { "type": "material_eligibility", items: Array<PackageItem>, } | { "type": "set_capture_exclusion", command: CaptureExclusion, } | { "type": "return_material_source", id: MaterialId, } | { "type": "open_source", path: string, packageId: string, } | { "type": "resume_source", sourceId: string, } | { "type": "attach_subtitles", sourceId: string, path: string, } | { "type": "source_window", sourceId: string, positionMs: number, } | { "type": "transcript", sourceId: string, afterIndex: number | null, query: string, } | { "type": "cue_position", sourceId: string, subtitleRevision: string, cueIndex: number, } | { "type": "set_subtitle_offset", sourceId: string, offsetMs: number, } | { "type": "align_subtitle_offset", sourceId: string, subtitleRevision: string, expectedOffsetRevision: number, positionMs: number, direction: SubtitleDirection, } | { "type": "set_playback_rate", sourceId: string, rate: number, } | { "type": "source_tracks", sourceId: string, } | { "type": "attach_embedded_subtitles", sourceId: string, number: number, } | { "type": "set_audio_track", sourceId: string, ordinal: number | null, } | { "type": "set_inspection_trigger", sourceId: string, trigger: InspectionTrigger, } | { "type": "set_source_language", sourceId: string, packageId: string, } | { "type": "save_position", sourceId: string, positionMs: number, durationMs: number, } | { "type": "analyze_source", sourceId: string, positionMs: number, } | { "type": "analyze_transcript", sourceId: string, afterIndex: number | null, query: string, } | { "type": "describe_language", packageId: string, } | { "type": "collection", query: CollectionQuery, } | { "type": "refresh_material_collection", query: CollectionQuery, } | { "type": "create_collection_selection", command: CollectionSelectionCreate, } | { "type": "collection_selection", id: CollectionSelectionId, } | { "type": "collection_selections" } | { "type": "collection_selection_membership", id: CollectionSelectionId, packageId: string | null, list: CollectionList, items: Array<CollectionItemId>, } | { "type": "collection_selection_page", id: CollectionSelectionId, after: string | null, } | { "type": "release_collection_selection", id: CollectionSelectionId, } | { "type": "prepare_collection", command: CollectionPreparationCommand, } | { "type": "collection_preparation_status", commandId: string | null, } | { "type": "cancel_collection_preparation", commandId: string, } | { "type": "look_up", met: MetItem, } | { "type": "tap", tap: Tap, } | { "type": "related", query: RelatedQuery, } | { "type": "prepare_source_practice", packageId: string, packageRevision: string, items: Array<SourceItem>, } | { "type": "prepare_word_sync", query: WordSyncQuery, } | { "type": "managed", action: ManagedAction, } | { "type": "plan_goals" } | { "type": "storage_usage" } | { "type": "progress", query: ProgressQuery, } | { "type": "next_change", topic: Topic, after: number | null, } | { "type": "learner_ready" } | { "type": "link_chances", query: LinkChanceQuery, } | { "type": "learning" } | { "type": "learning_decision", packageId: string, outcomeId: string | null, } | { "type": "save_plan_goal", command: PlanGoalSave, } | { "type": "remove_plan_goal", commandId: string, packageId: string, outcomeId: string, } | { "type": "plan_coverage", goal: PlanGoal, } | { "type": "prepare_assessment", query: AssessmentQuery, } | { "type": "assessment_result", sessionId: ReviewSessionId, } | { "type": "preview_material_practice", materialId: MaterialId, materialRevision: number, } | { "type": "inspect_items", sourceId: string, subtitleRevision: string, packageRevision: string,
/**
 * The words as the text gave them: the form that stands there decides the meaning.
 */
words: Array<Candidate>, } | { "type": "item_summaries", packageId: string, packageRevision: string, words: Array<Candidate>, } | { "type": "evidence", query: EvidenceQuery, } | { "type": "meet", meeting: MeetingReport, } | { "type": "keep_meeting", meeting: MeetingReport, } | { "type": "save_kept_meetings" } | { "type": "save_theme", document: ThemeDocument, expectedRevision: number, commandId: string, } | { "type": "save_inline_level_scale", scaleId: string | null,
/**
 * Return to the active language's own scale; `scale_id` must then be null.
 */
languageDefault: boolean, expectedRevision: number, commandId: string, } | { "type": "choose_learning_language", packageId: string, } | { "type": "choose_interface_language", language: string | null, } | { "type": "show_page_rail", shown: boolean, } | { "type": "show_word_mark", environment: Environment, mark: WordMark, shown: boolean, } | { "type": "keep_failure", sentence: string, } | { "type": "save_star_collapse", collapse: StarCollapse, expectedRevision: number, commandId: string, } | { "type": "install_package", command: PackageInstallCommand, } | { "type": "package_install_status", commandId: string, } | { "type": "current_package_install" } | { "type": "remove_package", packageId: string, } | { "type": "cancel_package_install", commandId: string, } | { "type": "invoke_plugin", packageId: string, capability: string, input: unknown, };

export type Response = { "type": "devices", status: DeviceStatus, } | { "type": "view_preferences", preferences: ViewPreferences, } | { "type": "related", page: RelatedPage, } | { "type": "collection", result: CollectionResult, } | { "type": "document_search", page: DocumentSearchPage, } | { "type": "collection_selection", selection: CollectionSelection, } | { "type": "collection_selections", selections: Array<CollectionSelection>, } | { "type": "collection_selection_membership", id: CollectionSelectionId, items: Array<CollectionSelectionMembership>, } | { "type": "collection_selection_page", id: CollectionSelectionId, page: CollectionSelectionPage, } | { "type": "collection_selection_released", id: CollectionSelectionId, } | { "type": "collection_preparation", status: CollectionPreparationStatus | null, } | { "type": "conversation", result: ConversationResult, } | { "type": "watch_together", session: WatchTogetherSession | null, } | { "type": "speech", result: SpeechResult, } | { "type": "exchange", result: ExchangeResult, } | { "type": "backup", result: BackupResult, } | { "type": "conversation_material_source", conversation: Conversation, message: ConversationMessage, anchor: SourceAnchor, } | { "type": "image_page", page: ImagePageDescriptor, } | { "type": "image_reader_settings", sourceId: string, settings: ImageReaderSettings, } | { "type": "image_page_location", location: ImagePageLocation, } | { "type": "ocr_plan", plan: OcrPlan, } | { "type": "ocr_page", page: OcrPage, } | { "type": "ocr_cached", page: OcrPage | null, } | { "type": "ocr_recovery", recovery: OcrRecovery, } | { "type": "ocr_cancelled", requestId: string, } | { "type": "ocr_evidence", evidence: OcrEvidence, } | { "type": "ocr_analysis", batch: OcrAnalysisBatch, } | { "type": "image_material_source", window: DocumentWindow, page: OcrPage, anchor: SourceAnchor, } | { "type": "document", window: DocumentWindow, } | { "type": "documents", sources: Array<DocumentRecord>, } | { "type": "document_contents", page: DocumentContentsPage, } | { "type": "document_analysis", batch: DocumentAnalysisBatch, } | { "type": "document_resource", location: DocumentResourceLocation, } | { "type": "document_material_source", window: DocumentWindow, anchor: SourceAnchor, } | { "type": "review", commit: ReviewCommit, } | { "type": "review_session", session: ReviewSession, } | { "type": "review_sessions", sessions: Array<ReviewSession>, } | { "type": "material_media_plan", plan: MediaCapturePlan, } | { "type": "material_media", location: MaterialMediaLocation, } | { "type": "materials", page: MaterialPage, } | { "type": "material", material: Material, } | { "type": "material_proposals", page: MaterialProposalPage, } | { "type": "material_generation", report: MaterialGenerationReport, } | { "type": "material_generations", page: MaterialGenerationPage, } | { "type": "material_proposal", proposal: MaterialProposal, } | { "type": "material_proposal_reviewed", receipt: MaterialProposalReceipt, } | { "type": "material_written", outcome: MaterialWriteResult, } | { "type": "material_removed", outcome: MaterialRemoval, } | { "type": "material_bulk_status", status: MaterialBulkStatus, } | { "type": "material_bulk_jobs", jobs: Array<MaterialBulkStatus>, } | { "type": "material_bulk_released", commandId: string, } | { "type": "material_bulk_page", commandId: string, page: MaterialBulkPage, } | { "type": "material_captured", results: Array<MaterialCaptureResult>, } | { "type": "material_eligibility", items: Array<MaterialEligibility>, } | { "type": "capture_exclusion_changed", item: MaterialEligibility, } | { "type": "material_source", window: SourceWindow, anchor: SourceAnchor, } | { "type": "snapshot", snapshot: Snapshot, } | { "type": "file_kind", kind: FileKind, } | { "type": "sources", sources: Array<SourceRecord>, } | { "type": "packages", packages: Array<PackageSummary>, } | { "type": "source", window: SourceWindow, } | { "type": "transcript", page: TranscriptPage, } | { "type": "cue_position", position: CuePosition, } | { "type": "position_saved" } | { "type": "analysis", batch: AnalysisBatch, } | { "type": "language", description: Description, } | { "type": "item", item: KnownItem, } | { "type": "dictionary", batch: DictionaryBatch, } | { "type": "item_summaries", packageId: string, packageRevision: string, items: Array<DictionaryResult>, } | { "type": "source_practice", items: Array<ItemPracticeItem>, } | { "type": "word_sync", items: Array<ItemPracticeItem>, } | { "type": "managed", accounts: Array<ManagedAccount>, } | { "type": "plan_goals", goals: Array<PlanGoal>, } | { "type": "storage_usage", categories: Array<StorageUsage>, } | { "type": "progress", page: ProgressPage, } | { "type": "change", topic: Topic, count: number, } | { "type": "learner_ready", ready: boolean, } | { "type": "link_chances", chances: Array<LinkChance> | null, } | { "type": "learning", report: LearningReport | null, } | { "type": "learning_decision", decision: LearningDecision, } | { "type": "plan_goal", goal: PlanGoal, } | { "type": "plan_coverage", coverage: ScopeCoverage, } | { "type": "assessment", sections: Array<AssessmentDraw>, } | { "type": "assessment_result", result: AssessmentResult, } | { "type": "material_practice_preview", preview: MaterialPracticePreview, } | { "type": "evidence", page: EvidencePage, } | { "type": "met" } | { "type": "saved", revision: number, } | { "type": "installed", package: PackageSummary, } | { "type": "media_tracks", sourceId: string, tracks: Array<MediaTrack>, } | { "type": "package_removed", packageId: string, } | { "type": "package_install_status", status: PackageInstallStatus | null, } | { "type": "plugin_result", output: unknown, } | { "type": "error", failure: Failure, };
