//! Live assist flags and the settings keys the boards edit.
//!
//! A change splices that key into the existing file. Other lines stay as they were.
//! A missing file is created on the first write.

use gazer_core::settings_catalog::{catalog_entry_visible, SETTINGS_CATALOG};
use gazer_core::{
    apply_array_command, apply_board_command, apply_desktop_settings, array_page, harper_keys_page,
    hex_page, lookto_map_page, lookto_pie_page, numpad_page, parse_hex_draft,
    persist_settings_json, set_color, set_numeric, setting_label, setting_prop, slider_ratio,
    speech_key_page, speech_link_page, swatch_color, write_settings_file, BoardSideEffect,
    DesktopSettings, PlaybackDevice, SettingsLive, LIVE_ARRAY, LIVE_COLOR, LIVE_HARPER_KEYS,
    LIVE_HEX, LIVE_LOOKTO_MAP, LIVE_LOOKTO_PIE, LIVE_NUMPAD, LIVE_SPEECH_KEY, LIVE_SPEECH_LINK,
};
use serde_json::{json, Value};

use crate::settings;

struct Assist {
    look_to_scroll: bool,
    look_to_mouse: bool,
    look_to_left: bool,
    look_to_right: bool,
    magnifier: bool,
    mag_pick: bool,
    reticle: bool,
    combo_mouse: bool,
    gaze_follow: bool,
    dwell_suspend: bool,
    click_loop: bool,
}

/// Live flags the boards bind that are not stored in settings.json.
#[derive(Clone, Debug, Default)]
pub struct LiveBind {
    pub look_scroll_suspended: bool,
    pub combo_drag: bool,
    pub left_drag: bool,
    pub mouse_move_to_gaze: bool,
    pub mouse_left_click: bool,
    pub mouse_right_click: bool,
    pub mouse_middle_click: bool,
    pub color_pick_at_gaze: bool,
    pub color_eyedropper: bool,
    pub compose_open: bool,
    pub compose_speaking: bool,
    pub compose_busy: bool,
    pub loop_keys: Vec<String>,
}

struct Frame {
    shift: bool,
    shift_locked: bool,
    ctrl: bool,
    ctrl_locked: bool,
    alt: bool,
    alt_locked: bool,
    win: bool,
    win_locked: bool,
    left: bool,
    middle: bool,
    right: bool,
    any_mod: bool,
}

#[derive(PartialEq)]
struct Pack {
    sequence: &'static [i32],
    rapid: &'static [i32],
    mouse: i32,
    mag: i32,
    blink: i32,
}

const SLOW: Pack = Pack {
    sequence: &[1200, 1000, 800, 600, 400],
    rapid: &[800, 700, 600, 500, 400, 200],
    mouse: 1200,
    mag: 800,
    blink: 250,
};
const NORMAL: Pack = Pack {
    sequence: &[800, 700, 600, 500, 400, 200],
    rapid: &[400, 600, 400, 300, 200, 100],
    mouse: 800,
    mag: 600,
    blink: 200,
};
const FAST: Pack = Pack {
    sequence: &[400, 600, 400, 250, 150, 50],
    rapid: &[100, 600, 400, 250, 150, 50],
    mouse: 400,
    mag: 300,
    blink: 150,
};

#[derive(Clone)]
enum LiveEditor {
    Numpad {
        key: String,
        buffer: String,
        sequence: bool,
    },
    Color {
        key: String,
        buffer: String,
    },
    Hex {
        buffer: String,
    },
    Array {
        key: String,
        steps: Vec<i32>,
    },
    SpeechKey {
        buffer: String,
    },
    SpeechLink {
        status: String,
    },
    Harper {
        kind: String,
        draft: String,
        shift: bool,
    },
    LookTo {
        dest: String,
    },
    LookToPie,
    DefaultsChoice,
}

/// Live editor page ids the board opens and closes.
pub const LIVE_EDITOR_IDS: &[&str] = &[
    LIVE_NUMPAD,
    LIVE_COLOR,
    LIVE_HEX,
    LIVE_ARRAY,
    LIVE_SPEECH_KEY,
    LIVE_SPEECH_LINK,
    LIVE_HARPER_KEYS,
    LIVE_LOOKTO_MAP,
    LIVE_LOOKTO_PIE,
    "settings_numpad",
    "settings_color",
    gazer_core::LIVE_VOICES,
    gazer_core::LIVE_STYLES,
    gazer_core::LIVE_TAGS,
    gazer_core::LIVE_HISTORY,
    gazer_core::LIVE_ITEM_EDIT,
    gazer_core::LIVE_FILES,
    crate::settings_defaults::LIVE_DEFAULTS_CHOICE,
];

pub struct Session {
    assist: Assist,
    frame: Frame,
    live: LiveBind,
    doc: Value,
    raw: String,
    desktop: DesktopSettings,
    expanded: bool,
    editors: Vec<LiveEditor>,
    pending_recenter: bool,
    pending_editor: bool,
    pending_scroll: Option<i32>,
    pending_page: Option<String>,
    pending_splash: bool,
    compose: crate::compose::ComposeState,
    board_actions: bool,
    history_open: bool,
    predictions: Vec<String>,
    undo: Vec<(String, i32)>,
    redo: Vec<(String, i32)>,
    editor_dirty: bool,
    defaults_query: String,
    defaults_choice_id: String,
    defaults_draft_kind: crate::settings_defaults::DefaultsDraftKind,
    defaults_draft_on: bool,
    defaults_draft_token: String,
    defaults_draft_mask: i32,
    theme_assign_primary: bool,
    head_point_index: usize,
    look_to_preview: bool,
    curve_scrub: bool,
    head_pose_seen: bool,
    clipboard: String,
    api_key: String,
    link_open: bool,
    link_click: bool,
    pending_close: Option<String>,
    devices: Vec<PlaybackDevice>,
    vigem_caption: String,
    volume: crate::volume::SystemVolume,
}

