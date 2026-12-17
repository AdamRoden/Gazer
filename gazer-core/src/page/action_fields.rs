//! Value parsers for one action attribute. Matches `PageActionParseFields`.

use super::dim::{parse_anchor, parse_dim, strict_bool};
use super::types::{
    default_layers, parse_layer_list, ActionType, ClickKind, MoveMode, NavScope, PageAction,
    RunKind, Verb, ZoomMode,
};

pub(crate) fn split_csv(value: &str) -> Vec<String> {
    let mut out: Vec<String> = value
        .split(',')
        .map(|part| part.trim().to_string())
        .collect();
    while out.last().is_some_and(|part| part.is_empty()) {
        out.pop();
    }
    out
}
fn no_extra(parts: &[String], count: usize) -> Result<(), String> {
    if parts.len() <= count {
        Ok(())
    } else {
        Err(format!("Unexpected extra field '{}'", parts[count]))
    }
}

fn parse_int_token(token: &str, what: &str) -> Result<Option<i32>, String> {
    let text = token.trim();
    if text.is_empty() {
        return Ok(None);
    }
    super::dim::qt_to_i32(text)
        .map(Some)
        .ok_or_else(|| format!("{what} must be an integer, got '{token}'"))
}

fn is_edge(token: &str) -> bool {
    let key = token.trim().to_ascii_lowercase();
    key == "down" || key == "up"
}

fn looks_numeric(token: &str) -> bool {
    let text = token.trim();
    !text.is_empty() && (super::dim::qt_to_f64(text).is_some() || text.contains('/'))
}
fn parse_nav_target(token: &str, out: &mut PageAction) {
    let text = token.trim();
    let key = text.to_ascii_lowercase();
    if text == "-all" || key == "all" {
        out.target_scope = NavScope::All;
        out.target_id.clear();
    } else if text == "-self" || key == "self" {
        out.target_scope = NavScope::SelfScope;
        out.target_id.clear();
    } else if text == "-!self" || text == "!self" {
        out.target_scope = NavScope::Others;
        out.target_id.clear();
    } else {
        out.target_scope = NavScope::Id;
        out.target_id = text.to_string();
    }
}

fn parse_click_kind_token(token: &str, out: &mut PageAction) -> Result<(), String> {
    let key = token.trim().to_ascii_lowercase();
    out.click_kind = match key.as_str() {
        "" | "default" | "single" => ClickKind::Default,
        "double" => ClickKind::Double,
        "down" => ClickKind::Down,
        "up" => ClickKind::Up,
        "toggle" => ClickKind::Toggle,
        _ => {
            return Err(format!(
                "Unknown click type '{token}' (default/double/down/up/toggle)"
            ));
        }
    };
    Ok(())
}

fn parse_zoom_spec(token: &str, out: &mut PageAction) -> Result<(), String> {
    let key = token.trim().to_ascii_lowercase();
    if key.is_empty() || key == "default" {
        out.zoom_mode = ZoomMode::Settings;
        out.zoom_level = 0;
        return Ok(());
    }
    let Some(zoom) = parse_int_token(token, "Zoom")? else {
        out.zoom_mode = ZoomMode::Settings;
        out.zoom_level = 0;
        return Ok(());
    };
    if zoom == 0 {
        out.zoom_mode = ZoomMode::Off;
        out.zoom_level = 0;
    } else if zoom > 0 {
        out.zoom_mode = ZoomMode::Level;
        out.zoom_level = zoom;
    } else {
        return Err("Zoom must be default, 0, or a positive zoom".to_string());
    }
    Ok(())
}

fn parse_zoom_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    let parts = split_csv(value);
    no_extra(&parts, 1)?;
    parse_zoom_spec(parts.first().map(String::as_str).unwrap_or(""), out)
}

pub(crate) fn parse_click_kind_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Click;
    let parts = split_csv(value);
    no_extra(&parts, 1)?;
    parse_click_kind_token(parts.first().map(String::as_str).unwrap_or(""), out)
}

pub(crate) fn parse_gaze_move(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Move;
    out.move_mode = MoveMode::Gaze;
    parse_zoom_value(value, out)
}

pub(crate) fn parse_gaze_click(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::MoveAndClick;
    parse_zoom_value(value, out)
}

pub(crate) fn parse_move_dir(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Move;
    out.move_mode = MoveMode::Direction;
    let parts = split_csv(value);
    if parts.is_empty() {
        return Ok(());
    }
    match parse_anchor(&parts[0]) {
        Ok(anchor) if !looks_numeric(&parts[0]) => out.move_direction = anchor,
        _ => return Err(format!("Unknown direction '{}'", parts[0])),
    }
    if parts.len() >= 2 && !parts[1].is_empty() {
        if let Some(amount) = parse_int_token(&parts[1], "Move amount")? {
            out.move_amount = amount;
        }
    }
    no_extra(&parts, 2)
}

