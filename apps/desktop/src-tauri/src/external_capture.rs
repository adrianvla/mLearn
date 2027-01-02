use crate::NativeState;
use mlearn_core::{Failure, Request, Response};
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::atomic::Ordering};
use tauri::WebviewWindow;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CaptureRequest {
    kind: CaptureKind,
    package_id: String,
    /// What the source is called, in the language of the interface. It becomes a file name, so it is no path.
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum CaptureKind {
    Clipboard,
    Screen,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum CaptureOutcome {
    Captured {
        #[serde(rename = "sourceId")]
        source_id: String,
    },
    PermissionDenied,
    Cancelled,
    Empty,
    TooLarge,
    Busy,
    Unavailable,
    Failed,
}

fn is_file_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && !name.contains(|letter: char| letter.is_control() || "/\\:*?\"<>|".contains(letter))
}

#[tauri::command]
pub(crate) async fn capture_external(
    window: WebviewWindow,
    state: tauri::State<'_, NativeState>,
    request: CaptureRequest,
) -> Result<CaptureOutcome, CaptureOutcome> {
    // No numeric coordinates, URL, path, or executable can cross this boundary.
    if window.label() != "main"
        || !window.url().is_ok_and(|url| {
            let Some(host) = url.host_str() else {
                return false;
            };
            let port = url
                .port()
                .map(|port| format!(":{port}"))
                .unwrap_or_default();
            crate::media::ORIGINS.contains(&format!("{}://{host}{port}", url.scheme()).as_str())
        })
        || !window.is_focused().unwrap_or(false)
        || request.package_id.is_empty()
        || request.package_id.len() > 128
        || !is_file_name(&request.name)
    {
        return Err(CaptureOutcome::Unavailable);
    }
    let Ok(_capture) = state.external_capture.try_acquire() else {
        return Err(CaptureOutcome::Busy);
    };
    let epoch = state.runtime.cancellation_handle();
    let admitted = epoch.load(Ordering::Relaxed);
    let Ok(staging) = tempfile::tempdir() else {
        return Err(CaptureOutcome::Failed);
    };
    let ending = match request.kind {
        CaptureKind::Clipboard => "txt",
        CaptureKind::Screen => "png",
    };
    let path = staging.path().join(format!("{}.{ending}", request.name));
    let captured = match request.kind {
        CaptureKind::Clipboard => {
            let path = path.clone();
            tauri::async_runtime::spawn_blocking(move || stage_clipboard(&path))
                .await
                .unwrap_or(Err(CaptureOutcome::Failed))
        }
        CaptureKind::Screen => stage_screen(&window, &path).await,
    };
    captured?;
    let Ok(permit) = state.permits.clone().try_acquire_owned() else {
        return Err(CaptureOutcome::Busy);
    };
    let runtime = state.runtime.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (_permit, _staging) = (permit, staging);
        if epoch.load(Ordering::Relaxed) != admitted {
            return Err(CaptureOutcome::Cancelled);
        }
        let path = path.to_string_lossy().into_owned();
        let package_id = request.package_id;
        let action = match request.kind {
            CaptureKind::Clipboard => Request::OpenDocument { path, package_id },
            CaptureKind::Screen => Request::ImportImageCollection {
                paths: vec![path],
                title: request.name,
                package_id,
            },
        };
        let Ok(command) = serde_json::to_string(&action) else {
            return Err(CaptureOutcome::Failed);
        };
        match serde_json::from_str::<Response>(&runtime.execute(&command)) {
            Ok(Response::Document { window }) => Ok(CaptureOutcome::Captured {
                source_id: window.source.id,
            }),
            Ok(Response::Error {
                failure: Failure::Cancelled,
                ..
            }) => Err(CaptureOutcome::Cancelled),
            Ok(Response::Error {
                failure: Failure::Busy,
                ..
            }) => Err(CaptureOutcome::Busy),
            _ => Err(CaptureOutcome::Failed),
        }
    })
    .await
    .map_err(|_| CaptureOutcome::Failed)?
}

fn stage_clipboard(path: &Path) -> Result<(), CaptureOutcome> {
    let mut clipboard = arboard::Clipboard::new().map_err(|_| CaptureOutcome::Unavailable)?;
    let text = match clipboard.get_text() {
        Ok(text) => text,
        Err(arboard::Error::ContentNotAvailable | arboard::Error::ConversionFailure) => {
            return Err(CaptureOutcome::Empty);
        }
        Err(_) => return Err(CaptureOutcome::Unavailable),
    };
    if text.len() > 16 * 1024 {
        return Err(CaptureOutcome::TooLarge);
    }
    if text.trim().is_empty() || text.contains('\0') {
        return Err(CaptureOutcome::Empty);
    }
    std::fs::write(path, text).map_err(|_| CaptureOutcome::Failed)
}