impl Session {
    pub fn load() -> Self {
        let raw = settings::settings_file()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let doc =
            serde_json::from_str(&raw).unwrap_or_else(|_| Value::Object(serde_json::Map::new()));
        let desktop = apply_desktop_settings(&DesktopSettings::default(), &raw);
        let mut session = Self {
            assist: Assist {
                look_to_scroll: false,
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            live: LiveBind::default(),
            doc,
            raw,
            desktop,
            expanded: false,
            editors: Vec::new(),
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            pending_page: None,
            pending_splash: false,
            compose: crate::compose::ComposeState::default(),
            board_actions: false,
            history_open: false,
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
            defaults_query: String::new(),
            defaults_choice_id: String::new(),
            defaults_draft_kind: crate::settings_defaults::DefaultsDraftKind::None,
            defaults_draft_on: false,
            defaults_draft_token: String::new(),
            defaults_draft_mask: 0,
            theme_assign_primary: true,
            head_point_index: 0,
            look_to_preview: false,
            curve_scrub: false,
            head_pose_seen: false,
            clipboard: String::new(),
            api_key: crate::tts::load_api_key(),
            devices: crate::audio_out::playback_devices(),
            vigem_caption: crate::vigem::describe_install(),
            link_open: false,
            link_click: false,
            pending_close: None,
            volume: crate::volume::SystemVolume::open(),
        };
        session.compose = crate::compose::ComposeState::load();
        session.configure_speech();
        let _ = session
            .volume
            .set_device_key(&session.desktop.speech_output_id);
        session
    }

    #[cfg(test)]
    pub fn blank() -> Self {
        Self {
            assist: Assist {
                look_to_scroll: false,
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            live: LiveBind::default(),
            doc: Value::Object(serde_json::Map::new()),
            raw: String::new(),
            desktop: DesktopSettings::default(),
            expanded: false,
            editors: Vec::new(),
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            pending_page: None,
            pending_splash: false,
            compose: crate::compose::ComposeState::default(),
            board_actions: false,
            history_open: false,
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
            defaults_query: String::new(),
            defaults_choice_id: String::new(),
            defaults_draft_kind: crate::settings_defaults::DefaultsDraftKind::None,
            defaults_draft_on: false,
            defaults_draft_token: String::new(),
            defaults_draft_mask: 0,
            theme_assign_primary: true,
            head_point_index: 0,
            look_to_preview: false,
            curve_scrub: false,
            head_pose_seen: false,
            clipboard: String::new(),
            api_key: String::new(),
            devices: crate::audio_out::playback_devices(),
            vigem_caption: crate::vigem::describe_install(),
            link_open: false,
            link_click: false,
            pending_close: None,
            volume: crate::volume::SystemVolume::mock(),
        }
    }

    pub fn set_expanded(&mut self, expanded: bool) {
        self.expanded = expanded;
    }

    pub fn apply_desktop(&mut self, desktop: &DesktopSettings) {
        self.desktop = desktop.clone().clamped();
        let _ = self.volume.set_device_key(&self.desktop.speech_output_id);
    }

    /// Speak-output master volume, 0–100. Mute reads as 0.
    #[must_use]
    pub fn volume_percent(&self) -> i32 {
        self.volume.percent()
    }

    /// True when the Speak output endpoint is muted.
    #[must_use]
    pub fn volume_muted(&self) -> bool {
        self.volume.muted()
    }

    pub fn volume_mut(&mut self) -> &mut crate::volume::SystemVolume {
        &mut self.volume
    }

    /// Run a `volume.*` command against the Speak output endpoint.
    pub fn apply_volume_command(&mut self, name: &str) -> Option<String> {
        crate::volume::apply_command(&mut self.volume, name)
    }

    pub fn desktop(&self) -> &DesktopSettings {
        &self.desktop
    }

    pub fn settings_doc(&self) -> &Value {
        &self.doc
    }

    pub fn locked(&self, bind: &str) -> bool {
        let key = bind.trim();
        if key.is_empty() {
            return false;
        }
        let lock_key =
            if key.starts_with("mod.") && !key.ends_with(".locked") && !key.ends_with(".down") {
                format!("{key}.locked")
            } else {
                key.to_string()
            };
        lock_key.ends_with(".locked") && self.prop(&lock_key)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_frame(
        &mut self,
        shift: bool,
        shift_locked: bool,
        ctrl: bool,
        ctrl_locked: bool,
        alt: bool,
        alt_locked: bool,
        win: bool,
        win_locked: bool,
        left: bool,
        middle: bool,
        right: bool,
    ) {
        self.frame = Frame {
            shift,
            shift_locked,
            ctrl,
            ctrl_locked,
            alt,
            alt_locked,
            win,
            win_locked,
            left,
            middle,
            right,
            any_mod: shift || ctrl || alt || win,
        };
    }

    pub fn set_live(&mut self, live: LiveBind) {
        self.live = live;
    }

    pub fn prop(&self, key: &str) -> bool {
        if let Some(rest) = key.strip_prefix('!') {
            return !self.prop(rest.trim());
        }
        match key {
            "hover_custom" | "settings.hover.custom.toggle" => self.bool("hoverCustom"),
            "flash_custom" | "settings.flash.custom.toggle" => self.bool("flashCustom"),
            "settings.dwell.slow" => self.preset() == Some(&SLOW),
            "settings.dwell.normal" => self.preset() == Some(&NORMAL),
            "settings.dwell.fast" => self.preset() == Some(&FAST),
            "settings.dwell.custom" => {
                self.preset().is_none() && self.doc.get("dwellSequence").is_some()
            }
            "mod.any" => self.frame.any_mod,
            "mod.shift" => self.frame.shift,
            "mod.shift.down" => self.frame.shift && !self.frame.shift_locked,
            "mod.shift.locked" => self.frame.shift_locked,
            "mod.ctrl" => self.frame.ctrl,
            "mod.ctrl.down" => self.frame.ctrl && !self.frame.ctrl_locked,
            "mod.ctrl.locked" => self.frame.ctrl_locked,
            "mod.alt" => self.frame.alt,
            "mod.alt.down" => self.frame.alt && !self.frame.alt_locked,
            "mod.alt.locked" => self.frame.alt_locked,
            "mod.win" => self.frame.win,
            "mod.win.down" => self.frame.win && !self.frame.win_locked,
            "mod.win.locked" => self.frame.win_locked,
            "mouse.leftHold" => self.frame.left,
            "mouse.middleHold" => self.frame.middle,
            "mouse.rightHold" => self.frame.right,
            "mouse.anyHold" => self.frame.left || self.frame.middle || self.frame.right,
            "lookToScroll" | "toggleLookToScroll" => self.assist.look_to_scroll,
            "lookToMouse" => self.assist.look_to_mouse,
            "lookToLeftStick" => self.assist.look_to_left,
            "lookToRightStick" => self.assist.look_to_right,
            "lookToScroll.suspended" => self.live.look_scroll_suspended,
            "volume.mute" | "volume.muted" => self.volume_muted(),
            "magnifier" => self.assist.magnifier,
            "mouseMoveMagPick" => self.assist.mag_pick,
            "mouseMoveMagPickCenter" => self.mag_pick_center_on_dwell(),
            "mouseMoveMagPickFullScreen" => self.mag_pick_full_screen(),
            "gazeReticle" => self.assist.reticle,
            "comboMouse" => self.assist.combo_mouse,
            "comboMouse.drag" => self.live.combo_drag,
            "gazeMouseFollow" => self.assist.gaze_follow,
            "dwellSuspend" => self.assist.dwell_suspend,
            "mouseMoveToGazeClickLoop" => self.assist.click_loop,
            "mouseMoveToGaze" => self.live.mouse_move_to_gaze,
            "mouseLeftClickAtGaze" => self.live.mouse_left_click,
            "mouseRightClickAtGaze" => self.live.mouse_right_click,
            "mouseMiddleClickAtGaze" => self.live.mouse_middle_click,
            "settings.color.pickAtGaze" => self.live.color_pick_at_gaze,
            "settings.color.eyedropper" => self.live.color_eyedropper,
            "mouseLeftDrag" | "leftDragFrom" | "leftDragTo" => self.live.left_drag,
            "expanded" => self.expanded,
            "headPose.enabled" => self.desktop.head.enabled,
            name if name.starts_with("soundboard.topic.") => {
                name.trim_start_matches("soundboard.topic.") == self.compose.topic_id()
            }
            "compose.boardActions" => self.board_actions,
            "compose.history" => self.history_open,
            "compose.editMode" => self.compose.edit_mode,
            "compose.open" => self.live.compose_open,
            "compose.speaking" => self.live.compose_speaking,
            "compose.busy" => self.live.compose_busy,
            "compose.assignMode" => self.compose.edit_mode && self.compose.edit_id.is_empty(),
            "compose.nameEdit" => self.compose.naming != crate::compose::NameCapture::None,
            "compose.editIcons" => {
                self.compose.naming != crate::compose::NameCapture::None
                    && self.compose.draft.picking_icons
            }
            "compose.fileView.list" => !self.compose.files_tiles,
            "compose.fileView.tiles" => self.compose.files_tiles,
            "compose.autoType" => self.compose.auto_type.enabled,
            "speech.gender.all" => self.compose.voice_gender.is_empty(),
            "speech.gender.female" => self.compose.voice_gender == "female",
            "speech.gender.male" => self.compose.voice_gender == "male",
            "speech.lang.all" => self.compose.voice_lang.is_empty() && !self.compose.lang_browse,
            "speech.lang.browse" => self.compose.lang_browse,
            name if name.starts_with("speech.lang.set.") => {
                !self.compose.lang_browse
                    && self.compose.voice_lang == name.trim_start_matches("speech.lang.set.")
            }
            "speech.voiceSearch" => self.compose.voice_search,
            "compose.styleOn" => !style_key(&json_text(&self.doc, "speechStyle")).is_empty(),
            name if name.starts_with("compose.style.") => {
                let live = style_key(&json_text(&self.doc, "speechStyle"));
                !live.is_empty()
                    && style_key(&percent_decode(name.trim_start_matches("compose.style."))) == live
            }
            name if name.starts_with("compose.favStyle.") => {
                let want = style_key(&percent_decode(
                    name.trim_start_matches("compose.favStyle."),
                ));
                self.compose
                    .style_favorites
                    .iter()
                    .any(|item| style_key(item) == want)
            }
            name if name.starts_with("compose.favTag.") => {
                let want = percent_decode(name.trim_start_matches("compose.favTag."))
                    .trim()
                    .to_ascii_lowercase();
                self.compose.tag_favorites.iter().any(|item| {
                    item.trim().eq_ignore_ascii_case(&want)
                        || item.trim().to_ascii_lowercase() == want
                })
            }
            name if name.starts_with("speech.voice.") => {
                let want = percent_decode(name.trim_start_matches("speech.voice."));
                json_text(&self.doc, "elevenVoiceId") == want
                    || json_text(&self.doc, "sapiVoiceToken") == want
            }
            name if name.starts_with("speech.fav.") => {
                let want = percent_decode(name.trim_start_matches("speech.fav."));
                self.desktop
                    .eleven_favorite_voice_ids
                    .iter()
                    .any(|id| id == &want)
            }
            "sapi" | "speech.model.sapi" | "settings.speech.model.sapi" => {
                speech_model_of(&self.doc) == "sapi"
            }
            "eleven_v4" | "speech.model.eleven_v4" | "settings.speech.model.eleven_v4" => {
                speech_model_of(&self.doc) == "eleven_v4"
            }
            "eleven_v4_turbo"
            | "speech.model.eleven_v4_turbo"
            | "settings.speech.model.eleven_v4_turbo"
            | "speech.model.eleven_flash_v2_5"
            | "settings.speech.model.eleven_flash_v2_5"
            | "speech.model.eleven_v3"
            | "settings.speech.model.eleven_v3" => speech_model_of(&self.doc) == "eleven_v4_turbo",
            "speech.hasKey" | "settings.speech.hasKey" => !self.api_key.is_empty(),
            name if name.starts_with("settings.harper.dialect.")
                || name.starts_with("harper.dialect.")
                || name.starts_with("dialect.") =>
            {
                let want = name.rsplit('.').next().unwrap_or("");
                json_text(&self.doc, "harperDialect").eq_ignore_ascii_case(want)
                    || (json_text(&self.doc, "harperDialect").is_empty()
                        && want.eq_ignore_ascii_case("American"))
            }
            name if name.starts_with("theme.tint.") || name.starts_with("accent.") => {
                let want = name.rsplit('.').next().unwrap_or("none");
                json_text(&self.doc, "themeTintFamily").eq_ignore_ascii_case(want)
                    || (json_text(&self.doc, "themeTintFamily").is_empty()
                        && want.eq_ignore_ascii_case("none"))
            }
            name if let Some(on) = crate::settings_head::lit(&self.doc, name) => on,
            name if name.starts_with("lookTo.map.") => crate::settings_lookto::map_lit(
                &self.doc,
                &self.look_editor_dest(),
                self.look_to_preview(),
                name,
            ),
            name if let Some(on) = crate::settings_defaults::lit(
                &self.doc,
                crate::settings_defaults::DraftView {
                    choice_id: &self.defaults_choice_id,
                    kind: self.defaults_draft_kind,
                    on: self.defaults_draft_on,
                    token: &self.defaults_draft_token,
                    mask: self.defaults_draft_mask,
                },
                name,
            ) =>
            {
                on
            }
            "settings.theme.assign.primary" => {
                self.theme_assign_lit("settings.theme.assign.primary")
            }
            "settings.theme.assign.secondary" => {
                self.theme_assign_lit("settings.theme.assign.secondary")
            }
            other if self.live.loop_keys.iter().any(|key| key == other) => true,
            other => setting_prop(&self.doc, other).unwrap_or(false),
        }
    }

    fn look_editor_dest(&self) -> String {
        self.editors
            .iter()
            .rev()
            .find_map(|editor| match editor {
                LiveEditor::LookTo { dest } => Some(dest.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "scroll".to_string())
    }

    #[must_use]
    pub fn look_to_preview(&self) -> bool {
        self.look_to_preview
            && self
                .editors
                .iter()
                .any(|editor| matches!(editor, LiveEditor::LookTo { .. }))
    }

    #[must_use]
    pub fn head_point_index(&self) -> usize {
        self.head_point_index
    }

    #[must_use]
    pub fn curve_scrubbing(&self) -> bool {
        self.curve_scrub && !json_text(&self.doc, "headPoseEditId").is_empty()
    }

    pub fn end_curve_scrub(&mut self) {
        self.curve_scrub = false;
    }

    pub fn apply_curve_scrub(
        &mut self,
        cell: gazer_core::page::BoardRect,
        x: f64,
        y: f64,
        persist: bool,
    ) -> Option<(f64, f64, usize)> {
        if json_text(&self.doc, "headPoseEditId").is_empty() {
            return None;
        }
        let view = gazer_core::curve_view(&self.doc, self.head_point_index);
        if view.points.is_empty() {
            return None;
        }
        let (input, output) =
            gazer_core::curve_value_at(cell.x, cell.y, cell.w, cell.h, x, y, &view.points);
        let index = gazer_core::scrub_head_curve_point(
            &mut self.doc,
            self.head_point_index,
            input,
            output,
        )?;
        self.head_point_index = index;
        self.editor_dirty = true;
        if persist {
            let _ = self.refresh_from_doc();
        } else if let Ok(raw) = serde_json::to_string(&self.doc) {
            self.desktop = apply_desktop_settings(&self.desktop, &raw);
        }
        Some((input, output, index))
    }

    #[must_use]
    pub fn look_to_preview_dest(&self) -> gazer_core::assist::LookToDest {
        gazer_core::assist::LookToDest::from_id(&self.look_editor_dest())
    }

    #[must_use]
    pub fn look_to_pie_open(&self) -> bool {
        self.editors
            .iter()
            .any(|editor| matches!(editor, LiveEditor::LookToPie))
    }

    #[must_use]
    pub fn look_to_pie_place(&self) -> String {
        let current = json_text(&self.doc, "lookToPiePlace");
        if current.is_empty() {
            "full".to_string()
        } else {
            current
        }
    }

    #[must_use]
    pub fn look_to_pie_slot(&self) -> i32 {
        self.doc
            .get("lookToPieSlot")
            .and_then(Value::as_i64)
            .unwrap_or(-1) as i32
    }

    #[must_use]
    pub fn look_to_pie(&self) -> gazer_core::assist::LookToPie {
        crate::settings_lookto::load_map(
            &self.doc,
            crate::settings_lookto::dest_from_id(&self.lookto_dest()),
        )
        .pie
    }

    #[must_use]
    pub fn color_pick_at_gaze(&self) -> bool {
        self.live.color_pick_at_gaze
    }

    #[must_use]
    pub fn color_eyedropper(&self) -> bool {
        self.live.color_eyedropper
    }

    pub fn apply_sampled_rgb(&mut self, r: u8, g: u8, b: u8) -> Option<String> {
        let hex = self.color_draft()?.to_string();
        let alpha = crate::theme::parse_css_color(&hex)
            .map(|color| color.a)
            .unwrap_or(255);
        let next = crate::theme::hex_of(crate::theme::Rgba::rgba(r, g, b, alpha));
        self.set_color_draft(&next);
        Some(next)
    }

    fn clear_color_sample_flags(&mut self) {
        self.live.color_pick_at_gaze = false;
        self.live.color_eyedropper = false;
    }

    pub fn end_color_eyedropper(&mut self) {
        self.live.color_eyedropper = false;
    }

    fn theme_assign_lit(&self, key: &str) -> bool {
        let primary = self.theme_assign_primary
            && json_text(&self.doc, "themeAssign") != "secondary"
            && json_text(&self.doc, "themeAssignTarget") != "secondary";
        if key.ends_with(".primary") {
            primary
        } else {
            !primary
        }
    }

    pub fn follows_gaze(&self) -> bool {
        self.assist.gaze_follow || self.assist.combo_mouse
    }

    pub fn show_reticle(&self) -> bool {
        self.assist.reticle
    }

    pub fn show_magnifier(&self) -> bool {
        self.assist.magnifier
    }

    pub fn look_to_scroll(&self) -> bool {
        self.assist.look_to_scroll
    }

    pub fn look_to_mouse(&self) -> bool {
        self.assist.look_to_mouse
    }

    pub fn look_to_left(&self) -> bool {
        self.assist.look_to_left
    }

    pub fn look_to_right(&self) -> bool {
        self.assist.look_to_right
    }

    pub fn combo_mouse(&self) -> bool {
        self.assist.combo_mouse
    }

    pub fn set_combo_mouse(&mut self, on: bool) {
        self.assist.combo_mouse = on;
    }

    pub fn gaze_follow(&self) -> bool {
        self.assist.gaze_follow
    }

    pub fn mag_pick(&self) -> bool {
        self.assist.mag_pick
    }

    pub fn click_loop(&self) -> bool {
        self.assist.click_loop
    }

    pub fn set_click_loop(&mut self, on: bool) {
        self.assist.click_loop = on;
    }

    pub fn set_look_to_scroll(&mut self, on: bool) {
        self.assist.look_to_scroll = on;
    }

    pub fn set_look_to_mouse(&mut self, on: bool) {
        self.assist.look_to_mouse = on;
    }

    pub fn set_look_to_left(&mut self, on: bool) {
        self.assist.look_to_left = on;
    }

    pub fn set_look_to_right(&mut self, on: bool) {
        self.assist.look_to_right = on;
    }

    pub fn disable_live_assist(&mut self) {
        self.assist.look_to_scroll = false;
        self.assist.look_to_mouse = false;
        self.assist.look_to_left = false;
        self.assist.look_to_right = false;
        self.assist.combo_mouse = false;
        self.assist.magnifier = false;
        self.assist.gaze_follow = false;
        self.assist.click_loop = false;
    }

    pub fn mouse_move_dwell_ms(&self) -> i32 {
        self.desktop.mouse_move_dwell_ms
    }

    pub fn mag_pick_dwell_ms(&self) -> i32 {
        self.desktop.mag_pick_dwell_ms
    }

    pub fn mag_lens_size(&self) -> f32 {
        self.doc
            .get("magLensSize")
            .and_then(Value::as_i64)
            .map(|value| value as f32)
            .unwrap_or(400.0)
            .clamp(160.0, 900.0)
    }

    pub fn mag_zoom(&self) -> f32 {
        self.doc
            .get("magZoom")
            .and_then(Value::as_f64)
            .map(|value| value as f32)
            .unwrap_or(2.0)
            .clamp(1.25, 6.0)
    }

    pub fn pick_zoom(&self) -> f64 {
        self.doc
            .get("pickZoom")
            .and_then(Value::as_f64)
            .unwrap_or(4.0)
            .clamp(1.25, 8.0)
    }

    pub fn pick_window_px(&self) -> i32 {
        self.doc
            .get("pickWindowPx")
            .and_then(Value::as_i64)
            .map(|value| value as i32)
            .unwrap_or(880)
            .clamp(200, 1600)
    }

    pub fn pick_window_round(&self) -> bool {
        self.bool("pickWindowRound")
    }

    pub fn mag_pick_center_on_dwell(&self) -> bool {
        self.doc
            .get("mouseMoveMagPickCenterOnDwell")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    pub fn mag_pick_full_screen(&self) -> bool {
        self.bool("mouseMoveMagPickFullScreen")
    }

    pub fn mouse_move_select_timeout_ms(&self) -> i32 {
        self.doc
            .get("mouseMoveSelectTimeoutMs")
            .and_then(Value::as_i64)
            .map(|value| value as i32)
            .unwrap_or(1500)
            .max(0)
    }

    pub fn combo_inner_radius_px(&self) -> f64 {
        self.doc
            .get("comboInnerRadiusPx")
            .and_then(Value::as_f64)
            .or_else(|| {
                self.doc
                    .get("comboInnerRadiusPx")
                    .and_then(Value::as_i64)
                    .map(|value| value as f64)
            })
            .unwrap_or(40.0)
    }

    pub fn combo_shared_radius_px(&self) -> f64 {
        self.doc
            .get("comboSharedRadiusPx")
            .and_then(Value::as_f64)
            .or_else(|| {
                self.doc
                    .get("comboSharedRadiusPx")
                    .and_then(Value::as_i64)
                    .map(|value| value as f64)
            })
            .unwrap_or(100.0)
    }

    pub fn combo_outer_radius_px(&self) -> f64 {
        self.doc
            .get("comboOuterRadiusPx")
            .and_then(Value::as_f64)
            .or_else(|| {
                self.doc
                    .get("comboOuterRadiusPx")
                    .and_then(Value::as_i64)
                    .map(|value| value as f64)
            })
            .unwrap_or(200.0)
    }

    pub fn combo_inner_color(&self) -> String {
        self.color_token("comboInnerColor", "#6633AAFF")
    }

    pub fn combo_outer_color(&self) -> String {
        self.color_token("comboOuterColor", "#66FFAA33")
    }

    pub fn look_to_map_settings(
        &self,
        dest: gazer_core::assist::LookToDest,
    ) -> gazer_core::assist::LookToMapSettings {
        crate::settings_lookto::load_map(&self.doc, dest)
    }

    pub fn show_splash(&self) -> bool {
        self.doc
            .get("showSplash")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    pub fn mag_follow_token(&self) -> &str {
        self.doc
            .get("magFollow")
            .and_then(Value::as_str)
            .unwrap_or("smooth")
    }

    pub fn dwell_suspended(&self) -> bool {
        self.assist.dwell_suspend
    }

    pub fn dwell_steps(&self) -> Vec<i32> {
        if self.desktop.dwell_sequence.is_empty() {
            NORMAL.sequence.to_vec()
        } else {
            self.desktop.dwell_sequence.clone()
        }
    }

    pub fn scan_ms(&self) -> i32 {
        self.desktop.scan_grace_ms
    }

    pub fn rapid_steps(&self) -> Vec<i32> {
        if self.desktop.rapid_dwell_sequence.is_empty() {
            NORMAL.rapid.to_vec()
        } else {
            self.desktop.rapid_dwell_sequence.clone()
        }
    }

    pub fn dwell_grace_ms(&self) -> i32 {
        self.desktop.dwell_grace_ms
    }

    pub fn key_gravity_size(&self) -> i32 {
        self.desktop.key_gravity_size
    }

    pub fn key_gravity_duration(&self) -> i32 {
        self.desktop.key_gravity_duration
    }

    pub fn layout_auto_close(&self) -> bool {
        self.desktop.layout_auto_close
    }

    pub fn auto_close_idle_ms(&self) -> i32 {
        self.desktop.layout_auto_close_idle_ms
    }

    pub fn auto_close_fade_ms(&self) -> i32 {
        self.desktop.layout_auto_close_fade_ms
    }

    pub fn flash_ms(&self) -> i32 {
        self.doc
            .get("flashMs")
            .and_then(Value::as_i64)
            .map(|ms| ms as i32)
            .unwrap_or(60)
            .max(40)
    }

    pub fn hover_border_weight(&self) -> f32 {
        self.doc
            .get("hoverBorderWeight")
            .and_then(Value::as_i64)
            .map(|weight| weight as f32)
            .unwrap_or(4.0)
            .clamp(0.0, 16.0)
    }

    pub fn hover_custom(&self) -> bool {
        if self
            .doc
            .get("hoverCustom")
            .and_then(Value::as_bool)
            .is_some()
        {
            return self.bool("hoverCustom");
        }
        if let Some(use_progress) = self
            .doc
            .get("hoverUseProgressColor")
            .and_then(Value::as_bool)
        {
            return !use_progress;
        }
        false
    }

    pub fn progress_style(&self) -> gazer_core::page::ProgressStyle {
        style_from_flags(gazer_core::progress_style_flags(&self.doc, false))
    }

    pub fn mouse_progress_style(&self) -> gazer_core::page::ProgressStyle {
        style_from_flags(gazer_core::progress_style_flags(&self.doc, true))
    }

    pub fn mouse_pick_style(&self) -> i32 {
        gazer_core::mouse_pick_flags(&self.doc)
    }

    pub fn flash_custom(&self) -> bool {
        self.bool("flashCustom")
    }

    pub fn flash_foreground_opacity(&self) -> i32 {
        self.doc
            .get("flashForegroundOpacity")
            .and_then(Value::as_i64)
            .map(|value| value as i32)
            .unwrap_or(60)
            .clamp(0, 100)
    }

    pub fn color_token(&self, key: &str, fallback: &str) -> String {
        self.doc
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .unwrap_or(fallback)
            .to_string()
    }

    pub fn label(&self, key: &str) -> String {
        if key == "volume" {
            return crate::volume::format_percent(self.volume.percent());
        }
        setting_label(&self.doc, key)
    }

    pub fn slider_ratio(&self, key: &str) -> f32 {
        slider_ratio(&self.doc, key)
    }

    pub fn swatch_color(&self, setting_key: &str, bind: &str) -> String {
        swatch_color(&self.doc, setting_key, bind)
    }

    pub fn set_dwell_suspend(&mut self, on: bool) {
        self.assist.dwell_suspend = on;
    }

    pub fn compose_topic(&self) -> &str {
        self.compose.topic_id()
    }

    pub fn set_compose_topic(&mut self, id: &str) {
        if self.compose.board.set_active_topic(id) {
            self.history_open = false;
            let _ = self.compose.save();
        }
    }

    pub fn compose(&self) -> &crate::compose::ComposeState {
        &self.compose
    }

    pub fn compose_mut(&mut self) -> &mut crate::compose::ComposeState {
        &mut self.compose
    }

    /// Copy the borrowed Settings search query onto the defaults filter.
    pub fn sync_guest_query(&mut self) {
        if self.compose.borrow.guest_keys {
            self.defaults_query = self.compose.borrow.guest_query.clone();
        }
    }

    pub fn history_open(&self) -> bool {
        self.history_open
    }

    pub fn set_history_open(&mut self, open: bool) {
        self.history_open = open;
        if open {
            self.board_actions = false;
        }
    }

    pub fn spoken(&self) -> Vec<String> {
        self.compose
            .history
            .iter()
            .map(|item| item.phrase.clone())
            .collect()
    }

    #[cfg(test)]
    pub fn remember_spoken(&mut self, text: &str) {
        self.compose.remember_history(text);
    }

    pub fn spoken_line(&self, index: usize) -> Option<String> {
        self.compose
            .history
            .get(index)
            .map(|item| item.phrase.clone())
    }

    pub fn board_actions(&self) -> bool {
        self.board_actions
    }

    pub fn toggle_board_actions(&mut self) {
        self.board_actions = !self.board_actions;
        if self.board_actions {
            self.history_open = false;
        }
    }

    pub fn set_predictions(&mut self, words: Vec<String>) {
        self.predictions = words;
    }

    pub fn prediction(&self, index: usize) -> Option<String> {
        self.predictions.get(index).cloned()
    }

    pub fn remember_phrase(&mut self, text: &str) {
        self.undo.push((text.to_string(), 0));
        self.redo.clear();
    }

    pub fn compose_history(&mut self, command: &str) -> String {
        if command == "compose.undo" {
            if let Some((text, caret)) = self.undo.pop() {
                self.redo.push((text.clone(), caret));
                return format!("undo:{caret}:{text}");
            }
        } else if let Some((text, caret)) = self.redo.pop() {
            self.undo.push((text.clone(), caret));
            return format!("redo:{caret}:{text}");
        }
        command.to_string()
    }

    pub fn take_recenter(&mut self) -> bool {
        let pending = self.pending_recenter;
        self.pending_recenter = false;
        pending
    }

    pub fn take_open_editor(&mut self) -> bool {
        let pending = self.pending_editor;
        self.pending_editor = false;
        pending
    }

    pub fn take_scroll(&mut self) -> Option<i32> {
        self.pending_scroll.take()
    }

    pub fn take_editor_dirty(&mut self) -> bool {
        let dirty = self.editor_dirty || self.compose.sheet_dirty;
        self.editor_dirty = false;
        self.compose.sheet_dirty = false;
        dirty
    }

    #[cfg(test)]
    pub fn editor_page(&self) -> Option<gazer_core::page::PageDocument> {
        self.editor_pages().into_iter().last()
    }

    pub fn editor_pages(&self) -> Vec<gazer_core::page::PageDocument> {
        let mut pages: Vec<_> = self
            .editors
            .iter()
            .map(|editor| self.page_for(editor))
            .collect();
        pages.extend(self.compose.live_pages(&self.doc));
        pages
    }

    pub fn editor_open(&self) -> bool {
        !self.editors.is_empty()
    }

    pub fn take_pending_page(&mut self) -> Option<String> {
        self.pending_page.take()
    }

    pub fn take_pending_close(&mut self) -> Option<String> {
        self.pending_close.take()
    }

    /// Arm clipboard polling after Click on the Create-key strip.
    pub fn note_link_click(&mut self) {
        if self.link_open {
            self.link_click = true;
        }
    }

    pub fn take_splash(&mut self) -> bool {
        let pending = self.pending_splash;
        self.pending_splash = false;
        pending
    }

    pub fn clipboard(&self) -> String {
        let live = crate::clipboard::text();
        if live.is_empty() {
            self.clipboard.clone()
        } else {
            live
        }
    }

    pub fn set_clipboard(&mut self, text: &str) {
        self.clipboard = text.to_string();
        crate::clipboard::set_text(text);
    }

    pub fn poll_speech_link(&mut self) -> Option<String> {
        if !self.link_open || !self.link_click {
            return None;
        }
        let clip = crate::clipboard::text();
        let key = clipboard_api_key(&clip);
        if !looks_like_api_key(&key) {
            return None;
        }
        if crate::tts::save_api_key(&key).is_err() {
            return None;
        }
        self.api_key = key;
        self.link_open = false;
        self.link_click = false;
        self.editors
            .retain(|editor| !matches!(editor, LiveEditor::SpeechLink { .. }));
        self.pending_page = Some("main_settings_speak".to_string());
        self.editor_dirty = true;
        Some("Saved key".to_string())
    }

    pub fn settings_stamp(&self) -> SettingsStamp {
        SettingsStamp {
            doc: self.doc.clone(),
            defaults_query: self.defaults_query.clone(),
            defaults_picked: picked_from_doc(&self.doc),
            head_edit_id: json_text(&self.doc, "headPoseEditId"),
            head_column: {
                let column = json_text(&self.doc, "headPoseColumn");
                if column.is_empty() {
                    "axes".to_string()
                } else {
                    column
                }
            },
            head_cmd_page: self
                .doc
                .get("headPoseCmdPage")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize,
            api_key: self.api_key.clone(),
            vigem_caption: self.vigem_caption.clone(),
            devices: self.devices.clone(),
            defaults_choice_id: self.defaults_choice_id.clone(),
            defaults_draft_kind: self.defaults_draft_kind,
            defaults_draft_on: self.defaults_draft_on,
            update_status: crate::updater::status_line(),
            update_note: String::new(),
            update_title: crate::updater::prompt_title(),
            update_now: crate::updater::now_label(),
        }
    }

    fn page_for(&self, editor: &LiveEditor) -> gazer_core::page::PageDocument {
        match editor {
            LiveEditor::Numpad {
                key,
                buffer,
                sequence,
            } => numpad_page(
                key,
                &numpad_title(key),
                if *sequence {
                    "Comma-separated steps"
                } else {
                    "Type a value"
                },
                buffer,
                *sequence,
            ),
            LiveEditor::Color { key, buffer } => crate::commands::color_page(key, buffer),
            LiveEditor::Hex { buffer } => hex_page(buffer),
            LiveEditor::Array { key, steps } => array_page(&numpad_title(key), steps),
            LiveEditor::SpeechKey { buffer } => speech_key_page(buffer),
            LiveEditor::SpeechLink { status } => speech_link_page(status),
            LiveEditor::Harper { kind, draft, shift } => harper_keys_page(
                if kind == "replace" {
                    "Abbreviation"
                } else if kind == "search" {
                    "Search settings"
                } else {
                    "Dictionary word"
                },
                draft,
                *shift,
            ),
            LiveEditor::LookTo { dest } => {
                let settings = crate::settings_lookto::load_map(
                    &self.doc,
                    crate::settings_lookto::dest_from_id(dest),
                );
                lookto_map_page(dest, &settings)
            }
            LiveEditor::LookToPie => {
                let dest = self.lookto_dest();
                let settings = crate::settings_lookto::load_map(
                    &self.doc,
                    crate::settings_lookto::dest_from_id(&dest),
                );
                let place = {
                    let current = json_text(&self.doc, "lookToPiePlace");
                    if current.is_empty() {
                        "full".to_string()
                    } else {
                        current
                    }
                };
                let slot = self
                    .doc
                    .get("lookToPieSlot")
                    .and_then(Value::as_i64)
                    .unwrap_or(-1) as i32;
                let mut page = lookto_pie_page(&settings, &place, slot);
                if let Some(cell) = find_cell_mut(&mut page, "pie_view") {
                    cell.leaf.caption =
                        crate::settings_lookto::preview_caption(&place, slot, &settings);
                }
                page
            }
            LiveEditor::DefaultsChoice => {
                let devices: Vec<(String, String)> = self
                    .devices
                    .iter()
                    .map(|device| (device.key.clone(), device.name.clone()))
                    .collect();
                let mut choices = crate::settings_defaults::choices(
                    &self.doc,
                    &self.defaults_choice_id,
                    &devices,
                );
                if self.defaults_draft_kind == crate::settings_defaults::DefaultsDraftKind::Mask {
                    for choice in &mut choices {
                        let flag = crate::settings_defaults::mouse_pick_flag(&choice.token);
                        choice.selected = flag != 0 && (self.defaults_draft_mask & flag) != 0;
                    }
                } else {
                    for choice in &mut choices {
                        choice.selected = choice.token == self.defaults_draft_token;
                    }
                }
                crate::settings_defaults::choice_page(
                    &self.defaults_choice_id,
                    &choices,
                    self.defaults_draft_kind,
                )
            }
        }
    }

    pub fn setting_write(&mut self, key: &str, value: Value) -> Result<(), String> {
        if let Some(map) = self.doc.as_object_mut() {
            map.insert(key.to_string(), value);
        }
        self.refresh_from_doc()
    }

    pub fn persist_head(&mut self, head: &gazer_core::HeadConfig) -> Result<(), String> {
        self.desktop.head = head.clone();
        if let Some(object) = self.doc.as_object_mut() {
            head.write_into(object);
        }
        self.raw = serde_json::to_string_pretty(&self.doc).unwrap_or_else(|_| self.raw.clone());
        self.write_raw()
    }

    pub fn toggle(&mut self, key: &str) -> String {
        let flag = match key {
            "lookToScroll" => &mut self.assist.look_to_scroll,
            "lookToMouse" => &mut self.assist.look_to_mouse,
            "lookToLeftStick" => &mut self.assist.look_to_left,
            "lookToRightStick" => &mut self.assist.look_to_right,
            "magnifier" => &mut self.assist.magnifier,
            "mouseMoveMagPick" => &mut self.assist.mag_pick,
            "gazeReticle" => &mut self.assist.reticle,
            "comboMouse" => &mut self.assist.combo_mouse,
            "gazeMouseFollow" => &mut self.assist.gaze_follow,
            "dwellSuspend" => &mut self.assist.dwell_suspend,
            "mouseMoveToGazeClickLoop" => &mut self.assist.click_loop,
            _ => return key.to_string(),
        };
        *flag = !*flag;
        let on = *flag;
        if key == "magnifier" && on {
            self.assist.reticle = false;
        }
        if key == "gazeReticle" && on {
            self.assist.magnifier = false;
        }
        format!("{key} {}", if on { "on" } else { "off" })
    }

    pub fn toggle_setting(&mut self, key: &str, default: bool) -> String {
        let on = !self
            .doc
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default);
        let _ = self.setting_write(key, Value::Bool(on));
        format!("{key} {}", if on { "on" } else { "off" })
    }

    pub fn set_tracker_pref(&mut self, pref: i32) {
        self.desktop.tracker_pref = pref;
        let _ = self.setting_write("trackerPref", Value::from(pref));
    }

    pub fn setting(&mut self, command: &str) -> Result<String, String> {
        if let Some(note) = self.editor_command(command)? {
            return Ok(note);
        }
        let Some(outcome) = apply_board_command(&mut self.doc, command) else {
            return Ok(command.to_string());
        };
        match outcome.side {
            BoardSideEffect::OpenNumpad(key) => self.open_numpad(&key),
            BoardSideEffect::OpenColor(key) => self.open_color(&key),
            BoardSideEffect::OpenArray(key) => self.open_array(&key),
            BoardSideEffect::OpenHex => self.open_hex(),
            BoardSideEffect::OpenSpeechKey => self.open_speech_key(),
            BoardSideEffect::OpenHarper(kind) => self.open_harper(&kind),
            BoardSideEffect::OpenLookTo(dest) => self.open_lookto(&dest),
            BoardSideEffect::OpenLookToPie => self.open_lookto_pie(),
            BoardSideEffect::OpenHeadEditor(_) => {
                self.head_point_index = 0;
                self.curve_scrub = false;
                self.editor_dirty = true;
            }
            BoardSideEffect::BeginCurveScrub => {
                self.curve_scrub = true;
                self.editor_dirty = true;
            }
            BoardSideEffect::OpenEditor => self.pending_editor = true,
            BoardSideEffect::RecenterHead => self.pending_recenter = true,
            BoardSideEffect::ResetAll => {}
            BoardSideEffect::Scroll(delta) => self.pending_scroll = Some(delta),
            BoardSideEffect::Host(command) => {
                let note = self.host_command(&command)?;
                if outcome.changed {
                    self.refresh_from_doc()?;
                }
                return Ok(note);
            }
            BoardSideEffect::None => {}
        }
        if command.starts_with("headPose.") {
            self.head_point_index = self
                .doc
                .get("headPosePointIndex")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            if command == "headPose.map.done" || command == "headPose.map.delete" {
                self.curve_scrub = false;
            }
        }
        if outcome.changed {
            self.refresh_from_doc()?;
        }
        Ok(outcome.note)
    }

    fn editor_command(&mut self, command: &str) -> Result<Option<String>, String> {
        if command.starts_with("settings.numpad.") {
            return self.numpad_command(command).map(Some);
        }
        if command.starts_with("settings.hex.") {
            return self.hex_command(command).map(Some);
        }
        if command.starts_with("settings.array.") {
            return self.array_command(command).map(Some);
        }
        if command.starts_with("settings.speech.key.")
            || command == "settings.speech.linkKey"
            || command == "settings.speech.linkCancel"
            || command == "settings.speech.linkClick"
        {
            return self.speech_key_command(command).map(Some);
        }
        if command.starts_with("settings.harper.key.") {
            return self.harper_command(command).map(Some);
        }
        if command.starts_with("lookTo.map.") {
            return self.lookto_command(command).map(Some);
        }
        if command.starts_with("settings.color.") {
            return self.color_command(command).map(Some);
        }
        if command == "settings.speech.clearKey" {
            return self.clear_speech_key().map(Some);
        }
        if command.starts_with("settings.theme.assign.") {
            return self.theme_assign_command(command).map(Some);
        }
        if command.starts_with("settings.defaults.") {
            return self.defaults_command(command).map(Some);
        }
        Ok(None)
    }

    fn numpad_command(&mut self, command: &str) -> Result<String, String> {
        let Some(LiveEditor::Numpad {
            key,
            buffer,
            sequence,
        }) = self.editors.last().cloned()
        else {
            return Ok(command.to_string());
        };
        if let Some(digit) = command.strip_prefix("settings.numpad.digit.") {
            self.set_top_buffer(&format!("{buffer}{digit}"));
            return Ok(self.top_buffer());
        }
        match command {
            "settings.numpad.period" => {
                if !buffer.contains('.') {
                    self.set_top_buffer(&format!("{buffer}."));
                }
            }
            "settings.numpad.comma" => {
                if sequence {
                    self.set_top_buffer(&format!("{buffer}, "));
                }
            }
            "settings.numpad.minus" => {
                if let Some(stripped) = buffer.strip_prefix('-') {
                    self.set_top_buffer(stripped);
                } else {
                    self.set_top_buffer(&format!("-{buffer}"));
                }
            }
            "settings.numpad.backspace" => {
                let mut next = buffer;
                next.pop();
                self.set_top_buffer(&next);
            }
            "settings.numpad.clear" => self.set_top_buffer(""),
            "settings.numpad.reset" => {
                let label = setting_label(&self.doc, &key);
                self.set_top_buffer(&label);
            }
            "settings.numpad.copy" => {
                self.set_clipboard(&buffer);
                return Ok("Copied".to_string());
            }
            "settings.numpad.paste" => {
                let pasted = self.clipboard();
                self.set_top_buffer(&pasted);
            }
            "settings.numpad.cancel" => {
                self.pop_editor();
                return Ok("Cancel".to_string());
            }
            "settings.numpad.save" => {
                let label = self.save_numpad(&key, &buffer)?;
                self.pop_editor();
                self.refresh_from_doc()?;
                return Ok(label);
            }
            _ => {}
        }
        self.editor_dirty = true;
        Ok(self.top_buffer())
    }

    pub fn color_draft(&self) -> Option<&str> {
        self.editors.iter().rev().find_map(|editor| match editor {
            LiveEditor::Color { buffer, .. } => Some(buffer.as_str()),
            _ => None,
        })
    }

    pub fn set_color_draft(&mut self, hex: &str) {
        if let Some(LiveEditor::Color { buffer, .. }) = self
            .editors
            .iter_mut()
            .rev()
            .find(|editor| matches!(editor, LiveEditor::Color { .. }))
        {
            if buffer != hex {
                *buffer = hex.to_string();
                self.editor_dirty = true;
            }
        }
    }

    pub fn pick_color_field(&mut self, rect: gazer_core::page::BoardRect, x: f64, y: f64) {
        let Some(hex) = self.color_draft().map(str::to_string) else {
            return;
        };
        let color =
            crate::theme::parse_css_color(&hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (h, _, _, a) = crate::theme::rgb_to_hsv(color);
        let field_x = rect.x + 2.0;
        let field_y = rect.y + 2.0;
        let field_w = (rect.w - 4.0).max(1.0);
        let field_h = (rect.h - 4.0).max(1.0);
        let handle = (field_w.min(field_h) * 0.035).clamp(7.0, 12.0);
        let span_x = (field_w - 2.0 * handle).max(1.0);
        let span_y = (field_h - 2.0 * handle).max(1.0);
        let s = ((x - field_x - handle) / span_x).clamp(0.0, 1.0);
        let v = (1.0 - (y - field_y - handle) / span_y).clamp(0.0, 1.0);
        let next =
            crate::theme::hsv_to_rgb(h, (s * 255.0).round() as u8, (v * 255.0).round() as u8, a);
        self.set_color_draft(&crate::theme::hex_of(next));
    }

    pub fn pick_color_slider(&mut self, channel: &str, t: f64) {
        let Some(hex) = self.color_draft().map(str::to_string) else {
            return;
        };
        let mut color =
            crate::theme::parse_css_color(&hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (_, s, v, _) = crate::theme::rgb_to_hsv(color);
        let t = t.clamp(0.0, 1.0);
        match channel {
            "h" => {
                color = crate::theme::hsv_to_rgb((t * 359.0).round() as i32, s, v, color.a);
            }
            "a" => {
                color.a = (t * 255.0).round() as u8;
            }
            _ => return,
        }
        self.set_color_draft(&crate::theme::hex_of(color));
    }

    fn color_command(&mut self, command: &str) -> Result<String, String> {
        if command == "settings.color.editHex" {
            self.open_hex();
            return Ok("Hex color".to_string());
        }
        if command == "settings.color.edit.a" {
            let pct = self
                .color_draft()
                .and_then(crate::theme::parse_css_color)
                .map(|color| ((f32::from(color.a) * 100.0) / 255.0).round() as i32)
                .unwrap_or(100);
            self.editors.push(LiveEditor::Numpad {
                key: "colorAlpha".to_string(),
                buffer: pct.to_string(),
                sequence: false,
            });
            self.editor_dirty = true;
            return Ok("Opacity".to_string());
        }
        if command == "settings.color.none" {
            if let Some(LiveEditor::Color { key, .. }) = self.color_editor().cloned() {
                if let Some(object) = self.doc.as_object_mut() {
                    object.remove(&key);
                }
                self.editors.clear();
                self.editor_dirty = true;
                self.refresh_from_doc()?;
                return Ok("None".to_string());
            }
            return Ok(command.to_string());
        }
        if command == "settings.color.pickAtGaze" {
            if self.color_draft().is_none() {
                return Ok("Pick at gaze".to_string());
            }
            self.live.color_pick_at_gaze = !self.live.color_pick_at_gaze;
            if self.live.color_pick_at_gaze {
                self.live.color_eyedropper = false;
            }
            return Ok(if self.live.color_pick_at_gaze {
                "Look at the square, slider, or swatch".to_string()
            } else {
                "Pick at gaze off".to_string()
            });
        }
        if command == "settings.color.eyedropper" {
            if self.color_draft().is_none() {
                return Ok("Eyedropper".to_string());
            }
            self.live.color_eyedropper = true;
            self.live.color_pick_at_gaze = false;
            return Ok("Eyedropper — dwell to sample a screen color".to_string());
        }
        if let Some(index) = command.strip_prefix("settings.color.palette.") {
            if let (Some(hex), Ok(index)) = (
                self.color_draft().map(str::to_string),
                index.parse::<usize>(),
            ) {
                let alpha = crate::theme::parse_css_color(&hex)
                    .map(|color| color.a)
                    .unwrap_or(255);
                if let Some(color) = crate::theme::picker_palette_color(index, alpha) {
                    let next = crate::theme::hex_of(color);
                    self.set_color_draft(&next);
                    return Ok(next);
                }
            }
        }
        if let Some(dir) = command.strip_prefix("settings.color.nudge.") {
            return self.nudge_color_channel(dir);
        }
        if let Some(dir) = command.strip_prefix("settings.color.field.") {
            return self.nudge_color_field(dir);
        }
        match command {
            "settings.color.cancel" => {
                self.clear_color_sample_flags();
                self.editors.clear();
                self.editor_dirty = true;
                Ok("Cancel".to_string())
            }
            "settings.color.save" => {
                let Some(LiveEditor::Color { key, buffer }) = self.color_editor().cloned() else {
                    return Ok(command.to_string());
                };
                let key = if key == "customPrimaryColor" || key == "customSecondaryColor" {
                    self.active_theme_color_key().to_string()
                } else {
                    key
                };
                let hex = set_color(&mut self.doc, &key, &buffer)?;
                self.clear_color_sample_flags();
                self.editors.clear();
                self.editor_dirty = true;
                self.refresh_from_doc()?;
                Ok(hex)
            }
            _ => Ok(command.to_string()),
        }
    }

    fn nudge_color_channel(&mut self, rest: &str) -> Result<String, String> {
        let Some(hex) = self.color_draft().map(str::to_string) else {
            return Ok(rest.to_string());
        };
        let (channel, dir) = if let Some(channel) = rest.strip_suffix(".inc") {
            (channel, 1)
        } else if let Some(channel) = rest.strip_suffix(".dec") {
            (channel, -1)
        } else {
            return Ok(rest.to_string());
        };
        let mut color =
            crate::theme::parse_css_color(&hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (h, s, v, a) = crate::theme::rgb_to_hsv(color);
        match channel {
            "h" => {
                let next = (h + dir).rem_euclid(360);
                color = crate::theme::hsv_to_rgb(next, s, v, a);
            }
            "a" => {
                let pct = ((f32::from(a) * 100.0) / 255.0).round() as i32;
                let next = (pct + dir).clamp(0, 100);
                color.a = ((next as f32) * 255.0 / 100.0).round() as u8;
            }
            _ => return Ok(rest.to_string()),
        }
        let next = crate::theme::hex_of(color);
        self.set_color_draft(&next);
        Ok(next)
    }

    fn nudge_color_field(&mut self, dir: &str) -> Result<String, String> {
        let Some(hex) = self.color_draft().map(str::to_string) else {
            return Ok(dir.to_string());
        };
        let mut color =
            crate::theme::parse_css_color(&hex).unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
        let (h, s, v, a) = crate::theme::rgb_to_hsv(color);
        let pct = |value: u8| ((f32::from(value) * 100.0) / 255.0).round() as i32;
        let from_pct = |value: i32| ((value.clamp(0, 100) as f32) * 255.0 / 100.0).round() as u8;
        let (ds, dv) = match dir {
            "up" => (0, 1),
            "down" => (0, -1),
            "left" => (-1, 0),
            "right" => (1, 0),
            _ => return Ok(dir.to_string()),
        };
        color = crate::theme::hsv_to_rgb(h, from_pct(pct(s) + ds), from_pct(pct(v) + dv), a);
        let next = crate::theme::hex_of(color);
        self.set_color_draft(&next);
        Ok(next)
    }

    fn color_editor(&self) -> Option<&LiveEditor> {
        self.editors
            .iter()
            .rev()
            .find(|editor| matches!(editor, LiveEditor::Color { .. }))
    }

    fn open_numpad(&mut self, key: &str) {
        let sequence = matches!(
            key,
            "dwellMs" | "rapidDwellMs" | "dwellSequence" | "rapidDwellSequence"
        );
        let buffer = match self.doc.get(key) {
            Some(Value::Number(number)) => number.to_string(),
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_i64().map(|n| n.to_string()))
                .collect::<Vec<_>>()
                .join(", "),
            Some(Value::String(text)) => text.clone(),
            _ => setting_label(&self.doc, key),
        };
        self.editors.push(LiveEditor::Numpad {
            key: key.to_string(),
            buffer,
            sequence,
        });
        self.editor_dirty = true;
    }

    fn open_color(&mut self, key: &str) {
        let buffer = swatch_color(&self.doc, key, "");
        self.editors.push(LiveEditor::Color {
            key: key.to_string(),
            buffer,
        });
        self.editor_dirty = true;
    }

    fn open_array(&mut self, key: &str) {
        let json_key = match key {
            "dwellMs" | "dwellSequence" => "dwellSequence",
            "rapidDwellMs" | "rapidDwellSequence" => "rapidDwellSequence",
            other => other,
        };
        let steps = self
            .doc
            .get(json_key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_i64().map(|n| n as i32))
                    .collect::<Vec<_>>()
            })
            .filter(|steps| !steps.is_empty())
            .unwrap_or_else(|| {
                if json_key == "rapidDwellSequence" {
                    gazer_core::default_rapid_dwell_sequence()
                } else {
                    gazer_core::default_dwell_sequence()
                }
            });
        self.editors.push(LiveEditor::Array {
            key: json_key.to_string(),
            steps,
        });
        self.editor_dirty = true;
    }

    fn open_hex(&mut self) {
        let buffer = self
            .color_draft()
            .map(|hex| hex.trim_start_matches('#').to_string())
            .unwrap_or_default();
        self.editors.push(LiveEditor::Hex { buffer });
        self.editor_dirty = true;
    }

    fn open_speech_key(&mut self) {
        self.editors.push(LiveEditor::SpeechKey {
            buffer: self.api_key.clone(),
        });
        self.editor_dirty = true;
    }

    fn open_harper(&mut self, kind: &str) {
        self.editors.push(LiveEditor::Harper {
            kind: kind.to_string(),
            draft: String::new(),
            shift: false,
        });
        self.editor_dirty = true;
    }

    fn open_lookto(&mut self, dest: &str) {
        self.editors.push(LiveEditor::LookTo {
            dest: dest.to_string(),
        });
        self.editor_dirty = true;
    }

    fn open_lookto_pie(&mut self) {
        self.editors.push(LiveEditor::LookToPie);
        self.editor_dirty = true;
    }

    fn pop_editor(&mut self) {
        self.editors.pop();
        self.editor_dirty = true;
    }

    fn top_buffer(&self) -> String {
        match self.editors.last() {
            Some(LiveEditor::Numpad { buffer, .. })
            | Some(LiveEditor::Hex { buffer })
            | Some(LiveEditor::SpeechKey { buffer })
            | Some(LiveEditor::Color { buffer, .. }) => buffer.clone(),
            Some(LiveEditor::Harper { draft, .. }) => draft.clone(),
            _ => String::new(),
        }
    }

    fn set_top_buffer(&mut self, text: &str) {
        match self.editors.last_mut() {
            Some(LiveEditor::Numpad { buffer, .. })
            | Some(LiveEditor::Hex { buffer })
            | Some(LiveEditor::SpeechKey { buffer })
            | Some(LiveEditor::Color { buffer, .. }) => *buffer = text.to_string(),
            Some(LiveEditor::Harper { draft, .. }) => *draft = text.to_string(),
            _ => {}
        }
        self.editor_dirty = true;
    }

    fn save_numpad(&mut self, key: &str, buffer: &str) -> Result<String, String> {
        if key == "colorAlpha" {
            let pct = buffer.parse::<f64>().unwrap_or(100.0).clamp(0.0, 100.0);
            if let Some(hex) = self.color_draft().map(str::to_string) {
                let mut color = crate::theme::parse_css_color(&hex)
                    .unwrap_or(crate::theme::Rgba::rgb(0, 220, 255));
                color.a = ((pct as f32) * 255.0 / 100.0).round() as u8;
                self.set_color_draft(&crate::theme::hex_of(color));
            }
            return Ok(format!("{pct}%"));
        }
        if let Some(rest) = key.strip_prefix("arrayStep.") {
            let index = rest.parse::<usize>().map_err(|_| key.to_string())?;
            let value = buffer
                .parse::<i32>()
                .map_err(|_| "Not a number".to_string())?;
            if let Some(LiveEditor::Array { steps, .. }) = self
                .editors
                .iter_mut()
                .rev()
                .find(|editor| matches!(editor, LiveEditor::Array { .. }))
            {
                if let Some(step) = steps.get_mut(index) {
                    *step = value.clamp(0, 10_000);
                }
            }
            self.editor_dirty = true;
            return Ok(format!("{value} ms"));
        }
        if let Some(rest) = key.strip_prefix("headPoint.") {
            return self.save_head_point(rest, buffer);
        }
        if let Some(field) = key.strip_prefix("lookTo.") {
            let dest = self.lookto_dest();
            let label = crate::settings_lookto::set_field(&mut self.doc, &dest, field, buffer)?;
            self.refresh_from_doc()?;
            return Ok(label);
        }
        set_numeric(&mut self.doc, key, buffer)
    }

    fn save_head_point(&mut self, rest: &str, buffer: &str) -> Result<String, String> {
        let mut parts = rest.split('.');
        let index = parts
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or_else(|| rest.to_string())?;
        let axis = parts.next().unwrap_or("in");
        let value = buffer
            .parse::<f64>()
            .map_err(|_| "Not a number".to_string())?;
        let next_index = gazer_core::set_head_curve_point(
            &mut self.doc,
            index,
            if axis == "out" { None } else { Some(value) },
            if axis == "out" { Some(value) } else { None },
        )
        .ok_or_else(|| "No point".to_string())?;
        self.head_point_index = next_index;
        Ok(buffer.to_string())
    }

    fn hex_command(&mut self, command: &str) -> Result<String, String> {
        let Some(LiveEditor::Hex { buffer }) = self.editors.last().cloned() else {
            return Ok(command.to_string());
        };
        if let Some(digit) = command.strip_prefix("settings.hex.digit.") {
            if buffer.len() < 8 {
                self.set_top_buffer(&format!("{buffer}{digit}"));
            }
            return Ok(self.top_buffer());
        }
        match command {
            "settings.hex.backspace" => {
                let mut next = buffer;
                next.pop();
                self.set_top_buffer(&next);
            }
            "settings.hex.clear" => self.set_top_buffer(""),
            "settings.hex.copy" => {
                self.set_clipboard(&format!("#{buffer}"));
                return Ok("Copied".to_string());
            }
            "settings.hex.paste" => {
                let pasted = self.clipboard().trim_start_matches('#').to_string();
                self.set_top_buffer(&pasted);
            }
            "settings.hex.cancel" => {
                self.pop_editor();
                return Ok("Cancel".to_string());
            }
            "settings.hex.save" => {
                let hex = parse_hex_draft(&buffer).ok_or_else(|| "Bad hex".to_string())?;
                if self.color_editor().is_some() {
                    self.set_color_draft(&hex);
                    self.pop_editor();
                    return Ok(hex);
                }
                self.pop_editor();
                return Ok(hex);
            }
            _ => {}
        }
        self.editor_dirty = true;
        Ok(self.top_buffer())
    }

    fn array_command(&mut self, command: &str) -> Result<String, String> {
        if command == "settings.array.cancel" {
            self.pop_editor();
            return Ok("Cancel".to_string());
        }
        if command == "settings.array.save" {
            let Some(LiveEditor::Array { key, steps }) = self.editors.last().cloned() else {
                return Ok(command.to_string());
            };
            let raw = steps
                .iter()
                .map(|step| step.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            let label = set_numeric(&mut self.doc, &key, &raw)?;
            self.pop_editor();
            self.refresh_from_doc()?;
            return Ok(label);
        }
        if command == "settings.array.reset" {
            let Some(LiveEditor::Array { key, .. }) = self.editors.last() else {
                return Ok(command.to_string());
            };
            let steps = if key == "rapidDwellSequence" {
                gazer_core::default_rapid_dwell_sequence()
            } else {
                gazer_core::default_dwell_sequence()
            };
            if let Some(LiveEditor::Array { steps: draft, .. }) = self.editors.last_mut() {
                *draft = steps;
            }
            self.editor_dirty = true;
            return Ok("Reset".to_string());
        }
        if let Some(index) = command.strip_prefix("settings.array.edit.") {
            let index = index.parse::<usize>().map_err(|_| command.to_string())?;
            let value = match self.editors.last() {
                Some(LiveEditor::Array { steps, .. }) => {
                    steps.get(index).copied().unwrap_or(0).to_string()
                }
                _ => return Ok(command.to_string()),
            };
            self.editors.push(LiveEditor::Numpad {
                key: format!("arrayStep.{index}"),
                buffer: value,
                sequence: false,
            });
            self.editor_dirty = true;
            return Ok("Edit step".to_string());
        }
        let Some(LiveEditor::Array { steps, .. }) = self.editors.last_mut() else {
            return Ok(command.to_string());
        };
        let note = apply_array_command(steps, command)?;
        self.editor_dirty = true;
        Ok(note)
    }

    fn speech_key_command(&mut self, command: &str) -> Result<String, String> {
        match command {
            "settings.speech.key.paste" => {
                let pasted = self.clipboard();
                self.set_top_buffer(pasted.trim());
                Ok("Pasted".to_string())
            }
            "settings.speech.key.clear" => {
                self.set_top_buffer("");
                Ok("Cleared".to_string())
            }
            "settings.speech.linkKey" => self.start_speech_link(),
            "settings.speech.linkClick" => {
                self.note_link_click();
                let _ = self.poll_speech_link();
                Ok("Click".to_string())
            }
            "settings.speech.linkCancel" => {
                self.link_open = false;
                self.link_click = false;
                self.editors
                    .retain(|editor| !matches!(editor, LiveEditor::SpeechLink { .. }));
                self.pending_page = Some("main_settings_speak".to_string());
                self.editor_dirty = true;
                Ok("Cancel".to_string())
            }
            "settings.speech.key.cancel" => {
                self.pop_editor();
                Ok("Cancel".to_string())
            }
            "settings.speech.key.save" => {
                let buffer = self.top_buffer();
                crate::tts::save_api_key(&buffer)?;
                self.api_key = buffer.trim().to_string();
                self.pop_editor();
                Ok("Saved key".to_string())
            }
            _ => Ok(command.to_string()),
        }
    }

    fn harper_command(&mut self, command: &str) -> Result<String, String> {
        let Some(LiveEditor::Harper { kind, draft, shift }) = self.editors.last().cloned() else {
            return Ok(command.to_string());
        };
        if let Some(letter) = command.strip_prefix("settings.harper.key.") {
            match letter {
                "shift" => {
                    if let Some(LiveEditor::Harper { shift, .. }) = self.editors.last_mut() {
                        *shift = !*shift;
                    }
                    self.editor_dirty = true;
                    return Ok("Shift".to_string());
                }
                "backspace" => {
                    let mut next = draft;
                    next.pop();
                    self.set_top_buffer(&next);
                    return Ok(next);
                }
                "space" => {
                    self.set_top_buffer(&format!("{draft} "));
                    return Ok(self.top_buffer());
                }
                "apostrophe" => {
                    self.set_top_buffer(&format!("{draft}'"));
                    return Ok(self.top_buffer());
                }
                "hyphen" => {
                    self.set_top_buffer(&format!("{draft}-"));
                    return Ok(self.top_buffer());
                }
                "cancel" => {
                    self.pop_editor();
                    return Ok("Cancel".to_string());
                }
                "save" => {
                    return self.save_harper(&kind, &draft);
                }
                other if other.len() == 1 => {
                    let ch = other.chars().next().unwrap();
                    let shown = if shift { ch.to_ascii_uppercase() } else { ch };
                    self.set_top_buffer(&format!("{draft}{shown}"));
                    return Ok(self.top_buffer());
                }
                _ => {}
            }
        }
        Ok(command.to_string())
    }

    fn save_harper(&mut self, kind: &str, draft: &str) -> Result<String, String> {
        let text = draft.trim();
        if kind == "search" {
            self.defaults_query = text.to_string();
            self.pop_editor();
            return Ok(self.defaults_query.clone());
        }
        if text.is_empty() {
            return Err("Type a word".to_string());
        }
        if kind == "replace" {
            let (from, to) = text
                .split_once('=')
                .or_else(|| text.split_once(' '))
                .unwrap_or((text, text));
            let mut list = self
                .doc
                .get("harperReplacements")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            list.push(json!({"from": from.trim(), "to": to.trim()}));
            self.doc["harperReplacements"] = json!(list);
        } else {
            let mut list = self
                .doc
                .get("harperDictionary")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            list.push(json!(text));
            self.doc["harperDictionary"] = json!(list);
        }
        self.pop_editor();
        self.refresh_from_doc()?;
        Ok(text.to_string())
    }

    fn lookto_dest(&self) -> String {
        self.editors
            .iter()
            .rev()
            .find_map(|editor| match editor {
                LiveEditor::LookTo { dest } => Some(dest.clone()),
                _ => None,
            })
            .unwrap_or_else(|| "scroll".to_string())
    }

    fn lookto_command(&mut self, command: &str) -> Result<String, String> {
        if command == "lookTo.map.done" {
            self.editors.retain(|editor| {
                !matches!(editor, LiveEditor::LookTo { .. } | LiveEditor::LookToPie)
            });
            self.look_to_preview = false;
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok("Done".to_string());
        }
        if command == "lookTo.map.pie.done" {
            self.pop_editor();
            self.refresh_from_doc()?;
            return Ok("Done".to_string());
        }
        if command == "lookTo.map.pie.edit" {
            if !self
                .editors
                .iter()
                .any(|editor| matches!(editor, LiveEditor::LookTo { .. }))
            {
                return Err("Open a look-to editor first".to_string());
            }
            self.doc["lookToPieSlot"] = json!(-1);
            self.doc["lookToPiePlace"] = json!("full");
            self.open_lookto_pie();
            return Ok("Dial buttons".to_string());
        }
        if command == "lookTo.map.preview.toggle" {
            self.look_to_preview = !self.look_to_preview;
            self.editor_dirty = true;
            return Ok(if self.look_to_preview {
                "Look-to preview on".to_string()
            } else {
                "Look-to preview off".to_string()
            });
        }
        let dest = self.lookto_dest();
        if command == "lookTo.map.hub.toggle" {
            crate::settings_lookto::toggle_hub(&mut self.doc, &dest);
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok("Hub".to_string());
        }
        if command == "lookTo.map.outerDeadzone.toggle" {
            crate::settings_lookto::toggle_outer(&mut self.doc, &dest);
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok("Outer deadzone".to_string());
        }
        if let Some(mode) = command.strip_prefix("lookTo.map.mode.") {
            let mode = match mode {
                "vertical" => gazer_core::assist::LtsScrollMode::Vertical,
                "horizontal" => gazer_core::assist::LtsScrollMode::Horizontal,
                _ => gazer_core::assist::LtsScrollMode::Both,
            };
            crate::settings_lookto::set_mode(&mut self.doc, &dest, mode);
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok(mode_label(mode).to_string());
        }
        if let Some(rest) = command.strip_prefix("lookTo.map.border.") {
            if let Some(part) = rest.strip_suffix(".toggle") {
                crate::settings_lookto::toggle_part(&mut self.doc, &dest, part, true);
                self.editor_dirty = true;
                self.refresh_from_doc()?;
                return Ok(command.to_string());
            }
        }
        if let Some(rest) = command.strip_prefix("lookTo.map.fill.") {
            if let Some(part) = rest.strip_suffix(".toggle") {
                crate::settings_lookto::toggle_part(&mut self.doc, &dest, part, false);
                self.editor_dirty = true;
                self.refresh_from_doc()?;
                return Ok(command.to_string());
            }
        }
        if let Some(place) = command.strip_prefix("lookTo.map.pie.place.") {
            self.doc["lookToPiePlace"] = json!(place);
            self.editor_dirty = true;
            return Ok(place.to_string());
        }
        if let Some(count) = command.strip_prefix("lookTo.map.pie.count.") {
            if let Ok(n) = count.parse::<usize>() {
                crate::settings_lookto::set_pie_count(&mut self.doc, &dest, n);
                let slot = self
                    .doc
                    .get("lookToPieSlot")
                    .and_then(Value::as_i64)
                    .unwrap_or(-1);
                if slot >= n as i64 {
                    self.doc["lookToPieSlot"] = json!(-1);
                }
                self.editor_dirty = true;
                self.refresh_from_doc()?;
            }
            return Ok(count.to_string());
        }
        if let Some(slot) = command.strip_prefix("lookTo.map.pie.select.") {
            if let Ok(n) = slot.parse::<i64>() {
                let count = crate::settings_lookto::load_map(
                    &self.doc,
                    crate::settings_lookto::dest_from_id(&dest),
                )
                .pie
                .count as i64;
                let next = if n < 0 { -1 } else { n.clamp(0, count - 1) };
                self.doc["lookToPieSlot"] = json!(next);
                self.editor_dirty = true;
            }
            return Ok(slot.to_string());
        }
        if let Some(action) = command
            .strip_prefix("lookTo.map.pie.assign.")
            .or_else(|| command.strip_prefix("lookTo.map.pie.action."))
        {
            let slot = self
                .doc
                .get("lookToPieSlot")
                .and_then(Value::as_i64)
                .unwrap_or(-1) as i32;
            crate::settings_lookto::assign_pie_action(
                &mut self.doc,
                &dest,
                slot,
                crate::settings_lookto::action_from_id(action),
            );
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok(action.to_string());
        }
        if command == "lookTo.map.pie.reset" || command == "lookTo.map.pie.clear" {
            crate::settings_lookto::reset_pie(&mut self.doc, &dest);
            self.doc["lookToPieSlot"] = json!(0);
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok("Reset".to_string());
        }
        if command == "lookTo.map.pie.apply" {
            self.pop_editor();
            self.refresh_from_doc()?;
            return Ok("Done".to_string());
        }
        if command == "lookTo.map.pie.move.left" || command == "lookTo.map.pie.move.right" {
            let slot = self
                .doc
                .get("lookToPieSlot")
                .and_then(Value::as_i64)
                .unwrap_or(-1) as i32;
            let dir = if command.ends_with("right") { 1 } else { -1 };
            let next = crate::settings_lookto::move_pie_slot(&mut self.doc, &dest, slot, dir);
            self.doc["lookToPieSlot"] = json!(next);
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok(command.to_string());
        }
        if let Some(field) = command.strip_prefix("lookTo.map.nudge.") {
            crate::settings_lookto::nudge(&mut self.doc, &dest, field);
            self.editor_dirty = true;
            self.refresh_from_doc()?;
            return Ok(command.to_string());
        }
        if let Some(field) = command.strip_prefix("lookTo.map.edit.") {
            let settings = crate::settings_lookto::load_map(
                &self.doc,
                crate::settings_lookto::dest_from_id(&dest),
            );
            let seed = crate::settings_lookto::field_seed(&settings, field);
            if seed.is_empty() {
                return Ok(command.to_string());
            }
            self.editors.push(LiveEditor::Numpad {
                key: format!("lookTo.{field}"),
                buffer: seed,
                sequence: false,
            });
            self.editor_dirty = true;
            return Ok(field.to_string());
        }
        Ok(command.to_string())
    }

    fn clear_speech_key(&mut self) -> Result<String, String> {
        crate::tts::save_api_key("")?;
        self.api_key.clear();
        self.configure_speech();
        self.editor_dirty = true;
        Ok("API key cleared".to_string())
    }

    fn active_theme_color_key(&self) -> &'static str {
        if self.theme_assign_primary
            && json_text(&self.doc, "themeAssign") != "secondary"
            && json_text(&self.doc, "themeAssignTarget") != "secondary"
        {
            "customPrimaryColor"
        } else {
            "customSecondaryColor"
        }
    }

    fn theme_assign_command(&mut self, command: &str) -> Result<String, String> {
        let primary = command.ends_with(".primary");
        if let Some(LiveEditor::Color { key, buffer }) = self.color_editor().cloned() {
            if key == "customPrimaryColor" || key == "customSecondaryColor" {
                let _ = set_color(&mut self.doc, &key, &buffer);
            }
        }
        self.theme_assign_primary = primary;
        self.doc["themeAssign"] = json!(if primary { "primary" } else { "secondary" });
        let next_key = if primary {
            "customPrimaryColor"
        } else {
            "customSecondaryColor"
        };
        if let Some(LiveEditor::Color { key, buffer }) = self
            .editors
            .iter_mut()
            .rev()
            .find(|editor| matches!(editor, LiveEditor::Color { .. }))
        {
            *key = next_key.to_string();
            *buffer = swatch_color(&self.doc, next_key, "");
        }
        self.editor_dirty = true;
        self.refresh_from_doc()?;
        Ok(if primary {
            "Editing Primary".to_string()
        } else {
            "Editing Secondary".to_string()
        })
    }

    fn close_defaults_editor(&mut self) {
        self.defaults_choice_id.clear();
        self.defaults_draft_kind = crate::settings_defaults::DefaultsDraftKind::None;
        self.defaults_draft_on = false;
        self.defaults_draft_token.clear();
        self.defaults_draft_mask = 0;
        self.editors
            .retain(|editor| !matches!(editor, LiveEditor::DefaultsChoice));
        self.editor_dirty = true;
    }

    fn defaults_command(&mut self, command: &str) -> Result<String, String> {
        let rest = command.trim_start_matches("settings.defaults.");
        if rest == "search" {
            self.open_harper("search");
            return Ok("Search".to_string());
        }
        if rest == "filterMenu" {
            self.close_defaults_editor();
            let next = !self.bool("defaultsFilterMenu");
            self.doc["defaultsFilterMenu"] = json!(next);
            self.refresh_from_doc()?;
            return Ok("Filter".to_string());
        }
        if let Some(page) = rest.strip_prefix("filter.") {
            self.close_defaults_editor();
            self.doc["defaultsFilter"] = json!(page);
            self.doc["defaultsFilterMenu"] = json!(false);
            self.refresh_from_doc()?;
            return Ok(format!("Filter {page}"));
        }
        if rest == "selectAll" {
            let filter = json_text(&self.doc, "defaultsFilter");
            let filter = if filter.is_empty() { "All" } else { &filter };
            let picked: Vec<String> = SETTINGS_CATALOG
                .iter()
                .filter(|entry| catalog_entry_visible(entry, filter, &self.defaults_query))
                .map(|entry| entry.id.to_string())
                .collect();
            self.doc["defaultsPicked"] = json!(picked);
            self.refresh_from_doc()?;
            return Ok("Selected all".to_string());
        }
        if rest == "deselectAll" {
            self.doc["defaultsPicked"] = json!([]);
            self.refresh_from_doc()?;
            return Ok("Cleared selection".to_string());
        }
        if rest == "resetSelected" {
            let picked = picked_from_doc(&self.doc);
            if picked.is_empty() {
                return Ok("Select settings to reset".to_string());
            }
            gazer_core::reset_selected_settings(&mut self.doc, &picked);
            self.doc["defaultsPicked"] = json!([]);
            self.refresh_from_doc()?;
            return Ok(format!("Reset {} settings", picked.len()));
        }
        if let Some(id) = rest.strip_prefix("pick.") {
            let mut picked = picked_from_doc(&self.doc);
            if let Some(index) = picked.iter().position(|item| item == id) {
                picked.remove(index);
            } else {
                picked.push(id.to_string());
            }
            self.doc["defaultsPicked"] = json!(picked);
            self.refresh_from_doc()?;
            return Ok(format!("Pick {id}"));
        }
        if let Some(id) = rest.strip_prefix("edit.") {
            return self.edit_default_setting(id);
        }
        if let Some(value) = rest.strip_prefix("value.") {
            let Some((id, token)) = value.split_once('.') else {
                return Ok(command.to_string());
            };
            return self.apply_defaults_choice(id, token);
        }
        Ok(command.to_string())
    }

    fn edit_default_setting(&mut self, id: &str) -> Result<String, String> {
        if gazer_core::settings_catalog::find_catalog_entry(id).is_none() {
            return Err("Unknown setting".to_string());
        }
        if self.defaults_choice_id == id {
            self.close_defaults_editor();
            return Ok("Closed".to_string());
        }
        self.close_defaults_editor();
        self.doc["defaultsFilterMenu"] = json!(false);
        match crate::settings_defaults::editor_kind(id) {
            crate::settings_defaults::DefaultsEditorKind::Sequence => {
                self.open_array(id);
                Ok(format!("Edit {id}"))
            }
            crate::settings_defaults::DefaultsEditorKind::Number => {
                self.open_numpad(id);
                Ok(format!("Edit {id}"))
            }
            crate::settings_defaults::DefaultsEditorKind::Color => {
                self.open_color(id);
                Ok(format!("Color {id}"))
            }
            crate::settings_defaults::DefaultsEditorKind::LookTo => {
                let dest = match id {
                    "lookToMouse" => "mouse",
                    "lookToLeftStick" => "leftStick",
                    "lookToRightStick" => "rightStick",
                    _ => "scroll",
                };
                self.open_lookto(dest);
                Ok(format!("Look-to {dest}"))
            }
            crate::settings_defaults::DefaultsEditorKind::Bool => {
                self.defaults_choice_id = id.to_string();
                self.defaults_draft_kind = crate::settings_defaults::DefaultsDraftKind::Bool;
                self.defaults_draft_on =
                    crate::settings_defaults::bool_value(&self.doc, id).unwrap_or(false);
                self.editor_dirty = true;
                Ok(format!("Edit {id}"))
            }
            crate::settings_defaults::DefaultsEditorKind::Choice => {
                let devices: Vec<(String, String)> = self
                    .devices
                    .iter()
                    .map(|device| (device.key.clone(), device.name.clone()))
                    .collect();
                let choices = crate::settings_defaults::choices(&self.doc, id, &devices);
                if choices.is_empty() {
                    return Err("This setting has no editor".to_string());
                }
                self.defaults_choice_id = id.to_string();
                if id == "mousePickStyle" {
                    self.defaults_draft_kind = crate::settings_defaults::DefaultsDraftKind::Mask;
                    self.defaults_draft_mask = gazer_core::mouse_pick_flags(&self.doc) & 0b111;
                } else {
                    self.defaults_draft_kind = crate::settings_defaults::DefaultsDraftKind::Token;
                    self.defaults_draft_token = choices
                        .iter()
                        .find(|choice| choice.selected)
                        .map(|choice| choice.token.clone())
                        .unwrap_or_default();
                }
                self.editors.push(LiveEditor::DefaultsChoice);
                self.editor_dirty = true;
                Ok(format!("Edit {id}"))
            }
            crate::settings_defaults::DefaultsEditorKind::Page => {
                let Some(fragment) = crate::settings_defaults::page_fragment(id) else {
                    return Err("This setting has no editor".to_string());
                };
                self.pending_page = Some(fragment.to_string());
                Ok(fragment.to_string())
            }
        }
    }

    fn apply_defaults_choice(&mut self, id: &str, token: &str) -> Result<String, String> {
        if token == "cancel" {
            if !self.defaults_choice_id.is_empty() && id != self.defaults_choice_id {
                return Ok(token.to_string());
            }
            self.close_defaults_editor();
            return Ok("Cancel".to_string());
        }
        if token == "commit" {
            if id != self.defaults_choice_id {
                return Ok(token.to_string());
            }
            return self.commit_defaults_draft();
        }
        if id != self.defaults_choice_id {
            return Ok(token.to_string());
        }
        match self.defaults_draft_kind {
            crate::settings_defaults::DefaultsDraftKind::Bool => {
                if token != "flip" {
                    return Ok(token.to_string());
                }
                self.defaults_draft_on = !self.defaults_draft_on;
                self.editor_dirty = true;
                Ok(if self.defaults_draft_on { "On" } else { "Off" }.to_string())
            }
            crate::settings_defaults::DefaultsDraftKind::Mask => {
                let flag = crate::settings_defaults::mouse_pick_flag(token);
                if flag == 0 {
                    return Ok(token.to_string());
                }
                self.defaults_draft_mask = (self.defaults_draft_mask ^ flag) & 0b111;
                self.editor_dirty = true;
                Ok(token.to_string())
            }
            crate::settings_defaults::DefaultsDraftKind::Token => {
                let devices: Vec<(String, String)> = self
                    .devices
                    .iter()
                    .map(|device| (device.key.clone(), device.name.clone()))
                    .collect();
                let known = crate::settings_defaults::choices(&self.doc, id, &devices)
                    .iter()
                    .any(|choice| choice.token == token);
                if !known {
                    return Ok(token.to_string());
                }
                self.defaults_draft_token = token.to_string();
                self.editor_dirty = true;
                Ok(token.to_string())
            }
            crate::settings_defaults::DefaultsDraftKind::None => Ok(token.to_string()),
        }
    }

    fn commit_defaults_draft(&mut self) -> Result<String, String> {
        let id = self.defaults_choice_id.clone();
        if id.is_empty() {
            return Ok("Pick a value".to_string());
        }
        match self.defaults_draft_kind {
            crate::settings_defaults::DefaultsDraftKind::Bool => {
                let next = self.defaults_draft_on;
                crate::settings_defaults::assign_bool(&mut self.doc, &id, next);
                self.close_defaults_editor();
                self.refresh_from_doc()?;
                Ok(format!(
                    "{}: {}",
                    gazer_core::settings_catalog::find_catalog_entry(&id)
                        .map(|entry| entry.title)
                        .unwrap_or(id.as_str()),
                    if next { "ON" } else { "OFF" }
                ))
            }
            crate::settings_defaults::DefaultsDraftKind::Mask => {
                let note =
                    crate::settings_defaults::apply_mask(&mut self.doc, self.defaults_draft_mask);
                self.close_defaults_editor();
                self.refresh_from_doc()?;
                Ok(note)
            }
            crate::settings_defaults::DefaultsDraftKind::Token => {
                let token = self.defaults_draft_token.clone();
                if token.is_empty() {
                    return Err("Pick a value".to_string());
                }
                if id == "headPoseOrigin" && token == "set" {
                    self.pending_recenter = true;
                    self.close_defaults_editor();
                    return Ok("Recenter".to_string());
                }
                let note = crate::settings_defaults::apply_token(&mut self.doc, &id, &token)?;
                self.close_defaults_editor();
                self.refresh_from_doc()?;
                Ok(note)
            }
            crate::settings_defaults::DefaultsDraftKind::None => Ok("Pick a value".to_string()),
        }
    }

    fn host_command(&mut self, command: &str) -> Result<String, String> {
        match command {
            "settings.defaults.search" => {
                let open = self.live.compose_open;
                self.compose.borrow.begin_guest(open);
                if !open {
                    self.pending_page = Some("compose".to_string());
                }
                self.compose.sheet_dirty = true;
                Ok("Search".to_string())
            }
            "settings.defaults.selectAll" => {
                let filter = json_text(&self.doc, "defaultsFilter");
                let filter = if filter.is_empty() { "All" } else { &filter };
                let picked: Vec<String> = SETTINGS_CATALOG
                    .iter()
                    .filter(|entry| catalog_entry_visible(entry, filter, &self.defaults_query))
                    .map(|entry| entry.id.to_string())
                    .collect();
                self.doc["defaultsPicked"] = json!(picked);
                self.refresh_from_doc()?;
                Ok("Selected all".to_string())
            }
            "settings.defaults.deselectAll" => {
                self.doc["defaultsPicked"] = json!([]);
                self.refresh_from_doc()?;
                Ok("Cleared selection".to_string())
            }
            "settings.speech.output.refresh" => {
                self.devices = crate::audio_out::playback_devices();
                Ok("Outputs refreshed".to_string())
            }
            "settings.import" => self.open_settings_files(false),
            "settings.export" => self.open_settings_files(true),
            "settings.vigem.refresh" => {
                self.vigem_caption = crate::vigem::describe_install();
                Ok(self.vigem_caption.clone())
            }
            "settings.vigem.install" => crate::vigem_installer::start(),
            "settings.vigem.launchSetup" => crate::vigem_installer::launch_pending(),
            "settings.update.check" => crate::updater::check_now(),
            "settings.update.now" => crate::updater::update_now(),
            "settings.update.later" => crate::updater::update_later(),
            "settings.session.showSplash.play" => {
                self.pending_splash = true;
                Ok("Splash".to_string())
            }
            "openLogFolder" => open_log_folder(),
            "main_settings_head_pose" => {
                self.pending_page = Some("main_settings_head_pose".to_string());
                Ok("Head pose".to_string())
            }
            other
                if other.starts_with("settings.numpad.")
                    || other.starts_with("settings.array.")
                    || other.starts_with("settings.hex.")
                    || other.starts_with("settings.harper.key.")
                    || other.starts_with("lookTo.map.")
                    || other.starts_with("settings.speech.")
                    || other.starts_with("settings.color.") =>
            {
                self.editor_command(other)?.ok_or_else(|| other.to_string())
            }
            other => Ok(other.to_string()),
        }
    }

    fn open_settings_files(&mut self, export: bool) -> Result<String, String> {
        let open = self.live.compose_open;
        self.compose.borrow.begin_settings_files(open);
        if !open {
            self.pending_page = Some("compose".to_string());
        }
        self.compose
            .open_files(export, crate::compose::FileJob::Settings);
        Ok(if export {
            "Export settings".to_string()
        } else {
            "Import settings".to_string()
        })
    }

    pub fn import_settings_from(&mut self, path: &std::path::Path) -> Result<String, String> {
        let raw = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        if raw.trim().is_empty() {
            return Err("Import file is empty".to_string());
        }
        let incoming: Value = serde_json::from_str(&raw).map_err(|err| err.to_string())?;
        if incoming
            .get("schemaVersion")
            .and_then(Value::as_i64)
            .is_some_and(|version| version > 2)
        {
            return Err("Newer settings schema".to_string());
        }
        if !incoming.is_object() {
            return Err("Settings JSON root must be an object".to_string());
        }
        self.backup_settings();
        self.doc = incoming;
        self.refresh_from_doc()?;
        Ok("Imported settings".to_string())
    }

    pub fn export_settings_to(&mut self, path: &std::path::Path) -> Result<String, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let raw = serde_json::to_string_pretty(&self.doc).unwrap_or_else(|_| "{}".to_string());
        std::fs::write(path, raw).map_err(|err| err.to_string())?;
        Ok("Exported settings".to_string())
    }

    fn backup_settings(&self) {
        let Some(path) = settings::settings_file() else {
            return;
        };
        if path.is_file() {
            let bak = path.with_extension("json.bak");
            let _ = std::fs::copy(&path, bak);
        }
    }

    fn start_speech_link(&mut self) -> Result<String, String> {
        crate::clipboard::clear();
        self.clipboard.clear();
        self.editors
            .retain(|editor| !matches!(editor, LiveEditor::SpeechKey { .. }));
        if !cfg!(test) {
            let _ = open_url("https://elevenlabs.io/app/api/api-keys?quickstart=true");
        }
        self.editors.push(LiveEditor::SpeechLink {
            status: "Dwell Click, then Authorize in the browser".to_string(),
        });
        self.link_open = true;
        self.link_click = false;
        self.pending_close = Some("main_settings_host".to_string());
        self.editor_dirty = true;
        Ok("Create key".to_string())
    }

    pub fn configure_speech_public(&self) {
        self.configure_speech();
    }

    fn configure_speech(&self) {
        let mut config = crate::settings::speech_from_json(&self.raw, self.api_key.clone());
        if config.output_device_id.is_empty() {
            config.output_device_id = self.desktop.speech_output_id.clone();
        }
        config.output_device_id = crate::tts::resolve_output_device(&config.output_device_id);
        crate::tts::configure(config);
    }

    pub fn type_editor_text(&mut self, text: &str) {
        if self.editors.is_empty() {
            return;
        }
        for ch in text.chars() {
            match self.editors.last() {
                Some(LiveEditor::Numpad {
                    sequence, buffer, ..
                }) => {
                    if ch.is_ascii_digit()
                        || ch == '.'
                        || ch == '-'
                        || (*sequence && (ch == ',' || ch == ' '))
                    {
                        let next = format!("{buffer}{ch}");
                        self.set_top_buffer(&next);
                    }
                }
                Some(LiveEditor::Hex { buffer }) => {
                    if ch.is_ascii_hexdigit() && buffer.len() < 8 {
                        let next = format!("{buffer}{}", ch.to_ascii_uppercase());
                        self.set_top_buffer(&next);
                    }
                }
                Some(LiveEditor::Harper { draft, .. })
                | Some(LiveEditor::SpeechKey { buffer: draft })
                    if !ch.is_control() =>
                {
                    let next = format!("{draft}{ch}");
                    self.set_top_buffer(&next);
                }
                _ => {}
            }
        }
    }

    pub fn editor_backspace(&mut self) {
        let next = {
            let mut text = self.top_buffer();
            text.pop();
            text
        };
        if !self.editors.is_empty() {
            self.set_top_buffer(&next);
        }
    }

    pub fn editor_enter(&mut self) -> Result<String, String> {
        match self.editors.last() {
            Some(LiveEditor::Numpad { .. }) => self.numpad_command("settings.numpad.save"),
            Some(LiveEditor::Hex { .. }) => self.hex_command("settings.hex.save"),
            Some(LiveEditor::Array { .. }) => self.array_command("settings.array.save"),
            Some(LiveEditor::SpeechKey { .. }) => {
                self.speech_key_command("settings.speech.key.save")
            }
            Some(LiveEditor::Harper { .. }) => self.harper_command("settings.harper.key.save"),
            Some(LiveEditor::Color { .. }) => self.color_command("settings.color.save"),
            _ => Ok(String::new()),
        }
    }

    pub fn editor_escape(&mut self) {
        if !self.editors.is_empty() {
            self.pop_editor();
        }
    }

    fn refresh_from_doc(&mut self) -> Result<(), String> {
        self.raw = persist_settings_json(&self.doc);
        self.desktop = apply_desktop_settings(&DesktopSettings::default(), &self.raw);
        self.configure_speech();
        self.write_raw()
    }

    /// Qt `onSessionChanged` / `decorateHeadPosePage` `m_headPoseSeen`.
    ///
    /// First time Head is showing after it was hidden, discard the in-column
    /// editor. Leaving Head also discards. Returns true when the host must restamp.
    pub fn note_head_pose_session(&mut self, showing: bool) -> bool {
        if showing {
            if self.head_pose_seen {
                return false;
            }
            self.head_pose_seen = true;
            self.discard_head_pose_editor();
            return true;
        }
        self.head_pose_seen = false;
        let column = json_text(&self.doc, "headPoseColumn");
        let open = !json_text(&self.doc, "headPoseEditId").is_empty()
            || (!column.is_empty() && column != "axes");
        if !open {
            return false;
        }
        self.discard_head_pose_editor();
        true
    }

    /// Qt `onSessionChanged`: Head discard, speech-link abandon, defaults popup drop.
    pub fn note_settings_session(
        &mut self,
        showing_head: bool,
        speech_link_open: bool,
        defaults_choice_open: bool,
    ) -> bool {
        let mut dirty = self.note_head_pose_session(showing_head);
        if self.link_open && !speech_link_open {
            self.link_open = false;
            self.link_click = false;
            self.editors
                .retain(|editor| !matches!(editor, LiveEditor::SpeechLink { .. }));
            self.editor_dirty = true;
            dirty = true;
        }
        let defaults_open = self
            .editors
            .iter()
            .any(|editor| matches!(editor, LiveEditor::DefaultsChoice));
        if defaults_open
            && !defaults_choice_open
            && self.defaults_draft_kind != crate::settings_defaults::DefaultsDraftKind::Bool
        {
            self.close_defaults_editor();
            dirty = true;
        }
        dirty
    }

    fn discard_head_pose_editor(&mut self) {
        self.curve_scrub = false;
        self.head_point_index = 0;
        if let Some(object) = self.doc.as_object_mut() {
            object.remove("headPoseEditId");
            object.insert("headPoseColumn".to_string(), json!("axes"));
            object.remove("headPosePointIndex");
            object.remove("headPoseCmdPage");
        }
        self.editor_dirty = true;
    }

    #[cfg(test)]
    pub fn persisted_raw(&self) -> &str {
        &self.raw
    }

    #[cfg(test)]
    fn write_raw(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Owned stamp fields for `PageStack`.
#[derive(Clone, Debug, Default)]
pub struct SettingsStamp {
    pub doc: Value,
    pub defaults_query: String,
    pub defaults_picked: Vec<String>,
    pub head_edit_id: String,
    pub head_column: String,
    pub head_cmd_page: usize,
    pub api_key: String,
    pub vigem_caption: String,
    pub devices: Vec<PlaybackDevice>,
    pub defaults_choice_id: String,
    pub defaults_draft_kind: crate::settings_defaults::DefaultsDraftKind,
    pub defaults_draft_on: bool,
    pub update_status: String,
    pub update_note: String,
    pub update_title: String,
    pub update_now: String,
}

impl SettingsStamp {
    pub fn live(&self) -> SettingsLive<'_> {
        SettingsLive {
            doc: &self.doc,
            defaults_query: &self.defaults_query,
            defaults_picked: &self.defaults_picked,
            head_edit_id: &self.head_edit_id,
            head_column: &self.head_column,
            head_cmd_page: self.head_cmd_page,
            api_key: &self.api_key,
            vigem_caption: &self.vigem_caption,
            devices: &self.devices,
            update_status: if self.update_status.is_empty() {
                "Gazer"
            } else {
                &self.update_status
            },
            update_note: &self.update_note,
            update_title: if self.update_title.is_empty() {
                "Update available"
            } else {
                &self.update_title
            },
            update_now: if self.update_now.is_empty() {
                "Close"
            } else {
                &self.update_now
            },
        }
    }

    pub fn stamp_defaults(&self, doc: &mut gazer_core::page::PageDocument) {
        if self.defaults_draft_kind == crate::settings_defaults::DefaultsDraftKind::Bool
            && !self.defaults_choice_id.is_empty()
        {
            crate::settings_defaults::stamp_bool_row(
                doc,
                &self.defaults_choice_id,
                self.defaults_draft_on,
            );
        }
    }
}

fn picked_from_doc(doc: &Value) -> Vec<String> {
    crate::settings_defaults::picked_ids(doc)
}

fn json_text(doc: &Value, key: &str) -> String {
    doc.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn speech_model_of(doc: &Value) -> String {
    let model = json_text(doc, "speechModel");
    if model.is_empty() {
        "sapi".to_string()
    } else {
        model
    }
}

fn style_key(name: &str) -> String {
    name.trim()
        .trim_matches(|ch| ch == '[' || ch == ']')
        .to_ascii_lowercase()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &text[i + 1..i + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn numpad_title(key: &str) -> String {
    match key {
        "dwellMs" | "dwellSequence" => "Standard dwell".to_string(),
        "rapidDwellMs" | "rapidDwellSequence" => "Rapid dwell".to_string(),
        "colorAlpha" => "Opacity".to_string(),
        other => format!("Edit {other}"),
    }
}

#[cfg(test)]
fn find_cell<'a>(
    page: &'a gazer_core::page::PageDocument,
    id: &str,
) -> Option<&'a gazer_core::page::PageCell> {
    fn walk<'a>(
        grid: &'a gazer_core::page::PageGrid,
        id: &str,
    ) -> Option<&'a gazer_core::page::PageCell> {
        if let Some(cell) = grid.cells.iter().find(|cell| cell.leaf.id == id) {
            return Some(cell);
        }
        for child in &grid.sub_grids {
            if let Some(cell) = walk(child, id) {
                return Some(cell);
            }
        }
        None
    }
    page.grids.iter().find_map(|grid| walk(grid, id))
}

fn find_cell_mut<'a>(
    page: &'a mut gazer_core::page::PageDocument,
    id: &str,
) -> Option<&'a mut gazer_core::page::PageCell> {
    fn walk<'a>(
        grid: &'a mut gazer_core::page::PageGrid,
        id: &str,
    ) -> Option<&'a mut gazer_core::page::PageCell> {
        if let Some(index) = grid.cells.iter().position(|cell| cell.leaf.id == id) {
            return Some(&mut grid.cells[index]);
        }
        for child in grid.sub_grids.iter_mut() {
            if let Some(cell) = walk(child, id) {
                return Some(cell);
            }
        }
        None
    }
    for grid in page.grids.iter_mut() {
        if let Some(cell) = walk(grid, id) {
            return Some(cell);
        }
    }
    None
}

fn mode_label(mode: gazer_core::assist::LtsScrollMode) -> &'static str {
    match mode {
        gazer_core::assist::LtsScrollMode::Vertical => "Vertical",
        gazer_core::assist::LtsScrollMode::Horizontal => "Horizontal",
        gazer_core::assist::LtsScrollMode::Both => "Both",
    }
}

