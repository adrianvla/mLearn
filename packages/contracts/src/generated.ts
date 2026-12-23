// Generated from mlearn-core. Run npm run codegen; do not edit.

export type JsonValue = number | string | boolean | Array<JsonValue> | { [key in string]?: JsonValue } | null;

export type RelationCategory = "identity" | "property" | "alternative" | "support";

export type GraphProperty = { id: string, label: string, value: JsonValue, attribution: string, };

export type LinguisticEntity = { id: string, kind: LinguisticLabel, label: string,
/**
 * Only this explicit binding permits learner access. Shared labels,
 * pronunciations, dictionary grouping and edges never imply a binding.
 */
targetId: string | null, capabilities: Array<Capability>, properties: Array<GraphProperty>, attribution: string, };

export type LinguisticRelation = { id: string, category: RelationCategory, predicate: LinguisticLabel, from: string, to: string, qualifiers: Array<GraphProperty>, attribution: string, };

export type GraphConnection = { relation: LinguisticRelation, entity: LinguisticEntity, };

export type GraphNeighborhood = { entity: LinguisticEntity, connections: Array<GraphConnection>, next: string | null, };

export type GraphCursor = { identity: string, after: string, };

export type GraphQuery = { packageId: string, targetId: string, expectedRevision: string | null, after: GraphCursor | null, };

export type GraphPage = { packageId: string, packageVersion: string, packageRevision: string, entity: LinguisticEntity, connections: Array<GraphConnection>, knowledge: Array<KnowledgeProjection>, next: GraphCursor | null, };

export type ContactId = string;

export type ConversationId = string;

export type MessageId = string;

export type GenerationId = string;

export type ConversationKind = "direct" | "thread" | "room";

export type ConversationRole = "user" | "assistant";

export type ConversationContentStatus = "pending" | "partial" | "complete" | "failed" | "cancelled" | "interrupted" | "invalidated" | "deleted";

export type GenerationStatus = "pending" | "streaming" | "complete" | "failed" | "cancelled" | "interrupted" | "invalidated";

export type ConversationTraceKind = "prompt" | "request" | "delta" | "response" | "tool_call" | "tool_result" | "error";

export type Contact = { id: ContactId, revision: number, name: string, description: string, archived: boolean,
/**
 * Persistent speaking voice for this person; empty uses the provider default.
 */
voice: string, };

export type ContactPage = { items: Array<Contact>, next: ContactId | null, };

export type Conversation = { id: ConversationId, revision: number, kind: ConversationKind, title: string, purpose: string, packageId: string, participants: Array<ContactId>, discarded: boolean,
/**
 * Members who are away: they neither speak nor witness what happens meanwhile.
 */
absent: Array<ContactId>, };

export type ConversationPreview = { conversationId: ConversationId, messageId: MessageId, text: string, createdAtMs: number, status: ConversationContentStatus, };

export type ConversationPage = { items: Array<Conversation>, previews: Array<ConversationPreview>, next: ConversationId | null, };

export type ConversationDraft = { conversationId: ConversationId, revision: number, text: string, replyTo: MessageReference | null, };

export type MessageReference = { id: MessageId, revision: number, };

export type ConversationMessage = { id: MessageId, conversationId: ConversationId, sequence: number, revision: number, role: ConversationRole, participantId: ContactId | null, replyTo: MessageReference | null, text: string, contentRevision: string, createdAtMs: number, status: ConversationContentStatus, generationId: GenerationId | null, sources: Array<SourceAnchor>,
/**
 * Participants present when this happened. Empty only for records written before
 * witnesses were recorded, which every participant of that conversation saw.
 */
witnesses: Array<ContactId>,
/**
 * The Thread message this Room event was deliberately integrated from.
 */
integratedFrom: MessageReference | null,
/**
 * How much of a spoken reply was actually heard.
 */
delivery: SpeechDelivery | null, };

export type ConversationMessagePage = { items: Array<ConversationMessage>, next: number | null, };

export type ConversationGeneration = { id: GenerationId, conversationId: ConversationId, conversationRevision: number, userMessageId: MessageId, assistantMessageId: MessageId, retryOf: GenerationId | null, status: GenerationStatus, startedAtMs: number | null, finishedAtMs: number | null, error: string | null, };

export type GenerationContext = { generation: ConversationGeneration, conversation: Conversation, participants: Array<Contact>, messages: Array<ConversationMessage>, truncated: boolean, };

export type ConversationTraceRow = { sequence: number, kind: ConversationTraceKind, content: string, atMs: number, };

export type ConversationTracePage = { generation: ConversationGeneration, inputs: Array<MessageReference>, items: Array<ConversationTraceRow>, next: number | null, };

export type MessageAnalysis = { messageId: MessageId, messageRevision: number, contentRevision: string, text: string, tokens: Array<AnalyzedToken>, };

export type MessageOccurrenceKnowledge = { messageId: MessageId, tokenStart: number, status: string, };

export type ConversationAnalysisBatch = { conversationId: ConversationId, packageId: string, packageVersion: string, packageRevision: string, messages: Array<MessageAnalysis>, knowledge: Array<KnowledgeProjection>, annotations: Array<MessageOccurrenceKnowledge>, };

export type ConversationProviderSettings = { revision: number, endpoint: string, model: string, sessionCredentialReady: boolean, };

export type CanonEntry = { position: number, text: string, };

export type ConversationWorld = { conversationId: ConversationId, revision: number, scenario: string, canon: Array<CanonEntry>, progress: number, };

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

export type SpeechResult = { "kind": "settings", settings: SpeechSettings, } | { "kind": "audio", audio: string, mime: string, model: string, voice: string, } | { "kind": "transcript", text: string, model: string, } | { "kind": "delivery", message: ConversationMessage, };

export type WatchTogetherCommand = { "action": "create", sourceId: string, } | { "action": "join", roomCode: string, } | { "action": "publish", playing: boolean, positionMs: number, playbackRate: number, } | { "action": "state" } | { "action": "leave" };

export type DeviceCommand = { "kind": "status" } | { "kind": "discover" } | { "kind": "receive", peer: string | null, } | { "kind": "connect", address: string, peer: string | null, pin: string | null, } | { "kind": "cancel" } | { "kind": "unpair", peer: string, } | { "kind": "set_relay", address: string | null, } | { "kind": "relay_sync" };

export type DevicePeer = { id: string, lastSync: string | null, };

export type DeviceStatus = { peers: Array<DevicePeer>, conflicts: Array<DeviceConflict>, nearby: Array<string>, port: number | null, address: string | null, relay: string | null, pin: string | null, failed: boolean, warnLimit: boolean, };

export type DeviceConflictKind = "knowledge" | "material" | "review" | "other";

export type DeviceConflictReason = "superseded" | "diverged" | "unavailable" | "newer";

export type DeviceConflict = { kind: DeviceConflictKind, reason: DeviceConflictReason, at: string, };

export type WatchTogetherConnection = "connected" | "reconnecting" | "lost";

export type WatchTogetherSource = { contentRevision: string, title: string, durationMs: number, };

export type SharedPlayback = {
/**
 * Room order assigned by the relay; a later change always has a higher revision.
 */
revision: number, playing: boolean, positionMs: number, playbackRate: number,
/**
 * This learner made the latest change, so their own player already shows it.
 */
own: boolean, };

export type WatchTogetherSession = { roomCode: string, hosting: boolean, connection: WatchTogetherConnection,
/**
 * Learners currently in the room, this one included.
 */
participants: number, source: WatchTogetherSource,
/**
 * This learner's own copy of the room's source; absent when it is not in their library.
 */
localSourceId: string | null, playback: SharedPlayback | null, };

