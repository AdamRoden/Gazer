//! Download the official Nefarius ViGEmBus setup and launch it with UAC.
//!
//! `settings.vigem.install` downloads. `settings.vigem.launchSetup` runs the
//! pending installer with `ShellExecuteW` `runas`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const LATEST: &str = "https://api.github.com/repos/nefarius/ViGEmBus/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Phase {
    Idle,
    Busy,
    Downloaded,
    Launched,
    Failed,
}

struct State {
    phase: Phase,
    status: String,
    setup: PathBuf,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            status: String::new(),
            setup: PathBuf::new(),
        }
    }
}

fn state() -> std::sync::MutexGuard<'static, State> {
    static STATE: Mutex<State> = Mutex::new(State {
        phase: Phase::Idle,
        status: String::new(),
        setup: PathBuf::new(),
    });
    STATE.lock().unwrap_or_else(|err| err.into_inner())
}

pub fn status_line() -> String {
    state().status.clone()
}

pub fn phase() -> Phase {
    state().phase.clone()
}

pub fn has_pending_setup() -> bool {
    let slot = state();
    !slot.setup.as_os_str().is_empty() && slot.setup.is_file()
}

/// `settings.vigem.install`
pub fn start() -> Result<String, String> {
    let _ = phase();
    let _ = command_note("settings.vigem.install", has_pending_setup(), false);
    if crate::vigem::describe_install().starts_with("Ready") {
        return Ok("ViGEmBus is already installed. Recheck if the status is stale.".to_string());
    }
    if has_pending_setup() {
        return launch_pending();
    }
    {
        let mut slot = state();
        if slot.phase == Phase::Busy {
            return Ok(slot.status.clone());
        }
        slot.phase = Phase::Busy;
        slot.status = "Looking up latest ViGEmBus setup…".to_string();
    }
    let url = fetch_setup_url()?;
    download_setup(&url)
}

/// `settings.vigem.launchSetup`
pub fn launch_pending() -> Result<String, String> {
    if !has_pending_setup() {
        return Err("Download the ViGEmBus setup first.".to_string());
    }
    if state().phase == Phase::Busy {
        return Ok(status_line());
    }
    let path = state().setup.clone();
    launch_setup(&path)
}

fn fetch_setup_url() -> Result<String, String> {
    let body = ureq::get(LATEST)
        .set("User-Agent", "Gazer")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| format!("Could not look up ViGEmBus setup: {err}"))?
        .into_string()
        .map_err(|err| err.to_string())?;
    setup_url_from_release_json(&body)
}

fn download_setup(url: &str) -> Result<String, String> {
    {
        let mut slot = state();
        slot.status = "Downloading ViGEmBus setup…".to_string();
    }
    let dir = std::env::temp_dir();
    let mut dest = dir.join("Gazer-ViGEmBus-setup.exe");
    let response = ureq::get(url)
        .set("User-Agent", "Gazer")
        .call()
        .map_err(|err| fail(&format!("ViGEm download failed: {err}")))?;
    let final_name = response
        .get_url()
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_string();
    let mut reader = response.into_reader();
    let mut file = fs::File::create(&dest).map_err(|err| fail(&err.to_string()))?;
    std::io::copy(&mut reader, &mut file).map_err(|err| fail(&err.to_string()))?;
    drop(file);
    let size = fs::metadata(&dest).map(|meta| meta.len()).unwrap_or(0);
    if size < 1024 {
        let _ = fs::remove_file(&dest);
        return Err(fail("ViGEm download was empty"));
    }
    if final_name.to_ascii_lowercase().ends_with(".msi") {
        let msi = dir.join(&final_name);
        if fs::rename(&dest, &msi).is_ok() {
            dest = msi;
        }
    }
    let mut slot = state();
    slot.setup = dest;
    slot.phase = Phase::Downloaded;
    slot.status = "Downloaded. A helper must dwell Launch setup (UAC).".to_string();
    Ok("ViGEmBus setup downloaded. A helper is needed for the UAC prompt.".to_string())
}