fn clipboard_api_key(text: &str) -> String {
    let mut value = text.trim().to_string();
    if value.len() >= 2 {
        let bytes = value.as_bytes();
        let quoted = (bytes[0] == b'"' && bytes[value.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[value.len() - 1] == b'\'');
        if quoted {
            value = value[1..value.len() - 1].trim().to_string();
        }
    }
    value.chars().filter(|ch| !ch.is_whitespace()).collect()
}

fn looks_like_api_key(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("sk_") else {
        return false;
    };
    rest.len() >= 20
        && rest
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map_err(|err| err.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
        Ok(())
    }
}

fn open_log_folder() -> Result<String, String> {
    let dir = crate::paths::user_root().join("logs");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }
    Ok(dir.display().to_string())
}

impl Session {
    #[cfg(not(test))]
    fn write_raw(&self) -> Result<(), String> {
        let Some(path) = settings::settings_file() else {
            return Ok(());
        };
        write_settings_file(&path, &self.raw)
    }

    fn bool(&self, key: &str) -> bool {
        self.doc.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    fn preset(&self) -> Option<&'static Pack> {
        let sequence = self.dwell_steps();
        [&SLOW, &NORMAL, &FAST]
            .into_iter()
            .find(|pack| pack.sequence == sequence.as_slice())
    }

