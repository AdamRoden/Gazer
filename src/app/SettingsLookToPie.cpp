#include "app/SettingsUi.h"
#include "app/CommandRegistry.h"
#include "app/SettingsLookToBuild.h"
#include "app/SettingsPageBuild.h"
#include "app/SettingsUiInternal.h"
#include "assist/LookToMap.h"
#include "layout/PageSession.h"
#include "layout/PageTypes.h"
#include "ui/LookToPiePreview.h"
#include "ui/PageHostWindow.h"

#include <QtGlobal>

namespace gazer {

using LookToPage::addLookToChrome;
using LookToPage::choiceRow;
using LookToPage::groupBox;
using LookToPage::pxRow;
using LookToPage::segmentStyle;
using SettingsPageBuild::adoptCallerBoard;
using SettingsPageBuild::cell;
using SettingsPageBuild::initGrid;
using SettingsPageBuild::makeNested;
using SettingsUiInternal::kLiveLookToPie;

void SettingsUi::pushLookToPieHover()
{
    if (PageHostWindow* window = m_pages.window()) {
        window->setPieHover(m_lookToPieHover, m_lookToPieHoverProg);
    }
}

void SettingsUi::closeLookToPieEditor()
{
    m_lookToPieHover = -1;
    m_lookToPieHoverProg = 0.0;
    m_lookToPieHoverMs = -1;
    m_lookToPieGazeGrace.reset();
    pushLookToPieHover();
    closeLive(m_lookToPie);
}

bool SettingsUi::openLookToPieEditor(QString* error)
{
    if (!m_lookToMap.active) {
        if (error) {
            *error = QStringLiteral("Open a look-to editor first");
        }
        return false;
    }
    m_lookToPieSlot = -1;
    m_lookToPiePlace = ComboMouseHit::Region::Full;
    m_lookToPieHover = -1;
    m_lookToPieHoverProg = 0.0;
    m_lookToPieHoverMs = -1;
    m_lookToPieGazeGrace.reset();
    if (!presentLive(m_lookToPie, QLatin1String(kLiveLookToPie), buildLookToPieEditor(), error)) {
        return false;
    }
    m_pages.refreshActive();
    return true;
}

void SettingsUi::refreshLookToPieEditor()
{
    if (!m_lookToPie.active) {
        return;
    }
    QString err;
    (void)m_pages.attachDocument(buildLookToPieEditor(), &err, false, false);
    m_pages.refreshActive();
}

void SettingsUi::lookToSetPieCount(int count)
{
    LookToMapSettings* c = lookToDraft();
    if (!c) {
        return;
    }
    lookToPieSetCount(c->pie, count);
    if (m_lookToPieSlot >= c->pie.count) {
        m_lookToPieSlot = -1;
    }
    commitLookToDraft(*c);
    refreshLookToEditor();
    refreshLookToPieEditor();
}

void SettingsUi::lookToSelectPieSlot(int slot)
{
    const LookToMapSettings* c = lookToDraft();
    if (!c) {
        return;
    }
    if (slot < 0) {
        slot = -1;
    } else {
        slot = qBound(0, slot, c->pie.count - 1);
    }
    if (slot == m_lookToPieSlot) {
        return;
    }
    m_lookToPieSlot = slot;
    refreshLookToPieEditor();
}

void SettingsUi::lookToSetPiePlace(ComboMouseHit::Region place)
{
    if (m_lookToPiePlace == place) {
        return;
    }
    m_lookToPiePlace = place;
    m_lookToPieHover = -1;
    m_lookToPieHoverProg = 0.0;
    m_lookToPieHoverMs = -1;
    m_lookToPieGazeGrace.reset();
    pushLookToPieHover();
    refreshLookToPieEditor();
}

void SettingsUi::lookToAssignPieAction(LtsMenuAction action)
{
    LookToMapSettings* c = lookToDraft();
    if (!c || action == LtsMenuAction::None || m_lookToPieSlot < 0) {
        return;
    }
    const int slot = qBound(0, m_lookToPieSlot, c->pie.count - 1);
    int found = -1;
    for (int i = 0; i < c->pie.count; ++i) {
        if (c->pie.buttons[i] == action) {
            found = i;
            break;
        }
    }
    if (found == slot) {
        return;
    }
    if (found >= 0) {
        const LtsMenuAction swapped = c->pie.buttons[slot];
        c->pie.buttons[slot] = action;
        c->pie.buttons[found] = swapped;
    } else {
        c->pie.buttons[slot] = action;
    }
    clampLookToPieLayout(c->pie);
    commitLookToDraft(*c);
    refreshLookToEditor();
    refreshLookToPieEditor();
}

void SettingsUi::lookToMovePieSlot(int dir)
{
    LookToMapSettings* c = lookToDraft();
    if (!c || c->pie.count < 2 || m_lookToPieSlot < 0) {
        return;
    }
    const int slot = qBound(0, m_lookToPieSlot, c->pie.count - 1);
    const int dest = slot + (dir > 0 ? 1 : -1);
    if (dest < 0 || dest >= c->pie.count) {
        return;
    }
    const LtsMenuAction tmp = c->pie.buttons[slot];
    c->pie.buttons[slot] = c->pie.buttons[dest];
    c->pie.buttons[dest] = tmp;
    m_lookToPieSlot = dest;
    clampLookToPieLayout(c->pie);
    commitLookToDraft(*c);
    refreshLookToEditor();
    refreshLookToPieEditor();
}

void SettingsUi::lookToResetPieLayout()
{
    LookToMapSettings* c = lookToDraft();
    if (!c) {
        return;
    }
    c->pie = defaultLookToPieLayout();
    m_lookToPieSlot = 0;
    commitLookToDraft(*c);
    refreshLookToEditor();
    refreshLookToPieEditor();
}

void SettingsUi::feedLookToPieGaze(const GazePoint& point)
{
    auto clearHover = [this]() {
        if (m_lookToPieHover < 0 && m_lookToPieHoverProg <= 0.0) {
            return;
        }
        m_lookToPieHover = -1;
        m_lookToPieHoverProg = 0.0;
        m_lookToPieHoverMs = -1;
        pushLookToPieHover();
    };
    if (!m_lookToPie.active) {
        clearHover();
        return;
    }
    m_lookToPieGazeGrace.graceMs = qMax(0, m_settings.dwellGraceMs);
    const qint64 now = point.timestampMs;
    if (!point.valid) {
        if (m_lookToPieGazeGrace.onInvalid(now) == InvalidGazeGrace::Result::Holding) {
            return;
        }
        clearHover();
        return;
    }
    m_lookToPieGazeGrace.onValid();
    const QRect view = m_pages.targetScreenRect(QLatin1String(kLiveLookToPie),
                                                QStringLiteral("pie_view"));
    const QPointF gaze = point.toPointF();
    if (view.isEmpty() || !QRectF(view).contains(gaze)) {
        clearHover();
        return;
    }
    const LookToMapSettings* map = lookToDraft();
    if (!map) {
        clearHover();
        return;
    }
    QPointF origin;
    const ComboMouseHit::Layout layout = lookToPiePreviewLayout(
        QRectF(0, 0, view.width(), view.height()), m_lookToPiePlace, map->pie, &origin);
    const ComboMouseHit::Result hit =
        ComboMouseHit::hit(gaze - QPointF(view.topLeft()), origin, layout);
    const int wedge = hit.band == ComboMouseHit::Band::Slice ? hit.wedge : -1;
    if (wedge < 0 || wedge == m_lookToPieSlot) {
        clearHover();
        return;
    }
    if (wedge != m_lookToPieHover) {
        m_lookToPieHover = wedge;
        m_lookToPieHoverProg = 0.0;
        m_lookToPieHoverMs = now;
        pushLookToPieHover();
        return;
    }
    const double dtSec = m_lookToPieHoverMs < 0
                             ? 0.016
                             : qBound(0.004, double(now - m_lookToPieHoverMs) / 1000.0, 0.08);
    m_lookToPieHoverMs = now;
    const int dwellMs =
        m_settings.dwellSequence.isEmpty() ? 800 : qMax(50, m_settings.dwellSequence.first());
    m_lookToPieHoverProg =
        qBound(0.0, m_lookToPieHoverProg + dtSec * 1000.0 / double(dwellMs), 1.0);
    pushLookToPieHover();
    if (m_lookToPieHoverProg >= 1.0) {
        m_lookToPieHover = -1;
        m_lookToPieHoverProg = 0.0;
        m_lookToPieHoverMs = -1;
        pushLookToPieHover();
        lookToSelectPieSlot(wedge);
    }
}

PageDocument SettingsUi::buildLookToPieEditor() const
{
    PageDocument doc;
    doc.id = QLatin1String(kLiveLookToPie);
    doc.name = QStringLiteral("Dial buttons");
    const ThemeColors theme = m_settings.resolvedTheme();
    initGrid(doc, 12, 2, 1080, 900, 6, 12, theme);
    addLookToChrome(doc);
    PageGrid& grid = doc.grids[0];
    adoptCallerBoard(grid, m_pages.pageBehind(QLatin1String(kLiveLookToPie)));
    grid.rows = 2;
    grid.columns = 12;
    grid.rowTracks = starTracks({1.0, 8.0});
    const EditorSwatch sw = editorSwatch();
    const LookToMapSettings* m = lookToDraft();
    LookToMapSettings fallback = defaultLookToMapSettings(m_lookToDest);
    if (!m) {
        m = &fallback;
    }
    const LookToPieLayout& pie = m->pie;
    const int n = qBound(kLookToPieMinButtons, pie.count, kLookToPieMaxButtons);
    const bool picked = m_lookToPieSlot >= 0 && m_lookToPieSlot < n;
    const int slot = picked ? m_lookToPieSlot : -1;

    PageCell title = cell(QStringLiteral("title"), QStringLiteral("Dial buttons"), 0, 0, {},
                          QColor(), 10, QStringLiteral("label"),
                          QStringLiteral("Pick where the pie sits, then dwell a slice."));
    title.textStyle = QStringLiteral("title");
    title.styleId = QStringLiteral("plain");
    grid.cells.push_back(title);
    grid.cells.push_back(cell(QStringLiteral("done"), QStringLiteral("Done"), 0, 10,
                              QStringLiteral("lookTo.map.pie.done"), sw.save, 2, {}, {},
                              QStringLiteral("check")));

    PageGrid left = makeNested(QStringLiteral("left"), 0, 0, 3, 1, 8);
    left.colSpan = 7;
    left.rowTracks = {pxRow(44), pxRow(264), PageTrackSize::starWeight(1.0)};

    PageCell where = cell(QStringLiteral("where"), QStringLiteral("On screen"), 0, 0, {}, {}, 1,
                          QStringLiteral("label"),
                          QStringLiteral("Each edge and corner draws a different pie."));
    where.textStyle = QStringLiteral("section");
    where.styleId = QStringLiteral("plain");
    left.cells.push_back(where);

    PageGrid places = makeNested(QStringLiteral("places"), 1, 0, 3, 3, 8);
    places.styleId = QStringLiteral("row");
    for (int i = 0; i < kLookToPiePlaceCount; ++i) {
        const LookToPiePlaceSpec& spec = kLookToPiePlaces[i];
        const int row = i / 3;
        const int col = i % 3;
        PageCell c = cell(QStringLiteral("place_%1").arg(QLatin1String(spec.id)),
                          QLatin1String(spec.label), row, col,
                          QStringLiteral("lookTo.map.pie.place.%1").arg(QLatin1String(spec.id)), {},
                          1);
        c.activeState = QStringLiteral("lookTo.map.pie.place.%1").arg(QLatin1String(spec.id));
        c.styleId = QStringLiteral("button");
        places.cells.push_back(c);
    }
    left.subGrids.push_back(std::move(places));

    PageGrid preview = makeNested(QStringLiteral("preview_host"), 2, 0, 1, 1, 0);
    preview.styleId = QStringLiteral("group");
    preview.marginPx = 8;
    PageCell view = cell(QStringLiteral("pie_view"), {}, 0, 0, {}, {}, 1,
                         QStringLiteral("piepreview"));
    view.caption = lookToPiePreviewCaption(m_lookToPiePlace, slot, pie, m->axisMode);
    view.styleId = QStringLiteral("plain");
    preview.cells.push_back(view);
    left.subGrids.push_back(std::move(preview));

    const char* countIds[] = {"3", "4", "5", "6", "7"};
    const char* countLabs[] = {"3", "4", "5", "6", "7"};
    PageGrid countGroup = groupBox(
        QStringLiteral("sec_count"), QStringLiteral("Buttons"),
        {choiceRow(QStringLiteral("count_r"), countIds, countLabs, 5,
                   QStringLiteral("lookTo.map.pie.count."),
                   QStringLiteral("lookTo.map.pie.count."))});
    countGroup.row = 0;

    QVector<PageGrid> assignRows;
    QString assignTitle = QStringLiteral("Assign");
    if (picked) {
        assignTitle = QStringLiteral("Assign  ·  %1")
                          .arg(QLatin1String(ltsMenuActionLabel(pie.buttons[slot])));
        constexpr int kAssignCols = 2;
        const int rowCount = (kLookToPieCatalogCount + kAssignCols - 1) / kAssignCols;
        for (int row = 0; row < rowCount; ++row) {
            const int begin = row * kAssignCols;
            const int count = qMin(kAssignCols, kLookToPieCatalogCount - begin);
            PageGrid rowg =
                makeNested(QStringLiteral("asgn_r%1").arg(row), 0, 0, 1, count, 8);
            rowg.styleId = QStringLiteral("row");
            for (int col = 0; col < count; ++col) {
                const LtsMenuAction a = kLookToPieCatalog[begin + col];
                PageCell btn =
                    cell(QStringLiteral("asgn_%1").arg(QLatin1String(ltsMenuActionId(a))),
                         QLatin1String(ltsMenuActionLabel(a)), 0, col,
                         QStringLiteral("lookTo.map.pie.assign.%1")
                             .arg(QLatin1String(ltsMenuActionId(a))),
                         {}, 1, QStringLiteral("choice"), {},
                         QLatin1String(ltsMenuActionIcon(a, m->axisMode)));
                btn.activeState = QStringLiteral("lookTo.map.pie.action.%1")
                                      .arg(QLatin1String(ltsMenuActionId(a)));
                btn.textStyle = QStringLiteral("row");
                btn.styleId = QLatin1String(segmentStyle(col, count));
                rowg.cells.push_back(btn);
            }
            assignRows.push_back(std::move(rowg));
        }
    } else {
        PageGrid hint = makeNested(QStringLiteral("asgn_hint"), 0, 0, 1, 1, 0);
        hint.styleId = QStringLiteral("row");
        PageCell lab = cell(QStringLiteral("asgn_hint_l"),
                            QStringLiteral("Dwell a slice on the pie."), 0, 0, {}, {}, 1,
                            QStringLiteral("label"));
        lab.styleId = QStringLiteral("plain");
        hint.cells.push_back(lab);
        assignRows.push_back(std::move(hint));
    }
    PageGrid assignGroup =
        groupBox(QStringLiteral("sec_assign"), assignTitle, std::move(assignRows));
    assignGroup.row = 1;

    PageGrid resetRow = makeNested(QStringLiteral("reset_row"), 2, 0, 1, 1, 0);
    resetRow.styleId = QStringLiteral("row");
    PageCell resetBtn = cell(QStringLiteral("reset"), QStringLiteral("Reset"), 0, 0,
                             QStringLiteral("lookTo.map.pie.reset"), {}, 1, {}, {},
                             QStringLiteral("cycle"));
    resetBtn.textStyle = QStringLiteral("row");
    resetBtn.styleId = QStringLiteral("button");
    resetRow.cells.push_back(resetBtn);

    PageGrid right = makeNested(QStringLiteral("right"), 0, 7, 3, 1, 8);
    right.colSpan = 5;
    right.rowTracks = {pxRow(168), PageTrackSize::starWeight(1.0), pxRow(96)};
    right.subGrids.push_back(std::move(countGroup));
    right.subGrids.push_back(std::move(assignGroup));
    right.subGrids.push_back(std::move(resetRow));

    PageGrid body = makeNested(QStringLiteral("body"), 1, 0, 1, 12, 12);
    body.colSpan = 12;
    body.subGrids.push_back(std::move(left));
    body.subGrids.push_back(std::move(right));
    grid.subGrids.push_back(std::move(body));
    return doc;
}

void SettingsUi::registerLookToPieCommands()
{
    m_commands.registerBuiltin(QStringLiteral("lookTo.map.pie.edit"), [this](QString* e) {
        return openLookToPieEditor(e);
    });
    m_commands.registerBuiltin(QStringLiteral("lookTo.map.pie.done"), [this](QString*) {
        closeLookToPieEditor();
        apply(true);
        return true;
    });
    m_commands.registerBuiltin(QStringLiteral("lookTo.map.pie.reset"), [this](QString*) {
        lookToResetPieLayout();
        return true;
    });
    m_commands.registerBuiltin(QStringLiteral("lookTo.map.pie.move.left"), [this](QString*) {
        lookToMovePieSlot(-1);
        return true;
    });
    m_commands.registerBuiltin(QStringLiteral("lookTo.map.pie.move.right"), [this](QString*) {
        lookToMovePieSlot(+1);
        return true;
    });
    for (int n = kLookToPieMinButtons; n <= kLookToPieMaxButtons; ++n) {
        m_commands.registerBuiltin(QStringLiteral("lookTo.map.pie.count.%1").arg(n),
                                   [this, n](QString*) {
                                       lookToSetPieCount(n);
                                       return true;
                                   });
    }
    m_commands.registerPrefix(
        QStringLiteral("lookTo.map.pie.select."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            bool ok = false;
            const int slot =
                inv.name.mid(int(QLatin1String("lookTo.map.pie.select.").size())).toInt(&ok);
            if (!ok) {
                return false;
            }
            lookToSelectPieSlot(slot);
            return true;
        });
    m_commands.registerPrefix(
        QStringLiteral("lookTo.map.pie.place."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            const QString id =
                inv.name.mid(int(QLatin1String("lookTo.map.pie.place.").size()));
            bool known = false;
            for (const LookToPiePlaceSpec& spec : kLookToPiePlaces) {
                if (id == QLatin1String(spec.id)) {
                    known = true;
                    lookToSetPiePlace(spec.region);
                    break;
                }
            }
            return known;
        });
    m_commands.registerPrefix(
        QStringLiteral("lookTo.map.pie.assign."),
        [this](const CommandRegistry::Invocation& inv, QString*) {
            const LtsMenuAction a =
                ltsMenuActionFromId(inv.name.mid(int(QLatin1String("lookTo.map.pie.assign.").size())));
            if (a == LtsMenuAction::None) {
                return false;
            }
            lookToAssignPieAction(a);
            return true;
        });
}

} // namespace gazer
