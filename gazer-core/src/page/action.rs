//! Action attributes and child elements. Matches `PageActionParse`.

use super::action_fields::{
    parse_click_kind_value, parse_command_value, parse_gaze_click, parse_gaze_move,
    parse_host_page_value, parse_layers_value, parse_left_drag_from, parse_left_drag_to,
    parse_legacy_click, parse_legacy_move, parse_legacy_move_and_click, parse_legacy_page,
    parse_move_dir, parse_move_point, parse_nav_value, parse_run_value, parse_send_value,
    parse_shift_send, parse_speak_value, split_csv,
};
use super::dim::dim_token;
use super::types::{
    layer_csv, normalized_layers, ActionType, ClickKind, MoveMode, NavScope, PageAction,
    PageAnchor, RunKind, Verb, ZoomMode,
};

fn csv_join(parts: &[String]) -> String {
    let mut last = parts.len();
    while last > 0 && parts[last - 1].is_empty() {
        last -= 1;
    }
    parts[..last].join(", ")
}

fn button_key(button: &str) -> &'static str {
    let key = button.trim().to_ascii_lowercase();
    if key == "right" {
        "right"
    } else if key == "middle" {
        "middle"
    } else {
        "left"
    }
}

type ParseValue = fn(&str, &mut PageAction) -> Result<(), String>;

struct ActionSpec {
    attr: &'static str,
    element: &'static str,
    ty: ActionType,
    verb: Verb,
    button: Option<&'static str>,
    scope: NavScope,
    listed: bool,
    parse: Option<ParseValue>,
    matches: fn(&PageAction, &ActionSpec) -> bool,
}

fn match_any(_: &PageAction, _: &ActionSpec) -> bool {
    true
}

fn match_button(action: &PageAction, spec: &ActionSpec) -> bool {
    button_key(&action.button) == spec.button.unwrap_or("left")
}

fn match_gaze(action: &PageAction, _: &ActionSpec) -> bool {
    action.move_mode == MoveMode::Gaze
}

fn match_dir(action: &PageAction, _: &ActionSpec) -> bool {
    action.move_mode == MoveMode::Direction
}

fn match_point(action: &PageAction, _: &ActionSpec) -> bool {
    action.move_mode == MoveMode::Absolute || action.move_mode == MoveMode::Relative
}

fn match_drag_from(action: &PageAction, _: &ActionSpec) -> bool {
    !action.drag_to
}

fn match_drag_to(action: &PageAction, _: &ActionSpec) -> bool {
    action.drag_to
}

fn match_nav_scope(action: &PageAction, spec: &ActionSpec) -> bool {
    action.target_scope == spec.scope
}

#[allow(clippy::too_many_arguments)]
const fn name(
    attr: &'static str,
    element: &'static str,
    ty: ActionType,
    verb: Verb,
    button: Option<&'static str>,
    listed: bool,
    parse: Option<ParseValue>,
    matches: fn(&PageAction, &ActionSpec) -> bool,
    scope: NavScope,
) -> ActionSpec {
    ActionSpec {
        attr,
        element,
        ty,
        verb,
        button,
        scope,
        listed,
        parse,
        matches,
    }
}

const fn spec(
    attr: &'static str,
    element: &'static str,
    ty: ActionType,
    parse: Option<ParseValue>,
) -> ActionSpec {
    name(
        attr,
        element,
        ty,
        Verb::Open,
        None,
        true,
        parse,
        match_any,
        NavScope::Id,
    )
}

