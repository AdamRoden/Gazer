#pragma once

#include "layout/PageBox.h"
#include "layout/ProgressStyle.h"

#include <QColor>
#include <QHash>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QStringView>
#include <QVector>
#include <optional>

namespace gazer {

/// One offset/size component. Proportion iff the token contained `.` or `/`; else pixels.
/// Suffix `h` (`0.25h`, `1/4h`) is a proportion of the reference *height* on either axis
/// (square boards: `size="0.25h,0.25h"`).
/// `Expression` is absolute pixels from `A_ScreenWidth` / `A_ScreenHeight` arithmetic
/// (`A_ScreenHeight/9*16`, `clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth)`).
struct PageDim {
    enum class Unit { Unset, Pixels, Proportion, HeightProportion, Expression };

    Unit unit = Unit::Unset;
    double value = 0.0;
    /// Original expression text when `unit == Expression`.
    QString expr;

    [[nodiscard]] bool isSet() const { return unit != Unit::Unset; }

    [[nodiscard]] static PageDim pixels(double px)
    {
        PageDim d;
        d.unit = Unit::Pixels;
        d.value = px;
        return d;
    }

    [[nodiscard]] static PageDim proportion(double p)
    {
        PageDim d;
        d.unit = Unit::Proportion;
        d.value = p;
        return d;
    }

    [[nodiscard]] static PageDim heightProportion(double p)
    {
        PageDim d;
        d.unit = Unit::HeightProportion;
        d.value = p;
        return d;
    }

    [[nodiscard]] static PageDim expression(const QString& text)
    {
        PageDim d;
        d.unit = Unit::Expression;
        d.expr = text.trimmed();
        return d;
    }

    /// @p axisRef is width for x / height for y. @p heightRef is the box height
    /// (used by HeightProportion on either axis). One-arg form uses @p axisRef for both.
    /// Expressions use @p screenWidth / @p screenHeight (`A_ScreenWidth` / `A_ScreenHeight`).
    [[nodiscard]] double resolve(double axisRef) const { return resolve(axisRef, axisRef); }

    [[nodiscard]] double resolve(double axisRef, double heightRef) const
    {
        return resolve(axisRef, heightRef, 0.0, 0.0);
    }

    [[nodiscard]] double resolve(double axisRef, double heightRef, double screenWidth,
                                 double screenHeight) const;
};

struct PageDimPair {
    PageDim x;
    PageDim y;

    [[nodiscard]] bool isSet() const { return x.isSet() || y.isSet(); }
};

/// One grid track (row height or column width). XAML GridLength-like:
/// `*` / `2*` share leftover after fixed tracks; otherwise a `PageDim`
/// (integer pixels, `0.25` / `1/4` of the inner axis, `h` height proportion,
/// or `A_ScreenWidth` / `A_ScreenHeight` expressions). Optional `px` suffix
/// forces pixels (`80px`).
struct PageTrackSize {
    enum class Kind { Star, Dim };

    Kind kind = Kind::Star;
    double star = 1.0;
    PageDim dim;

    [[nodiscard]] bool isStar() const { return kind == Kind::Star; }
    [[nodiscard]] bool isUnitStar() const { return isStar() && qAbs(star - 1.0) < 1e-9; }

    [[nodiscard]] static PageTrackSize starWeight(double w = 1.0)
    {
        PageTrackSize t;
        t.kind = Kind::Star;
        t.star = w > 0.0 ? w : 1.0;
        return t;
    }

    [[nodiscard]] static PageTrackSize fromDim(const PageDim& d)
    {
        PageTrackSize t;
        t.kind = Kind::Dim;
        t.dim = d;
        return t;
    }
};

/// Top pins top-center to top-center of the reference.
enum class PageAnchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight
};

/// One authored chrome color: empty, `#RRGGBB` / `#AARRGGBB`, a theme role, or a brand key.
/// Resolved at paint from the live theme.
struct PageColor {
    QString token;

