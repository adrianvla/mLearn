# M24 catalogue reconciliation

Date 2026-12-20. Branch agent/integration-v3 at 9626fcfe. Rows: 174 parsed, 174 row lines in docs/product/FEATURES.md, 174 unique IDs (match).

Method: each row is traced to (1) the unit's real-runtime journey spec, green in "v3 foundation" CI 50668641735 on 9626fcfe, and (2) the owning module (OWNERSHIP.md; feature paths are under apps/client/src/). Specs do not cite row IDs, so "done" means the unit journey plus an owner exist and no recorded gap names the row. It does NOT mean a per-row acceptance review or native-device proof. Rows with a recorded gap, maintainer blocker or missing owner (keyword traces) are overridden below. Physical iPhone/Android and Windows/Linux release evidence is BLOCKED-device for every row.

| Status | Rows |
|---|---|
| done | 145 |
| partial | 13 |
| accepted omission | 13 |
| missing | 2 |
| device-only | 1 |

Not done: SRC-03 (partial), LNG-02 (partial), LNG-05 (partial), VID-07 (partial), VID-09 (partial), VID-12 (accepted omission), POL-01 (partial), CON-09 (partial), CON-13 (partial), VOI-05 (partial), AGT-02 (accepted omission), AGT-03 (accepted omission), AGT-04 (accepted omission), AGT-06 (accepted omission), INT-06 (missing), INT-09 (accepted omission), INT-10 (accepted omission), SCH-04 (accepted omission), SCH-05 (accepted omission), OPS-01 (accepted omission), OPS-02 (partial), OPS-03 (accepted omission), OPS-06 (accepted omission), OPS-07 (partial), OPS-10 (missing), OPS-11 (accepted omission), OPS-12 (partial), OPS-13 (partial), OPS-14 (device-only).

## Source opening, continuity and shared text

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| SRC-01 | M01 | done | tests/web/journeys/m01.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-02 | M01 | done | tests/web/journeys/m01.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-03 | M02 | partial | tests/web/journeys/m02.spec.ts, features/source-entry, features/annotated-text | Maintainer blocker SRC-03/LNG-02 open (RESUME-20261215-0040.md); per-source video package only |
| SRC-04 | M01 | done | tests/web/journeys/m01.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-05 | M01 | done | tests/web/journeys/m01.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-06 | M02 | done | tests/web/journeys/m02.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-07 | M03 | done | tests/web/journeys/m03.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-08 | M01 | done | tests/web/journeys/m01.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-09 | M05 | done | tests/web/journeys/m05.spec.ts, features/source-entry, features/annotated-text |  |
| SRC-10 | M10 | done | tests/web/journeys/m10.spec.ts, features/source-entry, features/annotated-text |  |

## Language resources and Knowledge

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| LNG-01 | M01 | done | tests/web/journeys/m01.spec.ts, crates/runtime (catalog), features/settings |  |
| LNG-02 | M02 | partial | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings | No definition-language/dictionary selection owner found; maintainer blocker open |
| LNG-03 | M02 | done | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings |  |
| LNG-04 | M02 | done | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings |  |
| LNG-05 | M02 | partial | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings | No third-party package conformance/catalog proof found |
| LNG-06 | M02 | done | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings |  |
| LNG-07 | M02 | done | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings |  |
| LNG-08 | M02 | done | tests/web/journeys/m02.spec.ts, crates/runtime (catalog), features/settings |  |
| KNW-01 | M01 | done | tests/web/journeys/m01.spec.ts, features/knowledge, crates/storage |  |
| KNW-02 | M01 | done | tests/web/journeys/m01.spec.ts, features/knowledge, crates/storage |  |
| KNW-03 | M01 | done | tests/web/journeys/m01.spec.ts, features/knowledge, crates/storage |  |
| KNW-04 | M10 | done | tests/web/journeys/m10.spec.ts, features/knowledge, crates/storage |  |
| KNW-05 | M03 | done | tests/web/journeys/m03.spec.ts, features/knowledge, crates/storage |  |
| KNW-06 | M10 | done | tests/web/journeys/m10.spec.ts, features/knowledge, crates/storage |  |
| KNW-07 | M10 | done | tests/web/journeys/m10.spec.ts, features/knowledge, crates/storage |  |