fn specs() -> &'static [ActionSpec] {
    use ActionType::{
        Click, Command, GoBack, HostPage, LeftDrag, Move, MoveAndClick, Nav, Run, Send, ShowLayers,
        Speak,
    };
    const SPECS: &[ActionSpec] = &[
        spec("send", "Send", Send, Some(parse_send_value)),
        name(
            "mouseLeftClick",
            "MouseLeftClick",
            Click,
            Verb::Open,
            Some("left"),
            true,
            Some(parse_click_kind_value),
            match_button,
            NavScope::Id,
        ),
        name(
            "mouseMiddleClick",
            "MouseMiddleClick",
            Click,
            Verb::Open,
            Some("middle"),
            true,
            Some(parse_click_kind_value),
            match_button,
            NavScope::Id,
        ),
        name(
            "mouseRightClick",
            "MouseRightClick",
            Click,
            Verb::Open,
            Some("right"),
            true,
            Some(parse_click_kind_value),
            match_button,
            NavScope::Id,
        ),
        name(
            "mouseLeftClickAtGaze",
            "MouseLeftClickAtGaze",
            MoveAndClick,
            Verb::Open,
            Some("left"),
            true,
            Some(parse_gaze_click),
            match_button,
            NavScope::Id,
        ),
        name(
            "mouseMiddleClickAtGaze",
            "MouseMiddleClickAtGaze",
            MoveAndClick,
            Verb::Open,
            Some("middle"),
            true,
            Some(parse_gaze_click),
            match_button,
            NavScope::Id,
        ),
        name(
            "mouseRightClickAtGaze",
            "MouseRightClickAtGaze",
            MoveAndClick,
            Verb::Open,
            Some("right"),
            true,
            Some(parse_gaze_click),
            match_button,
            NavScope::Id,
        ),
        name(
            "mouseMoveByDirection",
            "MouseMoveByDirection",
            Move,
            Verb::Open,
            None,
            true,
            Some(parse_move_dir),
            match_dir,
            NavScope::Id,
        ),
        name(
            "mouseMoveToGaze",
            "MouseMoveToGaze",
            Move,
            Verb::Open,
            None,
            true,
            Some(parse_gaze_move),
            match_gaze,
            NavScope::Id,
        ),
        name(
            "mouseMoveToPoint",
            "MouseMoveToPoint",
            Move,
            Verb::Open,
            None,
            true,
            Some(parse_move_point),
            match_point,
            NavScope::Id,
        ),
        name(
            "leftDragFrom",
            "LeftDragFrom",
            LeftDrag,
            Verb::Open,
            None,
            true,
            Some(parse_left_drag_from),
            match_drag_from,
            NavScope::Id,
        ),
        name(
            "leftDragTo",
            "LeftDragTo",
            LeftDrag,
            Verb::Open,
            None,
            true,
            Some(parse_left_drag_to),
            match_drag_to,
            NavScope::Id,
        ),
        name(
            "click",
            "Click",
            Click,
            Verb::Open,
            None,
            false,
            Some(parse_legacy_click),
            match_any,
            NavScope::Id,
        ),
        name(
            "move",
            "Move",
            Move,
            Verb::Open,
            None,
            false,
            Some(parse_legacy_move),
            match_any,
            NavScope::Id,
        ),
        name(
            "moveAndClick",
            "MoveAndClick",
            MoveAndClick,
            Verb::Open,
            None,
            false,
            Some(parse_legacy_move_and_click),
            match_any,
            NavScope::Id,
        ),
        spec("command", "Command", Command, Some(parse_command_value)),
        spec("openPage", "OpenPage", Nav, Some(parse_nav_value)),
        name(
            "closePage",
            "ClosePage",
            Nav,
            Verb::Close,
            None,
            true,
            None,
            match_nav_scope,
            NavScope::SelfScope,
        ),
        name(
            "closeAllPages",
            "CloseAllPages",
            Nav,
            Verb::Close,
            None,
            true,
            None,
            match_nav_scope,
            NavScope::All,
        ),
        name(
            "closeOtherPages",
            "CloseOtherPages",
            Nav,
            Verb::Close,
            None,
            true,
            None,
            match_nav_scope,
            NavScope::Others,
        ),
        name(
            "togglePage",
            "TogglePage",
            Nav,
            Verb::Toggle,
            None,
            true,
            Some(parse_nav_value),
            match_any,
            NavScope::Id,
        ),
        spec(
            "hostPage",
            "HostPage",
            HostPage,
            Some(parse_host_page_value),
        ),
        spec(
            "showLayers",
            "ShowLayers",
            ShowLayers,
            Some(parse_layers_value),
        ),
        spec("goBack", "GoBack", GoBack, None),
        spec("speak", "Speak", Speak, Some(parse_speak_value)),
        spec("run", "Run", Run, Some(parse_run_value)),
    ];
    SPECS
}

fn find_spec(raw: &str) -> Option<&'static ActionSpec> {
    let key = raw.trim().to_ascii_lowercase();
    if key.is_empty() || key == "action" || key == "page" {
        return None;
    }
    specs().iter().find(|spec| {
        spec.attr.eq_ignore_ascii_case(&key) || spec.element.eq_ignore_ascii_case(&key)
    })
}

fn find_spec_for(action: &PageAction) -> Option<&'static ActionSpec> {
    let mut legacy = None;
    for spec in specs() {
        if spec.ty != action.ty {
            continue;
        }
        if action.ty == ActionType::Nav && spec.verb != action.verb {
            continue;
        }
        if !spec.listed {
            if legacy.is_none() {
                legacy = Some(spec);
            }
            continue;
        }
        if !(spec.matches)(action, spec) {
            continue;
        }
        return Some(spec);
    }
    legacy
}

