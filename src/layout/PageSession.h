#pragma once

#include "core/GazePoint.h"
#include "layout/DwellPhase.h"
#include "layout/DwellStateMachine.h"
#include "layout/InvalidGazeGrace.h"
#include "layout/KeyGravity.h"
#include "layout/PageHit.h"
#include "layout/PageNav.h"
#include "layout/PageTypes.h"

#include <QElapsedTimer>
#include <QHash>
#include <QObject>
#include <QPointer>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QScreen>
#include <QString>
#include <QTimer>
#include <QTransform>
#include <QVariantMap>
#include <QVector>
#include <functional>
#include <memory>

namespace gazer {

class PageCatalog;
class PageHostWindow;
struct ProgressVisuals;
struct ThemeColors;

class PageSession final : public QObject {
    Q_OBJECT

public:
    using DispatchFn = std::function<void(const QVector<PageAction>& actions, const QString& pageId,
                                          const QString& targetId)>;
    using DecorateFn = std::function<void(PageDocument&)>;
    using ActiveFn = std::function<bool(const QString& activeStateKey)>;
    using LoopToggleFn = std::function<bool(const PageTarget& t, const QString& pageId)>;
    using LoopLatchFn = std::function<void()>;
    using LoopStopPageFn = std::function<void(const QString& pageId)>;

    explicit PageSession(QObject* parent = nullptr);
    ~PageSession() override;

    [[nodiscard]] bool openRoot(const QString& xmlPath, QString* error = nullptr);
    void setLayoutsDirectory(const QString& dir) { m_layoutsDir = dir; }
    void setCatalog(PageCatalog* catalog) { m_catalog = catalog; }
    [[nodiscard]] bool openPage(const QString& id, QString* error = nullptr);
    /// Remember every open page, then show the root as it is plus @p pageId.
    /// Other boards stay in the session so listeners still see them as open, but
    /// they are not painted and do not reserve host space. The root keeps its
    /// current layers and stays hittable. `endExclusivePage` puts the saved
    /// documents back, which closes @p pageId when it was not already open.
    [[nodiscard]] bool beginExclusivePage(const QString& pageId, QString* error = nullptr);
    void endExclusivePage();
    [[nodiscard]] bool exclusivePageActive() const { return m_exclusiveActive; }
    /// Put the attached page's center on @p screenCenter. Size stays as authored.
    /// @p leaveGate: do not activate the cell under gaze until gaze leaves it.
    [[nodiscard]] bool placeAttachedCenter(const QString& id, const QPoint& screenCenter,
                                           bool leaveGate = true);
    void closePage(const QString& id);
    int closeAttached();
    [[nodiscard]] bool hasRoot() const { return m_root.isValid(); }
    /// Root or an attached document (the session stack).
    [[nodiscard]] bool hasPage(const QString& id) const;
    /// Stack, or a `src` fragment currently inlined into an open page.
    [[nodiscard]] bool showsPage(const QString& id) const;
    [[nodiscard]] const PageDocument& root() const { return m_root; }
    [[nodiscard]] PageHostWindow* window() const { return m_host.get(); }
    [[nodiscard]] const QVector<PageTarget>& targets() const { return m_targets; }
    [[nodiscard]] const QVector<PageGridPaint>& gridPaints() const { return m_gridPaints; }
    [[nodiscard]] double drawerScale() const { return m_drawerScale; }
    /// Attach or replace an in-memory page. decorate=true runs the session decorator.
    /// A new page always comes to front. Replacing a buried page restacks it unless
    /// `restack` is false (live refresh of a page behind a modal). Replacing the
    /// already-top page is a live refresh: dwell sequence continues.
    [[nodiscard]] bool attachDocument(PageDocument doc, QString* error = nullptr,
                                      bool decorate = false, bool restack = true);
    [[nodiscard]] PageDocument attachedCopy(const QString& id) const;
    /// The attached page behind @p id (older in the stack), the root when @p id
    /// is the bottom page, or the current top page when @p id is not attached.
    [[nodiscard]] PageDocument pageBehind(const QString& id) const;
    void registerMemoryPage(PageDocument doc);
    void closePreviewPages();
    static QString previewId(const QString& catalogId);
    static bool isPreviewId(const QString& id);

