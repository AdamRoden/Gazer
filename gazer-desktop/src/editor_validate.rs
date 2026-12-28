//! Page XML parse check and designer validation.

use std::collections::BTreeMap;

use gazer_core::page::{
    load_page_xml, ActionType, NavScope, PageAction, PageDocument, PageGrid, PageLeaf,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue {
    pub severity: Severity,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub(crate) struct XmlCheck {
    pub document: Option<PageDocument>,
    pub issues: Vec<Issue>,
}

impl XmlCheck {
    pub fn parse_ok(&self) -> bool {
        self.document.is_some()
    }

    pub fn error_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Warning)
            .count()
    }
}

pub(super) fn check_xml(xml: &str) -> XmlCheck {
    match load_page_xml(xml) {
        Ok(document) => {
            let issues = validate_page(&document);
            XmlCheck {
                document: Some(document),
                issues,
            }
        }
        Err(error) => XmlCheck {
            document: None,
            issues: vec![issue_from_parse_error(&error)],
        },
    }
}

pub(super) fn save_blocked(xml: &str) -> Option<String> {
    if load_page_xml(xml).is_err() {
        Some("Cannot save: the XML has parse errors.".to_string())
    } else {
        None
    }
}

pub(super) fn validate_page(page: &PageDocument) -> Vec<Issue> {
    let mut issues = Vec::new();
    if page.id.trim().is_empty() {
        issues.push(error("Page id is empty"));
    }
    if page.name.trim().is_empty() {
        issues.push(error("Page name is empty"));
    }
    let mut zone_ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut grid_ids: BTreeMap<String, usize> = BTreeMap::new();
    let mut cell_ids: BTreeMap<String, usize> = BTreeMap::new();
    for zone in &page.zones {
        note_explicit_id(&mut zone_ids, &zone.leaf);
        check_leaf_actions(&zone.leaf, &mut issues);
        if zone.leaf.label.trim().is_empty()
            && zone.leaf.icon.trim().is_empty()
            && zone.leaf.is_interactive()
        {
            issues.push(warning(format!(
                "Zone '{}' has no label or icon",
                zone.leaf.id
            )));
        }
    }
    for grid in &page.grids {
        check_grid(grid, None, &mut grid_ids, &mut cell_ids, &mut issues);
    }
    flag_duplicates(&zone_ids, "zone", &mut issues);
    flag_duplicates(&grid_ids, "grid", &mut issues);
    flag_duplicates(&cell_ids, "cell", &mut issues);
    issues
}

pub(super) fn format_issue(issue: &Issue) -> String {
    let kind = match issue.severity {
        Severity::Error => "Error",
        Severity::Warning => "Warning",
    };
    match (issue.line, issue.column) {
        (Some(line), Some(column)) => format!("{kind} {line}:{column}: {}", issue.message),
        (Some(line), None) => format!("{kind} line {line}: {}", issue.message),
        _ => format!("{kind}: {}", issue.message),
    }
}

fn flag_duplicates(ids: &BTreeMap<String, usize>, kind: &str, issues: &mut Vec<Issue>) {
    for (id, count) in ids {
        if *count > 1 {
            issues.push(error(format!("Duplicate {kind} id '{id}'")));
        }
    }
}

fn check_grid(
    grid: &PageGrid,
    parent: Option<&PageGrid>,
    grid_ids: &mut BTreeMap<String, usize>,
    cell_ids: &mut BTreeMap<String, usize>,
    issues: &mut Vec<Issue>,
) {
    if grid.authored_id && !grid.id.is_empty() {
        *grid_ids.entry(grid.id.clone()).or_insert(0) += 1;
    }
    if grid.rows <= 0 || grid.columns <= 0 {
        issues.push(error(format!(
            "Grid '{}' has invalid dimensions {}x{}",
            grid_name(grid),
            grid.rows,
            grid.columns
        )));
    }
    if let Some(parent) = parent {
        check_slot(
            &format!("Grid '{}'", grid_name(grid)),
            grid.row,
            grid.col,
            grid.row_span,
            grid.col_span,
            parent.rows,
            parent.columns,
            issues,
        );
    }
    for cell in &grid.cells {
        note_explicit_id(cell_ids, &cell.leaf);
        check_leaf_actions(&cell.leaf, issues);
        check_slot(
            &format!("Cell '{}'", leaf_name(&cell.leaf)),
            cell.row,
            cell.col,
            cell.row_span,
            cell.col_span,
            grid.rows,
            grid.columns,
            issues,
        );
        if cell.leaf.label.trim().is_empty()
            && cell.leaf.icon.trim().is_empty()
            && cell.leaf.is_interactive()
        {
            issues.push(warning(format!(
                "Cell '{}' has no label or icon",
                leaf_name(&cell.leaf)
            )));
        }
    }
    for sub in &grid.sub_grids {
        check_grid(sub, Some(grid), grid_ids, cell_ids, issues);
    }
}

#[allow(clippy::too_many_arguments)]
fn check_slot(
    name: &str,
    row: i32,
    col: i32,
    row_span: i32,
    col_span: i32,
    rows: i32,
    cols: i32,
    issues: &mut Vec<Issue>,
) {
    if row_span <= 0 || col_span <= 0 {
        issues.push(error(format!("{name} has an invalid span")));
    }
    if row < 0
        || col < 0
        || (rows > 0 && row_span > 0 && row.saturating_add(row_span) > rows)
        || (cols > 0 && col_span > 0 && col.saturating_add(col_span) > cols)
    {
        issues.push(error(format!("{name} is out of grid bounds")));
    }
}

fn check_leaf_actions(leaf: &PageLeaf, issues: &mut Vec<Issue>) {
    for action in &leaf.actions {
        check_action(leaf, action, issues);
    }
    for phase in &leaf.phases {
        for action in &phase.actions {
            check_action(leaf, action, issues);
        }
    }
}