fn apply_basics(out: &mut PageAction, spec: &ActionSpec) {
    out.ty = spec.ty;
    if let Some(button) = spec.button {
        out.button = button.to_string();
    }
    if spec.ty == ActionType::Nav {
        out.verb = spec.verb;
        out.target_scope = spec.scope;
    }
}

fn fill_from_spec(spec: &ActionSpec, value: &str, out: &mut PageAction) -> Result<(), String> {
    out.value = value.to_string();
    apply_basics(out, spec);
    if let Some(parse) = spec.parse {
        parse(value, out)?;
    }
    Ok(())
}

pub(crate) fn is_action_element(name: &str) -> bool {
    let key = name.trim();
    key.eq_ignore_ascii_case("action")
        || key.eq_ignore_ascii_case("ahk")
        || find_spec(key).is_some()
}

pub(crate) fn attribute_name(action: &PageAction) -> String {
    find_spec_for(action)
        .map(|spec| spec.attr.to_string())
        .unwrap_or_default()
}

pub(crate) fn element_name(action: &PageAction) -> String {
    if action.ty == ActionType::Ahk {
        return "AHK".to_string();
    }
    find_spec_for(action)
        .map(|spec| spec.element.to_string())
        .unwrap_or_else(|| "Action".to_string())
}

fn click_kind_text(kind: ClickKind) -> String {
    match kind {
        ClickKind::Double => "double".to_string(),
        ClickKind::Down => "down".to_string(),
        ClickKind::Up => "up".to_string(),
        ClickKind::Toggle => "toggle".to_string(),
        ClickKind::Default => String::new(),
    }
}

fn zoom_text(action: &PageAction) -> String {
    match action.zoom_mode {
        ZoomMode::Off => "0".to_string(),
        ZoomMode::Level => action.zoom_level.to_string(),
        ZoomMode::Settings => String::new(),
    }
}

fn compass_token(anchor: PageAnchor) -> String {
    match anchor {
        PageAnchor::Top => "n",
        PageAnchor::Bottom => "s",
        PageAnchor::Right => "e",
        PageAnchor::Left => "w",
        PageAnchor::TopRight => "ne",
        PageAnchor::TopLeft => "nw",
        PageAnchor::BottomRight => "se",
        PageAnchor::BottomLeft => "sw",
        PageAnchor::Center => "Center",
    }
    .to_string()
}

fn nav_target_text(action: &PageAction) -> String {
    match action.target_scope {
        NavScope::All => "-all".to_string(),
        NavScope::SelfScope => "-self".to_string(),
        NavScope::Others => "-!self".to_string(),
        NavScope::Id => action.target_id.clone(),
    }
}

fn run_kind_text(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Ahk => "ahk",
        RunKind::Python => "python",
    }
}

pub(crate) fn value_text(action: &PageAction) -> String {
    match action.ty {
        ActionType::Send => {
            let mut parts = vec![action.send_key.clone()];
            if !action.send_edge.is_empty() {
                parts.push(action.send_edge.clone());
            }
            if action.send_duration_ms > 0 {
                parts.push(action.send_duration_ms.to_string());
            }
            csv_join(&parts)
        }
        ActionType::Click => click_kind_text(action.click_kind),
        ActionType::Move => {
            if action.move_mode == MoveMode::Gaze {
                zoom_text(action)
            } else if action.move_mode == MoveMode::Direction {
                let dir = compass_token(action.move_direction);
                if action.move_amount >= 0 {
                    csv_join(&[dir, action.move_amount.to_string()])
                } else {
                    dir
                }
            } else if action.move_mode == MoveMode::Relative {
                csv_join(&[
                    "relative".to_string(),
                    dim_token(&action.move_x),
                    dim_token(&action.move_y),
                ])
            } else {
                csv_join(&[dim_token(&action.move_x), dim_token(&action.move_y)])
            }
        }
        ActionType::MoveAndClick => zoom_text(action),
        ActionType::LeftDrag => {
            if action.move_mode == MoveMode::Gaze {
                "gaze".to_string()
            } else if action.move_mode == MoveMode::Relative {
                csv_join(&[
                    "relative".to_string(),
                    dim_token(&action.move_x),
                    dim_token(&action.move_y),
                ])
            } else if action.move_mode == MoveMode::Absolute
                && action.move_x.is_set()
                && action.move_y.is_set()
            {
                csv_join(&[dim_token(&action.move_x), dim_token(&action.move_y)])
            } else {
                String::new()
            }
        }
        ActionType::Command => action.command.clone(),
        ActionType::Nav => {
            if action.verb == Verb::Close && action.target_scope != NavScope::Id {
                return String::new();
            }
            let id = nav_target_text(action);
            if action.breadcrumb {
                csv_join(&[id, "true".to_string()])
            } else {
                id
            }
        }
        ActionType::HostPage => {
            if !action.host_id.is_empty() {
                csv_join(&[action.host_id.clone(), action.target_id.clone()])
            } else {
                action.target_id.clone()
            }
        }
        ActionType::ShowLayers => layer_csv(&normalized_layers(&action.layers)),
        ActionType::GoBack => String::new(),
        ActionType::Speak => action.speak_text.clone(),
        ActionType::Run => {
            let mut parts = vec![
                run_kind_text(action.run_kind).to_string(),
                action.run_file.clone(),
            ];
            if action.run_persist {
                parts.push("persist".to_string());
            }
            if !action.run_key.is_empty() {
                if !action.run_persist {
                    parts.push("false".to_string());
                }
                parts.push(action.run_key.clone());
            }
            csv_join(&parts)
        }
        ActionType::Ahk | ActionType::Unknown => action.value.clone(),
    }
}