fn launch_setup(path: &Path) -> Result<String, String> {
    #[cfg(windows)]
    {
        windows_launch::runas(path)?;
        let mut slot = state();
        slot.phase = Phase::Launched;
        let _ = Phase::Launched;
        slot.status.clear();
        Ok("ViGEmBus setup started. Finish the installer, then Recheck.".to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err(fail("ViGEm is only available on Windows"))
    }
}

fn fail(message: &str) -> String {
    let mut slot = state();
    if !slot.setup.as_os_str().is_empty() {
        let _ = fs::remove_file(&slot.setup);
        slot.setup.clear();
    }
    slot.phase = Phase::Failed;
    slot.status.clear();
    message.to_string()
}

/// `browser_download_url` for a ViGEmBus setup `.exe` / `.msi`.
pub fn setup_url_from_release_json(json: &str) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|err| format!("ViGEm release JSON parse error: {err}"))?;
    let assets = value
        .get("assets")
        .and_then(|item| item.as_array())
        .ok_or_else(|| "ViGEm release has no setup asset".to_string())?;
    let mut any = String::new();
    for asset in assets {
        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.contains("vigembus") {
            continue;
        }
        if !lower.ends_with(".exe") && !lower.ends_with(".msi") {
            continue;
        }
        if any.is_empty() {
            any = url.to_string();
        }
        if lower.contains("x64") || lower.contains("x86_64") || lower.contains("arm64") {
            return Ok(url.to_string());
        }
    }
    if any.is_empty() {
        Err("ViGEm release has no setup asset".to_string())
    } else {
        Ok(any)
    }
}

/// Command handling without touching the network. Tests use this.
pub fn command_note(command: &str, pending: bool, busy: bool) -> Result<&'static str, String> {
    match command {
        "settings.vigem.launchSetup" if busy => Ok("busy"),
        "settings.vigem.launchSetup" if !pending => {
            Err("Download the ViGEmBus setup first.".to_string())
        }
        "settings.vigem.launchSetup" => Ok("launch"),
        "settings.vigem.install" if pending => Ok("launch"),
        "settings.vigem.install" => Ok("download"),
        other => Err(other.to_string()),
    }
}

#[cfg(windows)]
mod windows_launch {
    use std::path::Path;

    pub fn runas(path: &Path) -> Result<(), String> {
        let native = path.to_string_lossy();
        let msi = native.to_ascii_lowercase().ends_with(".msi");
        let verb = wide("runas");
        let file = if msi { wide("msiexec") } else { wide(&native) };
        let params = if msi {
            wide(&format!("/i \"{native}\""))
        } else {
            Vec::new()
        };
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                if params.is_empty() {
                    std::ptr::null()
                } else {
                    params.as_ptr()
                },
                std::ptr::null(),
                1,
            )
        } as isize;
        if rc <= 32 {
            Err(format!("Could not start ViGEm setup (code {rc})"))
        } else {
            Ok(())
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            verb: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> *mut std::ffi::c_void;
    }
}

#[cfg(test)]
mod tests {
    use super::{command_note, launch_pending, setup_url_from_release_json};

    #[test]
    fn release_json_prefers_x64_setup() {
        let json = r#"{
          "assets": [
            {"name": "notes.txt", "browser_download_url": "https://example/notes"},
            {"name": "ViGEmBus_Setup.exe", "browser_download_url": "https://example/any"},
            {"name": "ViGEmBus_1.22.0_x64_x86_arm64.exe", "browser_download_url": "https://example/x64"}
          ]
        }"#;
        assert_eq!(
            setup_url_from_release_json(json).unwrap(),
            "https://example/x64"
        );
        assert!(setup_url_from_release_json("{}").is_err());
    }

    #[test]
    fn launch_setup_needs_a_pending_download() {
        assert_eq!(
            command_note("settings.vigem.launchSetup", false, false).unwrap_err(),
            "Download the ViGEmBus setup first."
        );
        assert_eq!(
            command_note("settings.vigem.launchSetup", true, false).unwrap(),
            "launch"
        );
        assert_eq!(
            command_note("settings.vigem.install", false, false).unwrap(),
            "download"
        );
        assert_eq!(
            command_note("settings.vigem.install", true, false).unwrap(),
            "launch"
        );
        assert_eq!(
            launch_pending().unwrap_err(),
            "Download the ViGEmBus setup first."
        );
    }
}