export type ExchangeFormat = "mlearn_v2" | "mlearn_archive" | "anki";

export type ExchangeExportFormat = "mlearn_archive" | "anki_package" | "anki_collection";

export type ExchangeIssueReason = "unmapped" | "missing_media" | "invalid" | "conflict" | "rejected" | "missing_field";

export type ExchangeIssue = { reason: ExchangeIssueReason,
/**
 * The source's own name for the field, record kind or item.
 */
subject: string, count: number, };

export type ExchangeGroup = {
/**
 * The language the source recorded for these items; None when it recorded none.
 */
language: string | null,
/**
 * The language package the source itself named; such a group imports only into it.
 */
packageId: string | null, items: number, imported: number,
/**
 * Word knowledge the source recorded for this language (statuses and tracked words).
 */
knowledge: number, };

export type ExchangePreview = {
/**
 * Identifies the validated, staged source; imports name it so a changed file is never used.
 */
source: string, format: ExchangeFormat, title: string, groups: Array<ExchangeGroup>, media: number, reviews: number, issues: Array<ExchangeIssue>, };

export type ExchangeTally = { created: number, reused: number, updated: number, reviews: number,
/**
 * Word knowledge recorded by this import.
 */
knowledgeAdded: number,
/**
 * Word knowledge an earlier import already recorded, or that this profile already states.
 */
knowledgePresent: number, issues: Array<ExchangeIssue>, };

export type ExchangeProgress = { processed: number, total: number,
/**
 * The offset to continue from; None once the group is complete.
 */
next: number | null, tally: ExchangeTally, };

export type ExchangeExported = { items: number, media: number, reviews: number, knowledge: number, };

export type ImportedReview = { answeredAtMs: number,
/**
 * The source scheduler's own button (Anki: 1 again .. 4 easy).
 */
rating: number, intervalDays: number, durationMs: number, };

export type ImportedKnowledgeKind = "assertion" | "inference";

export type ImportedKnowledgeStatus = "known" | "learning" | "unknown";

export type ImportedKnowledge = { format: ExchangeFormat, kind: ImportedKnowledgeKind,
/**
 * Absent when the source tracked the word without reducing it to a status.
 */
status: ImportedKnowledgeStatus | null,
/**
 * False when the source spoke of the word and this target is one of several it may mean.
 */
exact: boolean, atMs: number | null,
/**
 * How often the source saw the word, when it counted.
 */
seen: number | null, };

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
endpoint: string, deck: string, noteType: string, phraseField: string, readingField: string, meaningField: string, };

export type AnkiPeer = { "state": "not_configured" } | { "state": "unavailable", reason: string, } | { "state": "connected", decks: Array<string>, noteTypes: Array<string>, };

export type AnkiStatus = { peer: AnkiPeer,
/**
 * Material already linked with the peer, available while it is away.
 */
linked: number, };

export type AnkiSent = { sent: number, issues: Array<ExchangeIssue>, };

export type ExchangeCommand = { "action": "inspect", path: string, } | { "action": "import", source: string, language: string | null, packageId: string, offset: number, } | { "action": "release", source: string, } | { "action": "export", path: string, format: ExchangeExportFormat, } | { "action": "origins", materialId: MaterialId, } | { "action": "read_anki" } | { "action": "save_anki", commandId: string, expectedRevision: number, endpoint: string, deck: string, noteType: string, phraseField: string, readingField: string, meaningField: string, } | { "action": "check_anki" } | { "action": "pull_anki", packageId: string, offset: number, } | { "action": "send_to_anki", after: MaterialId | null, };

export type ExchangeResult = { "kind": "preview", preview: ExchangePreview, } | { "kind": "progress", progress: ExchangeProgress, } | { "kind": "released" } | { "kind": "exported", exported: ExchangeExported, } | { "kind": "origins", origins: Array<MaterialOrigin>, } | { "kind": "anki_settings", settings: AnkiSettings, } | { "kind": "anki_status", status: AnkiStatus, } | { "kind": "anki_sent", sent: AnkiSent, next: MaterialId | null, };

export type BackupCommand = { "kind": "status" } | { "kind": "create", path: string, } | { "kind": "check", path: string, } | { "kind": "restore", path: string | null, };

export type BackupCounts = { items: number, answers: number,
/**
 * Words the learner marked Known or Unknown.
 */
words: number, documents: number, media: number, };

export type BackupResult = { "kind": "status",
/**
 * When the last restore replaced a profile that can still be put back.
 */
previousAtMs: number | null, } | { "kind": "created", counts: BackupCounts,
/**
 * Media this profile names whose files were already gone.
 */
missing: number, } | { "kind": "checked", counts: BackupCounts, createdAtMs: number, } | { "kind": "restored", counts: BackupCounts, };

export type ConversationTurn = { commandId: string, conversationId: ConversationId, expectedRevision: number, userMessageId: MessageId, assistantMessageId: MessageId, generationId: GenerationId, participantId: ContactId, text: string, replyTo: MessageReference | null, sources: Array<SourceAnchor>, };

export type ConversationRetry = { commandId: string, generationId: GenerationId, previousGenerationId: GenerationId, assistantMessageId: MessageId, expectedRevision: number, };

export type GenerationRequestRecord = { commandId: string, generationId: GenerationId, prompt: string, request: string, startedAtMs: number, };

export type GenerationDelta = { commandId: string, generationId: GenerationId, sequence: number, text: string, atMs: number, };

export type GenerationOutcome = { "kind": "complete", response: string, } | { "kind": "failed", error: string, } | { "kind": "cancelled" };

export type GenerationFinish = { commandId: string, generationId: GenerationId, outcome: GenerationOutcome, finishedAtMs: number, };

export type ConversationCommand = { "action": "list_contacts", after: ContactId | null, query: string, archived: boolean | null, } | { "action": "get_contact", id: ContactId, } | { "action": "save_contact", commandId: string, contact: Contact, expectedRevision: number, } | { "action": "list_conversations", after: ConversationId | null, query: string, } | { "action": "get_conversation", id: ConversationId, } | { "action": "create_conversation", commandId: string, conversation: Conversation, } | { "action": "update_conversation", commandId: string, conversation: Conversation, expectedRevision: number, } | { "action": "discard_conversation", commandId: string, id: ConversationId, expectedRevision: number, } | { "action": "read_messages", conversationId: ConversationId, before: number | null, query: string, } | { "action": "read_draft", conversationId: ConversationId, } | { "action": "save_draft", commandId: string, draft: ConversationDraft, expectedRevision: number, } | { "action": "edit_message", commandId: string, message: MessageReference, text: string, } | { "action": "delete_message", commandId: string, message: MessageReference, } | { "action": "prepare_turn", conversationId: ConversationId, expectedRevision: number, } | { "action": "send_turn", turn: ConversationTurn, } | { "action": "retry_generation", retry: ConversationRetry, } | { "action": "cancel_generation", commandId: string, id: GenerationId, } | { "action": "read_generation", id: GenerationId, } | { "action": "read_trace", id: GenerationId, after: number | null, } | { "action": "read_provider_settings" } | { "action": "save_provider_settings", commandId: string, expectedRevision: number, endpoint: string, model: string, } | { "action": "set_session_credential", credential: string | null, } | { "action": "analyze_visible_messages", conversationId: ConversationId, messages: Array<MessageReference>, } | { "action": "analyze_message_source", source: SourceAnchor, } | { "action": "explain", commandId: string, source: SourceAnchor, instruction: string, } | { "action": "generate_material", command: MaterialGenerationStart, } | { "action": "read_world", conversationId: ConversationId, } | { "action": "save_world", commandId: string, world: ConversationWorld, expectedRevision: number, } | { "action": "integrate_thread", commandId: string, threadId: ConversationId, roomId: ConversationId, expectedRoomRevision: number, messages: Array<MessageReference>, } | { "action": "read_memory", conversationId: ConversationId, contactId: ContactId, before: number | null, };

