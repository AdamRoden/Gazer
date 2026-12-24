//! Defaults-page catalog, matching Qt `SettingsCatalog`.

use serde_json::Value;

use crate::settings_board::setting_label;

/// One View-defaults row.
#[derive(Debug, Clone, Copy)]
pub struct SettingsCatalogEntry {
    pub id: &'static str,
    pub page: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub json_keys: &'static str,
}

pub const SETTINGS_DEFAULTS_PAGES: &[&str] = &[
    "All", "Dwell", "Pointer", "Gaze", "Head", "Speak", "Language", "Theme", "Setup",
];

pub const SETTINGS_CATALOG: &[SettingsCatalogEntry] = &[
    entry("dwellSequence", "Dwell", "Standard dwell", "Dwell times for settings, navigation, mouse, and AHK. The last step repeats.", "dwellSequence"),
    entry("rapidDwellSequence", "Dwell", "Rapid dwell", "Dwell times for keys, composer typing, and modifiers. The last step repeats.", "rapidDwellSequence"),
    entry("keyGravitySize", "Dwell", "Dynamic size", "How far a likely next character can claim the edge of a key. 0 is off.", "keyGravitySize"),
    entry("keyGravityDuration", "Dwell", "Dynamic duration", "How much a likely next character shortens rapid dwell. 0 is off.", "keyGravityDuration"),
    entry("scanGraceMs", "Dwell", "Scan grace", "Time on a cell before dwell progress starts.", "scanGraceMs"),
    entry("dwellGraceMs", "Dwell", "Blink grace", "How long gaze can leave a cell before dwell resets.", "dwellGraceMs"),
    entry("progressRadial", "Dwell", "Radial progress", "Draw the dwell ring on buttons.", "progressRadial"),
    entry("progressPie", "Dwell", "Pie progress", "Draw the dwell pie on buttons.", "progressPie"),
    entry("progressFill", "Dwell", "Fill progress", "Fill buttons as dwell advances.", "progressFill"),
    entry("customTiming", "Dwell", "Custom timing", "The saved Custom package: both dwell sequences, blink grace, pointer dwell, and zoom dwell.", "dwellSequenceCustom,rapidDwellSequenceCustom,customDwellGraceMs,customMouseMoveDwellMs,customMagPickDwellMs"),
    entry("mouseMoveDwellMs", "Pointer", "Pointer dwell", "Dwell time for mouse move and the click loop.", "mouseMoveDwellMs"),
    entry("mouseMoveSelectTimeoutMs", "Pointer", "Pick timeout", "Cancel an armed move when no target is chosen in this time. 0 stays armed.", "mouseMoveSelectTimeoutMs"),
    entry("mousePickStyle", "Pointer", "Move marker", "Cursor, dot, and crosshair drawn for a move-to pick.", "mousePickStyle"),
    entry("mouseProgressRadial", "Pointer", "Mouse radial", "Draw the dwell ring on the pointer.", "mouseProgressRadial"),
    entry("mouseProgressPie", "Pointer", "Mouse pie", "Draw the dwell pie on the pointer.", "mouseProgressPie"),
    entry("mouseProgressFill", "Pointer", "Mouse fill", "Fill the pointer as dwell advances.", "mouseProgressFill"),
    entry("pickZoom", "Pointer", "Zoom amount", "Magnification of the static pick window.", "pickZoom"),
    entry("pickWindowPx", "Pointer", "Zoom size", "Size of the static pick window.", "pickWindowPx"),
    entry("pickWindowRound", "Pointer", "Round zoom window", "Use a circle for the static pick window.", "pickWindowShape"),
    entry("mouseMoveMagPick", "Pointer", "Magnify pick", "A second dwell on a magnified view refines the click.", "mouseMoveMagPick"),
    entry("mouseMoveMagPickCenterOnDwell", "Pointer", "Zoom at gaze", "Place the pick window on the first dwell point.", "mouseMoveMagPickCenterOnDwell"),
    entry("mouseMoveMagPickFullScreen", "Pointer", "Full-screen zoom", "Grow the pick window to the short side of the monitor.", "mouseMoveMagPickFullScreen"),
    entry("magFollowProfile", "Gaze", "Gaze follow", "How the indicator, gaze mouse, and live lens follow the eyes.", "magFollow"),
    entry("magZoom", "Gaze", "Lens zoom", "Magnification of the live lens.", "magZoom"),
    entry("magLensSize", "Gaze", "Lens size", "Size of the live lens.", "magLensSize"),
    entry("lookToScroll", "Gaze", "Look to scroll", "Gaze disk that scrolls. Hub, deadzone, speed, and axis.", "lookToMaps.scroll"),
    entry("lookToMouse", "Gaze", "Look to mouse", "Gaze disk that moves the pointer.", "lookToMaps.mouse"),
    entry("lookToLeftStick", "Gaze", "Look to left stick", "Gaze disk that drives the left gamepad stick.", "lookToMaps.leftStick"),
    entry("lookToRightStick", "Gaze", "Look to right stick", "Gaze disk that drives the right gamepad stick.", "lookToMaps.rightStick"),
    entry("comboInnerRadiusPx", "Gaze", "Combo inner radius", "Hole in the middle of ComboMouse.", "comboInnerRadiusPx"),
    entry("comboSharedRadiusPx", "Gaze", "Combo shared radius", "Where the drift ring meets the command pie.", "comboSharedRadiusPx"),
    entry("comboOuterRadiusPx", "Gaze", "Combo outer radius", "Outer edge of the ComboMouse command pie.", "comboOuterRadiusPx"),
    entry("comboInnerColor", "Gaze", "Combo drift color", "Fill of the ComboMouse drift ring.", "comboInnerColor"),
    entry("comboOuterColor", "Gaze", "Combo command color", "Fill of the ComboMouse command slices.", "comboOuterColor"),
    entry("headPoseEnabled", "Head", "Head pose", "Turn head-pose maps on.", "headPoseEnabled"),
    entry("headPoseMaps", "Head", "Head pose maps", "Axis maps from head pose to mouse, sticks, or commands.", "headPoseMaps"),
    entry("headPoseOrigin", "Head", "Head pose origin", "The neutral pose. Reset clears the saved origin.", "headPoseOrigin,headPoseOriginSet"),
    entry("speechModel", "Speak", "Speech model", "SAPI or an ElevenLabs model.", "speechModel"),
    entry("elevenVoiceId", "Speak", "ElevenLabs voice", "Voice id used when the model is ElevenLabs.", "elevenVoiceId"),
    entry("sapiVoiceToken", "Speak", "Windows voice", "SAPI voice. Empty uses the Windows default.", "sapiVoiceToken"),
    entry("speechSpeed", "Speak", "Speech speed", "Speaking rate.", "speechSpeed"),
    entry("speechPitch", "Speak", "Speech pitch", "Speaking pitch.", "speechPitch"),
    entry("speechVolume", "Speak", "Speech boost", "Playback gain for composer clips.", "speechVolume"),
    entry("speechOutput", "Speak", "Speech output", "Playback device. Empty follows the Windows default.", "speechOutputId,speechOutputName"),
    entry("composePredictions", "Speak", "Word suggestions", "Show next-word chips on the Speak page.", "composePredictions"),
    entry("harperEnabled", "Language", "Grammar checker", "Underline completed words on Speak.", "harperEnabled"),
    entry("harperDialect", "Language", "English dialect", "American, British, Canadian, Australian, or Indian.", "harperDialect"),
    entry("harperSpelling", "Language", "Spelling", "Harper spelling and typo checks.", "harperSpelling"),
    entry("harperGrammar", "Language", "Grammar", "Harper grammar, agreement, and usage checks.", "harperGrammar"),
    entry("harperCapitalization", "Language", "Capitalization", "Harper capitalization checks.", "harperCapitalization"),
    entry("harperPunctuation", "Language", "Punctuation", "Harper punctuation checks.", "harperPunctuation"),
    entry("harperStyle", "Language", "Style", "Harper style suggestions. Off until you turn them on.", "harperStyle"),
    entry("harperReplacements", "Language", "Abbreviations", "Short forms that expand when you type a space or . ? !.", "harperReplacements"),
    entry("harperDictionary", "Language", "Ignored spellings", "Words Harper should treat as spelled correctly.", "harperDictionary"),
    entry("speechLangFilter", "Speak", "Voice language", "Limit the voice list to this language. Empty shows every language.", "speechLangFilter"),
    entry("elevenFavoriteVoiceIds", "Speak", "Favorite voices", "ElevenLabs voices pinned in the voice list.", "elevenFavoriteVoiceIds"),
    entry("savedSpeechTags", "Speak", "Speech tags", "Saved Speak tags and their colors.", "savedSpeechTags"),
    entry("speechStyle", "Speak", "Speech style", "Standing ElevenLabs style. Empty means none.", "speechStyle"),
    entry("voiceStyles", "Speak", "Voice styles", "Custom style names and favorites. Reset restores the built-in catalog.", "voiceStyles"),
    entry("railFavorites", "Speak", "Favorites rail", "Actions, styles, and tags pinned on the Speak rail.", "railFavorites"),
    entry("savedSpeechVoices", "Speak", "Saved voice presets", "Older voice presets kept so existing files still load.", "savedSpeechVoices"),
    entry("themeAppearance", "Theme", "Appearance", "Light or dark background, with or without a tint.", "themeAppearance"),
    entry("themeSaturation", "Theme", "Saturation", "How strong the background tint is.", "themeSaturation"),
    entry("themeTintFamily", "Theme", "Tint", "Hue washed onto the background shades.", "themeTintFamily"),
    entry("themeBrightness", "Theme", "Brightness", "How light or dark the background shades are.", "themeBrightness"),
    entry("customPrimaryColor", "Theme", "Accent", "Highlighted foreground.", "customPrimaryColor"),
    entry("customSecondaryColor", "Theme", "Progress color", "Dwell progress color.", "customSecondaryColor"),
    entry("customTextColor", "Theme", "Text color", "Custom text color.", "customTextColor"),
    entry("customDangerColor", "Theme", "Danger color", "Custom danger color.", "customDangerColor"),
    entry("customSourceColor", "Theme", "Source color", "Kept for older files. Accent and progress use their own colors.", "customSourceColor"),
    entry("progressColor", "Theme", "Progress ring", "Color of the dwell ring.", "progressColor"),
    entry("progressFillColor", "Theme", "Progress fill", "Color of the dwell fill.", "progressFillColor"),
    entry("hoverColor", "Theme", "Hover color", "Outline color when custom hover is on.", "hoverColor"),
    entry("hoverBorderWeight", "Theme", "Hover weight", "Thickness of the hover outline.", "hoverBorderWeight"),
    entry("hoverCustom", "Theme", "Custom hover", "Use the hover color instead of the progress color.", "hoverCustom"),
    entry("flashCustom", "Theme", "Custom flash", "Flash a chosen color instead of the item foreground.", "flashCustom"),
    entry("flashForegroundOpacity", "Theme", "Flash opacity", "Opacity of the foreground flash when custom flash is off.", "flashForegroundOpacity"),
    entry("flashColor", "Theme", "Flash color", "Color used when custom flash is on.", "flashColor"),
    entry("flashMs", "Theme", "Flash time", "How long the completion flash stays.", "flashMs"),
    entry("trackerPref", "Setup", "Tracker", "Auto Tobii or mouse only. Applies the next time Gazer starts.", "trackerPref"),
    entry("screenCapture", "Setup", "Screen capture", "What a screenshot includes: everything, boards, or neither.", "screenCapture"),
    entry("showSplash", "Setup", "Startup splash", "Play the dock tour when Gazer starts.", "showSplash"),
    entry("layoutAutoClose", "Setup", "Auto-close boards", "Close idle boards that opted in.", "layoutAutoClose"),
    entry("layoutAutoCloseIdleMs", "Setup", "Auto-close idle", "How long a board sits idle before it starts to close.", "layoutAutoCloseIdleMs"),
    entry("layoutAutoCloseFadeMs", "Setup", "Auto-close fade", "How long the closing fade lasts.", "layoutAutoCloseFadeMs"),
    entry("autoCollapseMain", "Setup", "Collapse the dock", "Collapse the main dock after a board opens.", "autoCollapseMain"),
    entry("startDocked", "Setup", "Start docked", "Start with the dock collapsed.", "startDocked"),
];