    void setDispatch(DispatchFn fn) { m_dispatch = std::move(fn); }
    void setDecorate(DecorateFn fn) { m_decorate = std::move(fn); }
    void setActiveResolver(ActiveFn fn) { m_active = std::move(fn); }
    void setLoopToggle(LoopToggleFn fn) { m_loopToggle = std::move(fn); }
    void setLoopLatchClear(LoopLatchFn fn) { m_loopLatchClear = std::move(fn); }
    void setLoopStopPage(LoopStopPageFn fn) { m_loopStopPage = std::move(fn); }
    void refreshDecorated();
    void refreshActive();
    void setShiftHeld(bool on);

    void setTheme(const ThemeColors& theme);
    void setProgressVisuals(const ProgressVisuals& visuals);
    void setThemeChromeVisibility(bool hoverCustom, bool flashCustom);
    void setDwellTiming(const QVector<int>& standard, const QVector<int>& rapid,
                        int blinkGraceMs, int scanGraceMs);
    /// Size and duration are 0–5. 0 leaves that effect off.
    void setKeyGravity(int sizeLevel, int durationLevel);
    void setKeyDistribution(const QHash<QChar, double>& distribution);

    void setAutoCollapseMain(bool on) { m_autoCollapseMain = on; }
    void setLayoutAutoClose(bool on, int idleMs, int fadeMs = 3000);
    void setDwellSuspended(bool on);
    /// Clear hover and block a new dwell for 500 ms (suspend / resume commands).
    void armDwellStartHold();
    [[nodiscard]] bool isDwellSuspended() const { return m_dwellSuspended; }
    [[nodiscard]] int openCount() const { return hasRoot() ? 1 + m_attached.size() : 0; }
    [[nodiscard]] QString topPageId() const;

    bool applyNav(const PageAction& action, const QString& sourcePageId,
                  const QString& sourceTargetId, QString* error = nullptr);
    /// Consecutive ShowLayers mutations, then one drawer reconcile.
    bool showLayers(const QVector<PageAction>& actions, const QString& sourcePageId,
                    const QString& sourceTargetId, QString* error = nullptr);
    [[nodiscard]] bool goBack(QString* error = nullptr);

    /// All boards, or only the master page plus the cell that armed mouse-dwell-move.
    enum class GazeScope { All, MasterAndActivator };

    /// One hit-test. `target` is valid until the next rebuild.
    struct GazeHit {
        const PageTarget* target = nullptr;
        bool overBoard = false;
        bool overMaster = false;
        bool overActivator = false;
        /// A front overlay covers this hit, so the cell underneath must not dwell.
        bool occluded = false;
    };

    [[nodiscard]] GazeHit classifyGaze(const GazePoint& point) const;
    /// Apply dwell using a prior `classifyGaze` result (no second hit-test).
    bool feedGaze(const GazePoint& point, const GazeHit& classified,
                  GazeScope scope = GazeScope::All);
    [[nodiscard]] bool onGaze(const GazePoint& point, GazeScope scope = GazeScope::All);
    /// Hit-test only: true if gaze is over a board/cell/zone (does not run dwell).
    [[nodiscard]] bool hitsChrome(const GazePoint& point) const;
    /// Screen rect of a live target (page id + cell/zone id, or a session key).
    [[nodiscard]] QRect targetScreenRect(const QString& pageId, const QString& targetId) const;
    /// Painted chip/cell box (on-screen visual), not the off-screen dwell union.
    [[nodiscard]] QRect targetVisualRect(const QString& pageId, const QString& targetId) const;
    /// Authored dwell box (may sit off-screen under a bottom chip).
    [[nodiscard]] QRect targetDwellRect(const QString& pageId, const QString& targetId) const;
    /// Cell that armed mouse-dwell-move; still dwellable so the action can be cancelled.
    void setAimActivator(const QString& pageId, const QString& targetId);
    void clearAimActivator();
    void leaveGaze();
    /// Screen rect of a front overlay. Cells that meet it, and the point inside it, do not dwell.
    void setGazeCover(const QRectF& screenRect) { m_gazeCover = screenRect; }
    /// Do not activate the cell under gaze on @p pageId until gaze leaves it.
    void gateHover(const QString& pageId);
    void raise();
    void hideHost();
    void showHost();

