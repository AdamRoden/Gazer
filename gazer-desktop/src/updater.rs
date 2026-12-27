//! GitHub MSI updates with Authenticode verification.
//!
//! `settings.update.now` downloads or launches the pending installer.
//! `settings.update.later` dismisses the prompt until the next launch.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MSI_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const RELEASES: &str = "https://api.github.com/repos/AdamRoden/Gazer/releases?per_page=20";

/// Product version used when comparing GitHub MSI names.
pub fn current_version() -> &'static str {
    "0.7.16"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub name: String,
    pub url: String,
}

struct State {
    phase: Phase,
    version: String,
    name: String,
    url: String,
    error: String,
    snoozed: String,
    pending: PathBuf,
    task_queried: bool,
    task_found: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            version: String::new(),
            name: String::new(),
            url: String::new(),
            error: String::new(),
            snoozed: String::new(),
            pending: PathBuf::new(),
            task_queried: false,
            task_found: false,
        }
    }
}

fn state() -> std::sync::MutexGuard<'static, State> {
    static STATE: Mutex<State> = Mutex::new(State {
        phase: Phase::Idle,
        version: String::new(),
        name: String::new(),
        url: String::new(),
        error: String::new(),
        snoozed: String::new(),
        pending: PathBuf::new(),
        task_queried: false,
        task_found: false,
    });
    STATE.lock().unwrap_or_else(|err| err.into_inner())
}

pub fn phase() -> Phase {
    state().phase
}

pub fn status_line() -> String {
    let slot = state();
    match slot.phase {
        Phase::Checking => "Checking for updates".to_string(),
        Phase::Available => format!("Update {} is available", slot.version),
        Phase::Downloading => format!("Downloading update {}", slot.version),
        Phase::Ready => format!("Update {} is ready to restart Gazer", slot.version),
        Phase::Failed => {
            if slot.error.is_empty() {
                "The update did not finish".to_string()
            } else {
                slot.error.clone()
            }
        }
        Phase::Idle => format!("Gazer {}", current_version()),
    }
}

/// `settings.update.check`
pub fn check_now() -> Result<String, String> {
    {
        let mut slot = state();
        if slot.phase == Phase::Downloading {
            return Ok(status_from(&slot));
        }
        slot.phase = Phase::Checking;
        slot.error.clear();
    }
    match fetch_release() {
        Ok(Some(release)) => {
            let mut slot = state();
            slot.version = release.version;
            slot.name = release.name;
            slot.url = release.url;
            slot.phase = if pending_ready(&slot) {
                Phase::Ready
            } else {
                Phase::Available
            };
            Ok(status_from(&slot))
        }
        Ok(None) => {
            let mut slot = state();
            slot.version.clear();
            slot.url.clear();
            slot.phase = Phase::Idle;
            Ok(format!("Gazer {} is up to date", current_version()))
        }
        Err(error) => {
            let mut slot = state();
            slot.error = error.clone();
            slot.phase = Phase::Failed;
            Err(error)
        }
    }
}

/// `settings.update.now` — download when available, launch when ready.
pub fn update_now() -> Result<String, String> {
    let phase = state().phase;
    match phase {
        Phase::Ready => launch_pending(),
        Phase::Available => download_pending(),
        Phase::Idle | Phase::Failed => check_now(),
        Phase::Checking | Phase::Downloading => Ok(status_line()),
    }
}

/// `settings.update.later`
pub fn update_later() -> Result<String, String> {
    let mut slot = state();
    if !slot.version.is_empty() {
        slot.snoozed = slot.version.clone();
    }
    Ok("Update later".to_string())
}

pub fn snoozed() -> bool {
    let slot = state();
    !slot.snoozed.is_empty() && slot.snoozed == slot.version
}

/// Scheduled-task probe matching Qt `AppUpdater::taskExists`.
/// Tests skip `schtasks` so Setup copy stays deterministic.
pub fn task_exists() -> bool {
    if cfg!(test) {
        return false;
    }
    {
        let slot = state();
        if slot.task_queried {
            return slot.task_found;
        }
    }
    let found = query_apply_update_task();
    let mut slot = state();
    slot.task_queried = true;
    slot.task_found = found;
    found
}