    PageColor() = default;
    PageColor(const QColor& c) { *this = c; }

    [[nodiscard]] bool isSet() const { return !token.isEmpty(); }
    [[nodiscard]] explicit operator bool() const { return isSet(); }

    void reset() { token.clear(); }

    void overlay(const PageColor& ovr)
    {
        if (ovr.isSet()) {
            *this = ovr;
        }
    }

    PageColor& operator=(const QColor& c)
    {
        if (!c.isValid()) {
            token.clear();
        } else if (c.alpha() < 255) {
            token = c.name(QColor::HexArgb);
        } else {
            token = c.name(QColor::HexRgb);
        }
        return *this;
    }

    [[nodiscard]] QColor parsed() const { return token.isEmpty() ? QColor() : QColor(token); }
};

struct PageChrome {
    PageColor background;
    PageColor foreground;
    PageColor borderColor;
    std::optional<PageBox> thickness;
    std::optional<PageBox> radius;
    std::optional<double> blur;
    std::optional<ProgressStyle> progressStyle;
    PageColor progressColor;

    [[nodiscard]] bool hasBlur() const { return blur.has_value() && *blur > 0.0; }

    static constexpr double kDefaultThickness = 1.0;
    static constexpr double kDefaultRadius = 8.0;

    [[nodiscard]] PageBox resolvedRadius() const
    {
        return radius.value_or(PageBox::all(kDefaultRadius));
    }

    [[nodiscard]] PageBox resolvedThickness() const
    {
        return thickness.value_or(PageBox::all(kDefaultThickness));
    }

    [[nodiscard]] bool hasAny() const
    {
        return background.isSet() || foreground.isSet() || borderColor.isSet()
               || thickness.has_value() || radius.has_value() || blur.has_value()
               || progressStyle.has_value() || progressColor.isSet();
    }

    /// Grids paint a surface only. Labels, dwell rings, and progress never use these.
    [[nodiscard]] PageChrome withoutItemPaint() const
    {
        PageChrome out = *this;
        out.foreground.reset();
        out.progressStyle.reset();
        out.progressColor.reset();
        return out;
    }

    [[nodiscard]] PageChrome withOverrides(const PageChrome& ovr) const
    {
        PageChrome out = *this;
        out.background.overlay(ovr.background);
        out.foreground.overlay(ovr.foreground);
        out.borderColor.overlay(ovr.borderColor);
        out.progressColor.overlay(ovr.progressColor);
        if (ovr.thickness) {
            out.thickness = ovr.thickness;
        }
        if (ovr.radius) {
            out.radius = ovr.radius;
        }
        if (ovr.blur) {
            out.blur = ovr.blur;
        }
        if (ovr.progressStyle) {
            out.progressStyle = ovr.progressStyle;
        }
        return out;
    }
};

struct PageDwell {
    std::optional<int> scanGrace;
    std::optional<int> dwellGrace;
    /// Present even when the sequence contains 0 (immediate fire after scan grace).
    std::optional<QVector<int>> activation;

    [[nodiscard]] bool hasAny() const
    {
        return scanGrace.has_value() || dwellGrace.has_value() || activation.has_value();
    }

    [[nodiscard]] PageDwell withOverrides(const PageDwell& ovr) const
    {
        PageDwell out = *this;
        if (ovr.scanGrace) {
            out.scanGrace = ovr.scanGrace;
        }
        if (ovr.dwellGrace) {
            out.dwellGrace = ovr.dwellGrace;
        }
        if (ovr.activation) {
            out.activation = ovr.activation;
        }
        return out;
    }
};

enum class PageActionType {
    Send,
    Click,
    Move,
    MoveAndClick,
    LeftDrag,
    Command,
    Nav,
    HostPage,
    ShowLayers,
    GoBack,
    Speak,
    Ahk,
    Run,
    Unknown
};