    #[allow(dead_code)]
    fn dwell_preset_command(&mut self, name: &str) -> Result<String, String> {
        let pack = match name {
            "slow" => SLOW,
            "normal" => NORMAL,
            "fast" => FAST,
            "custom" | "custom.save" | "custom.restore" => {
                return Ok("Custom timing stays on the Qt form".to_string());
            }
            _ => return Ok(name.to_string()),
        };
        self.desktop.dwell_sequence = pack.sequence.to_vec();
        self.desktop.rapid_dwell_sequence = pack.rapid.to_vec();
        self.desktop.mouse_move_dwell_ms = pack.mouse;
        self.desktop.mag_pick_dwell_ms = pack.mag;
        self.desktop.dwell_grace_ms = pack.blink;
        self.put_all(&[
            ("dwellSequence", json!(pack.sequence)),
            ("rapidDwellSequence", json!(pack.rapid)),
            ("mouseMoveDwellMs", json!(pack.mouse)),
            ("magPickDwellMs", json!(pack.mag)),
            ("dwellGraceMs", json!(pack.blink)),
        ])?;
        Ok(format!("Dwell: {name}"))
    }

    #[allow(dead_code)]
    fn flip_bool(&mut self, key: &str) -> Result<String, String> {
        let next = !self.bool(key);
        self.put(key, json!(next))?;
        Ok(format!("{key} {}", if next { "on" } else { "off" }))
    }

