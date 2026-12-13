//! Development readiness: one stdout line once the app is usable, for tools that
//! wait on a dev launch. The frontend reports after its first screen rendered
//! with a connected runtime client; window creation and page load come earlier.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub struct DevReady {
    reported: AtomicBool,
}

impl DevReady {
    /// The readiness line the first time only; every later report is a no-op.
    fn report(&self, port: u16, pid: u32) -> Option<String> {
        (!self.reported.swap(true, Ordering::AcqRel)).then(|| format!("MLEARN_READY {port} {pid}"))
    }
}

#[tauri::command]
pub fn report_dev_ready(
    app: tauri::AppHandle,
    ready: tauri::State<'_, DevReady>,
) -> Result<(), String> {
    let port = app
        .config()
        .build
        .dev_url
        .as_ref()
        .and_then(|url| url.port_or_known_default())
        .ok_or("This build has no development server")?;
    let Some(line) = ready.report(port, std::process::id()) else {
        return Ok(());
    };
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{line}")
        .and_then(|()| stdout.flush())
        .map_err(|error| format!("Readiness line was not written: {error}"))
}

#[cfg(test)]
mod tests {
    use super::DevReady;

    #[test]
    fn readiness_is_reported_once_with_port_and_pid() {
        let ready = DevReady::default();
        assert_eq!(
            ready.report(8081, 4242).as_deref(),
            Some("MLEARN_READY 8081 4242")
        );
        assert_eq!(ready.report(8081, 4242), None);
    }
}
