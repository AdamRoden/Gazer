#include "app/SettingsUi.h"

#include "app/ComposeUi.h"
#include "app/CommandRegistry.h"
#include "app/SettingsPageBuild.h"
#include "app/SettingsUiInternal.h"
#include "assist/HarperDiscovery.h"
#include "assist/HarperInstaller.h"
#include "layout/PageDim.h"
#include "layout/PageEdit.h"
#include "layout/PageSession.h"

#include <QtGlobal>

namespace gazer {

using SettingsPageBuild::cell;
using SettingsPageBuild::initGrid;
using SettingsUiInternal::kLiveHarperKeys;

namespace {

constexpr int kHarperShortMax = 32;
constexpr int kHarperExpansionMax = 80;

void resizeHarperCard(PageDocument& doc, const QString& cardId, int listRows)
{
    PageGrid* card = PageEdit::findGrid(doc, cardId);
    PageGrid* scroller = PageEdit::findGrid(doc, QStringLiteral("scroller"));
    if (!card || !scroller) {
        return;
    }
    const int listPx = qMax(72, listRows * 78);
    if (card->rowTracks.size() >= 2) {
        card->rowTracks[1] = PageTrackSize::fromDim(PageDim::pixels(listPx));
    }
    if (card->row >= 0 && card->row < scroller->rowTracks.size()) {
        scroller->rowTracks[card->row] =
            PageTrackSize::fromDim(PageDim::pixels(96 + listPx + 16));
    }
}

PageGrid harperListRow(const QString& id, int row, const QString& label, const QString& caption,
                       const QString& commandName, const QColor& trashBg)
{
    PageGrid line;
    line.nested = true;
    line.id = id;
    line.row = row;
    line.col = 0;
    line.rows = 1;
    line.columns = 2;
    line.columnTracks = {PageTrackSize::starWeight(1),
                         PageTrackSize::fromDim(PageDim::pixels(140))};
    PageCell name;
    name.id = id + QStringLiteral("_l");
    name.label = label;
    name.caption = caption;
    name.textStyle = QStringLiteral("row");
    name.role = QStringLiteral("label");
    name.row = 0;
    name.col = 0;
    line.cells.push_back(name);
    line.cells.push_back(cell(id + QStringLiteral("_x"), QStringLiteral("Trash"), 0, 1, commandName,
                              trashBg, 1, {}, {}, QStringLiteral("delete")));
    return line;
}

} // namespace

void SettingsUi::registerHarperCommands()
{
    m_commands.registerBuiltin(QStringLiteral("settings.harper.download"), [this](QString*) {
        if (m_harperInstall) {
            m_harperInstall->start();
        }
        return true;
    });
    m_commands.registerBuiltin(QStringLiteral("settings.harper.refresh"), [this](QString*) {
        m_pages.refreshDecorated();
        notifyStatus(HarperDiscovery::describeInstall());
        if (m_compose) {
            m_compose->syncFromSettings();
        }
        return true;
    });
    m_commands.registerBuiltin(QStringLiteral("settings.harper.replace.add"), [this](QString*) {
        beginHarperReplace();
        return true;
    });
    m_commands.registerBuiltin(QStringLiteral("settings.harper.dict.add"), [this](QString*) {
        beginHarperWord();
        return true;
    });
    m_commands.registerPrefix(
        QStringLiteral("settings.harper.dialect."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            const auto prefix = QLatin1String("settings.harper.dialect.");
            setHarperDialect(inv.name.mid(prefix.size()));
            return true;
        });
    m_commands.registerPrefix(
        QStringLiteral("settings.harper.replace.remove."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            const auto prefix = QLatin1String("settings.harper.replace.remove.");
            bool ok = false;
            const int index = inv.name.mid(prefix.size()).toInt(&ok);
            return ok && removeHarperReplace(index);
        });
    m_commands.registerPrefix(
        QStringLiteral("settings.harper.dict.remove."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            const auto prefix = QLatin1String("settings.harper.dict.remove.");
            bool ok = false;
            const int index = inv.name.mid(prefix.size()).toInt(&ok);
            return ok && removeHarperWord(index);
        });
    m_commands.registerPrefix(
        QStringLiteral("settings.harper.key."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            const auto prefix = QLatin1String("settings.harper.key.");
            const QString key = inv.name.mid(prefix.size());
            if (key == QLatin1String("space")) {
                harperType(QStringLiteral(" "));
            } else if (key == QLatin1String("period")) {
                harperType(QStringLiteral("."));
            } else if (key == QLatin1String("hyphen")) {
                harperType(QStringLiteral("-"));
            } else if (key == QLatin1String("apostrophe")) {
                harperType(QStringLiteral("'"));
            } else if (key == QLatin1String("backspace")) {
                harperBackspace();
            } else if (key == QLatin1String("shift")) {
                harperToggleShift();
            } else if (key == QLatin1String("save")) {
                return harperSave();
            } else if (key == QLatin1String("cancel")) {
                harperCancel();
            } else if (key.size() == 1 && key.at(0).isLetter()) {
                harperType(key);
            }
            return true;
        });
}

void SettingsUi::decorateLanguage(PageDocument& doc)
{
    PageEdit::forEachCell(doc, [this](PageGrid&, PageCell& c) {
        if (c.id != QLatin1String("harper_status")) {
            return;
        }
        if (m_harperInstall && m_harperInstall->isBusy() && !m_harperInstall->statusLine().isEmpty()) {
            c.caption = m_harperInstall->statusLine();
        } else {
            c.caption = HarperDiscovery::describeInstall();
        }
    });
    const int replaceRows = qMax(1, m_settings.harperReplacements.size());
    const int dictRows = qMax(1, m_settings.harperDictionary.size());
    if (PageGrid* list = PageEdit::findGrid(doc, QStringLiteral("harper_repl"))) {
        fillHarperReplaceList(*list);
    }
    if (PageGrid* list = PageEdit::findGrid(doc, QStringLiteral("harper_dict"))) {
        fillHarperDictList(*list);
    }
    resizeHarperCard(doc, QStringLiteral("sec_abbr"), replaceRows);
    resizeHarperCard(doc, QStringLiteral("sec_dict"), dictRows);
}

void SettingsUi::fillHarperReplaceList(PageGrid& host)
{
    host.cells.clear();
    host.subGrids.clear();
    host.rowTracks.clear();
    host.columns = 1;
    host.columnTracks.clear();
    host.gapPx = 6;
    const EditorSwatch sw = editorSwatch();
    if (m_settings.harperReplacements.isEmpty()) {
        host.rows = 1;
        host.rowTracks.push_back(PageTrackSize::fromDim(PageDim::pixels(72)));
        PageCell empty;
        empty.id = QStringLiteral("abbr_empty");
        empty.label = QStringLiteral("None yet");
        empty.caption = QStringLiteral("Add a short form, then what it expands to.");
        empty.textStyle = QStringLiteral("row");
        empty.role = QStringLiteral("label");
        host.cells.push_back(empty);
        return;
    }
    host.rows = m_settings.harperReplacements.size();
    for (int i = 0; i < m_settings.harperReplacements.size(); ++i) {
        const HarperReplacement& rule = m_settings.harperReplacements.at(i);
        host.rowTracks.push_back(PageTrackSize::fromDim(PageDim::pixels(72)));
        host.subGrids.push_back(harperListRow(
            QStringLiteral("abbr_%1").arg(i), i, rule.from, rule.to,
            QStringLiteral("settings.harper.replace.remove.%1").arg(i), sw.cancel));
    }
}

void SettingsUi::fillHarperDictList(PageGrid& host)
{
    host.cells.clear();
    host.subGrids.clear();
    host.rowTracks.clear();
    host.columns = 1;
    host.columnTracks.clear();
    host.gapPx = 6;
    const EditorSwatch sw = editorSwatch();
    if (m_settings.harperDictionary.isEmpty()) {
        host.rows = 1;
        host.rowTracks.push_back(PageTrackSize::fromDim(PageDim::pixels(72)));
        PageCell empty;
        empty.id = QStringLiteral("dict_empty");
        empty.label = QStringLiteral("None yet");
        empty.caption = QStringLiteral("Ignored words are treated as spelled correctly.");
        empty.textStyle = QStringLiteral("row");
        empty.role = QStringLiteral("label");
        host.cells.push_back(empty);
        return;
    }
    host.rows = m_settings.harperDictionary.size();
    for (int i = 0; i < m_settings.harperDictionary.size(); ++i) {
        host.rowTracks.push_back(PageTrackSize::fromDim(PageDim::pixels(72)));
        host.subGrids.push_back(harperListRow(
            QStringLiteral("dict_%1").arg(i), i, m_settings.harperDictionary.at(i), QString(),
            QStringLiteral("settings.harper.dict.remove.%1").arg(i), sw.cancel));
    }
}

void SettingsUi::setHarperDialect(const QString& name)
{
    const QString trimmed = name.trimmed();
    QString canon;
    for (const QString& dialect : harperDialects()) {
        if (trimmed.compare(dialect, Qt::CaseInsensitive) == 0) {
            canon = dialect;
            break;
        }
    }
    if (canon.isEmpty()) {
        return;
    }
    if (m_settings.harperDialect == canon) {
        m_pages.refreshDecorated();
        return;
    }
    m_settings.harperDialect = canon;
    apply(true);
    notifyStatus(QStringLiteral("Dialect: %1").arg(canon));
}

void SettingsUi::beginHarperReplace()
{
    if (m_settings.harperReplacements.size() >= kMaxHarperReplacements) {
        notifyStatus(QStringLiteral("The abbreviation list is full"));
        return;
    }
    m_harperEntry = HarperEntry::Short;
    m_harperDraft.clear();
    m_harperShort.clear();
    m_harperShift = false;
    refreshHarperKeys();
}

void SettingsUi::beginHarperWord()
{
    if (m_settings.harperDictionary.size() >= kMaxHarperDictionary) {
        notifyStatus(QStringLiteral("The ignore list is full"));
        return;
    }
    m_harperEntry = HarperEntry::Word;
    m_harperDraft.clear();
    m_harperShort.clear();
    m_harperShift = false;
    refreshHarperKeys();
}

void SettingsUi::refreshHarperKeys()
{
    QString err;
    if (!presentLive(m_harperKeys, QLatin1String(kLiveHarperKeys), buildHarperKeysDocument(), &err)) {
        notifyStatus(err);
    }
}

PageDocument SettingsUi::buildHarperKeysDocument() const
{
    PageDocument doc;
    doc.id = QLatin1String(kLiveHarperKeys);
    const QString title = m_harperEntry == HarperEntry::Expansion ? QStringLiteral("Expansion")
                          : m_harperEntry == HarperEntry::Word    ? QStringLiteral("Dictionary word")
                                                                  : QStringLiteral("Abbreviation");
    doc.name = title;
    initGrid(doc, 10, 6, 1080, 720, 8, 12, m_settings.resolvedTheme());
    PageGrid& grid = doc.grids[0];
    const EditorSwatch sw = editorSwatch();
    const QString shown = m_harperDraft.isEmpty() ? QStringLiteral("Type, then Save") : m_harperDraft;
    grid.cells.push_back(cell(QStringLiteral("harper_title"), title, 0, 0, {}, sw.value, 10,
                              QStringLiteral("label")));
    grid.cells.push_back(cell(QStringLiteral("harper_draft"), shown, 1, 0, {}, sw.edit, 10,
                              QStringLiteral("display")));

    const QString top = QStringLiteral("qwertyuiop");
    for (int i = 0; i < top.size(); ++i) {
        const QString letter = m_harperShift ? top.mid(i, 1).toUpper() : top.mid(i, 1);
        grid.cells.push_back(cell(QStringLiteral("hk_%1").arg(top.at(i)), letter, 2, i,
                                  QStringLiteral("settings.harper.key.%1").arg(top.at(i)), sw.key));
    }
    const QString home = QStringLiteral("asdfghjkl");
    for (int i = 0; i < home.size(); ++i) {
        const QString letter = m_harperShift ? home.mid(i, 1).toUpper() : home.mid(i, 1);
        grid.cells.push_back(cell(QStringLiteral("hk_%1").arg(home.at(i)), letter, 3, i,
                                  QStringLiteral("settings.harper.key.%1").arg(home.at(i)), sw.key));
    }
    grid.cells.push_back(cell(QStringLiteral("hk_apos"), QStringLiteral("'"), 3, 9,
                              QStringLiteral("settings.harper.key.apostrophe"), sw.key));
    grid.cells.push_back(cell(QStringLiteral("hk_shift"),
                              m_harperShift ? QStringLiteral("Shift on") : QStringLiteral("Shift"), 4, 0,
                              QStringLiteral("settings.harper.key.shift"), sw.add));
    const QString bottom = QStringLiteral("zxcvbnm");
    for (int i = 0; i < bottom.size(); ++i) {
        const QString letter = m_harperShift ? bottom.mid(i, 1).toUpper() : bottom.mid(i, 1);
        grid.cells.push_back(cell(QStringLiteral("hk_%1").arg(bottom.at(i)), letter, 4, i + 1,
                                  QStringLiteral("settings.harper.key.%1").arg(bottom.at(i)), sw.key));
    }
    grid.cells.push_back(cell(QStringLiteral("hk_hyphen"), QStringLiteral("-"), 4, 8,
                              QStringLiteral("settings.harper.key.hyphen"), sw.key));
    grid.cells.push_back(cell(QStringLiteral("hk_bs"), QStringLiteral("Back"), 4, 9,
                              QStringLiteral("settings.harper.key.backspace"), sw.cancel));
    grid.cells.push_back(cell(QStringLiteral("hk_space"), QStringLiteral("Space"), 5, 0,
                              QStringLiteral("settings.harper.key.space"), sw.key, 6));
    grid.cells.push_back(cell(QStringLiteral("hk_save"), QStringLiteral("Save"), 5, 6,
                              QStringLiteral("settings.harper.key.save"), sw.save, 2));
    grid.cells.push_back(cell(QStringLiteral("hk_cancel"), QStringLiteral("Cancel"), 5, 8,
                              QStringLiteral("settings.harper.key.cancel"), sw.cancel, 2));
    return doc;
}

void SettingsUi::harperType(const QString& text)
{
    if (!m_harperKeys.active || text.isEmpty()) {
        return;
    }
    QString piece = text;
    if (m_harperShift && piece.size() == 1 && piece.at(0).isLetter()) {
        piece = piece.toUpper();
        m_harperShift = false;
    }
    const int cap = m_harperEntry == HarperEntry::Expansion ? kHarperExpansionMax : kHarperShortMax;
    if (m_harperDraft.size() >= cap) {
        return;
    }
    if (m_harperEntry != HarperEntry::Expansion && piece == QLatin1String(" ")) {
        return;
    }
    m_harperDraft.append(piece.left(cap - m_harperDraft.size()));
    refreshHarperKeys();
}

void SettingsUi::harperBackspace()
{
    if (!m_harperKeys.active || m_harperDraft.isEmpty()) {
        return;
    }
    m_harperDraft.chop(1);
    refreshHarperKeys();
}

void SettingsUi::harperToggleShift()
{
    if (!m_harperKeys.active) {
        return;
    }
    m_harperShift = !m_harperShift;
    refreshHarperKeys();
}

bool SettingsUi::harperSave()
{
    if (!m_harperKeys.active) {
        return false;
    }
    const QString text = m_harperDraft.trimmed();
    if (m_harperEntry == HarperEntry::Short) {
        if (!harperIsWordToken(text) || text.size() > kHarperShortMax) {
            notifyStatus(QStringLiteral("Type a short form with no spaces"));
            return false;
        }
        if (harperHasShortForm(m_settings.harperReplacements, text)) {
            notifyStatus(QStringLiteral("That abbreviation is already in the list"));
            return false;
        }
        m_harperShort = text;
        m_harperDraft.clear();
        m_harperShift = false;
        m_harperEntry = HarperEntry::Expansion;
        refreshHarperKeys();
        notifyStatus(QStringLiteral("Type what %1 expands to").arg(text));
        return true;
    }
    if (m_harperEntry == HarperEntry::Expansion) {
        if (text.isEmpty() || text.size() > kHarperExpansionMax) {
            notifyStatus(QStringLiteral("Type the expansion"));
            return false;
        }
        HarperReplacement rule;
        rule.from = m_harperShort;
        rule.to = text;
        m_settings.harperReplacements.push_back(rule);
        m_harperEntry = HarperEntry::None;
        closeLive(m_harperKeys);
        apply(true);
        notifyStatus(QStringLiteral("Added %1").arg(rule.from));
        return true;
    }
    if (m_harperEntry == HarperEntry::Word) {
        const QString word = text.toLower();
        if (!harperIsWordToken(word) || word.size() > kHarperShortMax) {
            notifyStatus(QStringLiteral("Type one word"));
            return false;
        }
        if (harperHasDictionaryWord(m_settings.harperDictionary, word)) {
            notifyStatus(QStringLiteral("That word is already ignored"));
            return false;
        }
        m_settings.harperDictionary.push_back(word);
        m_harperEntry = HarperEntry::None;
        closeLive(m_harperKeys);
        apply(true);
        notifyStatus(QStringLiteral("Ignoring %1").arg(word));
        return true;
    }
    return false;
}

void SettingsUi::harperCancel()
{
    m_harperEntry = HarperEntry::None;
    m_harperDraft.clear();
    m_harperShort.clear();
    m_harperShift = false;
    closeLive(m_harperKeys);
}

bool SettingsUi::removeHarperReplace(int index)
{
    if (index < 0 || index >= m_settings.harperReplacements.size()) {
        return false;
    }
    const QString from = m_settings.harperReplacements.at(index).from;
    m_settings.harperReplacements.removeAt(index);
    apply(true);
    notifyStatus(QStringLiteral("Removed %1").arg(from));
    return true;
}

bool SettingsUi::removeHarperWord(int index)
{
    if (index < 0 || index >= m_settings.harperDictionary.size()) {
        return false;
    }
    const QString word = m_settings.harperDictionary.at(index);
    m_settings.harperDictionary.removeAt(index);
    apply(true);
    notifyStatus(QStringLiteral("No longer ignoring %1").arg(word));
    return true;
}

} // namespace gazer
