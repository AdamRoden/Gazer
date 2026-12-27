//! Head map editor chrome: ids, dest chips, curve-plot math, and clamp helpers.

use serde_json::Value;

use crate::head_pose::{default_head_pose_points, MAX_HEAD_POSE_POINTS};

/// PoseChart plot inset: left, top, right, bottom.
pub const CURVE_PLOT_INSET: (f64, f64, f64, f64) = (44.0, 28.0, 14.0, 28.0);

/// Curve shown on the Head chart / editor, matching Qt `syncHeadPosePaint`.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveView {
    pub points: Vec<(f64, f64)>,
    /// Selected handle while the in-column editor is open; `-1` on the axis list.
    pub selected: i32,
    pub source: String,
}

/// Editor draft, else `mapForChartAxis`, else the factory curve.
///
/// A stale `headPoseChartMap` falls through to the first map on the chart axis,
/// matching Qt `SettingsUi::mapForChartAxis`.
#[must_use]
pub fn curve_view(doc: &Value, point_index: usize) -> CurveView {
    let edit_id = json_str(doc, "headPoseEditId");
    if !edit_id.is_empty() {
        if let Some(map) = find_map(doc, edit_id) {
            let points = points_of(map);
            let source = map
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("yaw")
                .to_string();
            let column = json_str(doc, "headPoseColumn");
            let selected = if column.eq_ignore_ascii_case("edit") && !points.is_empty() {
                (point_index as i32).clamp(0, points.len() as i32 - 1)
            } else {
                -1
            };
            return CurveView {
                points,
                selected,
                source,
            };
        }
    }
    let chart_axis = {
        let axis = json_str(doc, "headPoseChartAxis");
        if axis.is_empty() {
            "yaw"
        } else {
            axis
        }
    };
    let chart_map = json_str(doc, "headPoseChartMap");
    let map = if !chart_map.is_empty() {
        find_map(doc, chart_map).or_else(|| {
            maps(doc)
                .iter()
                .find(|map| map.get("source").and_then(Value::as_str) == Some(chart_axis))
        })
    } else {
        maps(doc)
            .iter()
            .find(|map| map.get("source").and_then(Value::as_str) == Some(chart_axis))
    };
    if let Some(map) = map {
        let source = map
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or(chart_axis)
            .to_string();
        return CurveView {
            points: points_of(map),
            selected: -1,
            source,
        };
    }
    CurveView {
        points: default_head_pose_points(),
        selected: -1,
        source: chart_axis.to_string(),
    }
}