    #[allow(dead_code)]
    fn nudge(&mut self, rest: &str) -> Result<String, String> {
        let (key, dir) = if let Some(key) = rest.strip_suffix(".inc") {
            (key, 1.0)
        } else if let Some(key) = rest.strip_suffix(".dec") {
            (key, -1.0)
        } else {
            return Ok(rest.to_string());
        };
        let step = if key.ends_with("Ms") { 20.0 } else { 1.0 };
        let next = self.doc.get(key).and_then(Value::as_f64).unwrap_or(0.0) + dir * step;
        let value = if key.ends_with("Ms") || next.fract() == 0.0 {
            json!(next as i64)
        } else {
            json!(next)
        };
        self.put(key, value)?;
        Ok(format!("{key} {}", self.label(key)))
    }

    #[allow(dead_code)]
    fn put(&mut self, key: &str, value: Value) -> Result<(), String> {
        self.put_all(&[(key, value)])
    }

    #[allow(dead_code)]
    fn put_all(&mut self, pairs: &[(&str, Value)]) -> Result<(), String> {
        for (key, value) in pairs {
            self.doc[*key] = value.clone();
            self.raw = splice(&self.raw, key, value);
        }
        let Some(path) = settings::settings_file() else {
            return Err("AppData is not set".to_string());
        };
        write_settings_file(&path, &self.raw)
    }
}

