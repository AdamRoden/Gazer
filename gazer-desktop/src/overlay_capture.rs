/// What a screenshot of the desktop includes. Matches Qt `ScreenCaptureMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureMode {
    All,
    Pages,
    None,
}

impl CaptureMode {
    pub fn from_setting(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "none" | "2" => Self::None,
            "pages" | "1" => Self::Pages,
            _ => Self::All,
        }
    }

    /// The page host is excluded only when capture is `none`.
    pub fn exclude_host(self) -> bool {
        matches!(self, Self::None)
    }

    /// Assist overlay HWNDs are omitted in Pages and None, matching Qt
    /// `excludeFromScreenCapture(mode, overlay=true)`.
    pub fn exclude_overlay(self) -> bool {
        matches!(self, Self::Pages | Self::None)
    }
}

static CAPTURE_MODE: std::sync::Mutex<CaptureMode> = std::sync::Mutex::new(CaptureMode::All);
static INPUT_FOCUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Let the host accept keyboard focus, matching Qt `setInputFocusEnabled`.
pub fn set_input_focus(on: bool) {
    let previous = INPUT_FOCUS.swap(on, std::sync::atomic::Ordering::SeqCst);
    if previous == on {
        return;
    }
    apply_input_focus_chrome();
}

/// True while the host is allowed to activate for text input.
#[must_use]
pub fn input_focus_enabled() -> bool {
    INPUT_FOCUS.load(std::sync::atomic::Ordering::SeqCst)
}

fn apply_input_focus_chrome() {
    let _ = input_focus_enabled();
    #[cfg(windows)]
    {
        let hwnd = super::find_hwnd();
        if hwnd.is_null() {
            return;
        }
        super::apply_chrome(hwnd);
    }
}

/// Remember the live capture setting so grab helpers can read it.
pub fn set_live_capture(mode: CaptureMode) {
    if let Ok(mut slot) = CAPTURE_MODE.lock() {
        *slot = mode;
    }
}

/// Capture setting last applied to the host.
#[must_use]
pub fn live_capture() -> CaptureMode {
    CAPTURE_MODE
        .lock()
        .map(|slot| *slot)
        .unwrap_or(CaptureMode::All)
}

/// Force `WDA_EXCLUDEFROMCAPTURE` on the assist overlay HWND for one grab, then
/// restore the standing overlay policy. Matches Qt `MagnifierOverlay::refreshCapture`.
pub struct CaptureExclusionGuard {
    hwnd: usize,
    restore: u32,
    applied: bool,
}

impl CaptureExclusionGuard {
    #[must_use]
    pub fn begin() -> Self {
        Self::begin_for(live_capture())
    }

    #[must_use]
    pub fn begin_for(mode: CaptureMode) -> Self {
        #[cfg(windows)]
        {
            let hwnd = super::tool_hwnd();
            if hwnd.is_null() {
                return Self {
                    hwnd: 0,
                    restore: 0,
                    applied: false,
                };
            }
            let restore = if mode.exclude_overlay() {
                super::WDA_EXCLUDEFROMCAPTURE
            } else {
                super::WDA_NONE
            };
            super::apply_affinity(hwnd, super::WDA_EXCLUDEFROMCAPTURE);
            return Self {
                hwnd: hwnd as usize,
                restore,
                applied: true,
            };
        }
        #[cfg(not(windows))]
        {
            let _ = mode;
            Self {
                hwnd: 0,
                restore: 0,
                applied: false,
            }
        }
    }

    /// True when this guard changed overlay affinity.
    #[cfg(test)]
    #[must_use]
    pub fn applied(&self) -> bool {
        self.applied
    }
}

impl Drop for CaptureExclusionGuard {
    fn drop(&mut self) {
        if !self.applied {
            return;
        }
        #[cfg(windows)]
        {
            let hwnd = self.hwnd as *mut std::ffi::c_void;
            if super::hwnd_alive(self.hwnd) {
                super::apply_affinity(hwnd, self.restore);
            }
        }
        self.applied = false;
    }
}

/// Run `body` with the assist overlay HWND omitted from the shot.
pub fn with_capture_excluded<T>(body: impl FnOnce() -> T) -> T {
    let _guard = CaptureExclusionGuard::begin();
    body()
}