fn query_apply_update_task() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut child = match std::process::Command::new("schtasks")
            .args(["/Query", "/TN", r"Gazer\ApplyUpdate"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(_) => return false,
        };
        let started = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if started.elapsed() < std::time::Duration::from_secs(8) => {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Setup board note matching Qt `AppUpdater::setupNote`.
///
/// Call only when stamping `main_settings_setup` or `main_update`. The first
/// call probes `schtasks` on this thread and caches the result.
pub fn setup_note() -> String {
    if !task_exists() {
        "Silent updates start after this version is installed once.".to_string()
    } else {
        "Gazer checks for updates in the background.".to_string()
    }
}

/// Update prompt title matching Qt `SettingsUi::decorateUpdate`.
pub fn prompt_title() -> String {
    match phase() {
        Phase::Ready => "Restart Gazer to update".to_string(),
        Phase::Failed => "Update failed".to_string(),
        Phase::Downloading => "Downloading".to_string(),
        _ => "Update available".to_string(),
    }
}

/// Update-now chip label matching Qt `decorateUpdate`.
pub fn now_label() -> String {
    match phase() {
        Phase::Ready => "Restart Gazer".to_string(),
        Phase::Available => "Update now".to_string(),
        _ => "Close".to_string(),
    }
}

fn status_from(slot: &State) -> String {
    match slot.phase {
        Phase::Available => format!("Update {} is available", slot.version),
        Phase::Ready => format!("Update {} is ready to restart Gazer", slot.version),
        Phase::Idle => format!("Gazer {}", current_version()),
        Phase::Checking => "Checking for updates".to_string(),
        Phase::Downloading => format!("Downloading update {}", slot.version),
        Phase::Failed => slot.error.clone(),
    }
}

fn pending_ready(slot: &State) -> bool {
    !slot.pending.as_os_str().is_empty()
        && slot.pending.is_file()
        && msi_magic(&slot.pending)
        && signature_ok(&slot.pending)
}

fn fetch_release() -> Result<Option<Release>, String> {
    let body = ureq::get(RELEASES)
        .set("User-Agent", "Gazer")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|err| err.to_string())?
        .into_string()
        .map_err(|err| err.to_string())?;
    Ok(newest_msi(&body, current_version()))
}

fn download_pending() -> Result<String, String> {
    let url = state().url.clone();
    if url.is_empty() || !url.starts_with("https://") {
        return Err("The update link is not secure.".to_string());
    }
    {
        let mut slot = state();
        slot.phase = Phase::Downloading;
        slot.snoozed.clear();
    }
    let dir = std::env::temp_dir().join("GazerUpdate");
    fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let part = dir.join("pending.msi.part");
    let dest = dir.join("pending.msi");
    let _ = fs::remove_file(&part);
    let response = ureq::get(&url)
        .set("User-Agent", "Gazer")
        .call()
        .map_err(|err| err.to_string())?;
    let mut reader = response.into_reader();
    let mut file = fs::File::create(&part).map_err(|err| err.to_string())?;
    std::io::copy(&mut reader, &mut file).map_err(|err| err.to_string())?;
    drop(file);
    if !msi_magic(&part) || !signature_ok(&part) {
        let _ = fs::remove_file(&part);
        let mut slot = state();
        slot.phase = Phase::Failed;
        slot.error = "The update download could not be verified.".to_string();
        return Err(slot.error.clone());
    }
    let _ = fs::remove_file(&dest);
    fs::rename(&part, &dest).map_err(|err| err.to_string())?;
    let mut slot = state();
    slot.pending = dest;
    slot.phase = Phase::Ready;
    Ok(status_from(&slot))
}

fn launch_pending() -> Result<String, String> {
    let path = state().pending.clone();
    if path.as_os_str().is_empty() || !path.is_file() {
        return Err("The update is not ready to restart Gazer.".to_string());
    }
    if !msi_magic(&path) || !signature_ok(&path) {
        return Err("The update download could not be verified.".to_string());
    }
    launch_installer(&path)?;
    Ok("Starting the update installer".to_string())
}

pub fn msi_magic(path: &Path) -> bool {
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    bytes.len() >= 8 && bytes[..8] == MSI_MAGIC
}

/// WinVerifyTrust codes where the embedded signature still matches the file.
pub fn signature_intact(status: i32) -> bool {
    const ERROR_SUCCESS: i32 = 0;
    const TRUST_E_SUBJECT_NOT_TRUSTED: i32 = 0x800B0004u32 as i32;
    const CERT_E_UNTRUSTEDROOT: i32 = 0x800B0109u32 as i32;
    const CERT_E_UNTRUSTEDTESTROOT: i32 = 0x800B010Du32 as i32;
    status == ERROR_SUCCESS
        || status == TRUST_E_SUBJECT_NOT_TRUSTED
        || status == CERT_E_UNTRUSTEDROOT
        || status == CERT_E_UNTRUSTEDTESTROOT
}

fn signature_ok(path: &Path) -> bool {
    let _ = command_for_phase(phase(), "settings.update.now");
    let _ = snoozed();
    #[cfg(windows)]
    {
        windows_trust::verify(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        signature_intact(0)
    }
}

fn launch_installer(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_trust::launch(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Updates install on Windows".to_string())
    }
}

/// Highest Gazer MSI asset newer than `current` in a GitHub releases array.
pub fn newest_msi(releases_json: &str, current: &str) -> Option<Release> {
    let json: serde_json::Value = serde_json::from_str(releases_json).ok()?;
    let items = json.as_array()?;
    let current = parse_triplet(current)?;
    let mut best: Option<Release> = None;
    for release in items {
        if release
            .get("draft")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            continue;
        }
        let Some(assets) = release.get("assets").and_then(|v| v.as_array()) else {
            continue;
        };
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let Some(version) = msi_version(name) else {
                continue;
            };
            let Some(parsed) = parse_triplet(&version) else {
                continue;
            };
            if compare(parsed, current) <= 0 {
                continue;
            }
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let newer = best
                .as_ref()
                .and_then(|item| parse_triplet(&item.version))
                .map(|prev| compare(parsed, prev) > 0)
                .unwrap_or(true);
            let same_stable = best.as_ref().is_some_and(|item| {
                parse_triplet(&item.version) == Some(parsed)
                    && item.version.contains("-beta")
                    && !version.contains("-beta")
            });
            if !newer && !same_stable {
                continue;
            }
            best = Some(Release {
                version,
                name: name.to_string(),
                url,
            });
        }
    }
    best.filter(|item| item.url.starts_with("https://"))
}