export type ConversationResult = { "kind": "contacts", page: ContactPage, } | { "kind": "contact", contact: Contact, } | { "kind": "conversations", page: ConversationPage, } | { "kind": "conversation", conversation: Conversation, } | { "kind": "messages", page: ConversationMessagePage, } | { "kind": "message", message: ConversationMessage, } | { "kind": "draft", draft: ConversationDraft, } | { "kind": "prepared", conversation: Conversation, participants: Array<Contact>, messages: Array<ConversationMessage>, truncated: boolean,
/**
 * Scenario Director's choice of who answers next; None when nobody is present.
 */
speaker: ContactId | null, } | { "kind": "world", world: ConversationWorld, } | { "kind": "generation", generation: ConversationGeneration, } | { "kind": "trace", page: ConversationTracePage, } | { "kind": "provider_settings", settings: ConversationProviderSettings, } | { "kind": "credential_ready", ready: boolean, } | { "kind": "analysis", batch: ConversationAnalysisBatch, };

export type ImageFit = "contain" | "width" | "height";

export type ImageDirection = "ltr" | "rtl";

export type ImageReaderSettings = { fit: ImageFit, paired: boolean, firstPageSingle: boolean, collate: boolean, direction: ImageDirection, showOverlay: boolean, showAnnotations: boolean, };

export type ImagePageDescriptor = { sourceId: string, contentRevision: string, pageIndex: number, resourceId: string, position: DocumentPosition, };

export type OcrPoint = { x: number, y: number, };

export type OcrQuad = { topLeft: OcrPoint, topRight: OcrPoint, bottomRight: OcrPoint, bottomLeft: OcrPoint, };

export type OcrRect = { x: number, y: number, width: number, height: number, };

export type OcrCandidate = { text: string, confidence: number | null, };

export type OcrAvailability = "ready" | "unavailable";

export type OcrProvider = { id: string, label: string, revision: string, availability: OcrAvailability, languages: Array<string>, scripts: Array<string>, languageProvenance: string, reason: string | null, packageId?: string, };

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

export type OcrAnalysisBatch = { sourceId: string, contentRevision: string, resourceId: string, ocrRevision: number, packageId: string, packageVersion: string, packageRevision: string, regions: Array<OcrAnalyzedRegion>, knowledge: Array<KnowledgeProjection>, annotations: Array<OcrOccurrenceKnowledge>, };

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

export type DocumentNavigation = { label: string, position: DocumentPosition, };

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

export type DocumentAnalysisBatch = { sourceId: string, contentRevision: string, parserRevision: string, packageId: string, packageVersion: string, packageRevision: string, blocks: Array<DocumentAnalyzedBlock>, knowledge: Array<KnowledgeProjection>, annotations: Array<DocumentOccurrenceKnowledge>, };

export type ReviewSessionId = string;

export type ReviewEncounterId = string;

export type ReviewAttemptId = string;

export type ReviewWorkId = string;

export type ReviewCaptureId = string;

export type AttemptQuality = "missed" | "struggled" | "fluent";

export type ResponseMethod = "remembered" | "worked_out";

export type ReviewDirection = "written" | "focused" | "audio";

export type ReviewTarget = { id: string, label: string, mnemonic: string | null, key: KnowledgeKey | null, };

export type ReviewProbe = { id: string, contractVersion: number, direction: ReviewDirection, cue: string, answer: string, targets: Array<ReviewTarget>, supplied: Array<KnowledgeKey>, requiredMedia: AuthoredMediaId | null, };

export type AuthoredPracticePreview = { materialId: MaterialId, materialRevision: number, packageRevision: string, fingerprint: string, probes: Array<ReviewProbe>, };

export type ChoiceOption = { id: string, label: string, };

export type ChoiceRequest = { seed: number, distractors: Array<string>, };

export type ResponseSpec = { "kind": "self_report" } | { "kind": "typed_text", maxBytes: number, } | { "kind": "choice_id", options: Array<ChoiceOption>, };

export type TaskResponse = { "kind": "typed_text", text: string, } | { "kind": "choice_id", id: string, };

export type TaskContract = { revision: number, responseSpec: ResponseSpec, validatorId: string | null,
/**
 * Knowledge disclosed by revealing the answer, including related task directions.
 */
answerSupplied: Array<KnowledgeKey>, attribution: string, limitations: string, };

export type ReviewSubject = { materialId: MaterialId, materialRevision: number, } | { targetId: string, };

export type ReviewTask = { revision: number, responseSpec: ResponseSpec, attribution: string, limitations: string, };

export type ReviewCapture = { id: ReviewCaptureId, response: TaskResponse, conditions: ReviewConditions, feedback: ValidationOutput | null, };

export type ValidationResult = "accepted" | "rejected" | "unassessed";

export type ValidationOutcome = {
/**
 * The admitted probe row ID, not an independently supplied Knowledge identity.
 */
targetId: string, result: ValidationResult, reason: string, };

export type ValidationOutput = { contractVersion: number, taskId: string, taskRevision: number, validatorId: string, outcomes: Array<ValidationOutcome>, };

export type PracticeItem = { materialId: MaterialId, source: SourceAnchor | null, };

export type TargetPracticeItem = { packageId: string, packageRevision: string, targetId: string, capabilities: Array<string>, source: SourceAnchor | null, };

export type SourcePracticeTarget = { targetId: string, source: SourceAnchor, };

export type CalibrationQuery = { packageId: string, capability: string, filter: CollectionFilter, limit: number, };

export type ReviewPurpose = "review" | "practice" | "calibration" | "assessment";

export type ReviewMode = { "kind": "continuous" } | { "kind": "finite", limit: number, } | { "kind": "practice", items: Array<PracticeItem>, } | { "kind": "target_practice", items: Array<TargetPracticeItem>, assistance?: Array<ReviewAssistance>, } | { "kind": "collection_practice", selectionId: CollectionSelectionId, capabilities: Array<string>, } | { "kind": "calibration", query: CalibrationQuery, items: Array<TargetPracticeItem>, } | { "kind": "assessment", query: AssessmentQuery, sections: Array<AssessmentDraw>, } | { "kind": "authored_practice", materialId: MaterialId, materialRevision: number, packageRevision: string, fingerprint: string, };

export type ReviewSessionState = "active" | "paused" | "complete" | "unavailable" | "stopped";

export type ReviewDelivery = "not_required" | "pending" | "started" | "completed" | "interrupted" | "failed";

export type ReviewAssistance = "inspector" | "source" | "prior_disclosure" | "repeated_exposure";

export type ReviewConditions = { revealed: boolean, exposureCount: number, assistance: Array<ReviewAssistance>, delivery: ReviewDelivery, };

export type ReviewEncounter = { id: ReviewEncounterId, workId: ReviewWorkId, packageId: string, packageVersion: string, packageRevision: string, probeId: string, probeContractVersion: number, direction: ReviewDirection, cue: string, answer: string | null, targets: Array<ReviewTarget>, supplied: Array<KnowledgeKey>, requiredMedia: AuthoredMediaId | null, source: SourceAnchor | null, conditions: ReviewConditions, correction: boolean, task?: ReviewTask, capture?: ReviewCapture, } & ({ materialId: MaterialId, materialRevision: number, } | { targetId: string, });