    void activateTarget(const QString& targetId);
    [[nodiscard]] QVector<QRect> unpauseGapRects() const;

signals:
    void sessionChanged();
    void dwellSuspendChanged(bool suspended);
    void targetActivated(const QString& pageId, const QString& targetId);

private:
    [[nodiscard]] PageFrame frame() const;
    void rebuild();
    void applyDwellFor(const PageTarget& t);
    [[nodiscard]] const PageTarget* biasCharacter(const PageTarget* hit, const QPointF& gaze) const;
    void ensureGravityCells(const QTransform& xf) const;
    [[nodiscard]] double keySurprise(const PageTarget& t) const;
    void commitDwellPhase(const QString& targetId);
    void advanceDwellPhase(const PageTarget& t);
    void setLivePhase(const QString& key, int index);
    void stampLivePhases();
    void syncExpanded();
    [[nodiscard]] bool anyRootGridShown() const;
    [[nodiscard]] bool drawerMotionShown() const;
    /// Layers of shown top-level `drawerMotion` master grids.
    [[nodiscard]] QVector<int> drawerMotionLayers() const;
    [[nodiscard]] bool nonDrawerRootShown() const;
    void resetDrawerAnim();
    void snapHideDrawerMotion();
    void hideRootAutoClose(bool animate);
    void syncDrawerAnim(const QVector<int>& wasDrawerLayers);
    [[nodiscard]] const PageTarget* findTarget(const QString& id) const;
    [[nodiscard]] const PageTarget* findLiveTarget(const QString& pageId,
                                                   const QString& targetId) const;
    [[nodiscard]] QString xmlPathFor(const QString& id) const;
    void ingest(const PageDocument& doc, bool isMaster, QVector<PageTarget>& targets,
                QVector<PageGridPaint>& gridPaints, QHash<QString, QString>* pageBgTokens,
                bool includeDrawerMotion = false,
                const QHash<QString, const PageDocument*>* fragments = nullptr,
                const QVector<int>* drawerLayers = nullptr);
    [[nodiscard]] bool loadCatalogDoc(const QString& id, PageDocument& out, QString* error) const;
    [[nodiscard]] bool applyHostPage(const PageAction& action, const QString& sourcePageId,
                                     QString* error);
    [[nodiscard]] QString hostIdForFragment(const QString& fragmentId) const;
    [[nodiscard]] PageDocument* mutablePage(const QString& id);
    [[nodiscard]] bool gatherHosted(QString* error = nullptr);
    bool bringAttachedToFront(const QString& id);
    void ensureHost();
    [[nodiscard]] QTransform hitXf() const;
    void armLeaveGate(const QString& pageId);
    void clearLeaveGate();
    [[nodiscard]] bool blockedByLeaveGate(const PageTarget* hit);
    void noteActivity();
    void tickAutoClose();
    void syncAutoClose();
    void clearAutoCloseFade();
    [[nodiscard]] int autoCloseIdleMs() const;
    void syncDrawerScale();

    struct AttachedPage {
        PageDocument doc;
    };

    struct PageBreadcrumb {
        PageDocument root;
        QVector<PageDocument> attached;
    };