fn style_from_flags(flags: (bool, bool, bool)) -> gazer_core::page::ProgressStyle {
    gazer_core::page::ProgressStyle {
        radial: flags.0,
        pie: flags.1,
        fill: flags.2,
        fill_dir: gazer_core::page::FillDir::Center,
    }
}

fn splice(document: &str, key: &str, value: &Value) -> String {
    let rendered = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());
    let needle = format!("\"{key}\"");
    if let Some(at) = document.find(&needle) {
        let colon = skip_ws(document, at + needle.len());
        if document.as_bytes().get(colon) == Some(&b':') {
            let value_at = skip_ws(document, colon + 1);
            let end = json_value_end(document, value_at);
            return format!("{}{rendered}{}", &document[..value_at], &document[end..]);
        }
    }
    let Some(end) = document.rfind('}') else {
        return format!("{{\"{key}\": {rendered}}}");
    };
    let head = document[..end].trim_end();
    let comma = head
        .chars()
        .rev()
        .find(|ch| !ch.is_whitespace())
        .is_some_and(|ch| ch != '{');
    format!(
        "{head}{} \"{key}\": {rendered}\n{}",
        if comma { "," } else { "" },
        &document[end..]
    )
}

fn skip_ws(text: &str, mut index: usize) -> usize {
    let bytes = text.as_bytes();
    while index < bytes.len() && matches!(bytes[index], b' ' | b'\n' | b'\r' | b'\t') {
        index += 1;
    }
    index
}

