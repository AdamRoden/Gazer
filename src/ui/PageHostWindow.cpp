#include "ui/PageHostWindow.h"

#include "input/KeyGlyphs.h"
#include "input/KeyNames.h"

#include "ui/BoardPaint.h"
#include "ui/PhraseLayout.h"
#include "utils/WinOverlay.h"

#include <QCloseEvent>
#include <QHash>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPixmap>
#include <QQuickPaintedItem>
#include <QSet>
#include <QStringList>
#include <QTimer>
#include <QTransform>
#include <QtMath>
#include <utility>

#ifdef Q_OS_WIN
#  ifndef WIN32_LEAN_AND_MEAN
#    define WIN32_LEAN_AND_MEAN
#  endif
#  include <windows.h>
#  include <windowsx.h>
#endif

namespace gazer {

/// Hover fill delay. Independent of scan grace (rings/chips still use that).
constexpr int kHoverDelayMs = 100;
/// Idle-close warning. Applied per closing page, not to the host window.
constexpr double kPageFadeOpacity = 0.5;

namespace {

/// Drawer and More share a bottom edge and a height, so that slide does not
/// change the vertical span. Opening the keyboard does.
[[nodiscard]] bool verticalSpanJumped(const QRect& from, const QRect& to, int slack)
{
    if (from.width() <= 1 || from.height() <= 1 || to.width() <= 1 || to.height() <= 1) {
        return false;
    }
    return qAbs(to.top() - from.top()) > slack || qAbs(to.height() - from.height()) > slack;
}

} // namespace

class PageHostItem final : public QQuickPaintedItem {
public:
    explicit PageHostItem(PageHostWindow* host, QQuickItem* parent)
        : QQuickPaintedItem(parent)
        , m_host(host)
    {
        setAntialiasing(true);
        setOpaquePainting(false);
        setFillColor(Qt::transparent);
        setAcceptedMouseButtons(Qt::LeftButton);
    }