fn msi_version(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let rest = lower.strip_prefix("gazer-")?;
    let version = rest.strip_suffix(".msi")?;
    let core = version.strip_suffix("-beta").unwrap_or(version);
    parse_triplet(core)?;
    Some(if version.ends_with("-beta") {
        format!("{core}-beta")
    } else {
        core.to_string()
    })
}

pub fn parse_triplet(text: &str) -> Option<(i32, i32, i32)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            let slice = &text[start..i];
            let mut parts = slice.split('.');
            let major = parts.next()?.parse().ok()?;
            let minor = parts.next()?.parse().ok()?;
            let patch = parts.next()?.parse().ok()?;
            if parts.next().is_none() {
                return Some((major, minor, patch));
            }
        } else {
            i += 1;
        }
    }
    None
}

fn compare(a: (i32, i32, i32), b: (i32, i32, i32)) -> i32 {
    a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)) as i32
}

/// Apply a command against an explicit phase. Used by tests and [`update_now`].
pub fn command_for_phase(phase: Phase, command: &str) -> Result<&'static str, String> {
    match command {
        "settings.update.later" => Ok("later"),
        "settings.update.check" => Ok("check"),
        "settings.update.now" => match phase {
            Phase::Ready => Ok("launch"),
            Phase::Available => Ok("download"),
            Phase::Idle | Phase::Failed => Ok("check"),
            Phase::Checking | Phase::Downloading => Ok("wait"),
        },
        other => Err(other.to_string()),
    }
}

#[cfg(windows)]
mod windows_trust {
    use super::signature_intact;
    use std::path::Path;