export type ReviewSession = { id: ReviewSessionId, revision: number, mode: ReviewMode, state: ReviewSessionState, completed: number, total: number | null, encounter: ReviewEncounter | null, canUndo: boolean, message: string | null, };

export type ReviewStart = { commandId: string, sessionId: ReviewSessionId, mode: ReviewMode, };

export type ReviewMutation = { commandId: string, sessionId: ReviewSessionId, expectedRevision: number, };

export type ReviewGrade = { targetId: string, quality: AttemptQuality | null, method: ResponseMethod, easy: boolean, };

export type ReviewResponse = { encounterId: ReviewEncounterId, grades: Array<ReviewGrade>, captureId?: ReviewCaptureId, };

export type ReviewCommand = { "kind": "start", start: ReviewStart, } | { "kind": "next", mutation: ReviewMutation, } | { "kind": "stop", mutation: ReviewMutation, } | { "kind": "reveal", mutation: ReviewMutation, encounterId: ReviewEncounterId, } | { "kind": "delivery", mutation: ReviewMutation, encounterId: ReviewEncounterId, delivery: ReviewDelivery, } | { "kind": "assistance", mutation: ReviewMutation, encounterId: ReviewEncounterId, assistance: ReviewAssistance, } | { "kind": "capture_response", mutation: ReviewMutation, encounterId: ReviewEncounterId, response: TaskResponse, } | { "kind": "submit", mutation: ReviewMutation, response: ReviewResponse, } | { "kind": "undo", mutation: ReviewMutation, } | { "kind": "correct", mutation: ReviewMutation, response: ReviewResponse, } | { "kind": "pause", mutation: ReviewMutation, } | { "kind": "resume", mutation: ReviewMutation, };

export type ReviewCommit = { commandId: string, committedRevision: number, session: ReviewSession, };

export type ReviewSchedule = { dueAt: number, intervalSeconds: number, revision: number, ownerAttempt: ReviewAttemptId | null, };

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

export type MaterialAudioBinding = { packageId: string, targetId: string | null, phrase: string, };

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

export type MaterialTarget = { packageId: string, targetId: string, };

export type MaterialContent = { packageId: string, targetId: string | null, packageRevision: string | null,
/**
 * The selected package-produced snapshot, not a positional linguistic ID.
 */
sense: LexicalSense | null, phrase: string, reading: string, meaning: string, context: string, notes: string, examples: Array<string>, source: SourceAnchor | null, attachments: Array<MaterialAttachment>, };

export type Material = { id: MaterialId, revision: number, excluded: boolean, content: MaterialContent, media: Array<AuthoredMedia>, };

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
collected: boolean, proposalIds: Array<MaterialProposalId>, errors: Array<string>, };

export type MaterialGenerationPage = { items: Array<MaterialGenerationReport>, next: GenerationId | null, };

export type MaterialBulkPatch = { phrase: string | null, reading: string | null, meaning: string | null, context: string | null, notes: string | null, examples: Array<string> | null, };

export type MaterialBulkAction = { "kind": "add", distinct: boolean, } | { "kind": "edit", patch: MaterialBulkPatch, } | { "kind": "exclude", excluded: boolean, } | { "kind": "remove" };

export type MaterialBulkStart = { commandId: string, selectionId: CollectionSelectionId, action: MaterialBulkAction, };

export type MaterialBulkPhase = "running" | "completed" | "failed" | "cancelled" | "interrupted";

export type MaterialBulkStatus = { command: MaterialBulkStart, phase: MaterialBulkPhase, total: number, processed: number, succeeded: number, duplicates: number, failed: number, resultsAvailable: boolean, message: string | null, };

export type MaterialBulkOutcome = { "state": "saved", materialId: MaterialId, committedRevision: number, reused: boolean, } | { "state": "removed", materialId: MaterialId, committedRevision: number, } | { "state": "duplicate", materialIds: Array<MaterialId>, } | { "state": "failed", message: string, };

export type MaterialBulkItem = { entry: CollectionSelectionEntry, label: string, outcome: MaterialBulkOutcome | null, };

export type MaterialBulkPage = { items: Array<MaterialBulkItem>, next: string | null, };

export type MaterialBulkCommand = { "kind": "start", command: MaterialBulkStart, } | { "kind": "retry", commandId: string, } | { "kind": "status", commandId: string, } | { "kind": "jobs" } | { "kind": "cancel", commandId: string, } | { "kind": "results", commandId: string, after: string | null, } | { "kind": "release", commandId: string, };

export type MaterialQuery = { after: MaterialId | null, query: string, sourceId: string | null, includeExcluded: boolean, };

export type MaterialPage = { items: Array<Material>, next: MaterialId | null, };

export type MaterialWriteResult = { "status": "saved", material: Material, reused: boolean, committedRevision: number, } | { "status": "duplicate", items: Array<Material>, };

export type CaptureAvailability = { "state": "eligible" } | { "state": "existing", materialId: MaterialId, excluded: boolean, } | { "state": "excluded" };

export type MaterialEligibility = { target: MaterialTarget, availability: CaptureAvailability,
/**
 * External flashcard stores that already hold this target, whatever its local state.
 */
externalStorage: Array<ExternalStorageRef>, };

export type ExternalStorageRef = { providerId: string, label: string, };

export type CaptureExclusion = { commandId: string, target: MaterialTarget, excluded: boolean, };

export type MaterialCaptureBatch = { packageId: string, commands: Array<MaterialCreate>, };

export type MaterialCaptureResult = { "state": "saved", commandId: string, materialId: MaterialId, committedRevision: number, reused: boolean, } | { "state": "duplicate", commandId: string, materialIds: Array<MaterialId>, } | { "state": "failed", commandId: string, message: string, };

export type ReadingSpan = { start: number, end: number, text: string, attribution: string, base?: string, };

export type LinguisticLabel = { id: string, label: string, color: string | null, attribution: string, };

export type LevelScale = { id: string, label: string, attribution: string, };

export type TextColorLayer = { property: string, weight: number, };

export type TextColoring = { layers: Array<TextColorLayer>, knownFade: number, ink: number, };

export type InlineLevel = { scaleId: string, level: string, label: string, rank: number, attribution: string, };

export type ContourUnit = { text: string, height: number, };

export type PronunciationContour = { id: string, reading: string, units: Array<ContourUnit>, followingHeight: number | null, label: string, color: string | null, attribution: string, };

export type LinguisticPresentation = { readings: Array<ReadingSpan>, labels: Array<LinguisticLabel>, contours: Array<PronunciationContour>, levels?: Array<InlineLevel>, properties?: Array<LinguisticLabel>, };

export type AggregateClaim = "unavailable" | "untracked" | "claimed_known" | "claimed_unknown" | "mixed";

export type TargetKnowledge = { projections: Array<KnowledgeProjection>, claim: AggregateClaim, };

export type LexicalSummary = { targetId: string, headword: string, reading: string | null, summary: string, presentation: LinguisticPresentation | null, };

export type DictionaryResult = { "state": "available", summary: LexicalSummary, } | { "state": "unavailable", targetId: string, message: string, };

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

export type Capability = { id: string, label: string, };

export type CollectionDescription = { capabilities: Array<Capability>, calibrationCapabilities?: Array<string>, kinds: Array<LinguisticLabel>, scopes: Array<LinguisticLabel>, levels: Array<InlineLevel>, outcomes?: Array<OutcomeDefinition>, };

export type OutcomeProvenance = "community_list" | "authored_curriculum" | "assessment_mapping";

export type OutcomeMember = { "kind": "level", scaleId: string, level: string, } | { "kind": "scope", id: string, } | { "kind": "unsupplied", reason: string, };