    void paint(QPainter* p) override
    {
        if (!p || !m_host) {
            return;
        }
        const int hold = m_host->m_hold.load(std::memory_order_acquire);
        p->setRenderHint(QPainter::Antialiasing, true);
        p->save();
        p->setCompositionMode(QPainter::CompositionMode_Source);
        p->fillRect(boundingRect(), Qt::transparent);
        p->restore();
        m_host->paintScene(*p, PageHostWindow::ChromePass::Live);
        if (!m_host->m_flashRect.isEmpty()) {
            const QRectF fr = m_host->m_flashRect.translated(-m_host->paintOrigin());
            const QColor fc = m_host->m_progress.resolvedFlashColor(m_host->m_theme.text);
            const PageBox radii =
                m_host->m_flashRadii.isSet() ? m_host->m_flashRadii
                                             : PageBox::all(PageChrome::kDefaultRadius);
            p->save();
            const QHash<QString, int> stack =
                PageHit::pageStackOrder(m_host->m_targets, m_host->m_gridPaints);
            int flashZ = -1;
            for (const PageTarget& t : m_host->m_targets) {
                if (sessionKey(t) == m_host->m_flashId) {
                    flashZ = stack.value(t.pageId, -1);
                    break;
                }
            }
            QPainterPath holes;
            const QPoint origin = m_host->paintOrigin();
            for (const PageGridPaint& g : m_host->m_gridPaints) {
                if (stack.value(g.pageId, -1) <= flashZ) {
                    continue;
                }
                const QRectF r = PageHit::mapDrawer(g.drawerMotion, g.visual, m_host->m_drawerXf,
                                                    m_host->m_drawerScale)
                                     .translated(-origin);
                if (!r.isEmpty()) {
                    holes.addRect(r);
                }
            }
            if (!holes.isEmpty()) {
                QPainterPath window;
                window.addRect(boundingRect());
                p->setClipPath(window.subtracted(holes), Qt::IntersectClip);
            }
            BoardPaint::fillRound(*p, fr, radii, fc);
            BoardPaint::strokeRound(*p, fr, radii, fc, PageBox::all(3.5));
            p->restore();
        }
        if (hold == PageHostWindow::HoldArmed) {
            int expected = PageHostWindow::HoldArmed;
            m_host->m_hold.compare_exchange_strong(expected, PageHostWindow::HoldPainted,
                                                   std::memory_order_release,
                                                   std::memory_order_relaxed);
        }
    }

protected:
    void mouseReleaseEvent(QMouseEvent* event) override
    {
        if (!event || !m_host || event->button() != Qt::LeftButton) {
            return;
        }
        const QString id = m_host->mouseHit(event->globalPosition());
        if (!id.isEmpty()) {
            emit m_host->targetClicked(id);
        }
    }

private:
    PageHostWindow* m_host = nullptr;
};

PageHostWindow::PageHostWindow(QWindow* parent)
    : QQuickWindow(parent)
    , m_glass(this)
{
    setColor(Qt::transparent);
    setFlags(Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint | Qt::Tool
             | Qt::WindowDoesNotAcceptFocus);
    setTitle(QStringLiteral("Gazer"));
    QQuickWindow::setMinimumSize(QSize(1, 1));
    m_board = new PageHostItem(this, contentItem());
    connect(this, &QQuickWindow::widthChanged, this, &PageHostWindow::syncBoardSize);
    connect(this, &QQuickWindow::heightChanged, this, &PageHostWindow::syncBoardSize);
    connect(&m_glass, &GlassBackdrop::updated, this, [this]() {
        if (m_board) {
            m_board->update();
        }
    });
    m_theme = ThemeColors::darkPreset();
    m_flashTimer.setSingleShot(true);
    m_hoverShowTimer.setSingleShot(true);
    m_raiseTimer.setSingleShot(true);
    connect(&m_raiseTimer, &QTimer::timeout, this, [this]() {
        if (isVisible()) {
            restackGazerBand();
        }
    });
    connect(&m_flashTimer, &QTimer::timeout, this, [this]() {
        m_flashId.clear();
        m_flashRect = {};
        m_flashRadii = {};
        if (m_board) {
            m_board->update();
        }
    });
    connect(&m_hoverShowTimer, &QTimer::timeout, this, [this]() {
        m_hoverShown = true;
        if (m_board) {
            m_board->update();
        }
    });
    m_caretBlinkTimer.setInterval(kPhraseCaretBlinkMs / 2);
    connect(&m_caretBlinkTimer, &QTimer::timeout, this, [this]() {
        m_caretOn = !m_caretOn;
        if (m_board) {
            m_board->update();
        }
    });
    m_holdTimer.setSingleShot(true);
    connect(&m_holdTimer, &QTimer::timeout, this, &PageHostWindow::retryFrameHold);
}

void PageHostWindow::syncBoardSize()
{
    if (m_board) {
        m_board->setSize(QSizeF(width(), height()));
    }
}

void PageHostWindow::paintScene(QPainter& p, ChromePass pass)
{
    const bool live = pass == ChromePass::Live;
    GlassBackdrop* glass = live ? &m_glass : nullptr;
    const QPoint origin = paintOrigin();
    const QTransform& xf = m_drawerXf;
    auto mapRect = [&](const PageTarget& t, const QRectF& r) {
        return PageHit::mapDrawer(t, r, xf, m_drawerScale).translated(-origin);
    };
    auto canvasFor = [&](const QString& pageId) {
        return m_theme.pageCanvas(m_pageBgTokens.value(pageId));
    };
    auto paintGrid = [&](const PageGridPaint& g, const QColor& canvas) {
        if (!live && g.chrome.hasBlur()) {
            return;
        }
        const QRectF drawn = g.shape.isValid() ? g.shape : g.visual;
        const QRectF r =
            PageHit::mapDrawer(g.drawerMotion, drawn, xf, m_drawerScale).translated(-origin);
        const bool slice = g.shape.isValid();
        if (slice) {
            p.save();
            const QRectF cut =
                PageHit::mapDrawer(g.drawerMotion, g.visual, xf, m_drawerScale).translated(-origin);
            p.setClipRect(cut, Qt::IntersectClip);
        }
        BoardPaint::paintSurface(p, r, g.chrome, m_theme, glass, true, false, false, false, canvas);
        if (slice) {
            p.restore();
        }
    };
    auto paintTarget = [&](const PageTarget& t, const QColor& canvas) {
        if (!live && t.chrome.hasBlur()) {
            return;
        }
        PageTarget vis = t;
        if (!live || !m_caretOn) {
            vis.caretIndex = -1;
        }
        QString sendKey;
        for (const PageAction& a : t.actions) {
            if (a.type != PageActionType::Send || a.sendKey.isEmpty()
                || !a.sendEdge.trimmed().isEmpty() || KeyNames::isModifier(a.sendKey)) {
                continue;
            }
            sendKey = a.sendKey;
            break;
        }
        vis.label = KeyGlyphs::displayLabel(t.label, sendKey, m_shiftHeld);
        const bool onHoverId = live && sessionKey(t) == m_hoverId;
        const bool hovered = onHoverId && m_hoverShown;
        const bool flashing = live && sessionKey(t) == m_flashId;
        const bool active = live && m_activeIds.contains(sessionKey(t));
        const bool locked = live && m_lockedIds.contains(sessionKey(t));
        const double progress = onHoverId ? m_hoverProgress : 0.0;
        const bool showProgress =
            flashing || (onHoverId && (progress > 0.0 || m_revealProgress));
        if (t.kind == PageTarget::Kind::Zone && t.geom.hidesUntilProgress() && !showProgress) {
            return;
        }
        const QRectF contentBox = t.shape.isValid()
                                      ? t.shape
                                      : (t.kind == PageTarget::Kind::Zone ? t.geom.visual
                                                                         : t.geom.contentOnScreen());
        const QRectF content = mapRect(t, contentBox);
        const bool slice = t.shape.isValid();
        if (slice) {
            p.save();
            p.setClipRect(mapRect(t, t.geom.contentOnScreen()), Qt::IntersectClip);
        }
        if (!content.isEmpty()) {
            BoardPaint::Live extras = m_live;
            if (!live) {
                extras.sliderScrubId.clear();
            }
            BoardPaint::paintTarget(p, vis, content, m_theme, canvas, glass, hovered, progress,
                                    flashing, active, m_progress, extras, locked);
        } else if (showProgress && !t.geom.progressZone.isEmpty()) {
            const QRectF strip = mapRect(t, t.geom.progressZone);
            BoardPaint::paintTarget(p, vis, strip, m_theme, canvas, glass, hovered, progress,
                                    flashing, active, m_progress, m_live, locked);
        }
        if (slice) {
            p.restore();
        }
    };
    // Back-to-front: each page as one layer (grids + cells + zones). Attached
    // oldest first, master last so it paints in front of every open page.
    QStringList pageOrder;
    auto notePage = [&](const QString& id) {
        if (!id.isEmpty() && !pageOrder.contains(id)) {
            pageOrder.push_back(id);
        }
    };
    for (const PageTarget& t : m_targets) {
        notePage(t.pageId);
    }
    for (const PageGridPaint& g : m_gridPaints) {
        notePage(g.pageId);
    }
    auto paintPageLayer = [&](const QString& pageId, bool shell) {
        const QColor canvas = canvasFor(pageId);
        for (const PageGridPaint& g : m_gridPaints) {
            if (g.pageId == pageId && g.shell == shell) {
                paintGrid(g, canvas);
            }
        }
        for (const PageTarget& t : m_targets) {
            if (t.pageId == pageId && t.shell == shell && t.kind != PageTarget::Kind::Zone) {
                paintTarget(t, canvas);
            }
        }
        for (const PageTarget& t : m_targets) {
            if (t.pageId == pageId && t.shell == shell && t.kind == PageTarget::Kind::Zone) {
                paintTarget(t, canvas);
            }
        }
    };
    for (const QString& pageId : pageOrder) {
        const bool fade = live && m_fadedPageIds.contains(pageId);
        if (fade) {
            p.save();
            p.setOpacity(p.opacity() * kPageFadeOpacity);
        }
        paintPageLayer(pageId, false);
        paintPageLayer(pageId, true);
        if (fade) {
            p.restore();
        }
    }
}

void PageHostWindow::refreshUnderlay()
{
    const QSize sz = size();
    if (sz.width() < 1 || sz.height() < 1) {
        m_glass.setUnderlay({}, {});
        return;
    }
    QPixmap pm(sz);
    pm.fill(Qt::transparent);
    QPainter p(&pm);
    p.setRenderHint(QPainter::Antialiasing, true);
    paintScene(p, ChromePass::Underlay);
    m_glass.setUnderlay(pm, paintOrigin());
}

void PageHostWindow::syncFrost(bool grabNow)
{
    const bool rest = m_drawerScale >= 0.999;
    if (grabNow) {
        refreshUnderlay();
        m_glass.captureNow();
        if (!rest) {
            m_glass.stopRefresh();
        }
        return;
    }
    if (rest) {
        refreshUnderlay();
        return;
    }
    m_glass.stopRefresh();
}

void PageHostWindow::syncGlass()
{
    double blur = 0.0;
    for (const PageGridPaint& g : m_gridPaints) {
        blur = qMax(blur, g.chrome.blur.value_or(0.0));
    }
    for (const PageTarget& t : m_targets) {
        blur = qMax(blur, t.chrome.blur.value_or(0.0));
    }
    const QRect cap = PageHit::frostedBounds(m_targets, m_gridPaints).toAlignedRect();
    m_glass.setCaptureRect(cap);
    if (!qFuzzyCompare(blur + 1.0, m_blurMax + 1.0)) {
        m_blurMax = blur;
        m_glass.setActive(blur);
    }
}

void PageHostWindow::cacheDrawerXf()
{
    m_drawerXf = PageHit::drawerTransform(m_targets, m_drawerScale, m_gridPaints);
}

QPoint PageHostWindow::paintOrigin() const
{
    return geometry().topLeft();
}

void PageHostWindow::fitToChrome()
{
    QRectF u = PageHit::hostBounds(m_targets, m_gridPaints);
    if (!m_reserved.isEmpty()) {
        u = u.isEmpty() ? m_reserved : u.united(m_reserved);
    }
    const int pad = qMax(8, qCeil(m_blurMax * 2.0));
    QRect geo(0, 0, 1, 1);
    if (!u.isEmpty()) {
        geo = u.toAlignedRect().adjusted(-pad, -pad, pad, pad);
        if (geo.width() < 1) {
            geo.setWidth(1);
        }
        if (geo.height() < 1) {
            geo.setHeight(1);
        }
    }
    if (geo.topLeft() != m_origin || geo.size() != size()) {
        const QRect current(m_origin, size());
        if (isVisible() && verticalSpanJumped(current, geo, pad)) {
            armFrameHold();
        }
        m_origin = geo.topLeft();
        setGeometry(geo);
        syncBoardSize();
    }
    applyPieceClip();
}

void PageHostWindow::setPieceClip(bool on)
{
    m_pieceClip = on;
}

void PageHostWindow::applyPieceClip()
{
    // One pixel, not an empty region: empty means "no mask" and would show
    // the previous frame stretched across the new client.
    if (m_hold.load(std::memory_order_acquire) != HoldIdle) {
        const QRegion dot(0, 0, 1, 1);
        if (m_appliedClip == dot) {
            return;
        }
        m_appliedClip = dot;
        setMask(dot);
        return;
    }
    // The host rectangle is the bounding box of an L-shaped board. The region
    // is the painted pieces, so the empty corner is not this HWND.
    if (!m_pieceClip) {
        if (m_appliedClip.isEmpty()) {
            return;
        }
        m_appliedClip = {};
        setMask(QRegion());
        return;
    }
    const int pad = qMax(8, qCeil(m_blurMax * 2.0));
    QRegion region;
    auto add = [&](const QRectF& global) {
        if (global.isEmpty()) {
            return;
        }
        const QRect local =
            global.toAlignedRect().adjusted(-pad, -pad, pad, pad).translated(-m_origin);
        if (local.width() < 1 || local.height() < 1) {
            return;
        }
        region += local;
    };
    for (const PageGridPaint& g : m_gridPaints) {
        add(g.visual);
    }
    for (const PageTarget& t : m_targets) {
        add(t.geom.contentOnScreen());
        if (t.geom.hidesUntilProgress()) {
            add(t.geom.progressZone);
        }
    }
    if (region.isEmpty()) {
        if (!m_appliedClip.isEmpty()) {
            m_appliedClip = {};
            setMask(QRegion());
        }
        return;
    }
    if (region == m_appliedClip) {
        return;
    }
    m_appliedClip = region;
    setMask(region);
}

void PageHostWindow::commit(QVector<PageTarget> targets, QVector<PageGridPaint> grids,
                            double drawerScale, QRectF reserved, QHash<QString, QString> pageBgTokens)
{
    m_targets = std::move(targets);
    applyPhraseProof();
    m_gridPaints = std::move(grids);
    m_pageBgTokens = std::move(pageBgTokens);
    m_reserved = reserved;
    m_drawerScale = drawerScale;
    cacheDrawerXf();
    syncGlass();
    fitToChrome();
    syncFrost(true);
    bool caret = false;
    for (const PageTarget& t : m_targets) {
        if (t.caretIndex >= 0) {
            caret = true;
            break;
        }
    }
    if (caret) {
        if (!m_caretBlinkTimer.isActive()) {
            m_caretOn = true;
            m_caretBlinkTimer.start();
        }
    } else if (m_caretBlinkTimer.isActive()) {
        m_caretBlinkTimer.stop();
    }
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setTheme(const ThemeColors& theme)
{
    m_theme = theme;
    refreshUnderlay();
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setProgressVisuals(const ProgressVisuals& visuals)
{
    m_progress = visuals;
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setActiveIds(QSet<QString> ids)
{
    if (ids == m_activeIds) {
        return;
    }
    m_activeIds = std::move(ids);
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setLockedIds(QSet<QString> ids)
{
    if (ids == m_lockedIds) {
        return;
    }
    m_lockedIds = std::move(ids);
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setShiftHeld(bool on)
{
    if (m_shiftHeld == on) {
        return;
    }
    m_shiftHeld = on;
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setFadedPageIds(QSet<QString> ids)
{
    if (m_fadedPageIds == ids) {
        return;
    }
    m_fadedPageIds = std::move(ids);
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setDrawerScale(double scale)
{
    if (qFuzzyCompare(m_drawerScale + 1.0, scale + 1.0)) {
        return;
    }
    m_drawerScale = scale;
    cacheDrawerXf();
    syncFrost(false);
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setHover(const QString& id, double progress, bool revealProgress)
{
    const bool idChanged = m_hoverId != id;
    const bool reveal = revealProgress && !id.isEmpty();
    if (!idChanged && qFuzzyCompare(m_hoverProgress + 1.0, progress + 1.0)
        && m_revealProgress == reveal) {
        return;
    }
    m_hoverId = id;
    m_hoverProgress = progress;
    m_revealProgress = reveal;
    if (idChanged) {
        m_hoverShown = false;
        if (id.isEmpty()) {
            m_hoverShowTimer.stop();
        } else {
            m_hoverShowTimer.start(kHoverDelayMs);
        }
    }
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::flash(const QString& id)
{
    if (id.isEmpty()) {
        return;
    }
    m_flashId = id;
    m_flashRect = {};
    m_flashRadii = {};
    const QTransform& xf = m_drawerXf;
    for (const PageTarget& t : m_targets) {
        if (sessionKey(t) != id) {
            continue;
        }
        QRectF r = t.geom.contentOnScreen();
        if (r.isEmpty()) {
            r = t.geom.progressZone;
        }
        m_flashRect = PageHit::mapDrawer(t, r, xf, m_drawerScale);
        m_flashRadii = t.chrome.resolvedRadius();
        break;
    }
    m_flashTimer.start(qMax(40, m_progress.flashMs));
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setSliderScrub(const QString& id, double t, double progress)
{
    if (m_live.sliderScrubId == id && qFuzzyCompare(m_live.sliderScrubT + 1.0, t + 1.0)
        && qFuzzyCompare(m_live.sliderScrubProgress + 1.0, progress + 1.0)) {
        return;
    }
    m_live.sliderScrubId = id;
    m_live.sliderScrubT = t;
    m_live.sliderScrubProgress = progress;
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::releaseSliderScrub(const QString& id)
{
    if (id.isEmpty() || m_live.sliderScrubId != id) {
        return;
    }
    setSliderScrub({}, 0, 0);
}

void PageHostWindow::setPreviewColor(const QColor& color)
{
    const QColor next = color.isValid() ? color : ThemeColors::defaultProgressColor();
    if (m_live.previewColor == next) {
        return;
    }
    m_live.previewColor = next;
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setHeadPreviewImage(QImage image)
{
    m_live.headPreview = std::move(image);
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::setCurve(QVector<HeadPoseCurvePoint> points, int selected, double liveIn,
                              bool liveOn)
{
    m_live.curvePoints = std::move(points);
    m_live.curveSelected = selected;
    m_live.curveLiveIn = liveIn;
    m_live.curveLiveOn = liveOn;
    if (m_board) {
        m_board->update();
    }
}

void PageHostWindow::applyPhraseProof()
{
    if (m_phraseProof.isEmpty()) {
        return;
    }
    for (PageTarget& t : m_targets) {
        const auto it = m_phraseProof.constFind(sessionKey(t));
        if (it == m_phraseProof.cend()) {
            continue;
        }
        t.proofSpans = it.value();
    }
}

void PageHostWindow::setPhraseProof(const QString& targetKey, QVector<PhraseProofSpan> spans)
{
    if (targetKey.isEmpty()) {
        return;
    }
    QVector<PhraseProofSpan> clean;
    clean.reserve(spans.size());
    for (const PhraseProofSpan& span : spans) {
        if (span.start >= 0 && span.end > span.start) {
            clean.push_back(span);
        }
    }
    const auto prev = m_phraseProof.constFind(targetKey);
    bool sameOnTarget = prev != m_phraseProof.cend() && prev.value() == clean;
    if (sameOnTarget) {
        for (const PageTarget& t : m_targets) {
            if (sessionKey(t) == targetKey) {
                sameOnTarget = t.proofSpans == clean;
                break;
            }
        }
    }
    if (sameOnTarget) {
        return;
    }
    m_phraseProof.insert(targetKey, clean);
    bool painted = false;
    for (PageTarget& t : m_targets) {
        if (sessionKey(t) != targetKey) {
            continue;
        }
        t.proofSpans = clean;
        painted = true;
        break;
    }
    if (painted && m_board) {
        m_board->update();
    }
}

void PageHostWindow::setPhraseWordGrow(const QString& targetKey, int start, int end, double scale)
{
    if (targetKey.isEmpty()) {
        return;
    }
    if (start < 0 || end <= start) {
        start = -1;
        end = -1;
        scale = 1.0;
    }
    for (PageTarget& t : m_targets) {
        if (sessionKey(t) != targetKey) {
            continue;
        }
        if (t.gazeWordStart == start && t.gazeWordEnd == end && qAbs(t.gazeWordScale - scale) < 0.001) {
            return;
        }
        t.gazeWordStart = start;
        t.gazeWordEnd = end;
        t.gazeWordScale = scale;
        if (m_board) {
            m_board->update();
        }
        return;
    }
}

void PageHostWindow::setTargetCaret(const QString& targetKey, int caret, int caretLine,
                                    int selectionStart, int selectionEnd)
{
    if (targetKey.isEmpty()) {
        return;
    }
    for (PageTarget& t : m_targets) {
        if (sessionKey(t) != targetKey) {
            continue;
        }
        if (t.caretIndex == caret && t.caretLine == caretLine && t.selectionStart == selectionStart
            && t.selectionEnd == selectionEnd) {
            return;
        }
        t.caretIndex = caret;
        t.caretLine = caretLine;
        t.selectionStart = selectionStart;
        t.selectionEnd = selectionEnd;
        if (caret >= 0 && !m_caretBlinkTimer.isActive()) {
            m_caretOn = true;
            m_caretBlinkTimer.start();
        }
        if (m_board) {
            m_board->update();
        }
        return;
    }
}

void PageHostWindow::setTargetPhase(const QString& targetKey, int phaseIndex)
{
    if (targetKey.isEmpty()) {
        return;
    }
    for (PageTarget& t : m_targets) {
        if (sessionKey(t) != targetKey) {
            continue;
        }
        if (t.phaseIndex == phaseIndex) {
            return;
        }
        t.phaseIndex = phaseIndex;
        if (m_board) {
            m_board->update();
        }
        return;
    }
}

void PageHostWindow::applyInputFocusChrome()
{
#ifdef Q_OS_WIN
    HWND hwnd = reinterpret_cast<HWND>(winId());
    if (!hwnd) {
        return;
    }
    LONG_PTR ex = GetWindowLongPtr(hwnd, GWL_EXSTYLE);
    if (m_inputFocus) {
        ex &= ~WS_EX_NOACTIVATE;
    } else {
        ex |= WS_EX_NOACTIVATE;
    }
    SetWindowLongPtr(hwnd, GWL_EXSTYLE, ex);
    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
#endif
}

void PageHostWindow::setInputFocusEnabled(bool on)
{
    if (m_inputFocus == on) {
        if (on) {
            requestActivate();
        }
        return;
    }
    m_inputFocus = on;
    Qt::WindowFlags f = flags();
    if (on) {
        f &= ~Qt::WindowDoesNotAcceptFocus;
    } else {
        f |= Qt::WindowDoesNotAcceptFocus;
    }
    setFlags(f);
    applyChrome();
    if (on) {
        requestActivate();
    }
}

void PageHostWindow::keyPressEvent(QKeyEvent* event)
{
    if (m_inputFocus && event) {
        emit keyPressed(event->key(), event->text());
        event->accept();
        return;
    }
    QQuickWindow::keyPressEvent(event);
}

void PageHostWindow::applyChrome()
{
    applyOverlayWindowChrome(this, /*overlay=*/false);
    applyInputFocusChrome();
    setOverlayStackHost(this);
    restackGazerBand();
    // Explorer restacks Shell_TrayWnd after a show; reassert the band if it landed on us.
    m_raiseTimer.start(180);
}

void PageHostWindow::showHost()
{
    fitToChrome();
    show();
    applyChrome();
}

void PageHostWindow::raiseHost()
{
    if (!isVisible()) {
        showHost();
        return;
    }
    restackGazerBand();
    m_raiseTimer.start(180);
}

QString PageHostWindow::mouseHit(const QPointF& global) const
{
    const QTransform& xf = m_drawerXf;
    const PageGridPaint* cover =
        PageHit::coveringGrid(m_gridPaints, global, m_drawerScale, m_targets, &xf);
    const QHash<QString, int> stack = PageHit::pageStackOrder(m_targets, m_gridPaints);
    for (int i = m_targets.size() - 1; i >= 0; --i) {
        const PageTarget& t = m_targets.at(i);
        if (!t.interactive || PageHit::buriedByCover(t, cover, stack)) {
            continue;
        }
        const QString key = sessionKey(t);
        const bool showProgress = (key == m_flashId)
                                  || (key == m_hoverId && m_hoverProgress > 0.0);
        if (t.kind == PageTarget::Kind::Zone && !showProgress) {
            const QRectF dwell = PageHit::mapDrawer(t, t.geom.dwellZone, xf, m_drawerScale);
            if (dwell.contains(global)) {
                return key;
            }
            continue;
        }
        const QRectF content =
            PageHit::mapDrawer(t, t.geom.contentOnScreen(), xf, m_drawerScale);
        if (!content.isEmpty() && PageHit::shapeContains(content, t.chrome, global)) {
            return key;
        }
        if (showProgress) {
            const QRectF strip = PageHit::mapDrawer(t, t.geom.progressZone, xf, m_drawerScale);
            if (PageHit::shapeContains(strip, t.chrome, global)) {
                return key;
            }
        }
    }
    return {};
}

void PageHostWindow::closeEvent(QCloseEvent* event)
{
    if (event) {
        event->ignore();
    }
}

bool PageHostWindow::nativeEvent(const QByteArray& eventType, void* message, qintptr* result)
{
#ifdef Q_OS_WIN
    if (eventType == QByteArrayLiteral("windows_generic_MSG") && message && result) {
        MSG* msg = static_cast<MSG*>(message);
        if (msg->message == WM_WINDOWPOSCHANGING
            && m_hold.load(std::memory_order_acquire) != HoldIdle) {
            if (auto* pos = reinterpret_cast<WINDOWPOS*>(msg->lParam)) {
                pos->flags |= SWP_NOCOPYBITS;
            }
        }
        if (msg->message == WM_NCHITTEST) {
            if (OverlayInputPassThrough::active()) {
                *result = HTTRANSPARENT;
                return true;
            }
            const QPoint native(GET_X_LPARAM(msg->lParam), GET_Y_LPARAM(msg->lParam));
            const QPoint gp = logicalGlobalFromNative(this, native);
            if (mouseHit(gp).isEmpty()) {
                *result = HTTRANSPARENT;
                return true;
            }
            *result = HTCLIENT;
            return true;
        }
        if (msg->message == WM_CLOSE) {
            *result = 0;
            return true;
        }
    }
#else
    Q_UNUSED(eventType);
    Q_UNUSED(message);
    Q_UNUSED(result);
#endif
    return QQuickWindow::nativeEvent(eventType, message, result);
}

} // namespace gazer