pub(crate) fn can_inline(action: &PageAction) -> bool {
    if action.ty == ActionType::Ahk || action.ty == ActionType::Unknown {
        return false;
    }
    if (action.ty == ActionType::Command || action.ty == ActionType::Run) && !action.args.is_empty()
    {
        return false;
    }
    !attribute_name(action).is_empty()
}

fn collected_actions(attrs: &[(String, String)]) -> Vec<(String, String)> {
    attrs
        .iter()
        .filter_map(|(name, value)| {
            find_spec(name).map(|spec| (spec.attr.to_string(), value.clone()))
        })
        .collect()
}

pub(crate) fn take_action_attributes(
    attrs: &[(String, String)],
    actions: &mut Vec<PageAction>,
) -> Result<(), String> {
    let found = collected_actions(attrs);
    if found.len() > 1 {
        return Err("Only 1 action attribute is allowed on a Cell or Zone".to_string());
    }
    if found.is_empty() {
        return Ok(());
    }
    let mut action = PageAction::default();
    let Some(spec) = find_spec(&found[0].0) else {
        return Err(format!("Unknown action attribute '{}'", found[0].0));
    };
    fill_from_spec(spec, &found[0].1, &mut action)?;
    if action.ty == ActionType::Command {
        if let Some((_, args)) = attrs.iter().find(|(name, _)| name == "args") {
            action.args.clone_from(args);
        }
    }
    apply_shift_send(attrs, &mut action)?;
    actions.push(action);
    Ok(())
}

fn apply_shift_send(attrs: &[(String, String)], out: &mut PageAction) -> Result<(), String> {
    if out.ty != ActionType::Send {
        return Ok(());
    }
    let Some((_, value)) = attrs.iter().find(|(name, _)| name == "shiftSend") else {
        return Ok(());
    };
    parse_shift_send(value, out)
}

fn attr_value<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn action_value_from(attrs: &[(String, String)], cdata: &str) -> String {
    attr_value(attrs, "value").unwrap_or(cdata).to_string()
}

pub(crate) fn parse_action_element(
    element_name: &str,
    attrs: &[(String, String)],
    cdata: &str,
) -> Result<PageAction, String> {
    if element_name.eq_ignore_ascii_case("action") {
        return parse_action(attrs, cdata);
    }
    if element_name.eq_ignore_ascii_case("ahk") {
        return Ok(PageAction {
            ty: ActionType::Ahk,
            ahk_source: cdata.to_string(),
            ..PageAction::default()
        });
    }
    let Some(spec) = find_spec(element_name) else {
        return Err(format!("Unknown action '{element_name}'"));
    };
    let mut out = PageAction::default();
    fill_from_spec(spec, &action_value_from(attrs, cdata), &mut out)?;
    apply_shift_send(attrs, &mut out)?;
    if let Some(args) = attr_value(attrs, "args") {
        out.args = args.to_string();
        if spec.ty == ActionType::Command && out.command.is_empty() {
            out.command = out.args.trim().to_string();
        }
    }
    if spec.ty == ActionType::Run && out.run_file.is_empty() {
        return Err("Run needs a file".to_string());
    }
    Ok(out)
}

