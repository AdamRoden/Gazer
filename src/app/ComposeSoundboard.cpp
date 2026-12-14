#include "app/ComposeUi.h"

#include "app/AppSettings.h"
#include "app/ComposeUiInternal.h"
#include "app/SettingsPageBuild.h"
#include "assist/ElevenRequest.h"
#include "assist/SoundboardAction.h"
#include "assist/SoundboardStore.h"
#include "assist/SpeechEngine.h"
#include "assist/VoiceStyles.h"
#include "assist/SpeechHistory.h"
#include "layout/PageSession.h"
#include "layout/PageTypes.h"
#include "ui/Theme.h"
#include "utils/Log.h"

#include <QColor>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QVector>

namespace gazer {

using SettingsPageBuild::cell;
using compose_detail::ChoiceSlot;
using compose_detail::commandAction;
using compose_detail::fillChoiceGrid;
using compose_detail::paintInsertChip;
using compose_detail::paintItemFace;
using compose_detail::stampEditableGrid;
using compose_detail::paintSurface;
using compose_detail::trackPx;

void fillBoardActions(PageGrid& grid, const QColor& surface, const QColor& accent, bool naming,
                      bool editDone)
{
    grid.cells.clear();
    grid.subGrids.clear();
    grid.columns = 7;
    grid.rows = 4;
    grid.rowTracks.clear();
    // The spare space stays above the buttons, so the menu's bottom meets the composer.
    grid.rowTracks.push_back(PageTrackSize::starWeight());
    for (int row = 0; row < 3; ++row) {
        grid.rowTracks.push_back(trackPx(80));
    }

    struct Face {
        const char* id;
        const char* label;
        const char* icon;
        const char* command;
        int row;
        int col;
    };
    const Face faces[] = {
        {"act_undo", "Undo", "undo", "compose.undo", 1, 0},
        {"act_redo", "Redo", "redo", "compose.redo", 1, 1},
        {"act_select", "Select all", "check", "compose.selectAll", 1, 2},
        {"act_deselect", "Deselect", "close", "compose.deselect", 1, 3},
        {"act_cut", "Cut", "contentCut", "compose.cut", 1, 4},
        {"act_copy", "Copy", "contentCopy", "compose.copy", 1, 5},
        {"act_paste", "Paste", "contentPaste", "compose.paste", 1, 6},
        {"act_edit", "Edit", "edit", "compose.pin", 2, 0},
        {"act_tag", "Tag", "sell", "compose.openTags", 2, 1},
        {"act_style", "Style", "palette", "compose.openStyles", 2, 2},
        {"act_voice", "Voice", "recordVoiceOver", "compose.openVoices", 2, 3},
        {"act_history", "History", "history", "compose.openHistory", 2, 4},
        {"act_import", "Import", "folder", "compose.importFile", 2, 5},
        {"act_export", "Export", "description", "compose.exportFile", 2, 6},
        {"act_close", "Close", "close", "compose.toggleBoardActions", 3, 0},
        {"act_vol_down", "", "ArrowLeft", "volume.dec", 3, 1},
        {"act_vol_up", "", "ArrowRight", "volume.inc", 3, 6},
    };
    for (const Face& face : faces) {
        PageCell button = cell(QString::fromLatin1(face.id), QString::fromLatin1(face.label),
                               face.row, face.col, QString::fromLatin1(face.command), surface, 1,
                               {}, {}, QString::fromLatin1(face.icon));
        paintSurface(button, surface);
        if (qstrcmp(face.id, "act_edit") == 0) {
            button.activeState = QStringLiteral("compose.editMode");
            if (naming || editDone) {
                button.label = naming ? QStringLiteral("Save") : QStringLiteral("Done");
                button.icon = QStringLiteral("check");
                button.style.background = accent;
                button.style.foreground = ThemeColors::contrastOn(accent);
            }
        }
        grid.cells.push_back(std::move(button));
    }
    PageCell slider = cell(QStringLiteral("vol_track"), QStringLiteral("50%"), 3, 2, {}, QColor(),
                           4, QStringLiteral("slider"), QStringLiteral("volume"));
    grid.cells.push_back(std::move(slider));
}

QString ComposeUi::activeTopicId() const
{
    return m_board.activeTopicId();
}

void ComposeUi::rebuildBoard()
{
    const PageDocument live = m_pages.attachedCopy(QString(kPageId));
    PageDocument doc = m_composeAuthored.isValid() ? m_composeAuthored : live;
    if (!doc.isValid()) {
        return;
    }
    if (live.isValid()) {
        doc.showLayers = live.showLayers;
    }
    fillSoundboard(doc);
    QString err;
    (void)m_pages.attachDocument(std::move(doc), &err, false, false);
    prefetchBoardIcons();
    noteHarper();
    refresh();
    m_pages.gateHover(QString(kPageId));
    rebuildForm();
}

PageDim ComposeUi::speakBoardWidth() const
{
    if (!m_composeAuthored.grids.isEmpty() && m_composeAuthored.grids[0].size.x.isSet()) {
        return m_composeAuthored.grids[0].size.x;
    }
    return SettingsPageBuild::defaultSpeakBoardWidth();
}

void ComposeUi::toggleBoardActions()
{
    m_boardActions = !m_boardActions;
    if (m_boardActions && (editMode() || assignMode())) {
        m_interaction = Interaction::Use;
    }
    rebuildBoard();
}

void ComposeUi::fillSoundboard(PageDocument& doc) const
{
    stampEditKeys(doc);
    stampComposerChrome(doc);
    fillTopicsMode(doc);
}

QString ComposeUi::editKeyFace() const
{
    if (!isOpen() || capturingPhrase()) {
        return {};
    }
    if (m_pages.topPageId() == kPageId) {
        return editMode() ? QStringLiteral("pins-done") : QStringLiteral("pins-edit");
    }
    return {};
}

void ComposeUi::stampEditKeys(PageDocument& doc) const
{
    const QString face = editKeyFace();
    const bool done = face.endsWith(QLatin1String("-done"));
    QString command;
    if (face.startsWith(QLatin1String("pins-"))) {
        command = QStringLiteral("compose.editPins");
    }
    const ThemeColors theme = m_settings.resolvedTheme();
    const QColor accent = theme.accent.isValid() ? theme.accent : QColor(80, 160, 220);
    const QStringList ids = {QStringLiteral("edit"), QStringLiteral("edit_sym")};
    for (const QString& id : ids) {
        PageCell* key = doc.findCell(id);
        if (!key) {
            continue;
        }
        if (command.isEmpty()) {
            const PageCell* authored = m_composeAuthored.findCell(id);
            if (!authored || authored == key) {
                continue;
            }
            key->label = authored->label;
            key->icon = authored->icon;
            key->actions = authored->actions;
            key->activeState = authored->activeState;
            key->style = authored->style;
            continue;
        }
        key->actions.clear();
        key->activeState.clear();
        key->style.foreground.reset();
        key->style.background = QColor();
        key->label = done ? QStringLiteral("Done") : QStringLiteral("Edit");
        key->icon = done ? QStringLiteral("check") : QStringLiteral("edit");
        key->actions.push_back(commandAction(command));
        if (done) {
            key->style.background = accent;
            key->style.foreground = ThemeColors::contrastOn(accent);
        } else {
            key->style.background.token = QStringLiteral("bg90");
        }
    }
    // Actions-row Edit. Same command as the keyboard key, including Save while a name is open.
    if (PageCell* pin = doc.findCell(QStringLiteral("cmd_pin"))) {
        const bool naming = borrowingPhrase() || nameEditing();
        const bool done = !naming && m_interaction == Interaction::Edit;
        pin->actions.clear();
        pin->actions.push_back(commandAction(QStringLiteral("compose.pin")));
        pin->activeState = QStringLiteral("compose.editMode");
        pin->style.foreground.reset();
        pin->style.background = QColor();
        if (naming) {
            pin->label = QStringLiteral("Save");
            pin->icon = QStringLiteral("check");
            pin->style.background = accent;
            pin->style.foreground = ThemeColors::contrastOn(accent);
        } else if (done) {
            pin->label = QStringLiteral("Done");
            pin->icon = QStringLiteral("check");
            pin->style.background = accent;
            pin->style.foreground = ThemeColors::contrastOn(accent);
        } else {
            pin->label = QStringLiteral("Edit");
            pin->icon = QStringLiteral("edit");
            pin->style.background.token = QStringLiteral("bg90");
        }
    }
}

void ComposeUi::fillTopicsMode(PageDocument& doc) const
{
    const ThemeColors theme = m_settings.resolvedTheme();
    const QColor surface = theme.defaultCell();
    const QColor accent = theme.accent.isValid() ? theme.accent : QColor(80, 160, 220);
    const QColor value = theme.bgMain.isValid() ? theme.bgMain : QColor(24, 24, 26);
    const bool editing = editMode();

    QVector<ChoiceSlot> topics;
    const auto& list = m_board.topics();
    const int n = qMin(8, int(list.size()));
    topics.reserve(n);
    for (int i = 0; i < n; ++i) {
        const SoundboardTopic& t = list[i];
        ChoiceSlot s;
        s.label = t.name;
        s.icon = t.icon;
        s.color = t.color;
        s.border = t.borderColor;
        s.useCommand = QStringLiteral("soundboard.topic.%1").arg(t.id);
        s.editCommand = QStringLiteral("soundboard.editTopic.%1").arg(t.id);
        s.activeState = QStringLiteral("soundboard.topic.%1").arg(t.id);
        s.selected = editing && m_nameEdit == NameEditKind::Topic && t.id == m_editId;
        s.on = s.selected || (!editing && t.id == m_board.activeTopicId());
        topics.push_back(s);
    }
    fillChoiceGrid(doc.findGrid(QStringLiteral("rail")), 8, 1, QStringLiteral("topic_"), topics,
                   editing, QStringLiteral("soundboard.newTopic"), surface, accent, value);

    PageGrid* grid = doc.findGrid(QStringLiteral("soundboard"));
    if (m_boardActions && !editing && !assignMode()) {
        if (grid) {
            const bool naming = borrowingPhrase() || nameEditing();
            fillBoardActions(*grid, surface, accent, naming, false);
        }
        return;
    }
    stampEditableGrid(grid, editing, accent);
    const SoundboardTopic* topic = m_board.activeTopic();
    if (!grid || !topic) {
        return;
    }
    grid->cells.clear();
    grid->subGrids.clear();
    grid->columns = topic->gridCols;
    const bool placing = m_interaction == Interaction::Edit || assignMode();
    int rows = topic->gridRows;
    if (placing && rows < SoundboardStore::kMaxRows) {
        ++rows;
    }
    grid->rows = rows;
    for (int r = 0; r < rows; ++r) {
        for (int c = 0; c < topic->gridCols; ++c) {
            PageCell cell;
            cell.id = QStringLiteral("sb_%1_%2").arg(r).arg(c);
            cell.row = r;
            cell.col = c;
            const SoundboardButton* b = m_board.buttonAt(*topic, r, c);
            if (b) {
                const ButtonPress press = planButton(*b);
                const bool chip = press.insert;
                PageGrid slot = SettingsPageBuild::makeNested(
                    QStringLiteral("sb_slot_%1_%2").arg(r).arg(c), r, c, 1, chip ? 2 : 1, 0);
                // The soundboard stays up on every keyboard layer. A nested slot
                // defaults to layer 1, so symbols would drop the button.
                slot.layers = grid->layers;
                if (chip) {
                    slot.columnTracks = {PageTrackSize::starWeight(), trackPx(96)};
                }
                cell.label = b->label;
                cell.icon = b->icon;
                const bool selected = editing && m_nameEdit == NameEditKind::Pin && b->id == m_editId;
                if (selected) {
                    cell.style.background = accent;
                    cell.style.foreground = ThemeColors::contrastOn(accent);
                    cell.style.thickness = PageBox::all(0);
                    cell.style.radius = chip ? PageBox::of(10, 0, 0, 10) : PageBox::all(10);
                    cell.activeState = QStringLiteral("compose.editMode");
                } else {
                    paintItemFace(cell, b->color, b->borderColor, surface);
                    cell.style.radius = chip ? PageBox::of(10, 0, 0, 10) : PageBox::all(10);
                }
                if (m_interaction == Interaction::Edit || editing) {
                    cell.actions.push_back(
                        commandAction(QStringLiteral("soundboard.edit.%1").arg(b->id)));
                } else if (assignMode()) {
                    cell.actions.push_back(
                        commandAction(QStringLiteral("soundboard.assign.%1").arg(cell.id)));
                } else {
                    cell.actions.push_back(
                        commandAction(QStringLiteral("soundboard.play.%1").arg(b->id)));
                }
                cell.row = 0;
                cell.col = 0;
                if (!chip) {
                    cell.colSpan = 1;
                }
                slot.cells.push_back(cell);
                if (chip) {
                    PageCell plus;
                    plus.id = QStringLiteral("sb_ins_%1_%2").arg(r).arg(c);
                    plus.row = 0;
                    plus.col = 1;
                    plus.label = QStringLiteral("+");
                    paintInsertChip(plus, cell, b->color, b->borderColor);
                    plus.actions.push_back(
                        commandAction(QStringLiteral("soundboard.insert.%1").arg(b->id)));
                    slot.cells.push_back(std::move(plus));
                }
                grid->subGrids.push_back(std::move(slot));
                continue;
            } else if (placing) {
                cell.label = QStringLiteral("+");
                cell.style.background = value;
                cell.actions.push_back(
                    commandAction(QStringLiteral("soundboard.assign.%1").arg(cell.id)));
            } else {
                cell.role = QStringLiteral("label");
                cell.style.background = value;
            }
            grid->cells.push_back(cell);
        }
    }
    if (rows <= 0) {
        grid->rows = 1;
        grid->rowTracks = {PageTrackSize::starWeight()};
    } else {
        grid->rowTracks.clear();
        for (int r = 0; r < rows; ++r) {
            grid->rowTracks.push_back(trackPx(80));
        }
        grid->rowTracks.push_back(PageTrackSize::starWeight());
        grid->rows = rows + 1;
    }
}

bool ComposeUi::pin(QString* error)
{
    if (borrowingPhrase()) {
        return saveBorrowedPhrase(error);
    }
    if (nameEditing()) {
        return saveNameEdit(error);
    }
    Q_UNUSED(error);
    return editPins();
}

void ComposeUi::cancelAssign()
{
    if (borrowingPhrase()) {
        cancelBorrowedPhrase();
        return;
    }
    if (nameEditing()) {
        cancelNameEdit();
        return;
    }
    const bool any = assignMode() || editMode();
    m_interaction = Interaction::Use;
    endIconPick();
    if (any) {
        rebuildBoard();
    }
}

bool ComposeUi::editPins()
{
    if (borrowingPhrase()) {
        return true;
    }
    if (editMode()) {
        cancelAssign();
        return true;
    }
    m_boardActions = false;
    m_interaction = Interaction::Edit;
    rebuildBoard();
    notify(QStringLiteral("Dwell a phrase to edit, or an empty cell to add"));
    return true;
}

bool ComposeUi::playSoundboard(const QString& buttonId, QString* error)
{
    const SoundboardButton* b = m_board.findButton(buttonId);
    if (!b) {
        return false;
    }
    const ButtonPress plan = planButton(*b);
    if (!plan.ok) {
        const QString msg = plan.error.isEmpty() ? QStringLiteral("Unknown command") : plan.error;
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    if (plan.type == QLatin1String("playSound")) {
        if (m_speech.playFile(m_board.clipPath(b->clipId))) {
            return true;
        }
        const QString msg = QStringLiteral("Clip play failed");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    if (plan.type == QLatin1String("assign")) {
        bool changed = false;
        if (!plan.voiceId.isEmpty()) {
            if (elevenMode()) {
                m_settings.elevenVoiceId = plan.voiceId;
            } else {
                m_settings.sapiVoiceToken = plan.voiceId;
            }
            changed = true;
        }
        if (!plan.style.isEmpty()) {
            const QString name = VoiceStyles::normalizeStyleName(plan.style);
            if (!name.isEmpty()) {
                m_settings.speechStyle = name;
                changed = true;
            }
        }
        if (changed) {
            apply();
        }
        if (!plan.tag.isEmpty()) {
            const QString name = AppSettings::normalizeSpeechTag(plan.tag);
            if (!name.isEmpty()) {
                m_buffer.insertTag(name);
                commitEdit();
            }
        }
        return true;
    }
    if (plan.type == QLatin1String("command")) {
        if (plan.command == QLatin1String("selectAll")) {
            selectAll();
        } else if (plan.command == QLatin1String("deselect")) {
            deselect();
        } else if (plan.command == QLatin1String("cut")) {
            cut();
        } else if (plan.command == QLatin1String("copy")) {
            copy();
        } else if (plan.command == QLatin1String("paste")) {
            paste();
        } else if (plan.command == QLatin1String("undo")) {
            undo();
        } else if (plan.command == QLatin1String("redo")) {
            redo();
        } else if (plan.command == QLatin1String("openVoices")) {
            return openVoices(error);
        } else if (plan.command == QLatin1String("openStyles")) {
            return openStyles(error);
        } else if (plan.command == QLatin1String("openTags")) {
            return openTags(error);
        } else if (plan.command == QLatin1String("openHistory")) {
            return openHistory(error);
        } else if (plan.command == QLatin1String("import")) {
            return importChoose(error);
        } else if (plan.command == QLatin1String("export")) {
            return exportBoard(error);
        } else {
            const QString msg = QStringLiteral("Unknown command");
            notify(msg);
            if (error) {
                *error = msg;
            }
            return false;
        }
        return true;
    }
    if (plan.text.trimmed().isEmpty()) {
        const QString msg = QStringLiteral("Nothing to speak");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    m_speech.speak(plan.text, SpeakKind::Composed);
    return true;
}

bool ComposeUi::insertSoundboard(const QString& buttonId, QString* error)
{
    if (borrowingPhrase()) {
        const QString msg = QStringLiteral("Finish the name first");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    const SoundboardButton* b = m_board.findButton(buttonId);
    if (!b) {
        if (error) {
            *error = QStringLiteral("Unknown button");
        }
        return false;
    }
    const ButtonPress plan = planButton(*b);
    if (!plan.insert) {
        return true;
    }
    QString text = plan.insertText.trimmed();
    if (text.isEmpty()) {
        const QString msg = QStringLiteral("Nothing to insert");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    m_buffer.insertPadded(text);
    commitEdit();
    return true;
}

SoundboardButton ComposeUi::phraseSeed()
{
    SoundboardButton seed;
    const QString raw = m_buffer.text().trimmed();
    if (raw.isEmpty()) {
        return seed;
    }
    const QString source = ElevenRequest::stripInlineTags(raw);
    seed.label = ellipsis(source.isEmpty() ? raw : source, 24);
    seed.sourceText = source.isEmpty() ? raw : source;
    const SpeechEngine::LastClip clip = m_speech.lastClip();
    const bool clipMatches = !clip.path.isEmpty() && QFileInfo::exists(clip.path)
                             && clip.phrase == source;
    if (clipMatches) {
        QString clipErr;
        seed.clipId = m_board.importClip(clip.path, &clipErr, &m_history);
        if (seed.clipId.isEmpty()) {
            seed.utteranceText = raw;
        }
    } else {
        seed.utteranceText = raw;
    }
    return seed;
}

bool ComposeUi::openNewButtonEditor(int row, int col, QString* error)
{
    if (!m_board.assignCell(row, col, phraseSeed(), error)) {
        return false;
    }
    const SoundboardTopic* topic = m_board.activeTopic();
    const SoundboardButton* placed = topic ? m_board.buttonAt(*topic, row, col) : nullptr;
    if (!placed) {
        const QString msg = QStringLiteral("Could not add a button");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    const QString id = placed->id;
    m_pendingNewPin = true;
    if (!openPinEdit(id, error)) {
        QString removeErr;
        (void)m_board.removeButton(id, &removeErr);
        m_pendingNewPin = false;
        return false;
    }
    return true;
}

bool ComposeUi::assignSoundboard(const QString& cellOrButtonId, QString* error)
{
    if (m_interaction != Interaction::Edit) {
        return playSoundboard(cellOrButtonId, error);
    }
    int row = -1;
    int col = -1;
    static const QRegularExpression re(QStringLiteral("^sb_(\\d+)_(\\d+)$"));
    const auto m = re.match(cellOrButtonId);
    if (m.hasMatch()) {
        row = m.captured(1).toInt();
        col = m.captured(2).toInt();
    } else if (const SoundboardButton* b = m_board.findButton(cellOrButtonId)) {
        row = b->row;
        col = b->col;
    }
    if (row < 0 || col < 0) {
        if (error) {
            *error = QStringLiteral("Unknown cell");
        }
        return false;
    }
    return openNewButtonEditor(row, col, error);
}

bool ComposeUi::setTopic(const QString& topicId, QString* error)
{
    if (!m_board.setActiveTopic(topicId)) {
        if (error) {
            *error = QStringLiteral("Unknown topic");
        }
        return false;
    }
    m_interaction = Interaction::Use;
    endIconPick();
    rebuildBoard();
    return true;
}

bool ComposeUi::newTopic(QString* error)
{
    if (m_board.topics().size() >= 8) {
        const QString msg = QStringLiteral("Topic row is full");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    if (!m_board.newTopic(error)) {
        return false;
    }
    return openTopicEdit(m_board.activeTopicId(), error);
}

bool ComposeUi::loadStarters(QString* error)
{
    if (!m_board.loadStarters(error)) {
        return false;
    }
    rebuildBoard();
    return true;
}

void ComposeUi::setBoardNote(const QString& text, bool keep)
{
    m_boardNote = text;
    m_boardNoteKeep = keep && !text.isEmpty();
    notify(text);
}

void ComposeUi::dismissBoardNote()
{
    m_boardNote.clear();
    m_boardNoteKeep = false;
}

void ComposeUi::commitEdit()
{
    dismissPhraseChooser();
    dismissBoardNote();
    noteHarper();
    refresh();
    if (fieldEditing()) {
        rebuildFieldEditor();
        return;
    }
    if (nameEditing()) {
        rebuildForm();
    }
    if (m_borrowed == BorrowedPhrase::Style) {
        rebuildStyles();
    } else if (m_borrowed == BorrowedPhrase::Tag) {
        rebuildTags();
    }
    syncPunctUndo();
}

bool ComposeUi::importPending(bool replace, QString* error)
{
    if (capturingPhrase()) {
        const QString msg = QStringLiteral("Finish the name first");
        notify(msg);
        if (error) {
            *error = msg;
        }
        return false;
    }
    if (m_pendingImport.isEmpty()) {
        const QString msg = QStringLiteral("Dwell a JSON file first");
        setBoardNote(msg);
        if (error) {
            *error = msg;
        }
        refresh();
        return false;
    }
    QJsonParseError parseError;
    const QJsonDocument json = QJsonDocument::fromJson(m_pendingImport, &parseError);
    if (parseError.error != QJsonParseError::NoError || !json.isObject()) {
        m_pendingImport.clear();
        m_pendingImportName.clear();
        m_pendingImportPath.clear();
        const QString msg = QStringLiteral("Invalid file");
        setBoardNote(msg);
        if (error) {
            *error = msg;
        }
        refresh();
        return false;
    }
    const QVector<SoundboardTopic> backupTopics = m_board.topics();
    const QString backupActive = m_board.activeTopicId();
    SoundboardStore::WorkspaceImportedSettings imported;
    QString err;
    if (!m_board.importWorkspace(json.object(),
                                 replace ? SoundboardStore::WorkspaceMode::Replace
                                         : SoundboardStore::WorkspaceMode::Merge,
                                 &imported, &err)) {
        const QString msg = err.isEmpty() ? QStringLiteral("Import failed") : err;
        setBoardNote(msg);
        if (error) {
            *error = msg;
        }
        refresh();
        return false;
    }
    if (!m_board.save(&err)) {
        m_board.restoreTopics(backupTopics, backupActive);
        m_board.evictUnreferencedClips();
        const QString msg = QStringLiteral("Could not save boards");
        setBoardNote(msg);
        if (error) {
            *error = msg;
        }
        refresh();
        return false;
    }
    if (replace) {
        applyImportedSpeech(imported);
    }
    setBoardNote(replace ? QStringLiteral("Boards replaced") : QStringLiteral("Boards merged"), true);
    rebuildBoard();
    return true;
}

void ComposeUi::applyImportedSpeech(const SoundboardStore::WorkspaceImportedSettings& imported)
{
    if (imported.hasModel) {
        m_settings.speechModel = imported.model;
    }
    if (imported.hasSpeed) {
        m_settings.speechSpeed = imported.speed;
    }
    if (imported.hasPitch) {
        m_settings.speechPitch = imported.pitch;
    }
    if (imported.hasVolume) {
        m_settings.speechVolume = imported.volume;
    }
    if (imported.hasTheme) {
        m_settings.boardFileTheme = imported.theme;
        if (imported.theme == QLatin1String("dark") || imported.theme == QLatin1String("light")) {
            m_settings.setThemeDark(imported.theme == QLatin1String("dark"));
        }
    }
    if (imported.hasAccent) {
        m_settings.boardFileAccentSet = true;
        m_settings.boardFileAccent = imported.accentColor;
        if (!imported.accentColor.isEmpty()) {
            m_settings.customPrimaryColor = imported.accentColor;
            m_settings.applyTheme();
        }
    }
    if (imported.hasFontSize) {
        m_settings.boardFileFontSize = imported.fontSize;
    }
    apply();
}

} // namespace gazer