#[cfg(target_os = "macos")]
async fn stage_screen(window: &WebviewWindow, path: &Path) -> Result<(), CaptureOutcome> {
    use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
    use std::{io::ErrorKind, process::Stdio, time::Duration};
    let (answer, permission) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            let permitted = CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess();
            if answer.send(permitted).is_err() {
                eprintln!("External capture was closed while waiting for screen permission");
            }
        })
        .map_err(|_| CaptureOutcome::Failed)?;
    if !permission.await.map_err(|_| CaptureOutcome::Failed)? {
        return Err(CaptureOutcome::PermissionDenied);
    }
    window.hide().map_err(|_| CaptureOutcome::Failed)?;
    let mut picker = tokio::process::Command::new("/usr/sbin/screencapture");
    picker
        .args(["-i", "-s", "-x", "-t", "png"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let result = tokio::time::timeout(Duration::from_secs(120), picker.status()).await;
    window.show().map_err(|_| CaptureOutcome::Failed)?;
    window.set_focus().map_err(|_| CaptureOutcome::Failed)?;
    let status = result
        .map_err(|_| CaptureOutcome::Cancelled)?
        .map_err(|_| CaptureOutcome::Unavailable)?;
    if !CGPreflightScreenCaptureAccess() {
        return Err(CaptureOutcome::PermissionDenied);
    }
    match tokio::fs::metadata(path).await {
        Err(error) if error.kind() == ErrorKind::NotFound => Err(CaptureOutcome::Cancelled),
        Ok(file) if status.success() && file.is_file() && file.len() > 0 => {
            if file.len() <= 8 * 1024 * 1024 {
                Ok(())
            } else {
                Err(CaptureOutcome::TooLarge)
            }
        }
        _ => Err(CaptureOutcome::Failed),
    }
}

#[cfg(not(target_os = "macos"))]
async fn stage_screen(_: &WebviewWindow, _: &Path) -> Result<(), CaptureOutcome> {
    Err(CaptureOutcome::Unavailable)
}

#[cfg(target_os = "macos")]
pub(crate) fn register_shortcut(app: &tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    use tauri_plugin_global_shortcut::{
        Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState,
    };
    let shortcut = Shortcut::new(
        Some(Modifiers::SUPER | Modifiers::ALT | Modifiers::SHIFT),
        Code::KeyL,
    );
    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, key, event| {
            if key != &shortcut || event.state() != ShortcutState::Pressed {
                return;
            }
            if let Some(window) = app.get_webview_window("main") {
                let state = app.state::<NativeState>();
                let Ok(_capture) = state.external_capture.try_acquire() else {
                    return;
                };
                let result = window
                    .show()
                    .and_then(|()| window.set_focus())
                    .and_then(|()| window.emit_to("main", "external-definition-requested", ()));
                if let Err(error) = result {
                    eprintln!("External definition shortcut could not open mLearn: {error}");
                }
            }
        })
        .build();
    if let Err(error) = app.plugin(plugin) {
        eprintln!("External definition shortcut is unavailable: {error}");
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(error) = app.global_shortcut().register(shortcut) {
            eprintln!("External definition shortcut is unavailable: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_request_cannot_choose_a_path_url_command_or_screen_geometry() {
        let allowed = serde_json::json!({"kind": "screen", "packageId": "mlearn.english", "name": "Screen region"});
        assert!(serde_json::from_value::<CaptureRequest>(allowed.clone()).is_ok());
        for (key, value) in [
            ("path", serde_json::json!("/private/file")),
            ("url", serde_json::json!("https://example.invalid")),
            ("executable", serde_json::json!("/bin/sh")),
            ("region", serde_json::json!([0, 0, 100, 100])),
        ] {
            let mut payload = allowed.clone();
            payload[key] = value;
            assert!(serde_json::from_value::<CaptureRequest>(payload).is_err());
        }
    }

    #[test]
    fn the_name_of_a_capture_is_never_a_path() {
        for name in ["Copied text", "画面の一部", "Область экрана"] {
            assert!(is_file_name(name), "{name}");
        }
        for name in ["", " ", "../up", ".hidden", "a/b", "a\\b", "C:x", "a\0b"] {
            assert!(!is_file_name(name), "{name:?}");
        }
    }
}