fn points_of(map: &Value) -> Vec<(f64, f64)> {
    let points = map
        .get("points")
        .and_then(Value::as_array)
        .map(|points| {
            points
                .iter()
                .filter_map(|point| {
                    let pair = point.as_array()?;
                    Some((pair.first()?.as_f64()?, pair.get(1)?.as_f64()?))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if points.len() < 2 {
        default_head_pose_points()
    } else {
        points
    }
}

fn maps(doc: &Value) -> &[Value] {
    doc.get("headPoseMaps")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn find_map<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    maps(doc)
        .iter()
        .find(|map| map.get("id").and_then(Value::as_str) == Some(id))
}

fn json_str<'a>(doc: &'a Value, key: &str) -> &'a str {
    doc.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Caption `PoseChart::parseCaption` reads: `in,out;in,out` with two decimals.
#[must_use]
pub fn curve_caption(points: &[(f64, f64)]) -> String {
    points
        .iter()
        .map(|(input, output)| format!("{input:.2},{output:.2}"))
        .collect::<Vec<_>>()
        .join(";")
}

/// Parse a curve-field caption back into points.
#[must_use]
pub fn parse_curve_caption(caption: &str) -> Vec<(f64, f64)> {
    caption
        .split(';')
        .filter(|pair| !pair.trim().is_empty())
        .filter_map(|pair| {
            let mut parts = pair.split(',');
            let input = parts.next()?.trim().parse().ok()?;
            let output = parts.next()?.trim().parse().ok()?;
            Some((input, output))
        })
        .collect()
}

/// Unique 8-hex id, matching `QUuid::createUuid().left(8)`.
#[must_use]
pub fn unique_head_map_id<'a>(taken: impl IntoIterator<Item = &'a str>) -> String {
    use std::collections::HashSet;
    use std::time::{SystemTime, UNIX_EPOCH};
    let taken: HashSet<String> = taken.into_iter().map(str::to_string).collect();
    let mut n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15)
        ^ (taken.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    for _ in 0..64 {
        let id = format!("{:08x}", n as u32);
        if !taken.contains(&id) {
            return id;
        }
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    }
    format!("{:08x}", n as u32)
}

/// Step the command trigger by 1 and skip the unset gap around 0.
#[must_use]
pub fn step_head_pose_command_at(command_at: f64, dir: i32) -> f64 {
    let stepped = command_at + f64::from(dir);
    if stepped.abs() < 0.5 {
        if dir < 0 {
            -1.0
        } else {
            1.0
        }
    } else {
        stepped
    }
}

/// Sort, clamp, and restore a two-point factory curve when fewer than two remain.
pub fn clamp_head_pose_points(points: &mut Vec<(f64, f64)>) {
    for (input, output) in points.iter_mut() {
        *input = input.clamp(-1000.0, 1000.0);
        *output = output.clamp(-10_000.0, 10_000.0);
    }
    points.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut uniq: Vec<(f64, f64)> = Vec::new();
    for point in points.drain(..) {
        if let Some(last) = uniq.last_mut() {
            if (last.0 - point.0).abs() < 1e-6 {
                *last = point;
                continue;
            }
        }
        uniq.push(point);
        if uniq.len() >= MAX_HEAD_POSE_POINTS {
            break;
        }
    }
    if uniq.len() < 2 {
        uniq = default_head_pose_points();
    }
    *points = uniq;
}

/// Clamp `commandAt` the same way `clampHeadPoseMap` does.
#[must_use]
pub fn clamp_head_pose_command_at(command_at: f64) -> f64 {
    let command_at = command_at.clamp(-180.0, 180.0);
    if command_at.abs() < 0.5 {
        15.0
    } else {
        command_at
    }
}

/// After a sort/clamp, the handle that still matches `edited_in`.
#[must_use]
pub fn point_index_for_input(points: &[(f64, f64)], edited_in: f64, fallback: usize) -> usize {
    if points.is_empty() {
        return 0;
    }
    for (index, (input, _)) in points.iter().enumerate() {
        if (input - edited_in).abs() < 1e-4 {
            return index;
        }
    }
    fallback.min(points.len() - 1)
}

/// QUrl::toPercentEncoding: unreserved ALPHA / DIGIT / "-" / "." / "_" / "~".
#[must_use]
pub fn encode_cmd(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Inverse of [`encode_cmd`].
#[must_use]
pub fn decode_cmd(enc: &str) -> String {
    let bytes = enc.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &enc[index + 1..index + 3];
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Chip label on the Head editor output row.
#[must_use]
pub fn dest_chip_label(dest: &str) -> &'static str {
    match dest.trim().to_ascii_lowercase().as_str() {
        "mousex" => "Mouse H",
        "mousey" => "Mouse V",
        "scrollv" => "Scroll V",
        "scrollh" => "Scroll H",
        "gazex" => "Gaze H",
        "gazey" => "Gaze V",
        "joylx" | "lx" => "Left X",
        "joyly" | "ly" => "Left Y",
        "joyrx" | "rx" => "Right X",
        "joyry" | "ry" => "Right Y",
        "command" => "Command",
        _ => "Mouse H",
    }
}

/// Icon stem for a dest chip.
#[must_use]
pub fn dest_chip_icon(dest: &str) -> &'static str {
    match dest.trim().to_ascii_lowercase().as_str() {
        "mousex" | "mousey" => "mouseMove",
        "scrollv" => "ScrollUp",
        "scrollh" => "ScrollLeft",
        "gazex" | "gazey" => "MouseMagneticCursor",
        "joylx" | "joyly" | "joyrx" | "joyry" | "lx" | "ly" | "rx" | "ry" => "sportsEsports",
        "command" => "adsClick",
        _ => "",
    }
}

/// Source unit: degrees, or centimetres for position axes.
#[must_use]
pub fn source_unit(source: &str) -> &'static str {
    match source.trim().to_ascii_lowercase().as_str() {
        "x" | "y" | "z" => "cm",
        _ => "\u{00b0}",
    }
}

/// Output unit for analog dests.
#[must_use]
pub fn dest_unit(dest: &str) -> &'static str {
    match dest.trim().to_ascii_lowercase().as_str() {
        "mousex" | "mousey" => "px/s",
        "scrollv" | "scrollh" => "n/s",
        "gazex" | "gazey" => "px",
        _ => "",
    }
}