    pub fn verify(path: &Path) -> bool {
        let wide: Vec<u16> = path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut file = WinTrustFileInfo {
            cb_struct: std::mem::size_of::<WinTrustFileInfo>() as u32,
            file_path: wide.as_ptr(),
            file_handle: std::ptr::null_mut(),
            known_subject: std::ptr::null(),
        };
        let mut data = WinTrustData {
            cb_struct: std::mem::size_of::<WinTrustData>() as u32,
            policy_callback_data: std::ptr::null_mut(),
            sip_client_data: std::ptr::null_mut(),
            ui_choice: 2,
            revocation_checks: 0,
            union_choice: 1,
            file: &mut file,
            state_action: 1,
            state_data: std::ptr::null_mut(),
            url_reference: std::ptr::null_mut(),
            prov_flags: 0x0000_0010,
            ui_context: 0,
            signature_settings: std::ptr::null_mut(),
        };
        let mut action = Guid {
            data1: 0x00AAC56B,
            data2: 0xCD44,
            data3: 0x11d0,
            data4: [0x8C, 0xC2, 0x00, 0xC0, 0x4F, 0xC2, 0x95, 0xEE],
        };
        let status = unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data) };
        data.state_action = 2;
        unsafe {
            WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut data);
        }
        signature_intact(status)
    }

    pub fn launch(path: &Path) -> Result<(), String> {
        let native = path.to_string_lossy();
        let file = wide("msiexec");
        let params = wide(&format!("/i \"{native}\""));
        let verb = wide("runas");
        let rc = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                file.as_ptr(),
                params.as_ptr(),
                std::ptr::null(),
                1,
            )
        } as isize;
        if rc <= 32 {
            Err(format!("Could not start the update installer (code {rc})"))
        } else {
            Ok(())
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct WinTrustFileInfo {
        cb_struct: u32,
        file_path: *const u16,
        file_handle: *mut std::ffi::c_void,
        known_subject: *const Guid,
    }

    #[repr(C)]
    struct WinTrustData {
        cb_struct: u32,
        policy_callback_data: *mut std::ffi::c_void,
        sip_client_data: *mut std::ffi::c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        file: *mut WinTrustFileInfo,
        state_action: u32,
        state_data: *mut std::ffi::c_void,
        url_reference: *mut u16,
        prov_flags: u32,
        ui_context: u32,
        signature_settings: *mut std::ffi::c_void,
    }

    #[link(name = "wintrust")]
    extern "system" {
        fn WinVerifyTrust(
            hwnd: *mut std::ffi::c_void,
            action: *mut Guid,
            data: *mut WinTrustData,
        ) -> i32;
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
    use super::{
        command_for_phase, msi_magic, newest_msi, now_label, parse_triplet, prompt_title,
        setup_note, signature_intact, update_later, Phase,
    };
    use std::fs;

    #[test]
    fn signature_intact_matches_qt() {
        assert!(signature_intact(0));
        assert!(signature_intact(0x800B0004u32 as i32));
        assert!(signature_intact(0x800B0109u32 as i32));
        assert!(signature_intact(0x800B010Du32 as i32));
        assert!(!signature_intact(0x800B0100u32 as i32));
    }

    #[test]
    fn now_and_later_follow_the_phase() {
        assert_eq!(
            command_for_phase(Phase::Available, "settings.update.now").unwrap(),
            "download"
        );
        assert_eq!(
            command_for_phase(Phase::Ready, "settings.update.now").unwrap(),
            "launch"
        );
        assert_eq!(
            command_for_phase(Phase::Idle, "settings.update.later").unwrap(),
            "later"
        );
        assert_eq!(update_later().unwrap(), "Update later");
    }

    #[test]
    fn newest_msi_skips_drafts_and_older_builds() {
        let json = r#"[
          {"draft": true, "assets": [{"name": "Gazer-9.9.9.msi", "browser_download_url": "https://example/a"}]},
          {"draft": false, "assets": [
            {"name": "Gazer-0.7.16.msi", "browser_download_url": "https://example/old"},
            {"name": "Gazer-0.7.17-beta.msi", "browser_download_url": "https://example/beta"},
            {"name": "Gazer-0.7.17.msi", "browser_download_url": "https://example/stable"}
          ]}
        ]"#;
        let picked = newest_msi(json, "0.7.16").unwrap();
        assert_eq!(picked.version, "0.7.17");
        assert_eq!(picked.url, "https://example/stable");
        assert!(newest_msi(json, "0.8.0").is_none());
        assert_eq!(parse_triplet("v0.7.16-beta"), Some((0, 7, 16)));
    }

    #[test]
    fn setup_note_and_prompt_labels_match_idle_qt() {
        assert_eq!(
            setup_note(),
            "Silent updates start after this version is installed once."
        );
        assert_eq!(prompt_title(), "Update available");
        assert_eq!(now_label(), "Close");
    }

    #[test]
    fn msi_magic_rejects_short_files() {
        let path = std::env::temp_dir().join(format!("gazer-msi-{}", std::process::id()));
        fs::write(&path, b"not-msi").unwrap();
        assert!(!msi_magic(&path));
        fs::write(&path, [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0]).unwrap();
        assert!(msi_magic(&path));
        let _ = fs::remove_file(&path);
    }
}