pub(crate) fn parse_move_point(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Move;
    let parts = split_csv(value);
    let mut index = 0usize;
    if parts
        .first()
        .is_some_and(|part| part.eq_ignore_ascii_case("relative"))
    {
        out.move_mode = MoveMode::Relative;
        index = 1;
    } else {
        out.move_mode = MoveMode::Absolute;
    }
    if parts.len() - index == 0 {
        return Ok(());
    }
    if parts.len() - index < 2 {
        return Err("MouseMoveToPoint needs x,y".to_string());
    }
    out.move_x = parse_dim(&parts[index])?;
    out.move_y = parse_dim(&parts[index + 1])?;
    no_extra(&parts, index + 2)
}

pub(crate) fn parse_left_drag_from(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::LeftDrag;
    out.drag_to = false;
    let text = value.trim();
    if text.is_empty() {
        out.move_mode = MoveMode::Absolute;
        return Ok(());
    }
    if text.eq_ignore_ascii_case("gaze") {
        out.move_mode = MoveMode::Gaze;
        return Ok(());
    }
    let mut point = PageAction::default();
    if parse_move_point(text, &mut point).is_ok() && point.move_x.is_set() && point.move_y.is_set()
    {
        out.move_mode = point.move_mode;
        out.move_x = point.move_x;
        out.move_y = point.move_y;
        return Ok(());
    }
    out.move_mode = MoveMode::Absolute;
    Ok(())
}

pub(crate) fn parse_left_drag_to(value: &str, out: &mut PageAction) -> Result<(), String> {
    parse_left_drag_from(value, out)?;
    out.drag_to = true;
    Ok(())
}

pub(crate) fn parse_send_value(raw: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Send;
    let text = raw.trim();
    let rest = if let Some(rest) = text.strip_prefix(',') {
        out.send_key = ",".to_string();
        rest.strip_prefix(',').unwrap_or(rest).trim()
    } else {
        match text.find(',') {
            None => {
                out.send_key = text.to_string();
                return Ok(());
            }
            Some(cut) => {
                out.send_key = text[..cut].trim().to_string();
                text[cut + 1..].trim()
            }
        }
    };
    if rest.is_empty() {
        return Ok(());
    }
    let tail = split_csv(rest);
    let mut index = 0usize;
    if index < tail.len() && is_edge(&tail[index]) {
        out.send_edge.clone_from(&tail[index]);
        index += 1;
    }
    if index < tail.len() {
        if let Some(duration) = parse_int_token(&tail[index], "Send duration")? {
            out.send_duration_ms = duration;
        }
        index += 1;
    }
    no_extra(&tail, index)
}

pub(crate) fn parse_shift_send(raw: &str, out: &mut PageAction) -> Result<(), String> {
    let mut tmp = PageAction::default();
    parse_send_value(raw, &mut tmp)?;
    if !tmp.send_edge.is_empty() || tmp.send_duration_ms > 0 {
        return Err("shiftSend is a key".to_string());
    }
    out.shift_send_key = tmp.send_key;
    Ok(())
}

pub(crate) fn parse_command_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.command = value.trim().to_string();
    Ok(())
}

fn parse_run_kind(token: &str, out: &mut PageAction) -> Result<(), String> {
    let key = token.trim().to_ascii_lowercase();
    if key.is_empty() || key == "python" || key == "py" {
        out.run_kind = RunKind::Python;
        Ok(())
    } else if key == "ahk" || key == "autohotkey" {
        out.run_kind = RunKind::Ahk;
        Ok(())
    } else {
        Err(format!("Unknown Run kind '{token}' (python/ahk)"))
    }
}

pub(crate) fn parse_run_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Run;
    let text = value.trim();
    if text.is_empty() {
        return Ok(());
    }
    let parts = split_csv(text);
    if parts.is_empty() {
        return Ok(());
    }
    parse_run_kind(&parts[0], out)?;
    if parts.len() < 2 || parts[1].trim().is_empty() {
        return Err("Run needs kind,file".to_string());
    }
    out.run_file = parts[1].trim().to_string();
    if parts.len() >= 3 && !parts[2].is_empty() {
        let flag = parts[2].trim().to_ascii_lowercase();
        if flag == "persist" {
            out.run_persist = true;
        } else if let Some(persist) = strict_bool(&parts[2]) {
            out.run_persist = persist;
        } else {
            out.run_key = parts[2].trim().to_string();
        }
    }
    if parts.len() >= 4 && !parts[3].is_empty() {
        out.run_key = parts[3].trim().to_string();
    }
    no_extra(&parts, 4)
}

pub(crate) fn parse_speak_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.speak_text = value.to_string();
    Ok(())
}

