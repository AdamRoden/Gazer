//! Live Speak sheets: voices, styles, tags, history, item edit, and files.

use crate::page::{
    ActionType, PageAction, PageAnchor, PageCell, PageDim, PageDimPair, PageDocument, PageGrid,
    PageTrackSize,
};

pub const LIVE_VOICES: &str = "compose_voices_live";
pub const LIVE_STYLES: &str = "compose_styles_live";
pub const LIVE_TAGS: &str = "compose_tags_live";
pub const LIVE_HISTORY: &str = "compose_history_live";
pub const LIVE_ITEM_EDIT: &str = "compose_item_edit_live";
pub const LIVE_FILES: &str = "compose_files_live";

pub const LIVE_COMPOSE_IDS: &[&str] = &[
    LIVE_VOICES,
    LIVE_STYLES,
    LIVE_TAGS,
    LIVE_HISTORY,
    LIVE_ITEM_EDIT,
    LIVE_FILES,
];

pub const BUILTIN_STYLES: &[&str] = &[
    "anxious",
    "begging",
    "strict",
    "dull",
    "excited",
    "flirt",
    "happy",
    "indignant",
    "sad",
    "sing",
    "sing loud",
    "whisper",
    "yell",
];

pub const DEFAULT_STYLE_FAVORITES: &[&str] = &[
    "begging",
    "strict",
    "flirt",
    "happy",
    "indignant",
    "sing loud",
];

pub const DEFAULT_TAGS: &[&str] = &[
    "laugh",
    "cry",
    "burp",
    "loud",
    "soft",
    "sing",
    "english accent",
    "irish accent",
    "pirate accent",
];

pub const PALETTE_ICONS: &[&str] = &[
    "chat",
    "home",
    "favorite",
    "restaurant",
    "waterDrop",
    "wc",
    "hotel",
    "medicalServices",
    "sentimentSatisfied",
    "sentimentSad",
    "help",
    "person",
    "groups",
    "school",
    "ideas",
    "palette",
];

const PAGE_TILES: usize = 8;
const HISTORY_CARDS: usize = 4;

/// One voice row on the Voices sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceChoice {
    pub id: String,
    pub name: String,
    pub gender: String,
    pub language: String,
    pub favorite: bool,
}

/// One spoken line on the History sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryChoice {
    pub id: String,
    pub phrase: String,
    pub when: String,
}

/// Draft fields for the item / topic editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemEditDraft {
    pub topic: bool,
    pub name: String,
    pub phrase: String,
    pub icon: String,
    pub color: String,
    pub border: String,
    pub picking_icons: bool,
    pub icon_row: usize,
}

/// One file-browser row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChoice {
    pub name: String,
    pub path: String,
    pub dir: bool,
}