enum class PageVerb { Open, Close, Toggle };
enum class PageNavScope { Id, All, Self, Others };
enum class PageZoomMode { Off, Settings, Level };
enum class PageMoveMode { Gaze, Absolute, Relative, Direction };
enum class PageClickKind { Default, Double, Down, Up, Toggle };
enum class PageRunKind { Python, Ahk };

struct PageAction {
    PageActionType type = PageActionType::Unknown;
    QString value;
    QString args;
    QString ahkSource;
    PageRunKind runKind = PageRunKind::Python;
    QString runFile;
    QString runKey;
    bool runPersist = false;

    QString sendKey;
    QString sendEdge; // Down / Up / empty = tap
    int sendDurationMs = 0;
    /// Alternate Send key while OS Shift is held. Empty = use `sendKey`.
    QString shiftSendKey;

    PageVerb verb = PageVerb::Open;
    PageNavScope targetScope = PageNavScope::Id;
    QString targetId;
    /// HostPage: optional host catalog id. Empty = source page (or the host that embeds it).
    QString hostId;
    bool breadcrumb = false;

    QString button;
    PageClickKind clickKind = PageClickKind::Default;

    PageMoveMode moveMode = PageMoveMode::Gaze;
    PageDim moveX;
    PageDim moveY;
    /// LeftDrag: true = `LeftDragTo` (gaze start, this value is the end).
    bool dragTo = false;
    PageAnchor moveDirection = PageAnchor::Top;
    /// -1 = use the mouse-assist step amount.
    int moveAmount = -1;
    PageZoomMode zoomMode = PageZoomMode::Off;
    int zoomLevel = 0;

    QString command;
    QString speakText;
    /// ShowLayers: replace the page's visible set with these numbers.
    QVector<int> layers;
};

/// Rapid dwell for keys, composer typing, modifiers, and mapping key commands.
/// Settings / nav / assist toggles / mouse / AHK / Run use standard dwell.
[[nodiscard]] inline bool isRapidDwellCommand(QStringView name)
{
    const QString n = name.toString();
    if (n.isEmpty()) {
        return false;
    }
    if (n == QLatin1String("compose.backspace") || n == QLatin1String("compose.deleteWord")) {
        return true;
    }
    if (n.startsWith(QLatin1String("settings.")) || n.startsWith(QLatin1String("theme."))
        || n.startsWith(QLatin1String("speech.")) || n.startsWith(QLatin1String("history."))
        || n.startsWith(QLatin1String("soundboard.")) || n.startsWith(QLatin1String("compose."))
        || n.startsWith(QLatin1String("headPose.")) || n.startsWith(QLatin1String("lts."))
        || n.startsWith(QLatin1String("lookTo")) || n.startsWith(QLatin1String("gazer."))
        || n.startsWith(QLatin1String("toggle"))
        || n.startsWith(QLatin1String("mouse")) || n.startsWith(QLatin1String("cycleMouse"))
        || n.startsWith(QLatin1String("leftDrag"))) {
        return false;
    }
    static const QSet<QString> kChrome{
        QStringLiteral("quitApp"),
        QStringLiteral("openPageEditor"),
        QStringLiteral("openPreview"),
        QStringLiteral("openLogFolder"),
        QStringLiteral("suspendDwell"),
        QStringLiteral("resumeDwell"),
        QStringLiteral("stopAllActionLoops"),
    };
    return !kChrome.contains(n);
}

[[nodiscard]] inline bool usesRapidDwell(const QVector<PageAction>& actions)
{
    for (const PageAction& a : actions) {
        switch (a.type) {
        case PageActionType::Send:
            return true;
        case PageActionType::Command:
            if (isRapidDwellCommand(a.command)) {
                return true;
            }
            break;
        default:
            break;
        }
    }
    return false;
}

struct PagePhase {
    QVector<PageAction> actions;
};

