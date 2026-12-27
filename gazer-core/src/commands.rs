//! Builtin command names the shipped boards send.
//!
//! Qt `CommandRegistry` runs a builtin first, then the mapping profile.
//! This catalog is the recognition half: every `command="..."` on
//! `resources/layouts/*.xml` must match, plus the prefixes live editors emit.

/// Exact names that are not covered by a prefix.
const EXACT: &[&str] = &[
    "arrowDown",
    "arrowLeft",
    "arrowRight",
    "arrowUp",
    "backspace",
    "clearPhrase",
    "compose.backspace",
    "compose.clear",
    "compose.deleteWord",
    "compose.open",
    "compose.speak",
    "compose.toggleBoardActions",
    "cycleMouseMoveAmount",
    "cycleMouseScrollAmount",
    "delete",
    "end",
    "enter",
    "escape",
    "headPose.addMap",
    "headPose.enabled.toggle",
    "headPose.recenter",
    "home",
    "leftAlt",
    "leftCtrl",
    "leftDragFrom",
    "leftDragTo",
    "leftShift",
    "leftWin",
    "lookToLeftStick",
    "lookToMouse",
    "lookToRightStick",
    "lookToScroll",
    "mouseLeftClick",
    "mouseLeftClickAtGaze",
    "mouseLeftDownUp",
    "mouseLeftDrag",
    "mouseMiddleClick",
    "mouseMiddleClickAtGaze",
    "mouseMiddleDownUp",
    "mouseMoveDown",
    "mouseMoveLeft",
    "mouseMoveRight",
    "mouseMoveToBottom",
    "mouseMoveToGaze",
    "mouseMoveToGazeClickLoop",
    "mouseMoveToLeft",
    "mouseMoveToRight",
    "mouseMoveToTop",
    "mouseMoveUp",
    "mouseRightClick",
    "mouseRightClickAtGaze",
    "mouseRightDownUp",
    "mouseScrollDown",
    "mouseScrollLeft",
    "mouseScrollRight",
    "mouseScrollUp",
    "openLogFolder",
    "openPageEditor",
    "openPreview",
    "pageDown",
    "pageUp",
    "quitApp",
    "releaseModifiers",
    "rescue.reset",
    "resumeDwell",
    "rightAlt",
    "rightCtrl",
    "rightShift",
    "rightWin",
    "space",
    "speakPhrase",
    "stopAllActionLoops",
    "suspendDwell",
    "tab",
    "theme.dark",
    "theme.darkTinted",
    "theme.light",
    "theme.lightTinted",
    "toggleComboMouse",
    "toggleDwell",
    "toggleDwellSuspend",
    "toggleGazeMouseFollow",
    "toggleGazeReticle",
    "toggleLookToScroll",
    "toggleMagnifier",
    "toggleMouseMoveMagPick",
    "toggleMouseMoveMagPickCenter",
    "toggleMouseMoveMagPickFullScreen",
    "volume.dec",
    "volume.inc",
    "volume.mute",
    "volume.set",
];

/// Longest-prefix match after exact names. Each prefix ends with `.`.
const PREFIXES: &[&str] = &[
    "compose.",
    "gamepad.",
    "headPose.",
    "history.",
    "lookTo.",
    "settings.",
    "soundboard.",
    "speech.",
    "theme.",
    "volume.",
];

/// Mapping-profile names from `resources/mappings/default.json`.
const MAPPING: &[&str] = &[
    "arrowDown",
    "arrowLeft",
    "arrowRight",
    "arrowUp",
    "backspace",
    "clearPhrase",
    "delete",
    "end",
    "enter",
    "escape",
    "gamepad.a",
    "gamepad.analog.center",
    "gamepad.b",
    "gamepad.back",
    "gamepad.dpad.down",
    "gamepad.dpad.left",
    "gamepad.dpad.right",
    "gamepad.dpad.up",
    "gamepad.guide",
    "gamepad.l3",
    "gamepad.lb",
    "gamepad.ls.e",
    "gamepad.ls.n",
    "gamepad.ls.ne",
    "gamepad.ls.nw",
    "gamepad.ls.s",
    "gamepad.ls.se",
    "gamepad.ls.sw",
    "gamepad.ls.w",
    "gamepad.lt",
    "gamepad.r3",
    "gamepad.rb",
    "gamepad.rs.e",
    "gamepad.rs.n",
    "gamepad.rs.ne",
    "gamepad.rs.nw",
    "gamepad.rs.s",
    "gamepad.rs.se",
    "gamepad.rs.sw",
    "gamepad.rs.w",
    "gamepad.rt",
    "gamepad.start",
    "gamepad.x",
    "gamepad.y",
    "home",
    "pageDown",
    "pageUp",
    "space",
    "speakPhrase",
    "tab",
];