/// Voices sheet with model chips, gender filters, search, favorites, and paging.
#[must_use]
pub fn voices_page(
    voices: &[VoiceChoice],
    query: &str,
    gender: &str,
    language: &str,
    page: usize,
    current_id: &str,
    model: &str,
) -> PageDocument {
    let mut filtered: Vec<&VoiceChoice> = voices
        .iter()
        .filter(|voice| gender.is_empty() || voice.gender.eq_ignore_ascii_case(gender))
        .filter(|voice| {
            language.is_empty() || voice.language.to_ascii_lowercase().contains(language)
        })
        .filter(|voice| {
            query.is_empty()
                || voice
                    .name
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase())
        })
        .collect();
    filtered.sort_by_key(|voice| !voice.favorite);
    let start = page.min(filtered.len().saturating_sub(1));
    let mut doc = live_doc(LIVE_VOICES, "Voices");
    let mut grid = overlay_grid(5);
    grid.sub_grids
        .push(title_bar("Select Voice", "Voice model"));
    let mut models = nested("models", 1, 0, 1, 3, 8);
    for (col, (id, label, cmd)) in [
        ("sapi", "Windows", "speech.model.sapi"),
        ("v4", "Eleven v4", "speech.model.eleven_v4"),
        ("turbo", "Turbo", "speech.model.eleven_v4_turbo"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut cell = command_cell(id, label, cmd, col as i32, 0);
        cell.leaf.active_state = cmd.to_string();
        if model == cmd.trim_start_matches("speech.model.")
            || (id == "sapi" && (model.is_empty() || model == "sapi"))
        {
            cell.leaf.style.background = "accent".to_string();
        }
        models.cells.push(cell);
    }
    grid.sub_grids.push(models);
    let mut filters = nested("filters", 2, 0, 1, 4, 8);
    for (col, (id, label, cmd, on)) in [
        ("g_all", "All", "compose.voiceGender.all", gender.is_empty()),
        (
            "g_f",
            "Female",
            "compose.voiceGender.female",
            gender == "female",
        ),
        ("g_m", "Male", "compose.voiceGender.male", gender == "male"),
        (
            "lang",
            if language.is_empty() {
                "Language"
            } else {
                language
            },
            "compose.voiceLangBrowse",
            !language.is_empty(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut cell = command_cell(id, label, cmd, col as i32, 0);
        if on {
            cell.leaf.style.background = "accent".to_string();
        }
        filters.cells.push(cell);
    }
    grid.sub_grids.push(filters);
    let mut list = nested("voices", 3, 0, 4, 2, 8);
    if filtered.is_empty() {
        list.cells
            .push(label_cell("voice_empty", "No voices", query, 0, 0));
    } else {
        for (slot, voice) in filtered.iter().skip(start).take(PAGE_TILES).enumerate() {
            let row = (slot / 2) as i32;
            let col = (slot % 2) as i32;
            let mut card = nested(&format!("voice_{slot}"), row, col, 1, 3, 6);
            card.column_tracks = vec![
                PageTrackSize::star(1.0),
                PageTrackSize::from_dim(PageDim::pixels(72.0)),
                PageTrackSize::from_dim(PageDim::pixels(72.0)),
            ];
            let mut name = command_cell(
                &format!("v_{slot}"),
                &voice.name,
                &format!("compose.selectVoice.{}", voice.id),
                0,
                0,
            );
            if voice.id == current_id {
                name.leaf.style.background = "accent".to_string();
            }
            card.cells.push(name);
            let star = if voice.favorite { "star" } else { "starBorder" };
            card.cells.push(command_cell(
                &format!("vf_{slot}"),
                "",
                &format!("compose.favoriteVoice.{}", voice.id),
                1,
                0,
            ));
            card.cells.last_mut().unwrap().leaf.icon = star.to_string();
            card.cells.push(command_cell(
                &format!("vp_{slot}"),
                "",
                &format!("compose.previewVoice.{}", voice.id),
                2,
                0,
            ));
            card.cells.last_mut().unwrap().leaf.icon = "Speak".to_string();
            list.sub_grids.push(card);
        }
    }
    grid.sub_grids.push(list);
    grid.sub_grids.push(search_bar(
        "voice_search",
        query,
        "Search voices...",
        4,
        "compose.voices.prev",
        "compose.voices.next",
        start > 0,
        start + PAGE_TILES < filtered.len(),
    ));
    doc.grids.push(grid);
    doc
}

/// Styles sheet with search, favorites, paging, and None.
#[must_use]
pub fn styles_page(
    styles: &[String],
    favorites: &[String],
    query: &str,
    page: usize,
    current: &str,
    naming: bool,
) -> PageDocument {
    name_sheet(
        LIVE_STYLES,
        "Styles",
        "Select Style",
        "style",
        styles,
        favorites,
        query,
        page,
        current,
        naming,
        "compose.applyStyle.",
        "compose.favoriteStyle.",
        "compose.deleteStyle.",
        "compose.styles.prev",
        "compose.styles.next",
        "compose.addStyle",
        true,
    )
}

/// Tags sheet with search, favorites, paging, and insert.
#[must_use]
pub fn tags_page(
    tags: &[String],
    favorites: &[String],
    query: &str,
    page: usize,
    naming: bool,
) -> PageDocument {
    name_sheet(
        LIVE_TAGS,
        "Tags",
        "Insert Tag",
        "tag",
        tags,
        favorites,
        query,
        page,
        "",
        naming,
        "compose.insertTag.",
        "compose.favoriteTag.",
        "compose.deleteTag.",
        "compose.tags.prev",
        "compose.tags.next",
        "compose.addTag",
        false,
    )
}

/// History sheet with search, paging, play, restore, delete, save, and clear.
#[must_use]
pub fn history_page(
    items: &[HistoryChoice],
    query: &str,
    page: usize,
    clear_arm: bool,
) -> PageDocument {
    let filtered: Vec<&HistoryChoice> = items
        .iter()
        .filter(|item| {
            query.is_empty()
                || item
                    .phrase
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase())
        })
        .collect();
    let start = page.min(filtered.len().saturating_sub(1));
    let mut doc = live_doc(LIVE_HISTORY, "History");
    let mut grid = overlay_grid(3);
    let caption = if filtered.is_empty() {
        if query.is_empty() {
            "No history yet"
        } else {
            "No matches"
        }
    } else {
        ""
    };
    grid.sub_grids.push(title_bar("History", caption));
    let mut list = nested("history", 1, 0, HISTORY_CARDS as i32, 1, 8);
    for slot in 0..HISTORY_CARDS {
        let index = start + slot;
        if index >= filtered.len() {
            list.cells
                .push(label_cell(&format!("hist_{slot}"), "", "", 0, slot as i32));
            continue;
        }
        let item = filtered[index];
        let mut row = nested(&format!("hist_{slot}"), slot as i32, 0, 1, 6, 8);
        row.column_tracks = vec![
            PageTrackSize::star(1.0),
            PageTrackSize::from_dim(PageDim::pixels(108.0)),
            PageTrackSize::from_dim(PageDim::pixels(72.0)),
            PageTrackSize::from_dim(PageDim::pixels(72.0)),
            PageTrackSize::from_dim(PageDim::pixels(72.0)),
            PageTrackSize::from_dim(PageDim::pixels(72.0)),
        ];
        row.cells
            .push(label_cell(&format!("h_{slot}"), &item.phrase, "", 0, 0));
        row.cells
            .push(label_cell(&format!("when_{slot}"), &item.when, "", 1, 0));
        let mut play = command_cell(
            &format!("p_{slot}"),
            "",
            &format!("history.play.{}", item.id),
            2,
            0,
        );
        play.leaf.icon = "Speak".to_string();
        row.cells.push(play);
        let mut restore = command_cell(
            &format!("r_{slot}"),
            "",
            &format!("history.restore.{}", item.id),
            3,
            0,
        );
        restore.leaf.icon = "undo".to_string();
        row.cells.push(restore);
        let mut save = command_cell(
            &format!("s_{slot}"),
            "",
            &format!("history.save.{}", item.id),
            4,
            0,
        );
        save.leaf.icon = "description".to_string();
        row.cells.push(save);
        let mut remove = command_cell(
            &format!("d_{slot}"),
            "",
            &format!("history.delete.{}", item.id),
            5,
            0,
        );
        remove.leaf.icon = "delete".to_string();
        row.cells.push(remove);
        list.sub_grids.push(row);
    }
    grid.sub_grids.push(list);
    let mut bar = search_bar(
        "history_search",
        query,
        "Search speech history...",
        2,
        "history.list.prev",
        "history.list.next",
        start > 0,
        start + HISTORY_CARDS < filtered.len(),
    );
    let clear_label = if clear_arm {
        "Delete everything?"
    } else {
        "Delete all"
    };
    bar.cells.push(command_cell(
        "history_clear",
        clear_label,
        "history.clear",
        4,
        0,
    ));
    grid.sub_grids.push(bar);
    doc.grids.push(grid);
    doc
}

/// Phrase or topic editor: name, phrase, icon, color, delete, save.
#[must_use]
pub fn item_edit_page(draft: &ItemEditDraft) -> PageDocument {
    let mut doc = live_doc(
        LIVE_ITEM_EDIT,
        if draft.topic {
            "Edit Topic"
        } else {
            "Edit Phrase"
        },
    );
    let mut grid = overlay_grid(if draft.picking_icons { 4 } else { 6 });
    grid.cells.push(label_cell(
        "title",
        if draft.topic {
            "Edit Topic"
        } else {
            "Edit Phrase"
        },
        "",
        0,
        0,
    ));
    if draft.picking_icons {
        let mut icons = nested("icons", 1, 0, 4, 4, 8);
        let start = draft.icon_row * 4;
        for (slot, icon) in PALETTE_ICONS.iter().skip(start).take(16).enumerate() {
            let mut cell = command_cell(
                &format!("icon_{slot}"),
                "",
                &format!("compose.pickIcon.{icon}"),
                (slot % 4) as i32,
                (slot / 4) as i32,
            );
            cell.leaf.icon = (*icon).to_string();
            if draft.icon == *icon {
                cell.leaf.style.background = "accent".to_string();
            }
            icons.cells.push(cell);
        }
        grid.sub_grids.push(icons);
        grid.cells
            .push(command_cell("icon_done", "Done", "compose.iconDone", 0, 3));
    } else {
        grid.cells.push(field_cell(
            "form_name",
            "Name",
            if draft.name.is_empty() {
                "None"
            } else {
                &draft.name
            },
            "compose.formField.name",
            1,
        ));
        if !draft.topic {
            grid.cells.push(field_cell(
                "form_phrase",
                "Phrase",
                if draft.phrase.is_empty() {
                    "None"
                } else {
                    &draft.phrase
                },
                "compose.formField.phrase",
                2,
            ));
        }
        let mut icon = field_cell(
            "form_icon",
            "Symbol",
            if draft.icon.is_empty() { "None" } else { "" },
            "compose.editShowIcons",
            if draft.topic { 2 } else { 3 },
        );
        icon.leaf.icon = draft.icon.clone();
        grid.cells.push(icon);
        let mut color = field_cell(
            "form_bg",
            "Background",
            if draft.color.is_empty() {
                "None"
            } else {
                &draft.color
            },
            "compose.editShowColors",
            if draft.topic { 3 } else { 4 },
        );
        if !draft.color.is_empty() {
            color.leaf.style.background = draft.color.clone();
        }
        grid.cells.push(color);
        let row = if draft.topic { 4 } else { 5 };
        grid.cells
            .push(command_cell("form_save", "Save", "compose.pin", 0, row));
        grid.cells.push(command_cell(
            "form_delete",
            "Delete",
            "compose.deleteItem",
            1,
            row,
        ));
        grid.cells.push(command_cell(
            "form_cancel",
            "Cancel",
            "compose.cancelAssign",
            2,
            row,
        ));
    }
    doc.grids.push(grid);
    doc
}

/// File browser for import and export.
#[must_use]
pub fn files_page(
    export: bool,
    dir: &str,
    files: &[FileChoice],
    name: &str,
    page: usize,
    note: &str,
) -> PageDocument {
    files_browser_page(export, dir, files, name, page, note, "", false)
}

/// File browser with Yes/No confirm and a settings import/export face.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn files_browser_page(
    export: bool,
    dir: &str,
    files: &[FileChoice],
    name: &str,
    page: usize,
    note: &str,
    confirm: &str,
    settings: bool,
) -> PageDocument {
    let mut doc = live_doc(
        LIVE_FILES,
        if settings {
            if export {
                "Export settings"
            } else {
                "Import settings"
            }
        } else if export {
            "Export"
        } else {
            "Import"
        },
    );
    let mut grid = overlay_grid(4);
    let title = if !confirm.is_empty() {
        confirm
    } else if settings {
        if export {
            "Export settings"
        } else {
            "Import settings"
        }
    } else if export {
        "Export boards"
    } else {
        "Import boards"
    };
    grid.sub_grids
        .push(title_bar(title, if note.is_empty() { dir } else { note }));
    let start = page.min(files.len().saturating_sub(1));
    let mut list = nested("files", 1, 0, 6, 1, 6);
    if files.is_empty() {
        list.cells
            .push(label_cell("file_empty", "No files", dir, 0, 0));
    } else {
        for (slot, file) in files.iter().skip(start).take(6).enumerate() {
            let cmd = if file.dir {
                format!("compose.fileOpen.{}", file.path)
            } else {
                format!("compose.filePick.{}", file.path)
            };
            let mut cell = command_cell(&format!("file_{slot}"), &file.name, &cmd, 0, slot as i32);
            cell.leaf.icon = if file.dir { "folder" } else { "description" }.to_string();
            list.cells.push(cell);
        }
    }
    grid.sub_grids.push(list);
    grid.cells.push(label_cell(
        "file_name",
        if name.is_empty() { "File name" } else { name },
        "",
        0,
        2,
    ));
    let mut footer = nested("file_footer", 3, 0, 1, 4, 8);
    if confirm.is_empty() {
        footer.cells.push(command_cell(
            "file_prev",
            "Back",
            "compose.browserPrev",
            0,
            0,
        ));
        footer
            .cells
            .push(command_cell("file_up", "Up", "compose.browserUp", 1, 0));
        footer.cells.push(command_cell(
            "file_next",
            "Next",
            "compose.files.next",
            2,
            0,
        ));
        if export {
            footer
                .cells
                .push(command_cell("file_go", "Save", "compose.browserSave", 3, 0));
        } else if settings {
            footer.cells.push(command_cell(
                "file_go",
                "Import",
                "compose.importReplace",
                3,
                0,
            ));
        } else {
            footer.cells.push(command_cell(
                "file_merge",
                "Merge",
                "compose.importMerge",
                3,
                0,
            ));
        }
    } else {
        footer
            .cells
            .push(command_cell("file_yes", "Yes", "compose.fileYes", 0, 0));
        footer
            .cells
            .push(command_cell("file_no", "No", "compose.fileNo", 1, 0));
        footer.cells.push(command_cell(
            "file_cancel",
            "Cancel",
            "compose.browserBack",
            3,
            0,
        ));
    }
    grid.sub_grids.push(footer);
    if !export && !settings && confirm.is_empty() {
        grid.cells.push(command_cell(
            "file_replace",
            "Import",
            "compose.importReplace",
            0,
            3,
        ));
    }
    doc.grids.push(grid);
    doc
}