[[nodiscard]] inline bool usesRapidDwell(const QVector<PageAction>& actions,
                                         const QVector<PagePhase>& phases)
{
    if (!phases.isEmpty()) {
        for (const PagePhase& p : phases) {
            if (usesRapidDwell(p.actions)) {
                return true;
            }
        }
        return false;
    }
    return usesRapidDwell(actions);
}

/// Lock-on time for a slider or scrollbar. Gaze stays this long, the ring fills,
/// then `GazeTrack` may move the thumb. A cell `scanGrace` overrides it.
inline constexpr int kTrackLockMs = 400;

/// Master-volume track (`role="slider"` `caption="volume"`). Passive to dwell.
/// `VolumeBoard` uses `kTrackLockMs` when the cell omits `scanGrace`.
[[nodiscard]] inline bool isVolumeSlider(const QString& role, const QString& caption)
{
    return role.compare(QLatin1String("slider"), Qt::CaseInsensitive) == 0
           && caption.compare(QLatin1String("volume"), Qt::CaseInsensitive) == 0;
}

/// label / value / display / face / slider / preview / scrollbar / colorfield /
/// headpreview / curvefield / piepreview are not dwell targets (slider/curvefield with actions are).
/// `face` paints like a board button, including its icon.
[[nodiscard]] inline bool pageRoleIsPassive(QStringView role)
{
    const QString r = role.toString().trimmed().toLower();
    return r == QLatin1String("label") || r == QLatin1String("value")
           || r == QLatin1String("display") || r == QLatin1String("face")
           || r == QLatin1String("slider")
           || r == QLatin1String("preview") || r == QLatin1String("scrollbar")
           || r == QLatin1String("colorfield")
           || r == QLatin1String("headpreview") || r == QLatin1String("curvefield")
           || r == QLatin1String("piepreview");
}

/// How a grid lays out its children. `Mesh` is the row/column grid. `Card` lays out as a column.
enum class PageFlow { Mesh, Row, Column, Card };

struct PageLeaf {
    QString id;
    /// False when `id` was assigned so the session can address the control. The writer omits it.
    bool authoredId = true;
    QString styleId;
    QString dwellId;
    PageChrome style;
    PageDwell dwell;
    QString label;
    QString icon;
    QString caption;
    QString settingKey;
    QString activeState;
    QString role;
    QString textStyle;
    QString visibleWhen;
    /// UTF-16 offset in `label` for a blinking caret; -1 = none.
    int caretIndex = -1;
    /// Soft-wrap line for `caretIndex`. -1 lets paint pick the line that contains it.
    int caretLine = -1;
    /// Inclusive start and exclusive end of a phrase selection. -1 = none.
    int selectionStart = -1;
    int selectionEnd = -1;
    bool suspendExempt = false;
    bool actionLoop = false;
    /// Zones only. Cells take shell from their grid.
    bool shell = false;
    QVector<PageAction> actions;
    /// When non-empty, dwell activations cycle these instead of firing `actions`.
    QVector<PagePhase> phases;

    /// Dwell/click target. Passive roles are not. A tab with no actions is the
    /// current tab (selected, not a navigation target).
    [[nodiscard]] bool isInteractive() const
    {
        if ((role.compare(QLatin1String("slider"), Qt::CaseInsensitive) == 0
             || role.compare(QLatin1String("curvefield"), Qt::CaseInsensitive) == 0)
            && !actions.isEmpty()) {
            return true;
        }
        if (pageRoleIsPassive(role)) {
            return false;
        }
        if (role.compare(QLatin1String("tab"), Qt::CaseInsensitive) == 0 && actions.isEmpty()
            && phases.isEmpty()) {
            return false;
        }
        // A swatch with no action is a color well. Theme swatches keep their commands.
        const QString well = role.trimmed().toLower();
        if ((well == QLatin1String("swatch") || well == QLatin1String("swatchrect"))
            && actions.isEmpty() && phases.isEmpty()) {
            return false;
        }
        return true;
    }
};