fn json_value_end(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    if start >= bytes.len() {
        return start;
    }
    match bytes[start] {
        b'"' => string_end(bytes, start),
        b'{' | b'[' => nested_end(bytes, start),
        _ => {
            let mut index = start;
            while index < bytes.len()
                && !matches!(
                    bytes[index],
                    b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
                )
            {
                index += 1;
            }
            index
        }
    }
}

fn string_end(bytes: &[u8], start: usize) -> usize {
    let mut index = start + 1;
    while index < bytes.len() {
        if bytes[index] == b'\\' {
            index += 2;
            continue;
        }
        if bytes[index] == b'"' {
            return index + 1;
        }
        index += 1;
    }
    bytes.len()
}

fn nested_end(bytes: &[u8], start: usize) -> usize {
    let mut depth = 0;
    let mut in_string = false;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
        index += 1;
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_splice_changes_one_key_and_leaves_the_other_line() {
        let raw = "{\n  \"scanGraceMs\": 100,\n  \"dwellMs\": 800\n}\n";
        let next = splice(raw, "scanGraceMs", &json!(120));
        assert!(next.contains("\"scanGraceMs\": 120"));
        assert!(next.contains("\"dwellMs\": 800"));
        assert!(!next.contains("\"scanGraceMs\": 100"));
    }

    #[test]
    fn live_desktop_settings_drive_scan_and_dwell() {
        let mut session = Session {
            assist: Assist {
                look_to_scroll: false,
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            live: LiveBind::default(),
            doc: Value::Object(serde_json::Map::new()),
            raw: String::new(),
            desktop: gazer_core::DesktopSettings::default(),
            expanded: false,
            editors: Vec::new(),
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            pending_page: None,
            pending_splash: false,
            compose: crate::compose::ComposeState::default(),
            board_actions: false,
            history_open: false,
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
            defaults_query: String::new(),
            defaults_choice_id: String::new(),
            defaults_draft_kind: crate::settings_defaults::DefaultsDraftKind::None,
            defaults_draft_on: false,
            defaults_draft_token: String::new(),
            defaults_draft_mask: 0,
            theme_assign_primary: true,
            head_point_index: 0,
            look_to_preview: false,
            curve_scrub: false,
            head_pose_seen: false,
            clipboard: String::new(),
            api_key: String::new(),
            devices: crate::audio_out::playback_devices(),
            vigem_caption: crate::vigem::describe_install(),
            link_open: false,
            link_click: false,
            pending_close: None,
            volume: crate::volume::SystemVolume::mock(),
        };
        let desktop = gazer_core::DesktopSettings {
            scan_grace_ms: 180,
            dwell_sequence: vec![900, 300],
            ..gazer_core::DesktopSettings::default()
        };
        session.apply_desktop(&desktop);
        assert_eq!(session.scan_ms(), 180);
        assert_eq!(session.dwell_steps(), vec![900, 300]);
    }

    #[test]
    fn visible_when_props_cover_expanded_and_dwell_suspend() {
        let mut session = Session {
            assist: Assist {
                look_to_scroll: false,
                look_to_mouse: false,
                look_to_left: false,
                look_to_right: false,
                magnifier: false,
                mag_pick: false,
                reticle: false,
                combo_mouse: false,
                gaze_follow: false,
                dwell_suspend: false,
                click_loop: false,
            },
            frame: Frame {
                shift: false,
                shift_locked: false,
                ctrl: false,
                ctrl_locked: false,
                alt: false,
                alt_locked: false,
                win: false,
                win_locked: false,
                left: false,
                middle: false,
                right: false,
                any_mod: false,
            },
            live: LiveBind::default(),
            doc: Value::Object(serde_json::Map::new()),
            raw: String::new(),
            desktop: gazer_core::DesktopSettings::default(),
            expanded: false,
            editors: Vec::new(),
            pending_recenter: false,
            pending_editor: false,
            pending_scroll: None,
            pending_page: None,
            pending_splash: false,
            compose: crate::compose::ComposeState::default(),
            board_actions: false,
            history_open: false,
            predictions: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            editor_dirty: false,
            defaults_query: String::new(),
            defaults_choice_id: String::new(),
            defaults_draft_kind: crate::settings_defaults::DefaultsDraftKind::None,
            defaults_draft_on: false,
            defaults_draft_token: String::new(),
            defaults_draft_mask: 0,
            theme_assign_primary: true,
            head_point_index: 0,
            look_to_preview: false,
            curve_scrub: false,
            head_pose_seen: false,
            clipboard: String::new(),
            api_key: String::new(),
            devices: crate::audio_out::playback_devices(),
            vigem_caption: crate::vigem::describe_install(),
            link_open: false,
            link_click: false,
            pending_close: None,
            volume: crate::volume::SystemVolume::mock(),
        };
        assert!(!session.prop("expanded"));
        assert!(!session.prop("dwellSuspend"));
        session.set_expanded(true);
        session.toggle("dwellSuspend");
        assert!(session.prop("expanded"));
        assert!(session.prop("dwellSuspend"));
        assert!(!session.prop("missing"));
    }

    #[test]
    fn live_and_settings_binds_cover_the_parity_tokens() {
        let mut session = Session::blank();
        session.frame.left = true;
        assert!(session.prop("mouse.anyHold"));
        session.set_look_to_scroll(true);
        assert!(session.prop("toggleLookToScroll"));
        session.live.look_scroll_suspended = true;
        assert!(session.prop("lookToScroll.suspended"));
        session.live.combo_drag = true;
        assert!(session.prop("comboMouse.drag"));
        session.live.left_drag = true;
        assert!(session.prop("mouseLeftDrag"));
        assert!(session.prop("leftDragFrom"));
        assert!(session.prop("leftDragTo"));
        assert!(session.prop("mouseMoveMagPickCenter"));
        session.live.compose_open = true;
        session.live.compose_speaking = true;
        session.live.compose_busy = true;
        assert!(session.prop("compose.open"));
        assert!(session.prop("compose.speaking"));
        assert!(session.prop("compose.busy"));
        session.compose.naming = crate::compose::NameCapture::Topic;
        session.compose.draft.picking_icons = true;
        assert!(session.prop("compose.nameEdit"));
        assert!(session.prop("compose.editIcons"));
        session.doc = json!({
            "speechStyle": "[Happy]",
            "speechModel": "eleven_v4",
            "elevenVoiceId": "voice-1",
            "harperDialect": "British",
            "themeBrightness": 3,
            "themeAssign": "secondary",
            "headPoseChartAxis": "pitch",
            "headPoseMaps": [{
                "id": "m1",
                "enabled": true,
                "source": "yaw",
                "dest": "command",
                "command": "compose.speak"
            }],
            "headPoseEditId": "m1",
            "speechOutputId": "dev-1"
        });
        session.desktop.eleven_favorite_voice_ids = vec!["voice-1".to_string()];
        session.compose.style_favorites = vec!["Happy".to_string()];
        assert!(session.prop("compose.styleOn"));
        assert!(session.prop("compose.style.Happy"));
        assert!(session.prop("compose.favStyle.Happy"));
        assert!(session.prop("speech.voice.voice-1"));
        assert!(session.prop("speech.fav.voice-1"));
        assert!(session.prop("eleven_v4"));
        assert!(session.prop("settings.speech.model.eleven_v4"));
        assert!(!session.prop("sapi"));
        assert!(session.prop("settings.harper.dialect.British"));
        assert!(session.prop("theme.brightness.3"));
        assert!(session.prop("settings.theme.assign.secondary"));
        assert!(session.prop("settings.speech.output.dev-1"));
        assert!(session.prop("headPose.chart.axis.pitch"));
        assert!(session.prop("headPose.map.dest.command"));
        assert!(session.prop("headPose.map.command.compose.speak"));
        assert!(session.prop("command"));
        assert!(session.prop("headPose.map.enabled"));
        assert!(!session.prop("!compose.open"));
        session.doc["speechModel"] = json!("eleven_v4_turbo");
        assert!(session.prop("eleven_v4_turbo"));
        session.doc["lookToPiePlace"] = json!("tl");
        session.doc["lookToPieSlot"] = json!(0);
        session.doc["lookToMaps"] = json!({ "scroll": { "pieCount": 5 } });
        assert!(session.prop("lookTo.map.pie.place.tl"));
        assert!(session.prop("lookTo.map.pie.count.5"));
        assert!(session.prop("lookTo.map.pie.slot.0"));
        assert!(session.prop("lookTo.map.pie.action.faster"));
    }

    #[test]
    fn settings_toggle_step_theme_and_reset() {
        let mut session = Session::blank();
        session.setting("settings.hover.custom.toggle").unwrap();
        assert!(session.prop("settings.hover.custom.toggle"));
        session.setting("settings.nudge.scanGraceMs.inc").unwrap();
        assert_eq!(session.label("scanGraceMs"), "120 ms");
        session.setting("theme.dark").unwrap();
        session.setting("theme.light").unwrap();
        assert!(session.prop("theme.light"));
        session.setting("settings.reset").unwrap();
        assert!(session.prop("theme.dark"));
        session.setting("settings.edit.scanGraceMs").unwrap();
        assert!(session.editor_page().is_some());
        session.setting("settings.numpad.clear").unwrap();
        session.setting("settings.numpad.digit.2").unwrap();
        session.setting("settings.numpad.digit.0").unwrap();
        session.setting("settings.numpad.digit.0").unwrap();
        session.setting("settings.numpad.save").unwrap();
        assert_eq!(session.label("scanGraceMs"), "200 ms");
    }

    #[test]
    fn color_picker_uses_the_full_palette_and_keeps_alpha() {
        let mut session = Session::blank();
        session
            .setting("settings.edit.color.customPrimaryColor")
            .unwrap();
        session.setting("settings.color.nudge.a.dec").unwrap();
        session.setting("settings.color.palette.0").unwrap();
        let draft = session.color_draft().unwrap().to_string();
        assert!(draft.starts_with('#') && draft.len() == 9, "{draft}");
        session.setting("settings.color.field.right").unwrap();
        session.setting("settings.color.save").unwrap();
        let saved = session
            .settings_doc()
            .get("customPrimaryColor")
            .and_then(|value| value.as_str())
            .unwrap();
        assert!(saved.starts_with('#'));
    }

    #[test]
    fn dwell_array_editor_adds_and_saves_steps() {
        let mut session = Session::blank();
        session.setting("settings.edit.dwellMs").unwrap();
        let page = session.editor_page().unwrap();
        assert_eq!(page.id, LIVE_ARRAY);
        session.setting("settings.array.add").unwrap();
        session.setting("settings.array.nudge.0.inc").unwrap();
        session.setting("settings.array.save").unwrap();
        let steps = session
            .settings_doc()
            .get("dwellSequence")
            .and_then(Value::as_array)
            .unwrap();
        assert!(steps.len() >= 2);
        assert_eq!(steps[0].as_i64(), Some(850));
    }

    #[test]
    fn hex_keyboard_edits_the_color_draft() {
        let mut session = Session::blank();
        session
            .setting("settings.edit.color.customPrimaryColor")
            .unwrap();
        session.setting("settings.color.editHex").unwrap();
        assert_eq!(session.editor_page().unwrap().id, LIVE_HEX);
        session.setting("settings.hex.clear").unwrap();
        for digit in ["1", "E", "9", "7", "F", "3"] {
            session
                .setting(&format!("settings.hex.digit.{digit}"))
                .unwrap();
        }
        session.setting("settings.hex.save").unwrap();
        assert_eq!(session.color_draft(), Some("#1E97F3"));
        session.setting("settings.color.save").unwrap();
        assert_eq!(
            session
                .settings_doc()
                .get("customPrimaryColor")
                .and_then(Value::as_str),
            Some("#1E97F3")
        );
    }

    #[test]
    fn defaults_reset_selected_keeps_unpicked_keys() {
        let mut session = Session::blank();
        session.doc = json!({
            "scanGraceMs": 400,
            "dwellGraceMs": 50,
            "defaultsPicked": ["scanGraceMs"]
        });
        session.setting("settings.defaults.resetSelected").unwrap();
        assert!(session.settings_doc().get("scanGraceMs").is_none());
        assert_eq!(session.settings_doc()["dwellGraceMs"], json!(50));
    }

    #[test]
    fn live_lens_stays_off_when_only_mag_pick_is_enabled() {
        let mut session = Session::blank();
        session.assist.mag_pick = true;
        session.assist.magnifier = false;
        assert!(!session.show_magnifier());
        session.assist.magnifier = true;
        assert!(session.show_magnifier());
    }

    #[test]
    fn editor_boards_are_centered_and_themed() {
        let mut session = Session::blank();
        session.setting("settings.edit.scanGraceMs").unwrap();
        let numpad = session.editor_page().unwrap();
        assert_eq!(numpad.id, LIVE_NUMPAD);
        assert_eq!(numpad.grids[0].size.x.value, 560.0);
        assert_eq!(numpad.grids[0].style.background, "bgMain");
        session.setting("settings.numpad.cancel").unwrap();
        session
            .setting("settings.edit.color.customPrimaryColor")
            .unwrap();
        let color = session.editor_page().unwrap();
        assert_eq!(color.id, LIVE_COLOR);
        assert_eq!(color.grids[0].anchor, gazer_core::page::PageAnchor::Center);
        assert_eq!(color.grids[0].style.background, "bgMain");
    }

    #[test]
    fn clipboard_round_trip_keeps_the_copied_text() {
        let mut session = Session::blank();
        session.set_clipboard("copied-phrase");
        assert_eq!(session.clipboard(), "copied-phrase");
    }

    #[test]
    fn settings_import_and_export_open_the_file_browser() {
        let mut session = Session::blank();
        assert_eq!(
            session.setting("settings.import").unwrap(),
            "Import settings"
        );
        assert_eq!(
            session.compose().open_sheet.as_deref(),
            Some(gazer_core::LIVE_FILES)
        );
        assert!(!session.compose().files_export);
        assert_eq!(
            session.compose().files_job,
            crate::compose::FileJob::Settings
        );
        session.compose_mut().close_sheet();
        assert_eq!(
            session.setting("settings.export").unwrap(),
            "Export settings"
        );
        assert!(session.compose().files_export);
        assert_eq!(session.compose().files_name, "gazer-settings.json");
    }

    #[test]
    fn speech_link_key_opens_the_click_cancel_flow() {
        let mut session = Session::blank();
        session.set_clipboard("old");
        session.setting("settings.speech.editKey").unwrap();
        assert_eq!(
            session.setting("settings.speech.linkKey").unwrap(),
            "Create key"
        );
        assert!(session.editor_page().is_some());
        assert!(session.clipboard().is_empty());
        let page = session.editor_page().unwrap();
        assert_eq!(page.id, LIVE_SPEECH_LINK);
        assert!(page.grids[0]
            .cells
            .iter()
            .any(|cell| cell.leaf.label == "Click"));
        session.set_clipboard("sk_0123456789abcdef0123");
        assert!(session.poll_speech_link().is_none());
        session.note_link_click();
        assert_eq!(session.poll_speech_link().as_deref(), Some("Saved key"));
        session.setting("settings.speech.editKey").unwrap();
        session.setting("settings.speech.linkKey").unwrap();
        session.setting("settings.speech.linkCancel").unwrap();
        assert!(session.editor_page().is_none());
    }

    fn reload_doc(session: &Session) -> Session {
        let raw = serde_json::to_string(session.settings_doc()).unwrap();
        let mut next = Session::blank();
        next.doc = serde_json::from_str(&raw).unwrap();
        next.raw = raw.clone();
        next.desktop = apply_desktop_settings(&DesktopSettings::default(), &raw);
        next
    }

    #[test]
    fn speech_clear_key_and_theme_assign_update_live_state() {
        let mut session = Session::blank();
        crate::tts::save_api_key("sk_0123456789abcdef0123").unwrap();
        session.api_key = "sk_0123456789abcdef0123".to_string();
        assert!(session.prop("settings.speech.hasKey"));
        session.setting("settings.speech.clearKey").unwrap();
        assert!(!session.prop("speech.hasKey"));
        assert!(session.api_key.is_empty());
        assert!(crate::tts::load_api_key().is_empty());

        assert!(session.prop("settings.theme.assign.primary"));
        session
            .setting("settings.edit.color.customPrimaryColor")
            .unwrap();
        session.setting("settings.theme.assign.secondary").unwrap();
        assert!(session.prop("settings.theme.assign.secondary"));
        assert!(!session.prop("settings.theme.assign.primary"));
        session.setting("settings.color.palette.0").unwrap();
        session.setting("settings.color.save").unwrap();
        assert!(session
            .settings_doc()
            .get("customSecondaryColor")
            .and_then(Value::as_str)
            .is_some());
        let reloaded = reload_doc(&session);
        assert_eq!(
            reloaded
                .settings_doc()
                .get("themeAssign")
                .and_then(Value::as_str),
            Some("secondary")
        );
    }

    #[test]
    fn defaults_sub_editor_filters_picks_and_commits_drafts() {
        let mut session = Session::blank();
        session.doc = json!({
            "scanGraceMs": 400,
            "composePredictions": true,
            "themeAppearance": "dark"
        });
        session.setting("settings.defaults.filterMenu").unwrap();
        assert!(session.prop("settings.defaults.filterMenu"));
        session.setting("settings.defaults.filter.Speak").unwrap();
        assert!(session.prop("settings.defaults.filter.Speak"));
        assert!(!session.prop("settings.defaults.filterMenu"));
        session
            .setting("settings.defaults.pick.composePredictions")
            .unwrap();
        assert!(session.prop("settings.defaults.pick.composePredictions"));
        session.setting("settings.defaults.selectAll").unwrap();
        session.setting("settings.defaults.deselectAll").unwrap();
        assert!(!session.prop("settings.defaults.pick.composePredictions"));

        session
            .setting("settings.defaults.edit.composePredictions")
            .unwrap();
        assert!(session.prop("settings.defaults.draft.composePredictions"));
        session
            .setting("settings.defaults.value.composePredictions.flip")
            .unwrap();
        assert!(!session.prop("settings.defaults.draft.composePredictions"));
        session
            .setting("settings.defaults.value.composePredictions.commit")
            .unwrap();
        assert_eq!(session.settings_doc()["composePredictions"], json!(false));

        session
            .setting("settings.defaults.edit.themeAppearance")
            .unwrap();
        assert_eq!(
            session.editor_page().unwrap().id,
            crate::settings_defaults::LIVE_DEFAULTS_CHOICE
        );
        session
            .setting("settings.defaults.value.themeAppearance.light")
            .unwrap();
        assert!(session.prop("settings.defaults.draft.themeAppearance.light"));
        session
            .setting("settings.defaults.value.themeAppearance.commit")
            .unwrap();
        assert_eq!(session.settings_doc()["themeAppearance"], json!("light"));

        session
            .setting("settings.defaults.edit.scanGraceMs")
            .unwrap();
        session.setting("settings.numpad.clear").unwrap();
        session.setting("settings.numpad.digit.2").unwrap();
        session.setting("settings.numpad.digit.0").unwrap();
        session.setting("settings.numpad.digit.0").unwrap();
        session.setting("settings.numpad.save").unwrap();
        let reloaded = reload_doc(&session);
        assert_eq!(reloaded.settings_doc()["scanGraceMs"], json!(200));
        assert_eq!(reloaded.settings_doc()["themeAppearance"], json!("light"));
        assert_eq!(reloaded.settings_doc()["composePredictions"], json!(false));
    }

    #[test]
    fn look_to_map_and_pie_editor_persist_and_light_binds() {
        let mut session = Session::blank();
        session.setting("lookTo.edit.scroll").unwrap();
        session.setting("lookTo.map.hub.toggle").unwrap();
        assert!(!session.prop("lookTo.map.hub"));
        session.setting("lookTo.map.outerDeadzone.toggle").unwrap();
        assert!(session.prop("lookTo.map.outerDeadzone"));
        session.setting("lookTo.map.mode.vertical").unwrap();
        assert!(session.prop("lookTo.map.mode.vertical"));
        session.setting("lookTo.map.nudge.hub.inc").unwrap();
        session.setting("lookTo.map.nudge.deadzone.inc").unwrap();
        session.setting("lookTo.map.preview.toggle").unwrap();
        assert!(session.prop("lookTo.map.preview"));
        session.setting("lookTo.map.pie.edit").unwrap();
        session.setting("lookTo.map.pie.count.4").unwrap();
        session.setting("lookTo.map.pie.place.tl").unwrap();
        session.setting("lookTo.map.pie.select.1").unwrap();
        session.setting("lookTo.map.pie.assign.reset").unwrap();
        assert!(session.prop("lookTo.map.pie.count.4"));
        assert!(session.prop("lookTo.map.pie.place.tl"));
        assert!(session.prop("lookTo.map.pie.slot.1"));
        assert!(session.prop("lookTo.map.pie.action.reset"));
        let page = session.editor_page().unwrap();
        let caption = find_cell(&page, "pie_view")
            .map(|cell| cell.leaf.caption.clone())
            .unwrap_or_default();
        assert!(caption.starts_with("tl|1|"), "{caption}");
        session.setting("lookTo.map.pie.reset").unwrap();
        session.setting("lookTo.map.pie.done").unwrap();
        session.setting("lookTo.map.done").unwrap();

        let reloaded = reload_doc(&session);
        let map = reloaded.look_to_map_settings(gazer_core::assist::LookToDest::Scroll);
        assert!(!map.hub_enabled);
        assert!(map.outer_deadzone_enabled);
        assert_eq!(map.axis_mode, gazer_core::assist::LtsScrollMode::Vertical);
        assert_eq!(map.pie.count, 5);
        assert_eq!(
            reloaded
                .settings_doc()
                .get("lookToMaps")
                .and_then(|maps| maps.get("scroll"))
                .and_then(|map| map.get("hubPx"))
                .and_then(Value::as_i64),
            Some(50)
        );
    }

    #[test]
    fn head_pose_chart_and_map_editor_persist_and_light_binds() {
        let mut session = Session::blank();
        session.setting("headPose.enabled.toggle").unwrap();
        assert!(session.prop("headPose.enabled"));
        session.setting("headPose.chart.axis.pitch").unwrap();
        assert!(session.prop("headPose.chart.axis.pitch"));
        session.setting("headPose.axis.pitch.add").unwrap();
        let id = session.settings_doc()["headPoseMaps"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        session
            .setting(&format!("headPose.chart.map.{id}"))
            .unwrap();
        assert!(session.prop(&format!("headPose.chart.map.{id}")));
        session.setting(&format!("headPose.edit.{id}")).unwrap();
        session.setting("headPose.map.enabled.toggle").unwrap();
        assert!(!session.prop("headPose.map.enabled"));
        session.setting("headPose.map.source.yaw").unwrap();
        assert!(session.prop("headPose.map.source.yaw"));
        session.setting("headPose.map.dest.command").unwrap();
        assert!(session.prop("headPose.map.dest.command"));
        session.setting("headPose.map.pickCommand").unwrap();
        session.setting("headPose.cmd.compose.speak").unwrap();
        assert!(session.prop("headPose.map.command.compose.speak"));
        session.setting("headPose.map.commandAt.inc").unwrap();
        session.setting("headPose.map.point.add").unwrap();
        session.setting("headPose.map.point.0.out.inc").unwrap();
        session.setting("headPose.duplicate.pitch1").ok();
        session.setting("headPose.map.done").unwrap();

        let reloaded = reload_doc(&session);
        assert!(reloaded.desktop().head.enabled);
        assert!(!reloaded.desktop().head.maps.is_empty());
        assert_eq!(reloaded.desktop().head.maps[0].source, "yaw");
        let raw = serde_json::to_string(reloaded.settings_doc()).unwrap();
        let head = gazer_core::HeadConfig::from_json(&raw);
        assert!(head.enabled);
        assert_eq!(head.maps[0].command, "compose.speak");
    }

    #[test]
    fn head_pose_session_discards_the_editor_on_first_show_and_leave() {
        let mut session = Session::blank();
        assert!(session.note_head_pose_session(true));
        session.setting("headPose.axis.pitch.add").unwrap();
        let id = session.settings_doc()["headPoseMaps"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            session.settings_doc()["headPoseEditId"].as_str(),
            Some(id.as_str())
        );
        assert!(!session.persisted_raw().contains("headPoseEditId"));
        assert!(!session.note_head_pose_session(true));
        assert_eq!(
            session.settings_doc()["headPoseEditId"].as_str(),
            Some(id.as_str())
        );
        assert!(session.note_head_pose_session(false));
        assert!(session.settings_doc().get("headPoseEditId").is_none());
        assert_eq!(
            session.settings_doc()["headPoseColumn"].as_str(),
            Some("axes")
        );
    }
}
