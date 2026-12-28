use base64::Engine;
use mlearn_runtime::{BoundedReadError, Runtime, RuntimeExecutor, catalog::CatalogTrust};
use std::sync::{Arc, Mutex};
use tauri::Manager;

#[cfg(debug_assertions)]
mod dev_ready;
mod external_capture;
mod media;
mod media_capture;
mod ocr;
#[cfg(feature = "ocr-probe")]
pub mod ocr_probe;
mod startup;
mod window_material;
mod writing_font;

struct NativeState {
    clipboard: Mutex<Option<arboard::Clipboard>>,
    external_capture: tokio::sync::Semaphore,
    captures: Arc<media_capture::Captures>,
    media_base: String,
    runtime: Arc<RuntimeExecutor>,
    permits: Arc<tokio::sync::Semaphore>,
    operation_controls: Arc<tokio::sync::Semaphore>,
    material: Arc<Mutex<window_material::WindowMaterial>>,
    documents: media::DocumentResolver,
    ocr: Arc<ocr::OcrJobs>,
    ocr_models: Arc<mlearn_runtime::native_ocr::NativeOcrModels>,
}

#[tauri::command]
fn copy_text(state: tauri::State<'_, NativeState>, text: String) -> Result<(), String> {
    if text.len() > 32_768 || text.contains('\0') {
        return Err("Clipboard text exceeds its supported size".into());
    }
    let mut slot = state
        .clipboard
        .lock()
        .map_err(|_| "Clipboard owner lock poisoned")?;
    let mut clipboard = match slot.take() {
        Some(clipboard) => clipboard,
        None => arboard::Clipboard::new().map_err(|_| "Clipboard is unavailable; retry Copy")?,
    };
    let result = clipboard
        .set_text(text)
        .map_err(|_| "Copy failed; retry the action".into());
    // X11/Wayland serve the selected text from this live owner. Dropping a
    // temporary clipboard here would discard it before another app can paste.
    *slot = Some(clipboard);
    result
}

fn document_resolver(runtime: &Runtime) -> Result<media::DocumentResolver, String> {
    let reader = Mutex::new(runtime.document_resource_reader()?);
    Ok(Arc::new(move |source, resource| {
        let reader = reader
            .lock()
            .map_err(|_| tauri::http::StatusCode::SERVICE_UNAVAILABLE)?;
        reader(source, resource).map_err(|_| tauri::http::StatusCode::NOT_FOUND)
    }))
}

#[tauri::command]
async fn document_image_uri(
    state: tauri::State<'_, NativeState>,
    source_id: String,
    resource_id: String,
) -> Result<String, String> {
    let resolver = state.documents.clone();
    let location = tauri::async_runtime::spawn_blocking(move || resolver(&source_id, &resource_id))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|_| "Document image is unavailable")?;
    // The server does not read the name. It says the writing of the picture, so a web view that
    // still has the one of another language asks again.
    let name = std::path::Path::new(&location.path).file_name();
    Ok(format!(
        "{}document/{}/{}?{}",
        state.media_base,
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(location.source_id),
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(location.resource_id),
        name.unwrap_or_default().to_string_lossy()
    ))
}

fn media_resolver(runtime: &Runtime) -> Result<media::Resolver, String> {
    let reader = runtime.media_source_reader()?;
    let reader = Mutex::new(reader);
    Ok(Arc::new(move |id| {
        let reader = reader
            .lock()
            .map_err(|_| tauri::http::StatusCode::SERVICE_UNAVAILABLE)?;
        reader(id).map_err(|_| tauri::http::StatusCode::NOT_FOUND)
    }))
}