## Inspector and reading aids

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| INS-01 | M01 | done | tests/web/journeys/m01.spec.ts, features/inspector, features/linguistic |  |
| INS-02 | M01 | done | tests/web/journeys/m01.spec.ts, features/inspector, features/linguistic |  |
| INS-03 | M02 | done | tests/web/journeys/m02.spec.ts, features/inspector, features/linguistic |  |
| INS-04 | M01 | done | tests/web/journeys/m01.spec.ts, features/inspector, features/linguistic |  |
| INS-05 | M10 | done | tests/web/journeys/m10.spec.ts, features/inspector, features/linguistic |  |
| INS-06 | M02 | done | tests/web/journeys/m02.spec.ts, features/inspector, features/linguistic |  |
| INS-07 | M01 | done | tests/web/journeys/m01.spec.ts, features/inspector, features/linguistic |  |
| INS-08 | M07 | done | tests/web/journeys/m07.spec.ts, features/inspector, features/linguistic |  |
| INS-09 | M08 | done | tests/web/journeys/m08.spec.ts, features/inspector, features/linguistic |  |
| INS-10 | M03 | done | tests/web/journeys/m03.spec.ts, features/inspector, features/linguistic |  |
| INS-11 | M02 | done | tests/web/journeys/m02.spec.ts, features/inspector, features/linguistic | packages/ui/src/wordColor.ts, tests/client/word-color.test.ts |
| INS-12 | M02 | done | tests/web/journeys/m02.spec.ts, features/inspector, features/linguistic |  |
| INS-13 | M02 | done | tests/web/journeys/m02.spec.ts, features/inspector, features/linguistic |  |
| INS-14 | M07 | done | tests/web/journeys/m07.spec.ts, features/inspector, features/linguistic | features/settings/InlineLevelScaleSetting.tsx, tests/client/inline-level-scale.test.ts |
| INS-15 | M02 | done | tests/web/journeys/m02.spec.ts, features/inspector, features/linguistic |  |

## Watch and subtitles

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| VID-01 | M01 | done | tests/web/journeys/m01.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-02 | M01 | done | tests/web/journeys/m01.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-03 | M01 | done | tests/web/journeys/m01.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-04 | M02 | done | tests/web/journeys/m02.spec.ts, features/watch, crates/runtime/src/subtitles.rs | features/watch/MediaTracks.tsx, crates/runtime/src/media_tracks.rs |
| VID-05 | M02 | done | tests/web/journeys/m02.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-06 | M02 | done | tests/web/journeys/m02.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-07 | M02 | partial | tests/web/journeys/m02.spec.ts, features/watch, crates/runtime/src/subtitles.rs | crates/runtime/src/subtitles.rs:10 parses ASS but ignores styles/override tags/effects |
| VID-08 | M02 | done | tests/web/journeys/m02.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-09 | M02 | partial | tests/web/journeys/m02.spec.ts, features/watch, crates/runtime/src/subtitles.rs | Playback rate persisted; repeat/line/subtitle-aid controls not found (STATE.md:14514) |
| VID-10 | M03 | done | tests/web/journeys/m03.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-11 | M03 | done | tests/web/journeys/m03.spec.ts, features/watch, crates/runtime/src/subtitles.rs |  |
| VID-12 | M19 | accepted omission | tests/web/journeys/m19.spec.ts, features/watch, crates/runtime/src/subtitles.rs | Online media/subtitle routes deferred by maintainer request (.mlearn/lanes/m19.md) |
| VID-13 | M18 | done | tests/web/journeys/m18.spec.ts, features/watch, crates/runtime/src/subtitles.rs | Messenger invitation link not built; copy code is DEFAULT (.mlearn/lanes/m18.md) |