fn check_action(leaf: &PageLeaf, action: &PageAction, issues: &mut Vec<Issue>) {
    let owner = leaf_name(leaf);
    match action.ty {
        ActionType::Nav
            if action.target_scope == NavScope::Id && action.target_id.trim().is_empty() =>
        {
            issues.push(error(format!("'{owner}' has an empty page target")));
        }
        ActionType::HostPage if action.target_id.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty host target")));
        }
        ActionType::Command if action.command.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty command")));
        }
        ActionType::Send if action.send_key.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty send key")));
        }
        ActionType::Run if action.run_file.trim().is_empty() => {
            issues.push(error(format!("'{owner}' has an empty run file")));
        }
        ActionType::ShowLayers if action.layers.is_empty() => {
            issues.push(error(format!("'{owner}' has an empty layer target")));
        }
        _ => {}
    }
}

fn note_explicit_id(ids: &mut BTreeMap<String, usize>, leaf: &PageLeaf) {
    if leaf.authored_id && !leaf.id.is_empty() {
        *ids.entry(leaf.id.clone()).or_insert(0) += 1;
    }
}

fn issue_from_parse_error(error: &str) -> Issue {
    let (line, column, message) = split_parse_error(error);
    Issue {
        severity: Severity::Error,
        line,
        column,
        message,
    }
}

fn split_parse_error(error: &str) -> (Option<usize>, Option<usize>, String) {
    let trimmed = error.trim();
    if let Some(rest) = trimmed.strip_prefix("error at ") {
        if let Some((loc, message)) = rest.split_once(':') {
            if let Some((line, column)) = parse_line_col(loc) {
                return (Some(line), Some(column), message.trim().to_string());
            }
        }
    }
    if let Some((loc, message)) = trimmed.split_once(' ') {
        if let Some((line, column)) = parse_line_col(loc.trim_end_matches(':')) {
            return (Some(line), Some(column), message.trim().to_string());
        }
    }
    if let Some(at) = trimmed.rfind(" at ") {
        if let Some((line, column)) = parse_line_col(trimmed[at + 4..].trim()) {
            return (Some(line), Some(column), trimmed[..at].trim().to_string());
        }
    }
    if let Some(start) = trimmed.rfind("(line ") {
        if let Some(end) = trimmed[start + 6..].find(')') {
            if let Ok(line) = trimmed[start + 6..start + 6 + end].trim().parse::<usize>() {
                let message = trimmed[..start].trim().to_string();
                return (Some(line), None, message);
            }
        }
    }
    (None, None, trimmed.to_string())
}

fn parse_line_col(token: &str) -> Option<(usize, usize)> {
    let (line, column) = token.split_once(':')?;
    Some((line.parse().ok()?, column.parse().ok()?))
}

fn error(message: impl Into<String>) -> Issue {
    Issue {
        severity: Severity::Error,
        line: None,
        column: None,
        message: message.into(),
    }
}

fn warning(message: impl Into<String>) -> Issue {
    Issue {
        severity: Severity::Warning,
        line: None,
        column: None,
        message: message.into(),
    }
}

fn grid_name(grid: &PageGrid) -> &str {
    if grid.id.is_empty() {
        "(grid)"
    } else {
        &grid.id
    }
}

fn leaf_name(leaf: &PageLeaf) -> &str {
    if leaf.id.is_empty() {
        "(unnamed)"
    } else {
        &leaf.id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gazer_core::page::{load_page_xml, PageCell};

    #[test]
    fn validation_flags_duplicate_ids_bounds_and_zero_size() {
        let mut page = load_page_xml(super::super::STARTER_XML).unwrap();
        page.grids[0].cells[1].leaf.id = "hello".to_string();
        page.grids[0].cells[1].leaf.authored_id = true;
        let duplicate = validate_page(&page);
        assert!(duplicate
            .iter()
            .any(|issue| issue.message.contains("Duplicate cell id 'hello'")));

        let mut page = load_page_xml(super::super::STARTER_XML).unwrap();
        page.grids[0].cells[0].col = 4;
        let bounds = validate_page(&page);
        assert!(bounds
            .iter()
            .any(|issue| issue.message.contains("out of grid bounds")));

        let mut page = load_page_xml(super::super::STARTER_XML).unwrap();
        page.grids[0].cells[0].col_span = 0;
        let span = validate_page(&page);
        assert!(span
            .iter()
            .any(|issue| issue.message.contains("invalid span")));

        let mut page = load_page_xml(super::super::STARTER_XML).unwrap();
        page.grids[0].rows = 0;
        page.grids[0].columns = 0;
        let size = validate_page(&page);
        assert!(size
            .iter()
            .any(|issue| issue.message.contains("invalid dimensions")));

        let mut page = load_page_xml(super::super::STARTER_XML).unwrap();
        page.name.clear();
        let name = validate_page(&page);
        assert!(name
            .iter()
            .any(|issue| issue.message.contains("Page name is empty")));

        let mut page = load_page_xml(super::super::STARTER_XML).unwrap();
        page.grids[0].cells[0].leaf.actions[0].speak_text.clear();
        page.grids[0].cells.push(PageCell {
            leaf: PageLeaf {
                id: "open".to_string(),
                authored_id: true,
                label: "Open".to_string(),
                actions: vec![PageAction {
                    ty: ActionType::Nav,
                    target_scope: NavScope::Id,
                    ..PageAction::default()
                }],
                ..PageLeaf::default()
            },
            row: 0,
            col: 0,
            row_span: 1,
            col_span: 1,
        });
        let target = validate_page(&page);
        assert!(target
            .iter()
            .any(|issue| issue.message.contains("empty page target")));
    }
}