#[tauri::command]
async fn runtime_execute(
    app: tauri::AppHandle,
    state: tauri::State<'_, NativeState>,
    request: String,
) -> Result<String, String> {
    let started = std::time::Instant::now();
    if request.len() > 262_144 {
        return Err("Request exceeds 256 KiB".into());
    }
    let permit = state
        .permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| "Native runtime is busy; retry after the current operation")?;
    let runtime = state.runtime.clone();
    let action = window_material::ThemeAction::from_request(&request);
    let (response, snapshot) = tauri::async_runtime::spawn_blocking(move || {
        let worker_wait = started.elapsed();
        let _permit = permit;
        let response = runtime.execute(&request);
        let snapshot = action.accepted_snapshot(&runtime, &response);
        if std::env::var_os("MLEARN_PLUGIN_METRICS").is_some() {
            eprintln!(
                "runtime-ipc worker_wait_us={} elapsed_us={} response_bytes={}",
                worker_wait.as_micros(),
                started.elapsed().as_micros(),
                response.len()
            );
        }
        (response, snapshot)
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(snapshot) = snapshot
        && let Err(error) =
            window_material::synchronize(&app, state.material.clone(), snapshot).await
    {
        eprintln!("Native window material update failed: {error}");
    }
    Ok(response)
}

#[tauri::command]
fn window_material_active(state: tauri::State<'_, NativeState>) -> Result<bool, String> {
    state
        .material
        .lock()
        .map(|material| material.active())
        .map_err(|_| "Window material state poisoned".into())
}

#[tauri::command]
fn cancel_source_open(state: tauri::State<'_, NativeState>) {
    state.runtime.cancel_source_open();
}

fn bounded_read_failure(error: BoundedReadError) -> mlearn_core::Response {
    mlearn_core::Response::Error {
        code: error.code().into(),
        message: error.to_string(),
    }
}

#[tauri::command]
fn begin_bounded_read(
    state: tauri::State<'_, NativeState>,
) -> Result<String, mlearn_core::Response> {
    state
        .runtime
        .begin_bounded_read()
        .map_err(bounded_read_failure)
}

#[tauri::command]
async fn execute_bounded_read(
    state: tauri::State<'_, NativeState>,
    id: String,
    request: String,
) -> Result<String, mlearn_core::Response> {
    if request.len() > 262_144 {
        return Err(mlearn_core::Response::Error {
            code: "invalid_request".into(),
            message: "Request exceeds 256 KiB".into(),
        });
    }
    let permit = state
        .permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| bounded_read_failure(BoundedReadError::Busy))?;
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        runtime.execute_bounded_read(&id, &request)
    })
    .await
    .map_err(|_| mlearn_core::Response::Error {
        code: "operation_failed".into(),
        message: "Native bounded read worker failed".into(),
    })
}

#[tauri::command]
async fn cancel_bounded_read(
    state: tauri::State<'_, NativeState>,
    id: String,
) -> Result<(), mlearn_core::Response> {
    // Reserve before spawning; no guest/ordinary permit or unbounded worker queue.
    let permit = state
        .operation_controls
        .clone()
        .try_acquire_owned()
        .map_err(|_| bounded_read_failure(BoundedReadError::Busy))?;
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        runtime
            .cancel_bounded_read(&id)
            .map_err(bounded_read_failure)
    })
    .await
    .map_err(|_| mlearn_core::Response::Error {
        code: "operation_failed".into(),
        message: "Native read cancellation worker failed".into(),
    })?
}

#[tauri::command]
fn begin_review_validation(
    state: tauri::State<'_, NativeState>,
    request: String,
) -> Result<String, mlearn_core::Response> {
    state
        .runtime
        .begin_review_validation(&request)
        .map_err(bounded_read_failure)
}

#[tauri::command]
async fn execute_review_validation(
    state: tauri::State<'_, NativeState>,
    id: String,
    request: String,
) -> Result<String, mlearn_core::Response> {
    if request.len() > 262_144 {
        return Err(mlearn_core::Response::Error {
            code: "invalid_request".into(),
            message: "Request exceeds 256 KiB".into(),
        });
    }
    let permit = state
        .permits
        .clone()
        .try_acquire_owned()
        .map_err(|_| bounded_read_failure(BoundedReadError::Busy))?;
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        runtime.execute_review_validation(&id, &request)
    })
    .await
    .map_err(|_| mlearn_core::Response::Error {
        code: "operation_failed".into(),
        message: "Native validation worker failed".into(),
    })
}

#[tauri::command]
async fn cancel_review_validation(
    state: tauri::State<'_, NativeState>,
    id: String,
) -> Result<(), mlearn_core::Response> {
    let permit = state
        .operation_controls
        .clone()
        .try_acquire_owned()
        .map_err(|_| bounded_read_failure(BoundedReadError::Busy))?;
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        runtime
            .cancel_review_validation(&id)
            .map_err(bounded_read_failure)
    })
    .await
    .map_err(|_| mlearn_core::Response::Error {
        code: "operation_failed".into(),
        message: "Native validation cancellation worker failed".into(),
    })?
}