## Reader, OCR and image interaction

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| RDR-01 | M05 | done | tests/web/journeys/m05.spec.ts, features/reader, crates/document-* |  |
| RDR-02 | M05 | done | tests/web/journeys/m05.spec.ts, features/reader, crates/document-* |  |
| RDR-03 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/document-* |  |
| RDR-04 | M05 | done | tests/web/journeys/m05.spec.ts, features/reader, crates/document-* |  |
| RDR-05 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/document-* |  |
| RDR-06 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/document-* |  |
| RDR-07 | M05 | done | tests/web/journeys/m05.spec.ts, features/reader, crates/document-* |  |
| RDR-08 | M05 | done | tests/web/journeys/m05.spec.ts, features/reader, crates/document-* |  |
| RDR-09 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/document-* |  |
| RDR-10 | M07 | done | tests/web/journeys/m07.spec.ts, features/reader, crates/document-* |  |
| OCR-01 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-02 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-03 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-04 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-05 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-06 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-07 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-08 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-09 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-10 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |
| OCR-11 | M06 | done | tests/web/journeys/m06.spec.ts, features/reader, crates/desktop-ocr |  |

## Capture, authored material and collection management

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| MAT-01 | M03 | done | tests/web/journeys/m03.spec.ts, features/material, features/collection |  |
| MAT-02 | M03 | done | tests/web/journeys/m03.spec.ts, features/material, features/collection |  |
| MAT-03 | M03 | done | tests/web/journeys/m03.spec.ts, features/material, features/collection |  |
| MAT-04 | M03 | done | tests/web/journeys/m03.spec.ts, features/material, features/collection |  |
| MAT-05 | M10 | done | tests/web/journeys/m10.spec.ts, features/material, features/collection |  |
| MAT-06 | M10 | done | tests/web/journeys/m10.spec.ts, features/material, features/collection |  |
| MAT-07 | M10 | done | tests/web/journeys/m10.spec.ts, features/material, features/collection | features/material/MaterialGenerationControls.tsx |
| MAT-08 | M03 | done | tests/web/journeys/m03.spec.ts, features/material, features/collection |  |
| MAT-09 | M03 | done | tests/web/journeys/m03.spec.ts, features/material, features/collection |  |
| MAT-10 | M16 | done | tests/web/journeys/m16.spec.ts, features/material, features/collection |  |

## Review, Practice, calibration and assessment

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| LRN-01 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-02 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-03 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-04 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-05 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-06 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-07 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-08 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-09 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-10 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-11 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |
| LRN-12 | M11 | done | tests/web/journeys/m11.spec.ts, features/review, crates/storage |  |
| LRN-13 | M11 | done | tests/web/journeys/m11.spec.ts, features/review, crates/storage |  |
| LRN-14 | M11 | done | tests/web/journeys/m11.spec.ts, features/review, crates/storage |  |
| LRN-15 | M11 | done | tests/web/journeys/m11.spec.ts, features/review, crates/storage |  |
| LRN-16 | M12 | done | tests/web/journeys/m12.spec.ts, features/review, crates/storage |  |
| LRN-17 | M12 | done | tests/web/journeys/m12.spec.ts, features/review, crates/storage |  |
| LRN-18 | M11 | done | tests/web/journeys/m11.spec.ts, features/review, crates/storage | features/review/ExpertProbeSetup.tsx |
| LRN-19 | M04 | done | tests/web/journeys/m04.spec.ts, features/review, crates/storage |  |

