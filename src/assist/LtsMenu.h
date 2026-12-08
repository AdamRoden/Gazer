#pragma once

#include "assist/ComboMouseHit.h"
#include "assist/LtsScrollMode.h"

#include <QString>
#include <QtGlobal>

namespace gazer {

enum class LtsMenuAction {
    None = 0,
    Resume,
    Faster,
    Slower,
    Reset,
    Quit,
    CycleMode,
    Edit,
};

inline constexpr int kLookToPieMinButtons = 3;
inline constexpr int kLookToPieMaxButtons = 7;
inline constexpr int kLookToPieDefaultButtons = 5;

struct LookToPieLayout {
    int count = kLookToPieDefaultButtons;
    LtsMenuAction buttons[kLookToPieMaxButtons] = {LtsMenuAction::Faster, LtsMenuAction::Reset,
                                                   LtsMenuAction::Quit, LtsMenuAction::CycleMode,
                                                   LtsMenuAction::Slower, LtsMenuAction::Resume};
};

inline constexpr LtsMenuAction kLookToPieCatalog[] = {
    LtsMenuAction::Faster,    LtsMenuAction::Slower, LtsMenuAction::Reset, LtsMenuAction::Quit,
    LtsMenuAction::CycleMode, LtsMenuAction::Resume, LtsMenuAction::Edit,
};
inline constexpr int kLookToPieCatalogCount =
    int(sizeof(kLookToPieCatalog) / sizeof(kLookToPieCatalog[0]));

static_assert(kLookToPieMaxButtons <= ComboMouseHit::kMaxWedgeCount);
static_assert(kLookToPieCatalogCount >= kLookToPieMaxButtons);

[[nodiscard]] inline const char* ltsMenuActionId(LtsMenuAction a)
{
    switch (a) {
    case LtsMenuAction::Resume:
        return "resume";
    case LtsMenuAction::Faster:
        return "faster";
    case LtsMenuAction::Slower:
        return "slower";
    case LtsMenuAction::Reset:
        return "reset";
    case LtsMenuAction::Quit:
        return "quit";
    case LtsMenuAction::CycleMode:
        return "cycle";
    case LtsMenuAction::Edit:
        return "edit";
    case LtsMenuAction::None:
        return "";
    }
    return "";
}

[[nodiscard]] inline const char* ltsMenuActionLabel(LtsMenuAction a)
{
    switch (a) {
    case LtsMenuAction::Resume:
        return "Resume";
    case LtsMenuAction::Faster:
        return "Faster";
    case LtsMenuAction::Slower:
        return "Slower";
    case LtsMenuAction::Reset:
        return "Reset";
    case LtsMenuAction::Quit:
        return "Quit";
    case LtsMenuAction::CycleMode:
        return "Direction";
    case LtsMenuAction::Edit:
        return "Editor";
    case LtsMenuAction::None:
        return "";
    }
    return "";
}

[[nodiscard]] inline const char* ltsMenuActionIcon(LtsMenuAction a, LtsScrollMode mode)
{
    switch (a) {
    case LtsMenuAction::Resume:
        return "playArrow";
    case LtsMenuAction::Faster:
        return "LookToScrollSpeedFast";
    case LtsMenuAction::Slower:
        return "LookToScrollSpeedSlow";
    case LtsMenuAction::Reset:
        return "cycle";
    case LtsMenuAction::Quit:
        return "close";
    case LtsMenuAction::CycleMode:
        return ltsScrollModeIcon(mode);
    case LtsMenuAction::Edit:
        return "editSquare";
    case LtsMenuAction::None:
        return "";
    }
    return "";
}

[[nodiscard]] inline LtsMenuAction ltsMenuActionFromId(const QString& id)
{
    if (id == QLatin1String("resume")) {
        return LtsMenuAction::Resume;
    }
    if (id == QLatin1String("faster")) {
        return LtsMenuAction::Faster;
    }
    if (id == QLatin1String("slower")) {
        return LtsMenuAction::Slower;
    }
    if (id == QLatin1String("reset")) {
        return LtsMenuAction::Reset;
    }
    if (id == QLatin1String("quit")) {
        return LtsMenuAction::Quit;
    }
    if (id == QLatin1String("cycle")) {
        return LtsMenuAction::CycleMode;
    }
    if (id == QLatin1String("edit") || id == QLatin1String("editor")) {
        return LtsMenuAction::Edit;
    }
    return LtsMenuAction::None;
}

[[nodiscard]] inline bool lookToPieContains(const LookToPieLayout& p, LtsMenuAction a, int end)
{
    const int n = qBound(0, end, kLookToPieMaxButtons);
    for (int i = 0; i < n; ++i) {
        if (p.buttons[i] == a) {
            return true;
        }
    }
    return false;
}

[[nodiscard]] inline LtsMenuAction lookToPieFirstUnused(const LookToPieLayout& p, int usedCount)
{
    for (int i = 0; i < kLookToPieCatalogCount; ++i) {
        const LtsMenuAction a = kLookToPieCatalog[i];
        if (!lookToPieContains(p, a, usedCount)) {
            return a;
        }
    }
    return LtsMenuAction::Resume;
}

inline void clampLookToPieLayout(LookToPieLayout& p)
{
    p.count = qBound(kLookToPieMinButtons, p.count, kLookToPieMaxButtons);
    for (int i = 0; i < p.count; ++i) {
        if (p.buttons[i] == LtsMenuAction::None || lookToPieContains(p, p.buttons[i], i)) {
            p.buttons[i] = lookToPieFirstUnused(p, i);
        }
    }
}

[[nodiscard]] inline LookToPieLayout defaultLookToPieLayout()
{
    LookToPieLayout p;
    clampLookToPieLayout(p);
    return p;
}

inline void lookToPieSetCount(LookToPieLayout& p, int count)
{
    count = qBound(kLookToPieMinButtons, count, kLookToPieMaxButtons);
    if (count > p.count) {
        for (int i = p.count; i < count; ++i) {
            if (p.buttons[i] == LtsMenuAction::None || lookToPieContains(p, p.buttons[i], i)) {
                p.buttons[i] = lookToPieFirstUnused(p, i);
            }
        }
    }
    p.count = count;
    clampLookToPieLayout(p);
}

/// Pie hits: wedge slot → configured action. Hole / ring / miss → None.
[[nodiscard]] inline LtsMenuAction ltsMenuActionFromHit(ComboMouseHit::Band band, int wedge,
                                                        const LookToPieLayout& pie)
{
    if (band != ComboMouseHit::Band::Slice || wedge < 0 || wedge >= pie.count) {
        return LtsMenuAction::None;
    }
    return pie.buttons[wedge];
}

[[nodiscard]] inline LtsMenuAction ltsMenuActionFromHit(ComboMouseHit::Band band, int wedge)
{
    return ltsMenuActionFromHit(band, wedge, defaultLookToPieLayout());
}

inline void fillLtsSliceIcons(LtsScrollMode mode, const LookToPieLayout& pie,
                              const char* out[ComboMouseHit::kMaxWedgeCount])
{
    for (int i = 0; i < ComboMouseHit::kMaxWedgeCount; ++i) {
        out[i] = "";
    }
    const int n = qBound(0, pie.count, ComboMouseHit::kMaxWedgeCount);
    for (int i = 0; i < n; ++i) {
        out[i] = ltsMenuActionIcon(pie.buttons[i], mode);
    }
}

struct LookToPieSector {
    double fillStartDeg;
    bool clockwise;
    double outerScale;
};

/// Visible-arc packing for the look-to pie. Buttons keep user order along this arc.
inline constexpr LookToPieSector kLtsSector[ComboMouseHit::kRegionCount] = {
    {0.0, true, 1.0},
    {0.0, true, 1.0},
    {180.0, true, 1.0},
    {90.0, true, 1.0},
    {270.0, true, 1.0},
    {90.0, true, ComboMouseHit::kCornerOuterScale},
    {180.0, true, ComboMouseHit::kCornerOuterScale},
    {270.0, true, ComboMouseHit::kCornerOuterScale},
    {0.0, true, ComboMouseHit::kCornerOuterScale},
};

[[nodiscard]] inline ComboMouseHit::Layout makeLtsLayout(QPointF origin, const QRectF& screen,
                                                         double deadzone, double ringOuter,
                                                         double fullPieOuter,
                                                         const LookToPieLayout& pie)
{
    ComboMouseHit::Layout L;
    const ComboMouseHit::Region r =
        ComboMouseHit::initSector(L, origin, screen, deadzone, ringOuter, fullPieOuter);
    const LookToPieSector& sec = kLtsSector[int(r)];
    L.pieOuter = fullPieOuter * sec.outerScale;
    int order[ComboMouseHit::kMaxWedgeCount]{};
    const int n = qBound(kLookToPieMinButtons, pie.count, kLookToPieMaxButtons);
    for (int i = 0; i < n; ++i) {
        order[i] = i;
    }
    ComboMouseHit::fillBand(L, ringOuter, L.pieOuter, sec.fillStartDeg, L.arcSpanDeg, sec.clockwise,
                            order, n);
    return L;
}

[[nodiscard]] inline ComboMouseHit::Layout makeLtsLayout(QPointF origin, const QRectF& screen,
                                                         double deadzone, double ringOuter,
                                                         double fullPieOuter)
{
    return makeLtsLayout(origin, screen, deadzone, ringOuter, fullPieOuter,
                         defaultLookToPieLayout());
}

/// Screen-position picker for the dial editor, row-major, matching a 3×3 map.
struct LookToPiePlaceSpec {
    const char* id;
    const char* label;
    ComboMouseHit::Region region;
};

inline constexpr LookToPiePlaceSpec kLookToPiePlaces[] = {
    {"tl", "TL", ComboMouseHit::Region::TL},
    {"top", "Top", ComboMouseHit::Region::Top},
    {"tr", "TR", ComboMouseHit::Region::TR},
    {"left", "Left", ComboMouseHit::Region::Left},
    {"full", "Center", ComboMouseHit::Region::Full},
    {"right", "Right", ComboMouseHit::Region::Right},
    {"bl", "BL", ComboMouseHit::Region::BL},
    {"bottom", "Bottom", ComboMouseHit::Region::Bottom},
    {"br", "BR", ComboMouseHit::Region::BR},
};
inline constexpr int kLookToPiePlaceCount =
    int(sizeof(kLookToPiePlaces) / sizeof(kLookToPiePlaces[0]));

[[nodiscard]] inline const LookToPiePlaceSpec& lookToPiePlaceSpec(ComboMouseHit::Region region)
{
    for (const LookToPiePlaceSpec& spec : kLookToPiePlaces) {
        if (spec.region == region) {
            return spec;
        }
    }
    return kLookToPiePlaces[4];
}

[[nodiscard]] inline ComboMouseHit::Region lookToPiePlaceFromId(const QString& id)
{
    for (const LookToPiePlaceSpec& spec : kLookToPiePlaces) {
        if (id == QLatin1String(spec.id)) {
            return spec.region;
        }
    }
    return ComboMouseHit::Region::Full;
}

/// Fit the live pie for `place` inside `cell`. `originOut` is in `cell` coordinates.
/// Corner pies use the same 2× outer scale as the on-screen control.
[[nodiscard]] inline ComboMouseHit::Layout lookToPiePreviewLayout(const QRectF& cell,
                                                                  ComboMouseHit::Region place,
                                                                  const LookToPieLayout& pie,
                                                                  QPointF* originOut)
{
    const double pad = 8.0;
    const double w = qMax(1.0, cell.width());
    const double h = qMax(1.0, cell.height());
    const bool corner = place == ComboMouseHit::Region::TL || place == ComboMouseHit::Region::TR
                        || place == ComboMouseHit::Region::BR || place == ComboMouseHit::Region::BL;
    const bool verticalEdge =
        place == ComboMouseHit::Region::Left || place == ComboMouseHit::Region::Right;
    double outer = 0.0;
    if (place == ComboMouseHit::Region::Full || corner) {
        outer = qMin(w, h) * 0.5 - pad;
    } else if (verticalEdge) {
        outer = qMin(w - pad * 2.0, h * 0.5 - pad);
    } else {
        outer = qMin(h - pad * 2.0, w * 0.5 - pad);
    }
    outer = qMax(24.0, outer);
    const double inset = qMin(10.0, qMax(4.0, outer * 0.04));
    QPointF origin = cell.center();
    switch (place) {
    case ComboMouseHit::Region::Left:
        origin = QPointF(cell.left() + inset, cell.center().y());
        break;
    case ComboMouseHit::Region::Right:
        origin = QPointF(cell.right() - inset, cell.center().y());
        break;
    case ComboMouseHit::Region::Top:
        origin = QPointF(cell.center().x(), cell.top() + inset);
        break;
    case ComboMouseHit::Region::Bottom:
        origin = QPointF(cell.center().x(), cell.bottom() - inset);
        break;
    case ComboMouseHit::Region::TL:
        origin = QPointF(cell.left() + inset, cell.top() + inset);
        break;
    case ComboMouseHit::Region::TR:
        origin = QPointF(cell.right() - inset, cell.top() + inset);
        break;
    case ComboMouseHit::Region::BR:
        origin = QPointF(cell.right() - inset, cell.bottom() - inset);
        break;
    case ComboMouseHit::Region::BL:
        origin = QPointF(cell.left() + inset, cell.bottom() - inset);
        break;
    case ComboMouseHit::Region::Full:
        break;
    }
    if (originOut) {
        *originOut = origin;
    }
    return makeLtsLayout(origin, cell, outer * 0.22, outer * 0.50, outer, pie);
}

} // namespace gazer