    [[nodiscard]] PageBreadcrumb captureBreadcrumb() const;
    void restoreBreadcrumb(PageBreadcrumb snap);
    [[nodiscard]] bool applyNavPage(PageVerb verb, PageNavScope scope, const QString& id,
                                    const QString& sourcePageId, QString* error);
    [[nodiscard]] bool applyShowLayers(const QVector<int>& layers, const QString& sourcePageId,
                                       QString* error);
    [[nodiscard]] PageNav::Docs navDocs();
    /// Stack document, or the host that currently inlines @p id.
    [[nodiscard]] PageDocument* stackOrHost(const QString& id);
    [[nodiscard]] PageDocument* navPage(const QString& sourcePageId);
    void closePagesExcept(const QString& keepId);
    void emitShowChanged();
    [[nodiscard]] QRect mapLiveRect(const PageTarget* t, QRectF r) const;

    PageDocument m_root;
    QVector<PageBreadcrumb> m_crumbs;
    bool m_exclusiveActive = false;
    QString m_exclusivePageId;
    PageBreadcrumb m_exclusiveSnap;
    QString m_layoutsDir;
    QHash<QString, PageDocument> m_memory;
    QHash<QString, PageDocument> m_hosted;
    QVector<AttachedPage> m_attached;
    QVariantMap m_props;
    bool m_dwellSuspended = false;
    bool m_shiftHeld = false;
    bool m_autoCollapseMain = false;
    bool m_layoutAutoClose = true;
    int m_layoutAutoCloseIdleMs = 10000;
    int m_layoutAutoCloseFadeMs = 3000;
    QVector<PageTarget> m_targets;
    QVector<PageGridPaint> m_gridPaints;
    std::unique_ptr<PageHostWindow> m_host;
    DwellStateMachine m_dwell;
    DwellPhaseBank m_dwellPhases;
    QVector<int> m_standardSequence = {800};
    QVector<int> m_rapidSequence = {400, 600, 400, 300, 200, 100};
    int m_blinkGraceMs = 180;
    int m_scanGraceMs = 100;
    int m_keyGravitySize = 3;
    int m_keyGravityDuration = 3;
    QHash<QChar, double> m_keyProb;
    /// Symbols and ids follow the board. Rects follow the drawer transform.
    mutable QVector<KeyGravityCell> m_gravityCells;
    mutable QTransform m_gravityXf;
    mutable double m_gravityScale = -1;
    QString m_hoverId;
    DispatchFn m_dispatch;
    DecorateFn m_decorate;
    ActiveFn m_active;
    LoopToggleFn m_loopToggle;
    LoopLatchFn m_loopLatchClear;
    LoopStopPageFn m_loopStopPage;
    QTimer m_autoCloseTimer;
    QElapsedTimer m_idleClock;
    bool m_idleClockRunning = false;
    bool m_autoCloseFading = false;
    QVector<QPointer<QScreen>> m_boundScreens;
    PageCatalog* m_catalog = nullptr;
    GazePoint m_lastGaze;
    QString m_leaveGatePage;
    QString m_leaveGateKey;
    QString m_aimActivator;
    QRectF m_gazeCover;
    StartHold m_dwellStartHold;
    static constexpr int kDwellStartHoldMs = 500;

    QTimer m_drawerTimer;
    QElapsedTimer m_drawerClock;
    enum class DrawerPhase { Idle, Appear, Dismiss };
    DrawerPhase m_drawerPhase = DrawerPhase::Idle;
    double m_drawerScale = 1.0;
    /// Drawer layers that were shown when Dismiss began; only those paint while it runs.
    QVector<int> m_dismissLayers;
    static constexpr double kDrawerMinScale = 0.05;
    static constexpr int kDrawerAppearMs = 420;
    static constexpr int kDrawerDismissMs = 500;

    void playDrawerAppear();
    void playDrawerDismiss();
    void tickDrawer();
};

} // namespace gazer