#[tauri::command]
async fn pick_local_file(subtitles: bool) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picker = rfd::FileDialog::new();
        let picker = if subtitles {
            picker.add_filter("Subtitles", &["srt", "vtt", "ass", "ssa"])
        } else {
            picker.add_filter("Video", &["mp4", "mov", "m4v", "webm", "mkv"])
        };
        picker.pick_file().map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_exchange_source() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .add_filter("mLearn or Anki export", &["zip", "apkg", "colpkg"])
            .pick_file()
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_exchange_destination(name: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_file_name(&name)
            .save_file()
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())
}

pub fn run() {
    let mut media_listener =
        media::MediaListener::bind().expect("Cannot bind local media transport");
    // This script runs at document start, before the synchronous MediaHost.uri
    // consumer. Do not expose the capability to a navigated external document.
    let media_script = format!(
        "if ({}.includes(location.origin)) {{ Object.defineProperties(window, {{
            __MLEARN_MEDIA_BASE__: {{value:{}}},
            __MLEARN_SCREEN_CAPTURE__: {{value:{}}}
        }}); }}",
        serde_json::json!(media::ORIGINS),
        serde_json::json!(media_listener.base_url()),
        cfg!(target_os = "macos"),
    );
    tauri::Builder::default()
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("media")
                .js_init_script(media_script)
                .build(),
        )
        .setup(move |app| {
            let path = app.path().app_data_dir()?;
            let trust: Option<CatalogTrust> = option_env!("MLEARN_CATALOG_TRUST")
                .filter(|s| !s.is_empty())
                .map(serde_json::from_str)
                .transpose()?;
            // Desktop never receives bundled executable language modules.
            let Some(mut runtime) = startup::open_profile(&path, trust.as_ref()) else {
                std::process::exit(1);
            };
            let snapshot =
                window_material::startup_snapshot(&mut runtime).map_err(std::io::Error::other)?;
            let theme_script = window_material::initialization_script(&snapshot.theme)?;
            let resolver = media_resolver(&runtime).map_err(std::io::Error::other)?;
            let authored =
                media_capture::authored_resolver(&runtime).map_err(std::io::Error::other)?;
            let documents = document_resolver(&runtime).map_err(std::io::Error::other)?;
            media_listener.documents = Some(documents.clone());
            let material = Arc::new(Mutex::new(window_material::WindowMaterial::default()));
            let state = NativeState {
                clipboard: Mutex::new(None),
                external_capture: tokio::sync::Semaphore::new(1),
                captures: Arc::new(media_capture::Captures::new()),
                media_base: media_listener.base_url(),
                runtime: Arc::new(RuntimeExecutor::new(runtime)),
                // Three calls that work, and one that waits until the learner's owner is ready.
                permits: Arc::new(tokio::sync::Semaphore::new(4)),
                operation_controls: Arc::new(tokio::sync::Semaphore::new(2)),
                material: material.clone(),
                documents,
                ocr: Arc::new(ocr::OcrJobs::new()),
                ocr_models: Arc::new(
                    mlearn_runtime::native_ocr::NativeOcrModels::new(&path, trust.clone())
                        .map_err(std::io::Error::other)?,
                ),
            };
            let server = media_listener.start_with_authored(resolver, Some(authored))?;
            app.manage(Mutex::new(server));
            app.manage(state);
            #[cfg(debug_assertions)]
            app.manage(dev_ready::DevReady::default());
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|config| config.label == "main")
                .ok_or_else(|| std::io::Error::other("Main window configuration is missing"))?;
            let window = tauri::WebviewWindowBuilder::from_config(app, config)?
                .visible(false)
                .initialization_script(theme_script)
                .build()?;
            material
                .lock()
                .map_err(|_| std::io::Error::other("Window material state poisoned"))?
                .apply(&window, &snapshot)
                .map_err(std::io::Error::other)?;
            window.show()?;
            #[cfg(target_os = "macos")]
            external_capture::register_shortcut(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            copy_text,
            external_capture::capture_external,
            runtime_execute,
            begin_bounded_read,
            execute_bounded_read,
            cancel_bounded_read,
            begin_review_validation,
            execute_review_validation,
            cancel_review_validation,
            window_material_active,
            writing_font::writing_font,
            pick_local_file,
            pick_exchange_source,
            pick_exchange_destination,
            media_capture::pick_document,
            document_image_uri,
            cancel_source_open,
            media_capture::reserve_media_capture,
            media_capture::capture_media,
            media_capture::cancel_media_capture,
            media_capture::release_media_capture,
            media_capture::authored_media_uri,
            media_capture::export_authored_media,
            media_capture::pick_authored_media,
            ocr::ocr_providers,
            ocr::reserve_ocr,
            ocr::recognize_image,
            ocr::cancel_ocr,
            ocr::image_page_uri,
            ocr::pick_images,
            ocr::ocr_models,
            ocr::install_ocr_model,
            ocr::cancel_ocr_model_install,
            ocr::ocr_model_install_status,
            ocr::remove_ocr_model,
            ocr::test_ocr_model,
            #[cfg(debug_assertions)]
            dev_ready::report_dev_ready
        ])
        .build(tauri::generate_context!())
        .expect("mLearn desktop host failed to start")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { code, api, .. } = &event {
                app.state::<NativeState>().runtime.cancel_source_open();
                let owner = app.state::<NativeState>().captures.clone();
                let ocr = app.state::<NativeState>().ocr.clone();
                ocr.begin_shutdown();
                if let Err(error) = app.state::<NativeState>().ocr_models.cancel_install() {
                    eprintln!("OCR model shutdown cancellation failed: {error}");
                }
                if !owner.shutdown_finished() || !ocr.shutdown_finished() {
                    api.prevent_exit();
                    if owner.begin_shutdown() {
                        let app = app.clone();
                        let code = code.unwrap_or(0);
                        tauri::async_runtime::spawn(async move {
                            owner.shutdown().await;
                            ocr.drain().await;
                            app.exit(code);
                        });
                    }
                }
            }
            if matches!(event, tauri::RunEvent::Exit)
                && let Ok(mut server) = app.state::<Mutex<media::MediaServer>>().lock()
            {
                server.shutdown();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use mlearn_core::SourceRecord;
    use mlearn_storage::ProfileStore;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn admitted_media_remains_available_while_execution_owner_is_busy() {
        // Given an admitted source in real storage and the actual host resolver.
        let root = tempfile::tempdir().unwrap();
        let video = root.path().join("source.mp4");
        std::fs::write(&video, b"media authorization fixture").unwrap();
        let runtime = Runtime::open(
            root.path(),
            mlearn_language_host::CodePolicy::DesktopDownloaded,
            None,
            vec![],
        )
        .unwrap();
        let store = ProfileStore::open(&root.path().join("profile.sqlite3")).unwrap();
        store
            .save_source(&SourceRecord {
                id: "admitted".into(),
                title: "Source".into(),
                media_path: video.to_string_lossy().into_owned(),
                media_revision: "revision".into(),
                subtitle_path: None,
                subtitle_revision: None,
                package_id: "package".into(),
                package_version: "1".into(),
                position_ms: 0,
                duration_ms: 0,
                subtitle_offset_ms: 0,
                subtitle_offset_revision: 0,
                playback_rate: 1.0,
                inspection_trigger: Default::default(),
                subtitle_limitations: Vec::new(),
                audio_track: None,
            })
            .unwrap();
        let resolver = media_resolver(&runtime).unwrap();
        let runtime = Arc::new(Mutex::new(runtime));
        let execution = runtime.lock().unwrap();
        let (send, received) = mpsc::channel();

        // When execution retains its mutex, media authorization must still finish.
        let worker = std::thread::spawn(move || send.send(resolver("admitted")).unwrap());
        let result = received.recv_timeout(Duration::from_secs(5));
        drop(execution);
        worker.join().unwrap();

        // Then it resolves the admitted file without waiting for execution release.
        assert_eq!(
            result
                .expect("media authorization waited for language execution")
                .unwrap(),
            video.canonicalize().unwrap()
        );
    }
}