pub(crate) fn parse_nav_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    let parts = split_csv(value);
    if let Some(target) = parts.first() {
        parse_nav_target(target, out);
    }
    if parts.len() >= 2 && !parts[1].is_empty() {
        out.breadcrumb = strict_bool(&parts[1])
            .ok_or_else(|| format!("Expected true/false breadcrumb flag, got '{}'", parts[1]))?;
    }
    no_extra(&parts, 2)
}

pub(crate) fn parse_host_page_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    let parts = split_csv(value);
    if parts.len() >= 2 {
        out.host_id.clone_from(&parts[0]);
        out.target_id.clone_from(&parts[1]);
        return no_extra(&parts, 2);
    }
    out.host_id.clear();
    out.target_id = parts.first().cloned().unwrap_or_default();
    no_extra(&parts, 1)
}

pub(crate) fn parse_layers_value(value: &str, out: &mut PageAction) -> Result<(), String> {
    let text = value.trim();
    if text.is_empty() {
        out.layers = default_layers();
        return Ok(());
    }
    match parse_layer_list(text) {
        Some(layers) if !layers.is_empty() => {
            out.layers = layers;
            Ok(())
        }
        _ => Err(format!("Invalid ShowLayers value '{value}'")),
    }
}

pub(crate) fn parse_legacy_click(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Click;
    let parts = split_csv(value);
    if let Some(button) = parts.first() {
        out.button.clone_from(button);
    }
    let mut index = 1usize;
    let mut kind = ClickKind::Default;
    if index < parts.len() && !is_edge(&parts[index]) && !parts[index].is_empty() {
        let count = parse_int_token(&parts[index], "Click count")?.unwrap_or(1);
        if count >= 2 {
            kind = ClickKind::Double;
        }
        index += 1;
    }
    if index < parts.len() && is_edge(&parts[index]) {
        kind = if parts[index].eq_ignore_ascii_case("down") {
            ClickKind::Down
        } else {
            ClickKind::Up
        };
        index += 1;
    } else if index < parts.len() && parts[index].is_empty() {
        index += 1;
    }
    if index < parts.len() && !parts[index].is_empty() {
        parse_int_token(&parts[index], "Click speed")?;
        index += 1;
    }
    no_extra(&parts, index)?;
    out.click_kind = kind;
    Ok(())
}

pub(crate) fn parse_legacy_move(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::Move;
    let parts = split_csv(value);
    if parts.is_empty() {
        out.move_mode = MoveMode::Gaze;
        out.zoom_mode = ZoomMode::Settings;
        return Ok(());
    }
    let key = parts[0].trim().to_ascii_lowercase();
    if key == "gaze" {
        out.move_mode = MoveMode::Gaze;
        parse_zoom_spec(parts.get(1).map(String::as_str).unwrap_or(""), out)?;
        return no_extra(&parts, 2);
    }
    if key == "relative" || key == "absolute" {
        return parse_move_point(value, out);
    }
    if parse_anchor(&parts[0]).is_ok() && !looks_numeric(&parts[0]) {
        return parse_move_dir(value, out);
    }
    if parts.len() >= 2 {
        return parse_move_point(value, out);
    }
    Err(format!("Unknown Move value '{}'", parts[0]))
}

pub(crate) fn parse_legacy_move_and_click(value: &str, out: &mut PageAction) -> Result<(), String> {
    out.ty = ActionType::MoveAndClick;
    out.zoom_mode = ZoomMode::Settings;
    let parts = split_csv(value);
    if let Some(button) = parts.first() {
        out.button.clone_from(button);
    }
    if parts.len() >= 2 {
        parse_zoom_spec(&parts[1], out)?;
    }
    no_extra(&parts, 2)
}

pub(crate) fn parse_legacy_page(parts: &[String], out: &mut PageAction) -> Result<(), String> {
    if parts.len() < 2 {
        return Err("Page needs at least 2 value field(s)".to_string());
    }
    let verb = match parts[0].to_ascii_lowercase().as_str() {
        "open" | "show" => Verb::Open,
        "close" | "hide" => Verb::Close,
        "toggle" => Verb::Toggle,
        _ => return Err(format!("Unknown Page verb '{}'", parts[0])),
    };
    let kind = parts[1].to_ascii_lowercase();
    if kind == "layers" || kind == "layer" {
        out.ty = ActionType::ShowLayers;
        let csv = parts[2..].join(",");
        if csv.trim().is_empty() {
            out.layers = default_layers();
            return Ok(());
        }
        match parse_layer_list(&csv) {
            Some(layers) if !layers.is_empty() => {
                out.layers = layers;
                Ok(())
            }
            _ => Err(format!("Invalid ShowLayers value '{csv}'")),
        }
    } else if kind == "page" {
        out.ty = ActionType::Nav;
        out.verb = verb;
        if parts.len() >= 3 {
            parse_nav_target(&parts[2], out);
        }
        Ok(())
    } else {
        Err(format!("Unknown Page target '{}' (page/layers)", parts[1]))
    }
}