/// `QString::number(v, 'f', |v| >= 100 ? 0 : 1)` plus an optional unit.
#[must_use]
pub fn format_axis_value(value: f64, unit: &str) -> String {
    let number = if value.abs() >= 100.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    };
    if unit.is_empty() {
        number
    } else {
        format!("{number}{unit}")
    }
}

/// Axis display name.
#[must_use]
pub fn axis_label(source: &str) -> &'static str {
    match source.trim().to_ascii_lowercase().as_str() {
        "pitch" => "Pitch",
        "roll" => "Roll",
        "x" => "X",
        "y" => "Y",
        "z" => "Z",
        _ => "Yaw",
    }
}

/// Command dest summary: `cmd at 15°`.
#[must_use]
pub fn dest_summary(dest: &str, command: &str, command_at: f64, source: &str) -> String {
    if dest.eq_ignore_ascii_case("command") {
        let cmd = if command.is_empty() {
            "(none)"
        } else {
            command
        };
        let unit = if matches!(source.trim().to_ascii_lowercase().as_str(), "x" | "y" | "z") {
            " cm"
        } else {
            "\u{00b0}"
        };
        format!("{cmd} at {command_at:.0}{unit}")
    } else {
        dest_chip_label(dest).to_string()
    }
}

/// PoseChart `boundsOf`: 8% pad on each side.
#[must_use]
pub fn curve_bounds(points: &[(f64, f64)]) -> (f64, f64, f64, f64) {
    let (mut in_min, mut in_max, mut out_min, mut out_max) =
        if let Some((input, output)) = points.first() {
            (*input, *input, *output, *output)
        } else {
            (-30.0, 30.0, -1.0, 1.0)
        };
    for (input, output) in points {
        in_min = in_min.min(*input);
        in_max = in_max.max(*input);
        out_min = out_min.min(*output);
        out_max = out_max.max(*output);
    }
    if (in_max - in_min).abs() < 1e-6 {
        in_min -= 1.0;
        in_max += 1.0;
    }
    if (out_max - out_min).abs() < 1e-6 {
        out_min -= 1.0;
        out_max += 1.0;
    }
    let in_pad = (in_max - in_min) * 0.08;
    let out_pad = (out_max - out_min) * 0.08;
    (
        in_min - in_pad,
        in_max + in_pad,
        out_min - out_pad,
        out_max + out_pad,
    )
}

/// Plot rect inside a curve-field cell (`adjusted(44, 28, -14, -28)`).
#[must_use]
pub fn curve_plot_rect(x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
    let (left, top, right, bottom) = CURVE_PLOT_INSET;
    let plot_x = x + left;
    let plot_y = y + top;
    let plot_w = (w - left - right).max(1.0);
    let plot_h = (h - top - bottom).max(1.0);
    (plot_x, plot_y, plot_w, plot_h)
}