## Goals, policy, progress and retained history

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| POL-01 | M12 | partial | tests/web/journeys/m12.spec.ts, features/plan, crates/core/src/outcome.rs | English package has no outcome definition (.mlearn/lanes/m12.md gaps) |
| POL-02 | M12 | done | tests/web/journeys/m12.spec.ts, features/plan, crates/core/src/outcome.rs |  |
| POL-03 | M12 | done | tests/web/journeys/m12.spec.ts, features/plan, crates/core/src/outcome.rs |  |
| POL-04 | M13 | done | tests/web/journeys/m13.spec.ts, features/plan, crates/core/src/outcome.rs |  |
| POL-05 | M13 | done | tests/web/journeys/m13.spec.ts, features/plan, crates/core/src/outcome.rs |  |
| POL-06 | M13 | done | tests/web/journeys/m13.spec.ts, features/plan, crates/core/src/outcome.rs |  |
| POL-07 | M13 | done | tests/web/journeys/m13.spec.ts, features/plan, crates/core/src/outcome.rs |  |
| PRG-01 | M14 | done | tests/web/journeys/m14.spec.ts, features/knowledge, crates/core/src/storage_usage.rs |  |
| PRG-02 | M14 | done | tests/web/journeys/m14.spec.ts, features/knowledge, crates/core/src/storage_usage.rs |  |
| PRG-03 | M14 | done | tests/web/journeys/m14.spec.ts, features/knowledge, crates/core/src/storage_usage.rs |  |
| PRG-04 | M13 | done | tests/web/journeys/m13.spec.ts, features/knowledge, crates/core/src/storage_usage.rs |  |
| NAV-01 | M01 | done | tests/web/journeys/m01.spec.ts, features/home, features/navigation |  |
| NAV-02 | M10 | done | tests/web/journeys/m10.spec.ts, features/home, features/navigation |  |

## Conversations, people and world continuity

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| CON-01 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-02 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-03 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-04 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-05 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-06 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-07 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |
| CON-08 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| CON-09 | M09 | partial | tests/web/journeys/m09.spec.ts, features/messenger | What happened in a Room stays; no relationships follow from it yet |
| CON-10 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| CON-11 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| CON-12 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| CON-13 | M09 | partial | tests/web/journeys/m09.spec.ts, features/messenger | Maintainer blocker CON-13 open (RESUME-20261215-0040.md) |
| CON-14 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| CON-15 | M07 | done | tests/web/journeys/m07.spec.ts, features/messenger |  |

## Speech and agent lifecycle

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| VOI-01 | M08 | done | tests/web/journeys/m08.spec.ts, features/messenger, features/settings/VoiceSettings.tsx |  |
| VOI-02 | M08 | done | tests/web/journeys/m08.spec.ts, features/messenger, features/settings/VoiceSettings.tsx |  |
| VOI-03 | M08 | done | tests/web/journeys/m08.spec.ts, features/messenger, features/settings/VoiceSettings.tsx |  |
| VOI-04 | M08 | done | tests/web/journeys/m08.spec.ts, features/messenger, features/settings/VoiceSettings.tsx |  |
| VOI-05 | M08 | partial | tests/web/journeys/m08.spec.ts, features/messenger, features/settings/VoiceSettings.tsx | Voice selection exists (VoiceSettings.tsx); voice authoring not found |
| VOI-06 | M08 | done | tests/web/journeys/m08.spec.ts, features/messenger, features/settings/VoiceSettings.tsx |  |
| AGT-01 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| AGT-02 | M15 | accepted omission | features/messenger | unit M15 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| AGT-03 | M15 | accepted omission | features/messenger | unit M15 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| AGT-04 | M15 | accepted omission | features/messenger | unit M15 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| AGT-05 | M09 | done | tests/web/journeys/m09.spec.ts, features/messenger |  |
| AGT-06 | M15 | accepted omission | features/messenger | unit M15 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |

## Integrations, collaboration and managed use

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| INT-01 | M16 | done | tests/web/journeys/m16.spec.ts, features/exchange, features/settings |  |
| INT-02 | M16 | done | tests/web/journeys/m16.spec.ts, features/exchange, features/settings |  |
| INT-03 | M16 | done | tests/web/journeys/m16.spec.ts, features/exchange, features/settings | crates/runtime/src/anki_connect.rs, anki_connect_tests.rs, features/exchange/AnkiConnection.tsx |
| INT-04 | M17 | done | tests/web/journeys/m17.spec.ts, features/exchange, features/settings |  |
| INT-05 | M17 | done | tests/web/journeys/m17.spec.ts, features/exchange, features/settings |  |
| INT-06 | M17 | missing | tests/web/journeys/m17.spec.ts, features/exchange, features/settings | Local pairing+relay only (M17); no hosted/self-hosted sync service owner |
| INT-07 | M18 | done | tests/web/journeys/m18.spec.ts, features/exchange, features/settings | Messenger invitation link not built; copy code is DEFAULT (.mlearn/lanes/m18.md) |
| INT-08 | M19 | done | tests/web/journeys/m19.spec.ts, features/exchange, features/settings |  |
| INT-09 | M19 | accepted omission | tests/web/journeys/m19.spec.ts, features/exchange, features/settings | Browser extension/online subtitles deferred by maintainer request (.mlearn/lanes/m19.md) |
| INT-10 | M19 | accepted omission | tests/web/journeys/m19.spec.ts, features/exchange, features/settings | PiP/detached utilities only where separately supported; none added (.mlearn/lanes/m19.md) |
| SCH-01 | M20 | done | tests/web/journeys/m20.spec.ts, features/settings, features/material |  |
| SCH-02 | M20 | done | tests/web/journeys/m20.spec.ts, features/settings, features/material |  |
| SCH-03 | M20 | done | tests/web/journeys/m20.spec.ts, features/settings, features/material |  |
| SCH-04 | M21 | accepted omission | features/settings, features/material | unit M21 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| SCH-05 | M21 | accepted omission | features/settings, features/material | unit M21 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| SCH-06 | M20 | done | tests/web/journeys/m20.spec.ts, features/settings, features/material |  |

## Settings, resources, recovery and delivery

| ID | Unit | Status | Evidence | Note |
|---|---|---|---|---|
| OPS-01 | M22 | accepted omission | features/settings | unit M22 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| OPS-02 | H00 | partial | tests/web/foundation.spec.ts, features/settings | Built-in theme applied; user-defined theme path not verified (raw JSON editor removed) |
| OPS-03 | M22 | accepted omission | features/settings | unit M22 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| OPS-04 | M06 | done | tests/web/journeys/m06.spec.ts, features/settings | features/settings/OcrModels.tsx, tests/web/ocr-models.spec.ts |
| OPS-05 | M14 | done | tests/web/journeys/m14.spec.ts, features/settings | M14 storage maintenance (crates/core/src/storage_usage.rs) |
| OPS-06 | M22 | accepted omission | features/settings | unit M22 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| OPS-07 | M02 | partial | tests/web/journeys/m02.spec.ts, features/settings | Maintainer blocker OPS-07 open (RESUME-20261215-0040.md) |
| OPS-08 | H00 | done | tests/web/foundation.spec.ts, features/settings |  |
| OPS-09 | H00 | done | tests/web/foundation.spec.ts, features/settings |  |
| OPS-10 | M24 | missing | features/settings | No updater owner (grep updater/checkUpdate: 0 files); release work |
| OPS-11 | M22 | accepted omission | features/settings | unit M22 skipped by maintainer (.mlearn/lanes/RESUME-20261215-0040.md) |
| OPS-12 | M23 | partial | tests/web/journeys/m23.spec.ts, features/settings | Web touch layout journey only; native keyboard/safe-area unproven (.mlearn/lanes/m23-b.md gaps) |
| OPS-13 | M24 | partial | features/settings | Web-runtime >30-min session measured tonight (see M24 resources); device budget BLOCKED-device |
| OPS-14 | M24 | device-only | features/settings | Desktop bundles build in CI; Windows/Linux release artifacts + signed installers BLOCKED-device |
| OPS-15 | H00 | done | tests/web/foundation.spec.ts, features/settings |  |

## Release configuration review (signed catalog, update, privacy, license)