struct PageCell : PageLeaf {
    int row = 0;
    int col = 0;
    int rowSpan = 1;
    int colSpan = 1;
};

struct PageGrid {
    QString id;
    /// False when `id` was assigned so the session can address the grid. The writer omits it.
    bool authoredId = true;
    PageFlow flow = PageFlow::Mesh;
    bool nested = false;
    bool desktopMode = false;
    PageAnchor anchor = PageAnchor::TopLeft;
    PageDimPair offset;
    PageDimPair size;
    int rows = 1;
    int columns = 1;
    int row = 0;
    int col = 0;
    int rowSpan = 1;
    int colSpan = 1;
    int gapPx = 0;
    int marginPx = 0;
    /// Row sizes (`80,*,120`). Empty = all `*`.
    QVector<PageTrackSize> rowTracks;
    /// Column sizes (`200,*,*`). Empty = all `*`.
    QVector<PageTrackSize> columnTracks;
    bool drawerMotion = false;
    bool autoClose = false;
    /// Fixed tracks keep their pixel size when they overflow this grid. A star row is the
    /// natural height of the subgrid in that row. Children clip to the slot.
    /// `scrollOffset` is a runtime pixel shift and is not written back to XML.
    bool scroll = false;
    int scrollOffset = 0;
    /// Membership in page layers (`layers="1,2"`). Default `{1}`.
    QVector<int> layers{1};
    /// Root chrome: painted and hit above every non-shell Grid/Zone.
    bool shell = false;
    /// Catalog page id whose named grid fills this slot (nested placement).
    QString src;
    /// Grid id inside `src` (`grid="board"`). Empty = the fragment's first top-level grid.
    QString srcGrid;
    QString styleId;
    QString dwellId;
    PageChrome style;
    PageDwell dwell;
    QVector<PageGrid> subGrids;
    QVector<PageCell> cells;
};

[[nodiscard]] inline QVector<PageTrackSize> starTracks(const QVector<double>& weights)
{
    QVector<PageTrackSize> out;
    out.reserve(weights.size());
    for (double w : weights) {
        out.push_back(PageTrackSize::starWeight(w));
    }
    return out;
}

/// False if any token is not an integer >= 1. Empty input yields an empty list (true).
[[nodiscard]] inline bool parseLayerListStrict(QStringView csv, QVector<int>& out)
{
    out.clear();
    for (QString part : csv.toString().split(QLatin1Char(','))) {
        part = part.trimmed();
        if (part.isEmpty()) {
            continue;
        }
        bool ok = false;
        const int n = part.toInt(&ok);
        if (!ok || n < 1) {
            out.clear();
            return false;
        }
        if (!out.contains(n)) {
            out.push_back(n);
        }
    }
    return true;
}

[[nodiscard]] inline QVector<int> parseLayerList(QStringView csv)
{
    QVector<int> out;
    (void)parseLayerListStrict(csv, out);
    return out;
}

[[nodiscard]] inline QString layerListCsv(const QVector<int>& layers)
{
    QStringList parts;
    parts.reserve(layers.size());
    for (int n : layers) {
        parts.push_back(QString::number(n));
    }
    return parts.join(QLatin1Char(','));
}

[[nodiscard]] inline QVector<int> defaultLayers()
{
    return {1};
}

[[nodiscard]] inline bool isDefaultLayerList(const QVector<int>& layers)
{
    return layers.isEmpty() || (layers.size() == 1 && layers[0] == 1);
}

/// Empty means layer 1. A page always has a visible set.
[[nodiscard]] inline QVector<int> normalizedLayers(const QVector<int>& layers)
{
    return layers.isEmpty() ? defaultLayers() : layers;
}