/// PoseChart `valueAt`: map a cell-local gaze point onto the curve domain.
#[must_use]
pub fn curve_value_at(
    cell_x: f64,
    cell_y: f64,
    cell_w: f64,
    cell_h: f64,
    pos_x: f64,
    pos_y: f64,
    points: &[(f64, f64)],
) -> (f64, f64) {
    let (plot_x, plot_y, plot_w, plot_h) = curve_plot_rect(cell_x, cell_y, cell_w, cell_h);
    let (in_min, in_max, out_min, out_max) = curve_bounds(points);
    let u = if plot_w > 1.0 {
        ((pos_x - plot_x) / plot_w).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let v = if plot_h > 1.0 {
        ((plot_y + plot_h - pos_y) / plot_h).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (
        in_min + u * (in_max - in_min),
        out_min + v * (out_max - out_min),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::head_pose::default_head_pose_points;
    use serde_json::json;

    #[test]
    fn command_at_step_skips_zero() {
        assert!((step_head_pose_command_at(1.0, -1) + 1.0).abs() < 1e-9);
        assert!((step_head_pose_command_at(-1.0, 1) - 1.0).abs() < 1e-9);
        assert!((step_head_pose_command_at(15.0, 1) - 16.0).abs() < 1e-9);
        assert!((clamp_head_pose_command_at(0.0) - 15.0).abs() < 1e-9);
    }

    #[test]
    fn curve_caption_uses_two_decimals() {
        let points = default_head_pose_points();
        assert_eq!(
            curve_caption(&points),
            "-25.00,-600.00;-5.00,0.00;5.00,0.00;25.00,600.00"
        );
    }

    #[test]
    fn unique_map_id_is_eight_hex_and_avoids_taken() {
        let id = unique_head_map_id(["aaaaaaaa"]);
        assert_eq!(id.len(), 8);
        assert!(id.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_ne!(id, "aaaaaaaa");
    }

    #[test]
    fn encode_cmd_leaves_dots_and_encodes_spaces() {
        assert_eq!(encode_cmd("compose.speak"), "compose.speak");
        assert_eq!(encode_cmd("mouse left"), "mouse%20left");
        assert_eq!(decode_cmd("mouse%20left"), "mouse left");
    }

    #[test]
    fn curve_value_at_maps_the_plot_origin() {
        let points = default_head_pose_points();
        let (plot_x, plot_y, plot_w, plot_h) = curve_plot_rect(0.0, 0.0, 400.0, 200.0);
        let (in_min, in_max, out_min, out_max) = curve_bounds(&points);
        let u = (0.0 - in_min) / (in_max - in_min);
        let v = (0.0 - out_min) / (out_max - out_min);
        let x = plot_x + u * plot_w;
        let y = plot_y + plot_h - v * plot_h;
        let (input, output) = curve_value_at(0.0, 0.0, 400.0, 200.0, x, y, &points);
        assert!(input.abs() < 0.5, "{input}");
        assert!(output.abs() < 20.0, "{output}");
    }

    #[test]
    fn curve_view_uses_the_editor_draft_then_the_chart_axis() {
        let doc = json!({
            "headPoseEditId": "pitch1",
            "headPoseColumn": "edit",
            "headPoseChartAxis": "yaw",
            "headPoseMaps": [
                {
                    "id": "yaw1",
                    "source": "yaw",
                    "points": [[-30.0, -600.0], [30.0, 600.0]]
                },
                {
                    "id": "pitch1",
                    "source": "pitch",
                    "points": [[-10.0, -100.0], [10.0, 100.0]]
                }
            ]
        });
        let view = curve_view(&doc, 1);
        assert_eq!(view.source, "pitch");
        assert_eq!(view.selected, 1);
        assert_eq!(view.points, vec![(-10.0, -100.0), (10.0, 100.0)]);

        let listed = json!({
            "headPoseChartAxis": "yaw",
            "headPoseMaps": [{
                "id": "yaw1",
                "source": "yaw",
                "points": [[-30.0, -600.0], [30.0, 600.0]]
            }]
        });
        let chart = curve_view(&listed, 0);
        assert_eq!(chart.source, "yaw");
        assert_eq!(chart.selected, -1);
        assert_eq!(chart.points, vec![(-30.0, -600.0), (30.0, 600.0)]);
    }

    #[test]
    fn curve_view_falls_through_a_stale_chart_map() {
        let doc = json!({
            "headPoseChartAxis": "pitch",
            "headPoseChartMap": "gone",
            "headPoseMaps": [{
                "id": "pitch1",
                "source": "pitch",
                "points": [[-10.0, -100.0], [10.0, 100.0]]
            }]
        });
        let view = curve_view(&doc, 0);
        assert_eq!(view.source, "pitch");
        assert_eq!(view.points, vec![(-10.0, -100.0), (10.0, 100.0)]);
        assert_eq!(view.selected, -1);
    }
}