| Area | Finding | Evidence | Verdict |
|---|---|---|---|
| Catalog signing | Ed25519 envelope, verify_strict plus expiresAt; package identity/version/artifact hashes checked before activation | crates/runtime/src/catalog.rs:229-238, 363; crates/runtime/tests/catalog.rs | ok |
| Catalog trust (desktop) | Debug embeds .mlearn/dev-trust.json; release reads only MLEARN_RELEASE_CATALOG_TRUST, the development key is never trusted in release | apps/desktop/src-tauri/build.rs:117-131, src/lib.rs:351 | ok in code |
| Production publisher key + catalog URL | Not configured in any workflow or secret; a release build would have no catalog, so no installable language | .github/workflows/* (no MLEARN_RELEASE_CATALOG_TRUST) | BLOCKED-maintainer (key custody, hosting) |
| Mobile catalog trust for data | No trust wiring found in apps/client/modules/mlearn-native | grep CatalogTrust/catalog: 0 hits | needs trace before release |
| Code signing / notarization | tauri.conf.json bundle has no macOS signingIdentity, notarization, Windows certificate; no Android keystore, no iOS team/provisioning in config or workflows | apps/desktop/src-tauri/tauri.conf.json, apps/client/app.json | BLOCKED-maintainer (credentials) |
| Updater (OPS-10) | No updater plugin or update channel | grep updater: 0 hits | missing |
| Release identity | App id net.kikan.mlearn.v3dev, name "mLearn v3 Dev", version 3.0.0-dev.0 | tauri.conf.json, app.json | maintainer decision (release id/name) |
| Webview CSP / capabilities | Release CSP: self + ipc + loopback media only; 4 window/event permissions | tauri.conf.json app.security, capabilities/default.json | ok |
| Privacy strings | macOS: NSMicrophoneUsageDescription. iOS: NSLocalNetworkUsageDescription + Bonjour _mlearn-sync._tcp. macOS lacks a local-network string for M17 Bonjour; iOS mic string absent (no mobile mic owner found) | apps/desktop/src-tauri/Info.plist, apps/client/app.json | follow-up |
| Privacy manifest / policy | No PrivacyInfo.xcprivacy, no privacy policy document | grep PrivacyInfo: 0 hits | missing (App Store requirement) |
| Licenses | Root Sustainable Use License, Cargo license-file on all crates; plugin data licences shipped (WordNet, JMdict, vendor LICENSE, NOTICE); desktop OCR THIRD-PARTY.md bundled. apps/client/LICENSE is the Expo template MIT text (stray). No aggregated npm/cargo third-party notice | LICENSE, crates/*/Cargo.toml, language-plugins/*/*LICENSE*, crates/desktop-ocr/THIRD-PARTY.md | follow-up: generate notices, drop template LICENSE (maintainer) |

## Sustained session (web runtime, OPS-13 partial)

Scratch driver (not committed, .mlearn/m24-soak/soak.spec.ts) on the journey fixture: one runtime_browser_qa process (debug build of this tree) with a fresh profile, English package installed, War and Peace EPUB (tests/fixtures/reader/war-and-peace-pg2600.epub) in Reader. For 32 min it opened the Inspector on a visible word, captured every third word when offered, paged every fourth iteration, and every 25th went Home -> Review -> Home -> Reader. Then 3 min idle on Home. Sampled every 60 s: runtime RSS (ps), renderer JSHeapUsedSize/Nodes/JSEventListeners (CDP), profile.sqlite3 and -wal sizes. Playwright: 1 passed (35.1 min), 13283 iterations, 0 errors. Machine: M2 MacBook Air, 2026-12-20.

| Metric | Start | Peak | End of active (32 min) | Idle (3 min) |
|---|---|---|---|---|
| Runtime RSS | 53.3 MB | 53.3 MB | 50.3 MB | 50.3 MB |
| Renderer JS heap | 24.3 MB | 183 MB (minute 6, transient) | 63.9 MB | 36.8 MB |
| DOM nodes / listeners | 565 / 922 | 13443 / 15490 (transient) | 1875 / 1993 | 200 / 519 |
| profile.sqlite3 / -wal | 12.77 / 12.88 MB | same | same | same |
| Runtime CPU time | - | - | 1:46.86 | +0.00 s over 3 min |

Reading: no runtime or renderer growth across the session; heap and DOM peaks are released when the view changes; no idle work. Limits: database/WAL file sizes did not move, so write growth is not demonstrated (SQLite reuses free pages and the WAL at its high-water mark; row counts were not sampled). Iteration rate fell from 710/min to 245/min; not yet attributed (later, denser pages vs. accumulated work). Debug build, browser host, not Tauri or a device. Native renderer, model/OCR cache growth and device budgets: BLOCKED-device.