const fn entry(
    id: &'static str,
    page: &'static str,
    title: &'static str,
    description: &'static str,
    json_keys: &'static str,
) -> SettingsCatalogEntry {
    SettingsCatalogEntry {
        id,
        page,
        title,
        description,
        json_keys,
    }
}

#[must_use]
pub fn find_catalog_entry(id: &str) -> Option<&'static SettingsCatalogEntry> {
    SETTINGS_CATALOG.iter().find(|entry| entry.id == id)
}

#[must_use]
pub fn catalog_json_keys(entry: &SettingsCatalogEntry) -> Vec<&'static str> {
    entry
        .json_keys
        .split(',')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .collect()
}

#[must_use]
pub fn catalog_entry_visible(entry: &SettingsCatalogEntry, filter: &str, query: &str) -> bool {
    if filter != "All" && filter != entry.page {
        return false;
    }
    let needle = query.trim();
    if needle.is_empty() {
        return true;
    }
    let needle = needle.to_ascii_lowercase();
    [entry.title, entry.description, entry.id, entry.page]
        .iter()
        .any(|text| text.to_ascii_lowercase().contains(&needle))
}

#[must_use]
pub fn catalog_value_text(doc: &Value, id: &str) -> String {
    match id {
        "dwellSequence" => setting_label(doc, "dwellMs"),
        "rapidDwellSequence" => setting_label(doc, "rapidDwellMs"),
        "headPoseMaps" => {
            let n = doc
                .get("headPoseMaps")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            if n == 1 {
                "1 map".to_string()
            } else {
                format!("{n} maps")
            }
        }
        "headPoseOrigin" => {
            if doc.get("headPoseOriginSet").and_then(Value::as_bool) == Some(true) {
                "Set".to_string()
            } else {
                "Not set".to_string()
            }
        }
        "speechOutput" => doc
            .get("speechOutputName")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .unwrap_or("System default")
            .to_string(),
        "harperDictionary" => count_text(doc, "harperDictionary", "word", "words"),
        "harperReplacements" => count_text(doc, "harperReplacements", "rule", "rules"),
        "lookToScroll" | "lookToMouse" | "lookToLeftStick" | "lookToRightStick" => {
            look_to_text(doc, id)
        }
        "pickWindowRound" => {
            if doc.get("pickWindowShape").and_then(Value::as_str) == Some("square") {
                "OFF".to_string()
            } else {
                "ON".to_string()
            }
        }
        other => setting_label(doc, other),
    }
}

#[must_use]
pub fn catalog_factory_text(id: &str) -> String {
    catalog_value_text(&Value::Object(serde_json::Map::new()), id)
}

fn count_text(doc: &Value, key: &str, singular: &str, plural: &str) -> String {
    let n = doc
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    if n == 1 {
        format!("1 {singular}")
    } else {
        format!("{n} {plural}")
    }
}

fn look_to_text(doc: &Value, id: &str) -> String {
    let dest = match id {
        "lookToMouse" => "mouse",
        "lookToLeftStick" => "leftStick",
        "lookToRightStick" => "rightStick",
        _ => "scroll",
    };
    let hub = doc
        .get("lookToMaps")
        .and_then(|maps| maps.get(dest))
        .and_then(|map| map.get("hubPx"))
        .and_then(Value::as_i64)
        .unwrap_or(40);
    format!("hub {hub}")
}
