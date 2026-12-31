# Local media transport — M01 rescue

## Current implementation

Transport commit `4dba4b415655dcad88fa069bb8921e6147792653` replaces the desktop custom scheme with an ephemeral loopback HTTP listener. A custom scheme cannot carry media: WebKitGTK refuses protocols outside its own list, GStreamer has no handler for them, and Tauri's responder takes only a complete body. Rust still resolves admitted source IDs; neither the renderer nor a request can supply a filesystem path. The host initializes a per-process bearer URL only in the application's allowed local origins. CSP changes are restricted to media loading.

The listener admits four connections and four blocking resolver jobs, uses 64 KiB read/frame buffers and socket backpressure, and bounds headers to 16 KiB/32 fields. A resolver permit remains owned by its blocking job after caller cancellation. Media authorization reads the canonical source record through a separate read-only SQLite connection owned by Rust, rather than waiting for language execution's Runtime mutex. It has no source/path cache and observes committed reselection directly. The existing native-command gate remains separate. Disconnect releases the response body, and application exit owns listener/task/thread shutdown.

The M01 foundation correction reproduced a cold-development playback failure:
Japanese guest initialization held the execution owner for 22.192 seconds, and
the media GET waited 22.188 seconds before receiving headers. The native player
failed with media error 4. The actual host resolver regression failed while the
execution mutex was held, then passed with the independent read-only source
view. On the same cold native workflow, guest initialization still took 21.982
seconds, but media authorization acquired immediately and the full-range
response began in under 1 ms; the original MOV decoded, played and paused.
No retries, decoder substitution, cache, or relaxed authorization were added.
Local trace and native captures are under `.mlearn/m01/repair-cold-*`; temporary
trace code was removed. This explains the reproduced development failure, not
the separately reported historical raw-subtitle observation without a trace.

Full GET, single ranges, suffix ranges, HEAD, empty files and unsatisfiable ranges have truthful HTTP responses. Exact Host, process capability, source identity, method and optional Origin are checked. There is no wildcard CORS, directory route, whole-file response buffer, transcode or custom-scheme fallback.

The lead independently passed all seven real TCP owner tests and built the consuming macOS application. In that application, the untouched original WebM decoded and advanced from its saved 6-second position; paused seek moved from 22 to 37 seconds with a different decoded frame. The original MOV decoded and advanced from 122 seconds; paused seek moved from 139 to 124 seconds. Original-file captures remain under ignored `.mlearn/m01/rescue-desktop-original-{webm,mov}*.png`. The candidate's binary SHA-256 and exact source blobs are recorded in the rescue notepad.

The repaired Linux native gate passed in run `39066773729` at `9f36addf8e88c138a4211e7cb0a39bb9dd811aa8`, and again at final Japanese-source `662994c1` in run `39074202779`. It exercised decoded H.264/AAC playback, advancing time, seek, claims, exact application restart, missing-file/subtitle recovery and subsecond seeks. Two preceding failed runs exposed test readiness races; bounded event-driven waits precede the same real interactions and assertions. Linux synthetic-media evidence and macOS original-media evidence do not certify Windows playback. Audible-output quality was not assessed.

The current Japanese package also completes original MOV/SRT Watch → genuine Inspector → claim/withdraw → application restart on macOS and both offline mobile Release apps. This verifies analysis and byte-associated source continuity, not semantic correspondence to spoken audio. See `japanese-language-boundary.md`.

On the retained Android API 35 emulator, the untouched original VP9/Opus WebM decoded, advanced and resumed into an exact paused 15-second native seek with a different decoded frame (`android-webm-paused-seek.xml`, `rescue-android-original-webm.png`). Its original MOV is HEVC 10-bit and the platform decoder reports `NO_EXCEEDS_CAPABILITIES`; that explicit failure is preserved beside the player. Successful MOV import, subtitle analysis and claims are not a claim of Android MOV decoding. iOS and macOS decoded that original. No silent transcode, decoder replacement or fallback was introduced.
