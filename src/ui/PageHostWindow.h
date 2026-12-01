#pragma once

#include "layout/PageHit.h"
#include "ui/BoardPaint.h"
#include "ui/GlassBackdrop.h"
#include "ui/ProgressVisuals.h"
#include "ui/Theme.h"

#include <QColor>
#include <QHash>
#include <QImage>
#include <QRectF>
#include <QRegion>
#include <QQuickWindow>
#include <QSet>
#include <QString>
#include <QTimer>
#include <QTransform>
#include <QVector>

#include <atomic>

class QCloseEvent;
class QKeyEvent;
class QPainter;
class QQuickPaintedItem;

namespace gazer {

/// Single never-destroyed Page surface. Grids and Zones are regions, not child HWNDs.
class PageHostWindow final : public QQuickWindow {
    Q_OBJECT

public:
    explicit PageHostWindow(QWindow* parent = nullptr);

    void setTheme(const ThemeColors& theme);
    [[nodiscard]] const ThemeColors& theme() const { return m_theme; }
    void setProgressVisuals(const ProgressVisuals& visuals);
    void commit(QVector<PageTarget> targets, QVector<PageGridPaint> grids, double drawerScale,
                QRectF reserved = {}, QHash<QString, QString> pageBgTokens = {});
    void setDrawerScale(double scale);
    /// Pages painted at half opacity during the idle-close warning. Empty clears it.
    /// The window opacity stays 1, so pages that are not in @p ids stay solid.
    void setFadedPageIds(QSet<QString> ids);
    void setActiveIds(QSet<QString> ids);
    void setLockedIds(QSet<QString> ids);
    void setShiftHeld(bool on);
    void setHover(const QString& id, double progress, bool revealProgress = false);
    void flash(const QString& id);
    void setPreviewColor(const QColor& color);
    /// Live slider thumb. Empty @p id clears it. @p progress is the arming ring.
    void setSliderScrub(const QString& id, double t, double progress);
    /// Clear the live scrub only when @p id still owns the slot.
    void releaseSliderScrub(const QString& id);
    void setHeadPreviewImage(QImage image);
    void setCurve(QVector<HeadPoseCurvePoint> points, int selected, double liveIn, bool liveOn);
    void setTargetPhase(const QString& targetKey, int phaseIndex);
    /// Caret and selection on one painted target. Does not rebuild the page.
    void setTargetCaret(const QString& targetKey, int caret, int caretLine, int selectionStart,
                        int selectionEnd);
    /// Bold, growing phrase word. A negative start clears it. Does not rebuild the page.
    void setPhraseWordGrow(const QString& targetKey, int start, int end, double scale);
    /// Underlines on the phrase. Kept across `commit` so a rebuild does not drop them.
    void setPhraseProof(const QString& targetKey, QVector<PhraseProofSpan> spans);
    void setInputFocusEnabled(bool on);
    void showHost();
    void raiseHost();
    /// While set, the HWND is the painted pieces, not their bounding rectangle.
    /// The empty corner is then not part of this window. `commit` applies it.
    void setPieceClip(bool on);

    [[nodiscard]] QString mouseHit(const QPointF& global) const;
    [[nodiscard]] const QVector<PageTarget>& targets() const { return m_targets; }
    [[nodiscard]] QPoint origin() const { return m_origin; }
    [[nodiscard]] const QTransform& drawerXf() const { return m_drawerXf; }

signals:
    void targetClicked(const QString& targetId);
    void keyPressed(int key, const QString& text);

protected:
    bool nativeEvent(const QByteArray& eventType, void* message, qintptr* result) override;
    void closeEvent(QCloseEvent* event) override;
    void keyPressEvent(QKeyEvent* event) override;

private:
    void syncBoardSize();
    void syncGlass();
    void fitToChrome();
    /// Clip the HWND across a vertical resize until the new frame is presented.
    void armFrameHold();
    void scheduleHoldRelease();
    void retryFrameHold();
    void releaseFrameHold();
    void applyPieceClip();
    void applyChrome();
    void applyInputFocusChrome();
    void cacheDrawerXf();
    void applyPhraseProof();
    void syncFrost(bool grabNow);
    [[nodiscard]] QPoint paintOrigin() const;
    enum class ChromePass { Live, Underlay };
    void paintScene(QPainter& p, ChromePass pass);
    void refreshUnderlay();

    QQuickPaintedItem* m_board = nullptr;
    GlassBackdrop m_glass;
    ThemeColors m_theme;
    ProgressVisuals m_progress;
    QVector<PageTarget> m_targets;
    QHash<QString, QVector<PhraseProofSpan>> m_phraseProof;
    QVector<PageGridPaint> m_gridPaints;
    QHash<QString, QString> m_pageBgTokens;
    QRectF m_reserved;
    double m_drawerScale = 1.0;
    QSet<QString> m_fadedPageIds;
    QTransform m_drawerXf;
    double m_blurMax = 0.0;
    QSet<QString> m_activeIds;
    QSet<QString> m_lockedIds;
    bool m_shiftHeld = false;
    QString m_hoverId;
    double m_hoverProgress = 0.0;
    bool m_revealProgress = false;
    bool m_hoverShown = false;
    QTimer m_hoverShowTimer;
    QString m_flashId;
    QTimer m_flashTimer;
    QTimer m_raiseTimer;
    QTimer m_caretBlinkTimer;
    bool m_caretOn = true;
    QRectF m_flashRect;
    PageBox m_flashRadii;
    QPoint m_origin;
    bool m_pieceClip = false;
    QRegion m_appliedClip;
    /// Idle, clipped and waiting for a paint, or painted and waiting for that frame to swap.
    /// A vertical jump (the keyboard opening over the menu) clips the HWND so the
    /// previous frame is not stretched into the new client.
    enum HoldPhase { HoldIdle = 0, HoldArmed = 1, HoldPainted = 2 };
    std::atomic<int> m_hold{HoldIdle};
    bool m_holdRetried = false;
    QTimer m_holdTimer;
    BoardPaint::Live m_live;
    bool m_inputFocus = false;
    friend class PageHostItem;
};

} // namespace gazer