[[nodiscard]] inline bool layersVisible(const QVector<int>& itemLayers, const QVector<int>& shown)
{
    const QVector<int> item = normalizedLayers(itemLayers);
    const QVector<int> vis = normalizedLayers(shown);
    for (int n : item) {
        if (vis.contains(n)) {
            return true;
        }
    }
    return false;
}

struct PageZone : PageLeaf {
    bool desktopMode = false;
    PageAnchor anchor = PageAnchor::TopLeft;
    PageDimPair offset;
    PageDimPair size;
    PageDimPair dwellOffset;
    PageDimPair dwellSize;
    /// Membership in page layers (`layers="1,2"`). Default `{1}`.
    QVector<int> layers{1};
};

struct PageDocument {
    QString id;
    QString name;
    bool master = false;
    bool autoClose = false;
    /// Layers visible when the page opens. Default `{1}`. Live session mutates this.
    QVector<int> showLayers{1};
    PageChrome style;
    PageDwell dwell;
    QHash<QString, PageChrome> styles;
    QHash<QString, PageDwell> dwells;
    QVector<PageGrid> grids;
    QVector<PageZone> zones;

    [[nodiscard]] bool isValid() const { return !id.isEmpty(); }

    [[nodiscard]] const PageGrid* findGrid(const QString& gridId) const
    {
        return findGridIn(grids, gridId);
    }

    [[nodiscard]] PageGrid* findGrid(const QString& gridId)
    {
        return findGridIn(grids, gridId);
    }

    [[nodiscard]] const PageCell* findCell(const QString& cellId) const
    {
        return findCellIn(grids, cellId);
    }

    [[nodiscard]] PageCell* findCell(const QString& cellId)
    {
        return findCellIn(grids, cellId);
    }

    [[nodiscard]] const PageZone* findZone(const QString& zoneId) const
    {
        for (const PageZone& z : zones) {
            if (z.id == zoneId) {
                return &z;
            }
        }
        return nullptr;
    }

    [[nodiscard]] PageZone* findZone(const QString& zoneId)
    {
        for (PageZone& z : zones) {
            if (z.id == zoneId) {
                return &z;
            }
        }
        return nullptr;
    }

private:
    [[nodiscard]] static const PageGrid* findGridIn(const QVector<PageGrid>& nodes,
                                                    const QString& gridId)
    {
        for (const PageGrid& g : nodes) {
            if (!gridId.isEmpty() && g.id == gridId) {
                return &g;
            }
            if (const PageGrid* nested = findGridIn(g.subGrids, gridId)) {
                return nested;
            }
        }
        return nullptr;
    }

    [[nodiscard]] static PageGrid* findGridIn(QVector<PageGrid>& nodes, const QString& gridId)
    {
        for (PageGrid& g : nodes) {
            if (!gridId.isEmpty() && g.id == gridId) {
                return &g;
            }
            if (PageGrid* nested = findGridIn(g.subGrids, gridId)) {
                return nested;
            }
        }
        return nullptr;
    }

    [[nodiscard]] static const PageCell* findCellIn(const QVector<PageGrid>& nodes,
                                                    const QString& cellId)
    {
        if (cellId.isEmpty()) {
            return nullptr;
        }
        for (const PageGrid& g : nodes) {
            for (const PageCell& c : g.cells) {
                if (c.id == cellId) {
                    return &c;
                }
            }
            if (const PageCell* nested = findCellIn(g.subGrids, cellId)) {
                return nested;
            }
        }
        return nullptr;
    }

    [[nodiscard]] static PageCell* findCellIn(QVector<PageGrid>& nodes, const QString& cellId)
    {
        if (cellId.isEmpty()) {
            return nullptr;
        }
        for (PageGrid& g : nodes) {
            for (PageCell& c : g.cells) {
                if (c.id == cellId) {
                    return &c;
                }
            }
            if (PageCell* nested = findCellIn(g.subGrids, cellId)) {
                return nested;
            }
        }
        return nullptr;
    }
};

} // namespace gazer