fn parse_action(attrs: &[(String, String)], cdata: &str) -> Result<PageAction, String> {
    let found = collected_actions(attrs);
    if found.len() > 1 {
        return Err("Only 1 action attribute is allowed on Action".to_string());
    }
    if found.len() == 1 {
        let mut out = PageAction::default();
        let Some(spec) = find_spec(&found[0].0) else {
            return Err(format!("Unknown action attribute '{}'", found[0].0));
        };
        fill_from_spec(spec, &found[0].1, &mut out)?;
        if let Some(args) = attr_value(attrs, "args") {
            out.args = args.to_string();
        }
        apply_shift_send(attrs, &mut out)?;
        return Ok(out);
    }
    let id = attr_value(attrs, "id").unwrap_or("").trim();
    if id.is_empty() {
        return Err("Action needs an action attribute or id".to_string());
    }
    let value = action_value_from(attrs, cdata);
    let mut out = PageAction {
        args: attr_value(attrs, "args").unwrap_or("").to_string(),
        ahk_source: cdata.to_string(),
        value: value.clone(),
        ..PageAction::default()
    };
    if id.eq_ignore_ascii_case("page") {
        parse_legacy_page(&split_csv(&value), &mut out)?;
        return Ok(out);
    }
    if id.eq_ignore_ascii_case("ahk") {
        out.ty = ActionType::Ahk;
        return Ok(out);
    }
    let Some(spec) = find_spec(id) else {
        return Err(format!("Unknown Action id '{id}'"));
    };
    fill_from_spec(spec, &value, &mut out)?;
    if spec.ty == ActionType::Command && out.command.is_empty() {
        out.command = out.args.trim().to_string();
    }
    apply_shift_send(attrs, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(attr: &str) -> &'static str {
        match attr {
            "send" => "a",
            "mouseMoveByDirection" => "n",
            "mouseMoveToPoint" => "10,20",
            "leftDragFrom" | "leftDragTo" => "1,2",
            "command" => "compose.open",
            "openPage" | "togglePage" | "hostPage" => "main",
            "showLayers" => "2",
            "speak" => "hi",
            "run" => "python,app.py",
            "closePage" | "closeAllPages" | "closeOtherPages" | "goBack" => "true",
            "mouseLeftClick"
            | "mouseMiddleClick"
            | "mouseRightClick"
            | "mouseLeftClickAtGaze"
            | "mouseMiddleClickAtGaze"
            | "mouseRightClickAtGaze"
            | "mouseMoveToGaze" => "",
            other => panic!("listed action '{other}' needs a round-trip sample"),
        }
    }

    #[test]
    fn listed_names_round_trip() {
        for spec in specs().iter().filter(|spec| spec.listed) {
            let mut action = PageAction::default();
            fill_from_spec(spec, sample(spec.attr), &mut action)
                .unwrap_or_else(|error| panic!("{}: {error}", spec.attr));
            assert_eq!(action.ty, spec.ty, "{}", spec.attr);
            assert_eq!(attribute_name(&action), spec.attr, "{}", spec.attr);
            assert_eq!(element_name(&action), spec.element, "{}", spec.attr);
            let written = value_text(&action);
            let again_value = if written.is_empty() {
                sample(spec.attr)
            } else {
                written.as_str()
            };
            let mut again = PageAction::default();
            fill_from_spec(spec, again_value, &mut again)
                .unwrap_or_else(|error| panic!("{}: {error}", spec.attr));
            assert_eq!(value_text(&again), written, "{}", spec.attr);
            assert_eq!(attribute_name(&again), spec.attr, "{}", spec.attr);
        }
    }

    fn parse_named(attr: &str, value: &str) -> PageAction {
        let spec = find_spec(attr).unwrap_or_else(|| panic!("missing spec {attr}"));
        let mut action = PageAction::default();
        fill_from_spec(spec, value, &mut action).unwrap_or_else(|error| panic!("{attr}: {error}"));
        action
    }

    #[test]
    fn gaze_zoom_tokens_parse_settings_off_and_level() {
        let settings = parse_named("mouseMoveToGaze", "");
        assert_eq!(settings.zoom_mode, ZoomMode::Settings);
        assert_eq!(settings.zoom_level, 0);

        let off = parse_named("mouseLeftClickAtGaze", "0");
        assert_eq!(off.zoom_mode, ZoomMode::Off);
        assert_eq!(off.zoom_level, 0);

        let level = parse_named("mouseRightClickAtGaze", "4");
        assert_eq!(level.zoom_mode, ZoomMode::Level);
        assert_eq!(level.zoom_level, 4);

        let default = parse_named("mouseMiddleClickAtGaze", "default");
        assert_eq!(default.zoom_mode, ZoomMode::Settings);
    }
}