export type OutcomeGroup = { id: string, label: string, member: OutcomeMember, };

export type OutcomeRequirement = { id: string, label: string, groups: Array<string>, capability: string, };

export type AssessmentGrading = "self_graded" | "validated";

export type AssessmentFeedback = "answer_after_each_response" | "after_completion";

export type AssessmentSection = { id: string, label: string, group: string, capability: string, items: number,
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

export type OutcomeDefinition = { id: string, label: string, provenance: OutcomeProvenance, attribution: string, groups: Array<OutcomeGroup>, requirements: Array<OutcomeRequirement>, assessments: Array<AssessmentBlueprint>,
/**
 * The package's own statement of what its definition cannot establish.
 */
limitations: string, };

export type ManagedAction = { "kind": "list" } | { "kind": "connect", issuer: string, token: string, } | { "kind": "sync", id: string, } | { "kind": "consent", id: string, detail: boolean, } | { "kind": "disconnect", id: string, };

export type ManagedAssignment = { title: string, materialId: MaterialId, completed: boolean, };

export type AssignmentBadge = { materialId: MaterialId, institution: string, title: string, completed: boolean, };

export type ManagedAccount = { id: string, issuer: string, institution: string, role: string, required: Array<string>, completion: boolean, performance: boolean, detail: boolean, pending: number, assignments: Array<ManagedAssignment>, };

export type PlanGoal = { packageId: string, outcomeId: string, groups: Array<string>,
/**
 * Calendar date `YYYY-MM-DD`; it changes action selection, not evidence.
 */
deadline: string | null, dailyMinutes: number | null, revision: number, };

export type LearningAction = { "kind": "resume", sessionId: ReviewSessionId, } | { "kind": "read", sourceId: string, title: string, } | { "kind": "watch", sourceId: string, title: string, } | { "kind": "conversation", conversationId: ConversationId, title: string, } | { "kind": "teach", mode: ReviewMode, title: string, } | { "kind": "maintain", mode: ReviewMode, title: string, } | { "kind": "diagnose", query: CalibrationQuery, } | { "kind": "defer" };

export type LearningOption = { action: LearningAction, effortSeconds: number, interruptionSeconds: number,
/**
 * Scenario value, not an empirically fitted intervention effect.
 */
instructionValue: number, informationValue: number, prediction: RetrievalPrediction | null, direction: ReviewDirection | null, capabilityLabel: string | null, };

export type LearningDecision = { predictorVersion: number, policyVersion: number, selected: number, options: Array<LearningOption>, dailyMinutes: number | null, deadline: string | null, goalLabel: string | null, learningAvailable: boolean, };

export type StorageCategory = "review_log" | "presentation" | "traces" | "summaries" | "archive" | "learner" | "material" | "documents" | "conversations" | "catalogs" | "packages" | "other";

export type StorageUsage = { category: StorageCategory, bytes: number,
/**
 * A maintenance threshold, never a quota on protected content.
 */
budgetBytes: number | null, overBudget: boolean, };

export type HistoryMaintenance = { commandId: string, finished: boolean, intervals: number, };

export type ProgressQuery = { scope: CollectionQuery | null, capability: string | null, after: string | null, };

export type ProgressObservation = { targetId: string, capability: string, assessed: boolean | null, quality: AttemptQuality | null, method: ResponseMethod, easy: boolean, validated: boolean, };

export type HistoryPeriod = { "kind": "detail", attemptId: ReviewAttemptId, } | { "kind": "summary", days: number, };

export type HistoryEntry = { at: number, period: HistoryPeriod, packageId: string, packageRevision: string, materialId: MaterialId | null, direction: ReviewDirection, contract: number, probe: string, purpose: ReviewPurpose, conditions: ReviewConditions, observations: Array<ProgressObservation>, attempts: number, };

export type ProgressPage = { attempts: number, assessed: number, fluent: number, items: Array<HistoryEntry>, next: string | null, };

export type PredictionHistory = "retained_replay" | "compatible_checkpoint" | "recent_only";

export type RetrievalPrediction = { chance: number,
/**
 * Prior sensitivity band, not a calibrated confidence interval.
 */
lower: number, upper: number, measurements: number, history: PredictionHistory, };

export type PlanGoalSave = { commandId: string,
/**
 * `goal.revision` is the expected stored revision; 0 creates the goal.
 */
goal: PlanGoal, };

export type GroupAvailability = { "state": "available" } | { "state": "unavailable", reason: GroupUnavailable, };

export type GroupUnavailable = { "kind": "unsupplied", reason: string, } | { "kind": "not_in_catalog" };

export type GroupCoverage = { group: string, label: string, availability: GroupAvailability, targets: number,
/**
 * Members also in another selected group, counted once in the distinct total.
 */
shared: number, };

export type CoverageCounts = { supported: number, weak: number, unmeasured: number, claimedKnown: number, claimedUnknown: number, };

export type RequirementCoverage = { requirement: string, label: string, capability: string, counts: CoverageCounts, unavailableGroups: Array<string>, };

export type AssessmentAvailability = { assessment: string, label: string, timeLimitSeconds: number | null, grading: AssessmentGrading,
/**
 * Options per item of the package's checked choice form, where it offers one.
 */
checkedOptions: number | null, items: number, unavailable: string | null, };

export type EvidenceLimit = { "kind": "not_official", provenance: OutcomeProvenance, } | { "kind": "no_success_condition" } | { "kind": "unavailable_group", group: string, label: string, } | { "kind": "claims_are_not_measurements", count: number, } | { "kind": "unmeasured", count: number, } | { "kind": "self_graded" } | { "kind": "sample", drawn: number, pool: number, section: string, } | { "kind": "no_pass_mark", section: string, } | { "kind": "late_not_scored", count: number, } | { "kind": "unanswered", count: number, } | { "kind": "package", text: string, };

export type ScopeCoverage = { packageId: string, packageRevision: string, outcomeId: string, groups: Array<GroupCoverage>, distinctTargets: number, overlappingTargets: number, requirements: Array<RequirementCoverage>, assessments: Array<AssessmentAvailability>, limits: Array<EvidenceLimit>, };

export type AssessmentQuery = { packageId: string, outcomeId: string, assessmentId: string,
/**
 * The package's checked choice form instead of the self-graded one.
 */
checked: boolean, };

export type AssessmentDraw = { section: string, items: Array<TargetPracticeItem>, choices: Array<ChoiceRequest>, };

export type AssessmentItemOutcome = "correct" | "incorrect" | "late" | "unanswered";

export type AssessmentItemResult = { targetId: string, label: string, outcome: AssessmentItemOutcome, };

export type AssessmentSectionResult = { section: string, label: string, capability: string, pool: number, minimumCorrect: number | null,
/**
 * Present only where a pass mark exists and the section is finished.
 */
met: boolean | null, items: Array<AssessmentItemResult>, };

export type AssessmentProgress = "in_progress" | "finished" | "ended";

export type AssessmentResult = { sessionId: ReviewSessionId, query: AssessmentQuery, label: string, packageRevision: string, grading: AssessmentGrading, feedback: AssessmentFeedback, timeLimitSeconds: number | null, elapsedSeconds: number, pausedSeconds: number, progress: AssessmentProgress, sections: Array<AssessmentSectionResult>, limits: Array<EvidenceLimit>, };

export type CollectionLevelMembership = { scaleId: string, level: string, };

export type CollectionTarget = { summary: LexicalSummary, kind: string, capabilities: Array<string>, calibrationCapabilities?: Array<string>, scopes: Array<string>,
/**
 * Full source memberships, separate from the selected inline display level.
 */
levels: Array<CollectionLevelMembership>, extensions: Record<string, unknown>, };

export type CollectionSurface = "knowledge" | "material";

export type CollectionSort = "default" | "label_ascending" | "label_descending" | "due_ascending" | "due_descending";

export type CollectionKnowledgeState = "untracked" | "claimed_known" | "claimed_unknown" | "assessed_known" | "assessed_unknown";

export type CollectionMaterialState = "assigned" | "saved" | "unsaved" | "excluded" | "not_excluded";

export type CollectionFilter = { "kind": "all", filters: Array<CollectionFilter>, } | { "kind": "any", filters: Array<CollectionFilter>, } | { "kind": "not", filter: CollectionFilter, } | { "kind": "text", text: string, } | { "kind": "scope", id: string, } | { "kind": "level", scaleId: string, level: string, } | { "kind": "capability", capability: string, states: Array<CollectionKnowledgeState>, } | { "kind": "material", state: CollectionMaterialState, } | { "kind": "source", sourceId: string, } | { "kind": "entity_kind", id: string, };

export type CollectionQuery = {
/**
 * None browses Material across packages; Knowledge requires one package.
 */
packageId: string | null, surface: CollectionSurface, filter: CollectionFilter, sort: CollectionSort,
/**
 * Opaque, query- and revision-bound cursor; never a renderer array offset.
 */
after: string | null, };

export type CollectionItem = { "kind": "target", target: CollectionTarget, knowledge: Array<KnowledgeProjection>, materialCount: number, } | { "kind": "material", material: Material, target: CollectionTarget | null, knowledge: Array<KnowledgeProjection>, };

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

export type CollectionResult = { "state": "ready", page: CollectionPage, } | { "state": "preparing", processed: number, total: number, } | { "state": "unavailable", message: string, };

export type CollectionPreparationCommand = { commandId: string, packageId: string, };

export type CollectionPreparationPhase = "preparing" | "cancelling" | "succeeded" | "cancelled" | "failed";

export type CollectionPreparationStatus = { command: CollectionPreparationCommand, phase: CollectionPreparationPhase, processed: number, total: number | null, message: string | null, };

export type CollectionSelectionId = string;

export type CollectionItemId = { "kind": "target", targetId: string, } | { "kind": "material", id: MaterialId, };

export type CollectionSelectionSource = { "kind": "matching", query: CollectionQuery, } | { "kind": "items", query: CollectionQuery, items: Array<CollectionItemId>, } | { "kind": "amend", selectionId: CollectionSelectionId, query: CollectionQuery, add: Array<CollectionItemId>, remove: Array<CollectionItemId>, };

export type CollectionSelectionCreate = { commandId: string, source: CollectionSelectionSource, };

export type CollectionSelection = { id: CollectionSelectionId, packageId: string | null, packageRevision: string | null, targetCount: number, materialCount: number, inUse?: boolean, };

export type CollectionSelectionEntry = { item: CollectionItemId, packageId: string, packageRevision: string | null, materialRevision: number | null, };

export type CollectionSelectionPage = { items: Array<CollectionSelectionEntry>, next: string | null, };

export type CollectionSelectionMembership = { item: CollectionItemId, selected: boolean, };

export type LanguageDescription = { language: string, label: string, capabilities: Array<Capability>, annotationCapability: string, attribution: string, levelScales?: Array<LevelScale>, textColoring?: TextColoring, catalog?: CollectionDescription, };

export type AnalyzedToken = { start: number, end: number, text: string, targets: Array<string>, displayText?: string, presentation?: LinguisticPresentation, nearbyMeaning?: boolean, };

export type CueAnalysis = { cue: Cue, tokens: Array<AnalyzedToken>, };

export type AnalysisBatch = { sourceId: string, subtitleRevision: string, packageId: string, packageVersion: string, packageRevision: string, cues: Array<CueAnalysis>, knowledge: Array<KnowledgeProjection>, annotations: Array<OccurrenceKnowledge>, };

export type LexicalSense = { heading: string, labels: Array<string>, definitions: Array<string>, notes: Array<string>, };

export type LexicalEntry = { targetId: string, headword: string, reading: string | null, partOfSpeech: string, definition: string, summary: string | null, senses: Array<LexicalSense> | null, attribution: string, capabilities: Array<Capability>, canonicalPracticeCapabilities?: Array<string>, presentation?: LinguisticPresentation, };

export type Dot = string;

export type Link = string;

export type End = string;

export type LinkEnd = string;

export type Shown = { ch: string, v: string,
/**
 * A stretch of the source, or the time it was there.
 */
span?: [number, number], };

export type Share = "part" | "all";

export type Aid = { what: string,
/**
 * After the start of the event; negative for what came before.
 */
ms: number, gives: { [key in LinkEnd]?: Share }, };

export type EndMeaning = { dot: Dot, shown: Array<Shown>, };

export type KnowledgeState = "untracked" | "known" | "unknown" | "inferred_known" | "inferred_unknown";

export type Listed = { kind: string, scopes: Array<string>, levels: Array<CollectionLevelMembership>, };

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

export type Item = { item: Dot,
/**
 * What sort of thing it is, in the package's own words.
 */
label: string, shown: Array<Shown>, links: Array<ItemLink>,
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
more?: boolean, senses?: Array<LexicalSense>, presentation?: LinguisticPresentation | null, attribution: string, };

export type WordQuery = { packageId: string,
/**
 * Set if the item was found by this revision of the package.
 */
expectedRevision: string | null, item: Dot, seen: Array<Dot>, };

export type LinkState = { link: LinkEnd, state: KnowledgeState, };

export type Word = { packageId: string, packageVersion: string, packageRevision: string, item: Item,
/**
 * Every end of every link that is not untracked.
 */
states: Array<LinkState>, };

export type TapKind = "known" | "unknown" | "withdraw" | "wrong";

export type Tap = {
/**
 * A repeated command is the same tap.
 */
commandId: string, word: WordQuery, link: LinkEnd, said: TapKind,
/**
 * The environment, such as inspector or watch.
 */
at: string, cue: Array<Shown>, aid: Array<Aid>, minutesEast: number, };

export type KnowledgeKey = { packageId: string, targetId: string, capability: string, };

export type KnowledgeProjection = { key: KnowledgeKey, claim: boolean | null, assessed: boolean | null, prediction: number | null, revision: number, status: string, imported?: ImportedKnowledge, };

export type KnowledgeEvidenceCursor = { identity: string, before: number, revision: number, };

export type KnowledgeEvidenceQuery = { key: KnowledgeKey, after: KnowledgeEvidenceCursor | null, };

export type KnowledgeObservation = { sequence: number, attemptId: ReviewAttemptId, sessionId: ReviewSessionId, encounterId: ReviewEncounterId, active: boolean, createdAt: number, packageVersion: string, packageRevision: string, probeId: string, probeContractVersion: number, direction: ReviewDirection, conditions: ReviewConditions, grade: ReviewGrade, assessed: boolean | null, practice: boolean, purpose?: ReviewPurpose, source: SourceAnchor | null, capture?: ReviewCapture, } & ({ materialId: MaterialId, materialRevision: number, } | { targetId: string, });

export type KnowledgeEvidencePage = { projection: KnowledgeProjection, claimRevision: number | null, assessedAttempt: ReviewAttemptId | null, observations: Array<KnowledgeObservation>, next: KnowledgeEvidenceCursor | null, };

export type ClaimChange = { key: KnowledgeKey, claim: boolean | null, commandId: string, };

export type ThemeColors = { background: string, surface: string, text: string, muted: string, accent: string, onAccent: string, border: string, };

export type ThemeDocument = { schemaVersion: number, id: string, name: string, colors: ThemeColors, radius: number, textScale: number, spacingScale: number, extensions: Record<string, unknown>, };

export type ViewPreferences = { revision: number, inlineLevelScale: string | null,
/**
 * False until the learner picks marks: the active language's own scale applies.
 * True with no scale is an explicit "no level marks".
 */
inlineLevelScaleChosen: boolean, starCollapse: StarCollapse, };

export type StarCollapse = "auto" | "always" | "never";

export type PluginSummary = { id: string, displayName?: string | null, version: string, capabilities: Array<string>, };

export type PackageIssue = { packageId: string, message: string, };

export type PackageInstallCommand = { pluginId: string, commandId: string, };

export type PackageInstallPhase = "downloading" | "validating" | "succeeded" | "failed" | "cancelled";

export type PackageInstallStatus = { command: PackageInstallCommand, phase: PackageInstallPhase, downloadedBytes: number, totalBytes: number | null, message: string | null, };

export type Snapshot = { protocolVersion: number, revision: number, theme: ThemeDocument, viewPreferences?: ViewPreferences, codePolicy: string, catalogConfigured: boolean, availablePlugins: Array<PluginSummary>, installedPlugins: Array<PluginSummary>, packageIssues?: Array<PackageIssue>, };

export type Request = { "type": "devices", command: DeviceCommand, } | { "type": "graph_neighborhood", query: GraphQuery, } | { "type": "conversation", command: ConversationCommand, } | { "type": "watch_together", command: WatchTogetherCommand, } | { "type": "speech", command: SpeechCommand, } | { "type": "exchange", command: ExchangeCommand, } | { "type": "backup", command: BackupCommand, } | { "type": "image_page", sourceId: string, pageIndex: number, } | { "type": "image_reader_settings", sourceId: string, } | { "type": "save_image_reader_settings", sourceId: string, settings: ImageReaderSettings, } | { "type": "import_image_collection", paths: Array<string>, title: string, packageId: string, } | { "type": "image_page_location", sourceId: string, resourceId: string, } | { "type": "plan_ocr", request: OcrRequest, } | { "type": "ocr_recovery", request: OcrRequest, } | { "type": "complete_ocr", result: OcrNativeResult, } | { "type": "cancel_ocr", requestId: string, } | { "type": "read_ocr", sourceId: string, resourceId: string, ocrRevision: number | null, } | { "type": "ocr_evidence", sourceId: string, resourceId: string, ocrRevision: number, } | { "type": "correct_ocr", correction: OcrCorrection, } | { "type": "analyze_ocr", sourceId: string, resourceId: string, ocrRevision: number, regionIds: Array<string>, } | { "type": "postprocess_ocr", sourceId: string, resourceId: string, ocrRevision: number, } | { "type": "open_document", path: string, packageId: string, } | { "type": "resume_document", sourceId: string, } | { "type": "recent_documents" } | { "type": "document_window", sourceId: string, position: DocumentPosition | null, } | { "type": "document_contents", sourceId: string, after: number | null, } | { "type": "search_document", query: DocumentSearchQuery, } | { "type": "return_source_anchor", anchor: SourceAnchor, } | { "type": "checkpoint_document", checkpoint: DocumentCheckpoint, } | { "type": "set_document_language", sourceId: string, packageId: string, } | { "type": "analyze_document", sourceId: string, position: DocumentPosition | null, } | { "type": "document_resource", sourceId: string, resourceId: string, } | { "type": "review", command: ReviewCommand, } | { "type": "review_session", sessionId: ReviewSessionId, } | { "type": "review_sessions" } | { "type": "return_review_source", sessionId: ReviewSessionId, encounterId: ReviewEncounterId, } | { "type": "snapshot" } | { "type": "recent_sources" } | { "type": "available_packages" } | { "type": "plan_material_media", request: MediaCaptureRequest, } | { "type": "material_media", id: AuthoredMediaId, } | { "type": "materials", query: MaterialQuery, } | { "type": "material", id: MaterialId, } | { "type": "material_proposals", query: MaterialProposalQuery, } | { "type": "material_generation", id: GenerationId, } | { "type": "material_generations", after: GenerationId | null, } | { "type": "collect_material_generation", id: GenerationId, } | { "type": "material_proposal", id: MaterialProposalId, } | { "type": "suggest_material", command: MaterialSuggestion, } | { "type": "review_material_proposal", command: MaterialProposalReview, } | { "type": "return_material_proposal_source", id: MaterialProposalId, } | { "type": "create_material", command: MaterialCreate, } | { "type": "update_material", command: MaterialEdit, } | { "type": "remove_material", command: MaterialRemove, } | { "type": "material_bulk", command: MaterialBulkCommand, } | { "type": "capture_materials", batch: MaterialCaptureBatch, } | { "type": "material_eligibility", targets: Array<MaterialTarget>, } | { "type": "set_capture_exclusion", command: CaptureExclusion, } | { "type": "return_material_source", id: MaterialId, } | { "type": "open_source", path: string, packageId: string, } | { "type": "resume_source", sourceId: string, } | { "type": "attach_subtitles", sourceId: string, path: string, } | { "type": "source_window", sourceId: string, positionMs: number, } | { "type": "transcript", sourceId: string, afterIndex: number | null, query: string, } | { "type": "cue_position", sourceId: string, subtitleRevision: string, cueIndex: number, } | { "type": "set_subtitle_offset", sourceId: string, offsetMs: number, } | { "type": "align_subtitle_offset", sourceId: string, subtitleRevision: string, expectedOffsetRevision: number, positionMs: number, direction: SubtitleDirection, } | { "type": "set_playback_rate", sourceId: string, rate: number, } | { "type": "source_tracks", sourceId: string, } | { "type": "attach_embedded_subtitles", sourceId: string, number: number, } | { "type": "set_audio_track", sourceId: string, ordinal: number | null, } | { "type": "set_inspection_trigger", sourceId: string, trigger: InspectionTrigger, } | { "type": "set_source_language", sourceId: string, packageId: string, } | { "type": "save_position", sourceId: string, positionMs: number, durationMs: number, } | { "type": "analyze_source", sourceId: string, positionMs: number, } | { "type": "analyze_transcript", sourceId: string, afterIndex: number | null, query: string, } | { "type": "describe_language", packageId: string, } | { "type": "collection", query: CollectionQuery, } | { "type": "refresh_material_collection", query: CollectionQuery, } | { "type": "create_collection_selection", command: CollectionSelectionCreate, } | { "type": "collection_selection", id: CollectionSelectionId, } | { "type": "collection_selections" } | { "type": "collection_selection_membership", id: CollectionSelectionId, packageId: string | null, surface: CollectionSurface, items: Array<CollectionItemId>, } | { "type": "collection_selection_page", id: CollectionSelectionId, after: string | null, } | { "type": "release_collection_selection", id: CollectionSelectionId, } | { "type": "prepare_collection", command: CollectionPreparationCommand, } | { "type": "collection_preparation_status", commandId: string | null, } | { "type": "cancel_collection_preparation", commandId: string, } | { "type": "look_up", word: WordQuery, } | { "type": "tap", tap: Tap, } | { "type": "inspect_target", packageId: string, targetId: string, expectedRevision: string | null, } | { "type": "prepare_source_practice", packageId: string, packageRevision: string, targets: Array<SourcePracticeTarget>, } | { "type": "prepare_calibration", query: CalibrationQuery, } | { "type": "managed", action: ManagedAction, } | { "type": "plan_goals" } | { "type": "storage_usage" } | { "type": "progress", query: ProgressQuery, } | { "type": "compact_history", commandId: string, explicit: boolean, } | { "type": "learning_decision", packageId: string, outcomeId: string | null, } | { "type": "save_plan_goal", command: PlanGoalSave, } | { "type": "remove_plan_goal", commandId: string, packageId: string, outcomeId: string, } | { "type": "plan_coverage", goal: PlanGoal, } | { "type": "prepare_assessment", query: AssessmentQuery, } | { "type": "assessment_result", sessionId: ReviewSessionId, } | { "type": "preview_authored_practice", materialId: MaterialId, materialRevision: number, } | { "type": "inspect_targets", sourceId: string, subtitleRevision: string, packageRevision: string, targetIds: Array<string>, } | { "type": "target_summaries", packageId: string, packageRevision: string, targetIds: Array<string>, } | { "type": "knowledge", keys: Array<KnowledgeKey>, } | { "type": "knowledge_evidence", query: KnowledgeEvidenceQuery, } | { "type": "change_claim", change: ClaimChange, } | { "type": "save_theme", document: ThemeDocument, expectedRevision: number, commandId: string, } | { "type": "save_inline_level_scale", scaleId: string | null,
/**
 * Return to the active language's own scale; `scale_id` must then be null.
 */
languageDefault: boolean, expectedRevision: number, commandId: string, } | { "type": "save_star_collapse", collapse: StarCollapse, expectedRevision: number, commandId: string, } | { "type": "install_plugin", pluginId: string, } | { "type": "install_package", command: PackageInstallCommand, } | { "type": "package_install_status", commandId: string, } | { "type": "current_package_install" } | { "type": "remove_package", pluginId: string, } | { "type": "cancel_package_install", commandId: string, } | { "type": "invoke_plugin", pluginId: string, capability: string, input: unknown, };

export type Response = { "type": "devices", status: DeviceStatus, } | { "type": "graph_neighborhood", page: GraphPage, } | { "type": "collection", result: CollectionResult, } | { "type": "document_search", page: DocumentSearchPage, } | { "type": "collection_selection", selection: CollectionSelection, } | { "type": "collection_selections", selections: Array<CollectionSelection>, } | { "type": "collection_selection_membership", id: CollectionSelectionId, items: Array<CollectionSelectionMembership>, } | { "type": "collection_selection_page", id: CollectionSelectionId, page: CollectionSelectionPage, } | { "type": "collection_selection_released", id: CollectionSelectionId, } | { "type": "collection_preparation", status: CollectionPreparationStatus | null, } | { "type": "conversation", result: ConversationResult, } | { "type": "watch_together", session: WatchTogetherSession | null, } | { "type": "speech", result: SpeechResult, } | { "type": "exchange", result: ExchangeResult, } | { "type": "backup", result: BackupResult, } | { "type": "conversation_material_source", conversation: Conversation, message: ConversationMessage, anchor: SourceAnchor, } | { "type": "image_page", page: ImagePageDescriptor, } | { "type": "image_reader_settings", sourceId: string, settings: ImageReaderSettings, } | { "type": "image_page_location", location: ImagePageLocation, } | { "type": "ocr_plan", plan: OcrPlan, } | { "type": "ocr_page", page: OcrPage, } | { "type": "ocr_cached", page: OcrPage | null, } | { "type": "ocr_recovery", recovery: OcrRecovery, } | { "type": "ocr_cancelled", requestId: string, } | { "type": "ocr_evidence", evidence: OcrEvidence, } | { "type": "ocr_analysis", batch: OcrAnalysisBatch, } | { "type": "image_material_source", window: DocumentWindow, page: OcrPage, anchor: SourceAnchor, } | { "type": "document", window: DocumentWindow, } | { "type": "documents", sources: Array<DocumentRecord>, } | { "type": "document_contents", page: DocumentContentsPage, } | { "type": "document_analysis", batch: DocumentAnalysisBatch, } | { "type": "document_resource", location: DocumentResourceLocation, } | { "type": "document_material_source", window: DocumentWindow, anchor: SourceAnchor, } | { "type": "review", commit: ReviewCommit, } | { "type": "review_session", session: ReviewSession, } | { "type": "review_sessions", sessions: Array<ReviewSession>, } | { "type": "material_media_plan", plan: MediaCapturePlan, } | { "type": "material_media", location: MaterialMediaLocation, } | { "type": "materials", page: MaterialPage, } | { "type": "material", material: Material, } | { "type": "material_proposals", page: MaterialProposalPage, } | { "type": "material_generation", report: MaterialGenerationReport, } | { "type": "material_generations", page: MaterialGenerationPage, } | { "type": "material_proposal", proposal: MaterialProposal, } | { "type": "material_proposal_reviewed", receipt: MaterialProposalReceipt, } | { "type": "material_written", outcome: MaterialWriteResult, } | { "type": "material_removed", outcome: MaterialRemoval, } | { "type": "material_bulk_status", status: MaterialBulkStatus, } | { "type": "material_bulk_jobs", jobs: Array<MaterialBulkStatus>, } | { "type": "material_bulk_released", commandId: string, } | { "type": "material_bulk_page", commandId: string, page: MaterialBulkPage, } | { "type": "material_captured", results: Array<MaterialCaptureResult>, } | { "type": "material_eligibility", items: Array<MaterialEligibility>, } | { "type": "capture_exclusion_changed", item: MaterialEligibility, } | { "type": "material_source", window: SourceWindow, anchor: SourceAnchor, } | { "type": "snapshot", snapshot: Snapshot, } | { "type": "sources", sources: Array<SourceRecord>, } | { "type": "packages", plugins: Array<PluginSummary>, } | { "type": "source", window: SourceWindow, } | { "type": "transcript", page: TranscriptPage, } | { "type": "cue_position", position: CuePosition, } | { "type": "position_saved" } | { "type": "analysis", batch: AnalysisBatch, } | { "type": "language", description: LanguageDescription, } | { "type": "word", word: Word, } | { "type": "entry", entry: LexicalEntry, packageVersion: string, packageRevision: string, knowledge: TargetKnowledge, } | { "type": "dictionary", batch: DictionaryBatch, } | { "type": "target_summaries", packageId: string, packageRevision: string, items: Array<DictionaryResult>, } | { "type": "source_practice", items: Array<TargetPracticeItem>, } | { "type": "calibration", items: Array<TargetPracticeItem>, } | { "type": "managed", accounts: Array<ManagedAccount>, } | { "type": "plan_goals", goals: Array<PlanGoal>, } | { "type": "storage_usage", categories: Array<StorageUsage>, } | { "type": "progress", page: ProgressPage, } | { "type": "history_maintenance", result: HistoryMaintenance, } | { "type": "learning_decision", decision: LearningDecision, } | { "type": "plan_goal", goal: PlanGoal, } | { "type": "plan_coverage", coverage: ScopeCoverage, } | { "type": "assessment", sections: Array<AssessmentDraw>, } | { "type": "assessment_result", result: AssessmentResult, } | { "type": "authored_practice_preview", preview: AuthoredPracticePreview, } | { "type": "knowledge", projections: Array<KnowledgeProjection>, } | { "type": "knowledge_evidence", page: KnowledgeEvidencePage, } | { "type": "claim_changed", projection: KnowledgeProjection, } | { "type": "saved", revision: number, } | { "type": "installed", plugin: PluginSummary, } | { "type": "media_tracks", sourceId: string, tracks: Array<MediaTrack>, } | { "type": "package_removed", pluginId: string, } | { "type": "package_install_status", status: PackageInstallStatus | null, } | { "type": "plugin_result", output: unknown, } | { "type": "error", code: string, message: string, };
