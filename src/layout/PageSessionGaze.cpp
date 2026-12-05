#include "layout/PageSession.h"

#include "layout/KeyGravity.h"
#include "layout/PageHit.h"
#include "ui/PageHostWindow.h"
#include "utils/ScreenGrab.h"

#include <QStringList>
#include <QTransform>
#include <QtGlobal>

#include <algorithm>
#include <cmath>

namespace gazer {

void PageSession::setLayoutAutoClose(bool on, int idleMs, int fadeMs)
{
    m_layoutAutoClose = on;
    m_layoutAutoCloseIdleMs = qBound(500, idleMs, 120000);
    m_layoutAutoCloseFadeMs = qBound(50, fadeMs, 60000);
    syncAutoClose();
}

int PageSession::autoCloseIdleMs() const
{
    // Duration is the global Settings value. XML autoClose flags only opt boards in.
    if (!m_layoutAutoClose) {
        return -1;
    }
    if (PageNav::rootWillAutoClose(m_root)) {
        return m_layoutAutoCloseIdleMs;
    }
    for (const AttachedPage& a : m_attached) {
        if (PageNav::optsIntoAutoClose(a.doc)) {
            return m_layoutAutoCloseIdleMs;
        }
    }
    return -1;
}

void PageSession::noteActivity()
{
    clearAutoCloseFade();
    m_idleClock.start();
    m_idleClockRunning = true;
}

void PageSession::clearAutoCloseFade()
{
    if (!m_autoCloseFading) {
        return;
    }
    m_autoCloseFading = false;
    if (m_host) {
        m_host->setFadedPageIds({});
    }
}

void PageSession::syncAutoClose()
{
    if (m_dwellSuspended || autoCloseIdleMs() < 0) {
        m_autoCloseTimer.stop();
        m_idleClockRunning = false;
        clearAutoCloseFade();
        return;
    }
    if (!m_idleClockRunning) {
        noteActivity();
    }
    if (!m_autoCloseTimer.isActive()) {
        m_autoCloseTimer.start();
    }
}

void PageSession::tickAutoClose()
{
    if (m_dwellSuspended) {
        return;
    }
    const int idle = autoCloseIdleMs();
    if (idle < 0 || !m_idleClockRunning) {
        clearAutoCloseFade();
        return;
    }
    const qint64 elapsed = m_idleClock.elapsed();
    if (elapsed < idle) {
        clearAutoCloseFade();
        return;
    }
    if (elapsed < idle + m_layoutAutoCloseFadeMs) {
        if (m_host) {
            m_host->setFadedPageIds(PageNav::autoCloseFadePages(navDocs()));
        }
        m_autoCloseFading = true;
        return;
    }
    clearAutoCloseFade();
    QStringList drop;
    for (const AttachedPage& a : m_attached) {
        if (PageNav::optsIntoAutoClose(a.doc)) {
            drop.push_back(a.doc.id);
        }
    }
    for (const QString& id : drop) {
        closePage(id);
    }
    hideRootAutoClose(true);
}

const PageTarget* PageSession::findTarget(const QString& id) const
{
    for (const PageTarget& t : m_targets) {
        if (sessionKey(t) == id) {
            return &t;
        }
    }
    return nullptr;
}

void PageSession::setKeyGravity(int sizeLevel, int durationLevel)
{
    m_keyGravitySize = qBound(0, sizeLevel, 5);
    m_keyGravityDuration = qBound(0, durationLevel, 5);
}

void PageSession::setKeyDistribution(const QHash<QChar, double>& distribution)
{
    m_keyProb = distribution;
}

double PageSession::keySurprise(const PageTarget& t) const
{
    const QChar symbol = characterSymbol(t);
    if (symbol.isNull() || m_keyProb.isEmpty()) {
        return 0;
    }
    double sum = 0;
    int count = 0;
    double self = 0;
    bool haveSelf = false;
    for (const PageTarget& cell : m_targets) {
        if (cell.gridId != t.gridId) {
            continue;
        }
        const QChar next = characterSymbol(cell);
        if (next.isNull()) {
            continue;
        }
        const double p = std::max(m_keyProb.value(next, 0.0), 1e-6);
        const double logP = std::log(p);
        sum += logP;
        ++count;
        if (next == symbol) {
            self = logP;
            haveSelf = true;
        }
    }
    if (!haveSelf || count <= 0) {
        return 0;
    }
    return std::clamp(self - (sum / double(count)), -1.0, 1.0);
}

void PageSession::ensureGravityCells(const QTransform& xf) const
{
    const bool sameBoard = m_gravityCells.size() == m_targets.size() && m_gravityScale >= 0;
    if (sameBoard && m_gravityScale == m_drawerScale && m_gravityXf == xf) {
        return;
    }
    if (!sameBoard) {
        m_gravityCells.resize(m_targets.size());
    }
    for (int i = 0; i < m_targets.size(); ++i) {
        const PageTarget& t = m_targets.at(i);
        KeyGravityCell& cell = m_gravityCells[i];
        if (!sameBoard) {
            cell.id = sessionKey(t);
            cell.gridId = t.gridId;
            cell.symbol = characterSymbol(t);
        }
        cell.rect = PageHit::mapDrawer(t, t.geom.dwellZone, xf, m_drawerScale);
    }
    m_gravityXf = xf;
    m_gravityScale = m_drawerScale;
}

const PageTarget* PageSession::biasCharacter(const PageTarget* hit, const QPointF& gaze) const
{
    if (!hit || m_keyGravitySize <= 0) {
        return hit;
    }
    const QTransform xf = hitXf();
    ensureGravityCells(xf);
    KeyGravityQuery query;
    query.cells = m_gravityCells;
    query.gaze = gaze;
    query.level = m_keyGravitySize;
    query.probability = &m_keyProb;
    query.stickyId = m_hoverId;
    query.geometricIndex = -1;
    for (int i = 0; i < m_targets.size(); ++i) {
        if (&m_targets.at(i) == hit) {
            query.geometricIndex = i;
            break;
        }
    }
    if (query.geometricIndex < 0) {
        return hit;
    }
    const int pick = keyGravityPick(query);
    if (pick < 0 || pick >= m_targets.size()) {
        return hit;
    }
    return &m_targets.at(pick);
}

void PageSession::applyDwellFor(const PageTarget& t)
{
    const bool rapid = usesRapidDwell(t.actions, t.phases);
    int scan = m_scanGraceMs;
    int grace = m_blinkGraceMs;
    if (t.dwell.scanGrace) {
        scan = *t.dwell.scanGrace;
    }
    if (t.dwell.dwellGrace) {
        grace = *t.dwell.dwellGrace;
    }
    QVector<int> seq;
    if (rapid) {
        const QVector<int>* authored = nullptr;
        if (t.dwell.activation && !t.dwell.activation->isEmpty()) {
            authored = &(*t.dwell.activation);
        }
        seq = chooseRapidSteps(m_rapidSequence, authored, m_keyGravityDuration, keySurprise(t));
    } else if (t.dwell.activation && !t.dwell.activation->isEmpty()) {
        seq = *t.dwell.activation;
    } else {
        seq = m_standardSequence;
    }
    m_dwell.setScanGraceMs(scan);
    m_dwell.setInvalidGraceMs(grace);
    m_dwell.setDwellSequence(seq);
    m_dwell.setRescanAfterStep(!t.phases.isEmpty());
}

QTransform PageSession::hitXf() const
{
    return PageHit::drawerTransform(m_targets, m_drawerScale, m_gridPaints);
}

const PageTarget* PageSession::findLiveTarget(const QString& pageId, const QString& targetId) const
{
    if (targetId.isEmpty()) {
        return nullptr;
    }
    if (const PageTarget* t = findTarget(targetId)) {
        return t;
    }
    for (const PageTarget& cand : m_targets) {
        if (cand.id == targetId && (pageId.isEmpty() || cand.pageId == pageId)) {
            return &cand;
        }
    }
    return nullptr;
}

PageSession::GazeHit PageSession::classifyGaze(const GazePoint& point) const
{
    GazeHit out;
    if (!hasRoot() || !point.valid) {
        return out;
    }
    const QTransform xf = hitXf();
    const QPointF g = point.toPointF();
    const QString engaged =
        (m_dwell.isScanGraceComplete() && !m_hoverId.isEmpty()) ? m_hoverId : QString();
    const PageTarget* hit = PageHit::at(m_targets, g, m_drawerScale, engaged, m_gridPaints, &xf);
    out.target = hit;
    if (hit) {
        out.overBoard = true;
        out.overMaster = hit->master;
        out.overActivator = !m_aimActivator.isEmpty() && sessionKey(*hit) == m_aimActivator;
    }
    if (!out.overMaster) {
        for (int i = m_gridPaints.size() - 1; i >= 0; --i) {
            const PageGridPaint& gp = m_gridPaints.at(i);
            if (!gp.master || gp.visual.isEmpty()) {
                continue;
            }
            const QRectF z = PageHit::mapDrawer(gp.drawerMotion, gp.visual, xf, m_drawerScale);
            if (PageHit::shapeContains(z, gp.chrome, g)) {
                out.overMaster = true;
                out.overBoard = true;
                break;
            }
        }
    }
    if (!out.overBoard) {
        out.overBoard =
            !PageHit::coveringPageId(m_gridPaints, g, m_drawerScale, m_targets, &xf).isEmpty();
    }
    if (!m_gazeCover.isEmpty()) {
        const bool pointInside = m_gazeCover.contains(g);
        bool coversTarget = false;
        if (out.target != nullptr) {
            const QRectF cell = PageHit::mapDrawer(*out.target, out.target->geom.contentOnScreen(), xf,
                                                   m_drawerScale);
            coversTarget = m_gazeCover.intersects(cell);
        }
        if (pointInside || coversTarget) {
            out.target = nullptr;
            out.occluded = true;
            if (pointInside) {
                out.overBoard = true;
            }
        }
    }
    return out;
}

bool PageSession::feedGaze(const GazePoint& point, const GazeHit& classified, GazeScope scope)
{
    if (!hasRoot()) {
        return false;
    }
    if (m_dwellStartHold.blocking(point.timestampMs)) {
        if (point.valid) {
            m_lastGaze = point;
        }
        leaveGaze();
        return classified.overBoard;
    }
    if (!point.valid) {
        GazePoint invalid = point;
        invalid.valid = false;
        m_dwell.onGazeSample(invalid, {});
        return !m_hoverId.isEmpty();
    }
    if (classified.occluded) {
        leaveGaze();
        return classified.overBoard;
    }
    m_lastGaze = point;
    const PageTarget* hit = classified.target;
    if (scope == GazeScope::MasterAndActivator) {
        const bool allow = (hit && hit->master) || classified.overActivator;
        if (!allow) {
            leaveGaze();
            return classified.overMaster;
        }
    }
    if (blockedByLeaveGate(hit)) {
        leaveGaze();
        return classified.overBoard;
    }
    if (m_keyGravitySize > 0 && hit) {
        hit = biasCharacter(hit, point.toPointF());
    }
    const QString id = hit ? sessionKey(*hit) : QString();
    if (hit && !m_dwellSuspended) {
        noteActivity();
    }
    if (hit && id != m_hoverId) {
        if (m_loopLatchClear) {
            m_loopLatchClear();
        }
        applyDwellFor(*hit);
    }
    m_dwell.onGazeSample(point, id);
    return hit != nullptr;
}

bool PageSession::onGaze(const GazePoint& point, GazeScope scope)
{
    return feedGaze(point, classifyGaze(point), scope);
}

bool PageSession::hitsChrome(const GazePoint& point) const
{
    return classifyGaze(point).overBoard;
}

QRect PageSession::mapLiveRect(const PageTarget* t, QRectF r) const
{
    if (!t) {
        return {};
    }
    r = PageHit::mapDrawer(*t, r, hitXf(), m_drawerScale);
    return r.toAlignedRect();
}

QRect PageSession::targetScreenRect(const QString& pageId, const QString& targetId) const
{
    const PageTarget* t = findLiveTarget(pageId, targetId);
    return t ? mapLiveRect(t, PageHit::gazeHitRect(*t, {})) : QRect{};
}

QRect PageSession::targetVisualRect(const QString& pageId, const QString& targetId) const
{
    const PageTarget* t = findLiveTarget(pageId, targetId);
    if (!t) {
        return {};
    }
    QRectF r = t->geom.contentOnScreen();
    if (r.isEmpty()) {
        r = t->geom.visual;
    }
    return mapLiveRect(t, r);
}

QRect PageSession::targetDwellRect(const QString& pageId, const QString& targetId) const
{
    const PageTarget* t = findLiveTarget(pageId, targetId);
    return t ? mapLiveRect(t, t->geom.dwellZone) : QRect{};
}

void PageSession::setAimActivator(const QString& pageId, const QString& targetId)
{
    m_aimActivator.clear();
    if (const PageTarget* t = findLiveTarget(pageId, targetId)) {
        m_aimActivator = sessionKey(*t);
    }
}

void PageSession::clearAimActivator()
{
    m_aimActivator.clear();
}

void PageSession::leaveGaze()
{
    if (m_loopLatchClear) {
        m_loopLatchClear();
    }
    m_dwell.leave();
    m_hoverId.clear();
}

void PageSession::raise()
{
    if (m_host) {
        m_host->raiseHost();
    }
}

void PageSession::hideHost()
{
    if (m_host) {
        m_host->hide();
    }
}

void PageSession::showHost()
{
    if (m_host) {
        m_host->showHost();
    }
}

QVector<QRect> PageSession::unpauseGapRects() const
{
    QVector<QRect> gaps;
    const QTransform xf = hitXf();
    const QString engaged =
        (m_dwell.isScanGraceComplete() && !m_hoverId.isEmpty()) ? m_hoverId : QString();
    auto isUnpause = [](const PageTarget& t) {
        for (const PageAction& a : t.actions) {
            if (a.type == PageActionType::Command
                && (a.command == QLatin1String("toggleDwellSuspend")
                    || a.command == QLatin1String("resumeDwell"))) {
                return true;
            }
        }
        return false;
    };
    for (const PageTarget& t : m_targets) {
        if (!t.interactive || !isUnpause(t)) {
            continue;
        }
        const QString key = (sessionKey(t) == engaged) ? engaged : QString();
        QRectF r = PageHit::gazeHitRect(t, key);
        r = PageHit::mapDrawer(t, r, xf, m_drawerScale);
        const QRectF vis = QRectF(virtualDesktop()).intersected(r);
        if (!vis.isEmpty()) {
            gaps.push_back(vis.toRect().adjusted(-16, -16, 16, 16));
        }
    }
    return gaps;
}

void PageSession::stampLivePhases()
{
    for (PageTarget& t : m_targets) {
        t.phaseIndex = m_dwellPhases.current(sessionKey(t)).value_or(-1);
    }
}

void PageSession::setLivePhase(const QString& key, int index)
{
    for (PageTarget& live : m_targets) {
        if (sessionKey(live) == key) {
            live.phaseIndex = index;
            break;
        }
    }
    if (m_host) {
        m_host->setTargetPhase(key, index);
    }
}

void PageSession::advanceDwellPhase(const PageTarget& t)
{
    const QString key = sessionKey(t);
    const int before = m_dwellPhases.current(key).value_or(-1);
    m_dwellPhases.onActivated(key, t.phases.size());
    const int idx = m_dwellPhases.current(key).value_or(0);
    setLivePhase(key, idx);
    if (m_host && idx != before) {
        m_host->flash(key);
    }
}

void PageSession::commitDwellPhase(const QString& targetId)
{
    const std::optional<int> idx = m_dwellPhases.takeCommit(targetId);
    if (!idx) {
        return;
    }
    const PageTarget* t = findTarget(targetId);
    if (!t || t->phases.isEmpty()) {
        return;
    }
    const int i = qBound(0, *idx, t->phases.size() - 1);
    const QVector<PageAction> actions = t->phases[i].actions;
    const QString pageId = t->pageId.isEmpty() ? m_root.id : t->pageId;
    setLivePhase(targetId, -1);
    if (m_host) {
        m_host->flash(targetId);
    }
    emit targetActivated(pageId, t->id);
    if (m_dispatch) {
        m_dispatch(actions, pageId, sessionKey(*t));
    }
}

void PageSession::activateTarget(const QString& targetId)
{
    const PageTarget* t = findTarget(targetId);
    if (!t) {
        return;
    }
    if (!t->phases.isEmpty()) {
        advanceDwellPhase(*t);
        return;
    }
    const QVector<PageAction> actions = t->actions;
    const QString pageId = t->pageId.isEmpty() ? m_root.id : t->pageId;
    if (m_host) {
        m_host->flash(sessionKey(*t));
    }
    emit targetActivated(pageId, t->id);
    if (t->actionLoop && m_loopToggle) {
        m_loopToggle(*t, pageId);
        return;
    }
    if (m_dispatch) {
        m_dispatch(actions, pageId, sessionKey(*t));
    }
}

} // namespace gazer