#[allow(clippy::too_many_arguments)]
fn name_sheet(
    id: &str,
    name: &str,
    title: &str,
    prefix: &str,
    names: &[String],
    favorites: &[String],
    query: &str,
    page: usize,
    current: &str,
    naming: bool,
    use_prefix: &str,
    fav_prefix: &str,
    delete_prefix: &str,
    prev: &str,
    next: &str,
    add: &str,
    include_none: bool,
) -> PageDocument {
    let mut entries: Vec<String> = names
        .iter()
        .filter(|item| {
            query.is_empty()
                || item
                    .to_ascii_lowercase()
                    .contains(&query.to_ascii_lowercase())
        })
        .cloned()
        .collect();
    entries.sort_by_key(|item| !favorites.iter().any(|fav| fav.eq_ignore_ascii_case(item)));
    if include_none && query.is_empty() {
        entries.insert(0, "None".to_string());
    }
    let start = page.min(entries.len().saturating_sub(1));
    let mut doc = live_doc(id, name);
    let mut grid = overlay_grid(3);
    grid.sub_grids.push(title_bar(title, ""));
    let mut list = nested("names", 1, 0, 4, 2, 8);
    if entries.is_empty() {
        list.cells
            .push(label_cell("name_empty", "No matches", query, 0, 0));
    } else {
        for (slot, item) in entries.iter().skip(start).take(PAGE_TILES).enumerate() {
            let row = (slot / 2) as i32;
            let col = (slot % 2) as i32;
            if item == "None" {
                let mut cell = command_cell(
                    &format!("{prefix}_{slot}"),
                    "None",
                    "compose.clearStyle",
                    col,
                    row,
                );
                if current.is_empty() {
                    cell.leaf.style.background = "accent".to_string();
                }
                list.cells.push(cell);
                continue;
            }
            let mut card = nested(&format!("{prefix}_{slot}"), row, col, 1, 3, 6);
            card.column_tracks = vec![
                PageTrackSize::star(1.0),
                PageTrackSize::from_dim(PageDim::pixels(64.0)),
                PageTrackSize::from_dim(PageDim::pixels(64.0)),
            ];
            let encoded = encode_name(item);
            let mut name_cell = command_cell(
                &format!("{prefix}_n_{slot}"),
                item,
                &format!("{use_prefix}{encoded}"),
                0,
                0,
            );
            if item.eq_ignore_ascii_case(current) {
                name_cell.leaf.style.background = "accent".to_string();
            }
            card.cells.push(name_cell);
            let fav = favorites.iter().any(|f| f.eq_ignore_ascii_case(item));
            let mut star = command_cell(
                &format!("{prefix}_f_{slot}"),
                "",
                &format!("{fav_prefix}{encoded}"),
                1,
                0,
            );
            star.leaf.icon = if fav { "star" } else { "starBorder" }.to_string();
            card.cells.push(star);
            let mut trash = command_cell(
                &format!("{prefix}_d_{slot}"),
                "",
                &format!("{delete_prefix}{encoded}"),
                2,
                0,
            );
            trash.leaf.icon = "delete".to_string();
            card.cells.push(trash);
            list.sub_grids.push(card);
        }
    }
    grid.sub_grids.push(list);
    let mut bar = search_bar(
        &format!("{prefix}_search"),
        query,
        "Search...",
        2,
        prev,
        next,
        start > 0,
        start + PAGE_TILES < entries.len(),
    );
    bar.cells
        .push(command_cell(&format!("{prefix}_add"), "+", add, 4, 0));
    if naming {
        bar.cells.push(command_cell(
            &format!("{prefix}_save"),
            "Save",
            "compose.pin",
            5,
            0,
        ));
    }
    grid.sub_grids.push(bar);
    doc.grids.push(grid);
    doc
}