/// Command dest catalog: exact and mapping names, minus settings/editor prefixes.
#[must_use]
pub fn head_pose_command_catalog() -> Vec<&'static str> {
    const SKIP: &[&str] = &[
        "settings.",
        "headPose.",
        "theme.",
        "compose.",
        "speech.",
        "soundboard.",
        "history.",
        "gazer.",
        "lts.",
        "lookTo.",
    ];
    let mut names: Vec<&'static str> = EXACT
        .iter()
        .copied()
        .chain(MAPPING.iter().copied())
        .filter(|name| !SKIP.iter().any(|prefix| name.starts_with(prefix)))
        .collect();
    names.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
    names.dedup();
    names
}

/// True when the registry or the mapping profile knows `name`.
#[must_use]
pub fn recognizes(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    EXACT.binary_search(&name).is_ok()
        || MAPPING.binary_search(&name).is_ok()
        || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// True when `name` is a builtin, so mapping inject must not swallow it.
///
/// Mapping-only names (`backspace`, `gamepad.a`) stay with the profile.
#[must_use]
pub fn is_builtin(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || MAPPING.binary_search(&name).is_ok() {
        return false;
    }
    EXACT.binary_search(&name).is_ok() || PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// Every `command="..."` value in one XML document, in document order.
#[must_use]
pub fn commands_in_xml(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find("command=\"") {
        rest = &rest[at + 9..];
        if let Some(end) = rest.find('"') {
            let name = rest[..end].trim();
            if !name.is_empty() {
                out.push(name.to_string());
            }
            rest = &rest[end + 1..];
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn layouts_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/layouts")
    }

    #[test]
    fn exact_and_mapping_tables_stay_sorted() {
        let mut exact = EXACT.to_vec();
        exact.sort_unstable();
        assert_eq!(exact, EXACT);
        let mut mapping = MAPPING.to_vec();
        mapping.sort_unstable();
        assert_eq!(mapping, MAPPING);
    }

    #[test]
    fn shipped_layout_commands_are_recognized() {
        let dir = layouts_dir();
        let mut missing = Vec::new();
        let mut seen = 0usize;
        for entry in fs::read_dir(&dir).expect("layouts") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("xml") {
                continue;
            }
            let xml = fs::read_to_string(&path).expect("xml");
            for name in commands_in_xml(&xml) {
                seen += 1;
                if !recognizes(&name) {
                    missing.push(format!("{}: {name}", path.display()));
                }
            }
        }
        assert!(
            seen > 200,
            "expected shipped command attributes, got {seen}"
        );
        assert!(
            missing.is_empty(),
            "unknown commands:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn unknown_names_are_rejected() {
        assert!(!recognizes(""));
        assert!(!recognizes("not.a.real.command"));
        assert!(recognizes("settings.nudge.scanGraceMs.inc"));
        assert!(recognizes("theme.brightness.2"));
        assert!(recognizes("compose.acceptPrediction.0"));
        assert!(is_builtin("theme.light"));
        assert!(!is_builtin("backspace"));
        assert!(recognizes("backspace"));
        for name in [
            "compose.browserPrev",
            "compose.browserUp",
            "compose.browserSave",
            "compose.fileYes",
            "compose.fileNo",
            "compose.importMerge",
            "compose.importReplace",
            "compose.openFiles",
            "compose.stop",
            "settings.import",
            "settings.export",
            "settings.speech.linkKey",
            "settings.speech.linkCancel",
        ] {
            assert!(recognizes(name), "{name}");
            assert!(is_builtin(name), "{name}");
        }
    }

    #[test]
    fn mouse_pad_and_preview_commands_are_registered() {
        for name in [
            "mouseLeftClick",
            "mouseRightClick",
            "mouseMiddleClick",
            "mouseLeftDownUp",
            "mouseRightDownUp",
            "mouseMiddleDownUp",
            "mouseMoveUp",
            "mouseMoveDown",
            "mouseMoveLeft",
            "mouseMoveRight",
            "mouseMoveToTop",
            "mouseMoveToBottom",
            "mouseMoveToLeft",
            "mouseMoveToRight",
            "leftDragFrom",
            "leftDragTo",
            "openPreview",
        ] {
            assert!(recognizes(name), "{name}");
            assert!(is_builtin(name), "{name}");
        }
    }
}