/// Percent-encode a style or tag name for a command suffix.
#[must_use]
pub fn encode_name(name: &str) -> String {
    let mut out = String::new();
    for byte in name.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                out.push(*byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Decode a command suffix produced by [`encode_name`].
#[must_use]
pub fn decode_name(encoded: &str) -> String {
    let bytes = encoded.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(&encoded[i + 1..i + 3], 16) {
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

fn live_doc(id: &str, name: &str) -> PageDocument {
    PageDocument {
        id: id.to_string(),
        name: name.to_string(),
        show_layers: vec![1],
        ..PageDocument::default()
    }
}

fn overlay_grid(rows: i32) -> PageGrid {
    PageGrid {
        id: "board".to_string(),
        desktop_mode: true,
        anchor: PageAnchor::Top,
        size: PageDimPair {
            x: PageDim::pixels(960.0),
            y: PageDim::pixels(520.0),
        },
        rows,
        columns: 1,
        gap_px: 8,
        margin_px: 16,
        style: crate::page::PageChrome {
            background: "bgMain".to_string(),
            radius: Some(crate::page::PageBox { values: vec![16.0] }),
            ..crate::page::PageChrome::default()
        },
        ..PageGrid::default()
    }
}

fn nested(id: &str, row: i32, col: i32, rows: i32, columns: i32, gap: i32) -> PageGrid {
    PageGrid {
        id: id.to_string(),
        nested: true,
        row,
        col,
        rows,
        columns,
        gap_px: gap,
        ..PageGrid::default()
    }
}

fn title_bar(title: &str, caption: &str) -> PageGrid {
    let mut bar = nested("title", 0, 0, 1, 2, 8);
    bar.column_tracks = vec![
        PageTrackSize::star(1.0),
        PageTrackSize::from_dim(PageDim::pixels(72.0)),
    ];
    bar.cells
        .push(label_cell("sheet_title", title, caption, 0, 0));
    let mut close = command_cell("sheet_close", "", "compose.closeSheet", 1, 0);
    close.leaf.icon = "close".to_string();
    bar.cells.push(close);
    bar
}

#[allow(clippy::too_many_arguments)]
fn search_bar(
    id: &str,
    query: &str,
    placeholder: &str,
    row: i32,
    prev: &str,
    next: &str,
    prev_on: bool,
    next_on: bool,
) -> PageGrid {
    let mut bar = nested(id, row, 0, 1, 4, 8);
    bar.column_tracks = vec![
        PageTrackSize::from_dim(PageDim::pixels(72.0)),
        PageTrackSize::star(1.0),
        PageTrackSize::from_dim(PageDim::pixels(72.0)),
        PageTrackSize::from_dim(PageDim::pixels(72.0)),
    ];
    let mut back = command_cell("page_prev", "", if prev_on { prev } else { "" }, 0, 0);
    back.leaf.icon = "ArrowLeft".to_string();
    bar.cells.push(back);
    bar.cells.push(label_cell(
        "search_query",
        if query.is_empty() { placeholder } else { query },
        "",
        1,
        0,
    ));
    let mut fwd = command_cell("page_next", "", if next_on { next } else { "" }, 2, 0);
    fwd.leaf.icon = "ArrowRight".to_string();
    bar.cells.push(fwd);
    bar.cells.push(command_cell(
        "search_clear",
        "Clear",
        "compose.clearSearch",
        3,
        0,
    ));
    bar
}

fn command_cell(id: &str, label: &str, command: &str, col: i32, row: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    if !command.is_empty() {
        cell.leaf.actions.push(PageAction {
            ty: ActionType::Command,
            command: command.to_string(),
            ..PageAction::default()
        });
    }
    cell.row = row;
    cell.col = col;
    cell
}

fn label_cell(id: &str, label: &str, caption: &str, col: i32, row: i32) -> PageCell {
    let mut cell = PageCell::default();
    cell.leaf.id = id.to_string();
    cell.leaf.label = label.to_string();
    cell.leaf.caption = caption.to_string();
    cell.leaf.role = "label".to_string();
    cell.row = row;
    cell.col = col;
    cell
}

fn field_cell(id: &str, name: &str, value: &str, command: &str, row: i32) -> PageCell {
    let mut cell = command_cell(id, &format!("{name}: {value}"), command, 0, row);
    cell.leaf.caption = name.to_string();
    cell
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_styles_tags_and_history_sheets_expose_search_and_actions() {
        let voices = vec![
            VoiceChoice {
                id: "v1".into(),
                name: "Ada".into(),
                gender: "female".into(),
                language: "en".into(),
                favorite: true,
            },
            VoiceChoice {
                id: "v2".into(),
                name: "Ben".into(),
                gender: "male".into(),
                language: "en".into(),
                favorite: false,
            },
        ];
        let page = voices_page(&voices, "", "female", "", 0, "v1", "sapi");
        assert_eq!(page.id, LIVE_VOICES);
        assert!(page.find_cell("v_0").is_some());
        assert_eq!(
            page.find_cell("v_0").unwrap().leaf.actions[0].command,
            "compose.selectVoice.v1"
        );
        assert!(page.find_cell("search_query").is_some());

        let styles: Vec<String> = BUILTIN_STYLES.iter().map(|s| (*s).to_string()).collect();
        let favs: Vec<String> = DEFAULT_STYLE_FAVORITES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let styles_doc = styles_page(&styles, &favs, "hap", 0, "happy", false);
        assert_eq!(styles_doc.id, LIVE_STYLES);
        assert!(
            styles_doc.find_cell("style_n_0").is_some()
                || styles_doc.find_cell("style_0").is_some()
        );

        let tags: Vec<String> = DEFAULT_TAGS.iter().map(|s| (*s).to_string()).collect();
        let tags_doc = tags_page(&tags, &tags, "", 0, false);
        assert_eq!(tags_doc.id, LIVE_TAGS);
        assert!(tags_doc.find_cell("tag_add").is_some());

        let history = vec![HistoryChoice {
            id: "0".into(),
            phrase: "Hello there".into(),
            when: "9:00 AM".into(),
        }];
        let hist = history_page(&history, "", 0, false);
        assert_eq!(hist.id, LIVE_HISTORY);
        assert_eq!(
            hist.find_cell("p_0").unwrap().leaf.actions[0].command,
            "history.play.0"
        );
        assert_eq!(
            hist.find_cell("r_0").unwrap().leaf.actions[0].command,
            "history.restore.0"
        );
        assert_eq!(
            hist.find_cell("history_clear").unwrap().leaf.label,
            "Delete all"
        );
    }

    #[test]
    fn item_edit_and_files_pages_have_save_and_browse() {
        let edit = item_edit_page(&ItemEditDraft {
            topic: false,
            name: "Hello".into(),
            phrase: "Hello".into(),
            icon: "chat".into(),
            color: "#8AB4F8".into(),
            border: String::new(),
            picking_icons: false,
            icon_row: 0,
        });
        assert_eq!(edit.id, LIVE_ITEM_EDIT);
        assert_eq!(
            edit.find_cell("form_save").unwrap().leaf.actions[0].command,
            "compose.pin"
        );
        let files = files_page(
            false,
            "/tmp",
            &[FileChoice {
                name: "boards.json".into(),
                path: "/tmp/boards.json".into(),
                dir: false,
            }],
            "",
            0,
            "",
        );
        assert_eq!(files.id, LIVE_FILES);
        assert!(files.find_cell("file_0").is_some());
        assert_eq!(
            files.find_cell("file_prev").unwrap().leaf.actions[0].command,
            "compose.browserPrev"
        );
        assert_eq!(
            files.find_cell("file_up").unwrap().leaf.actions[0].command,
            "compose.browserUp"
        );
        assert_eq!(
            files.find_cell("file_merge").unwrap().leaf.actions[0].command,
            "compose.importMerge"
        );
        assert_eq!(
            files.find_cell("file_replace").unwrap().leaf.actions[0].command,
            "compose.importReplace"
        );
        let export = files_browser_page(true, "/tmp", &[], "aac-workspace.json", 0, "", "", false);
        assert_eq!(
            export.find_cell("file_go").unwrap().leaf.actions[0].command,
            "compose.browserSave"
        );
        let confirm = files_browser_page(
            true,
            "/tmp",
            &[],
            "out.json",
            0,
            "",
            "Save out.json?",
            false,
        );
        assert_eq!(
            confirm.find_cell("file_yes").unwrap().leaf.actions[0].command,
            "compose.fileYes"
        );
        assert_eq!(
            confirm.find_cell("file_no").unwrap().leaf.actions[0].command,
            "compose.fileNo"
        );
        assert_eq!(decode_name(&encode_name("sing loud")), "sing loud");
    }
}
