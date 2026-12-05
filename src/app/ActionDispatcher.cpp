#include "app/ActionDispatcher.h"

#include "app/CommandRegistry.h"
#include "app/ComposeUi.h"
#include "app/GazerServices.h"
#include "assist/AhkLauncher.h"
#include "assist/AssistCommands.h"
#include "assist/SidecarHost.h"
#include "layout/PageCatalog.h"
#include "assist/ComboMouse.h"
#include "assist/MouseAssistState.h"
#include "assist/MouseDwellMove.h"
#include "assist/SpeechEngine.h"
#include "input/KeyGlyphs.h"
#include "input/KeyStateManager.h"
#include "input/MouseInjector.h"
#include "layout/PageDim.h"
#include "layout/PageSession.h"
#include "predict/TypingContext.h"
#include "utils/Log.h"
#include "utils/ScreenGrab.h"

#include <QFileInfo>
#include <QtGlobal>

namespace gazer {

namespace {

MouseDwellMove::ArmPurpose clickPurpose(const QString& button)
{
    const QString b = button.trimmed().toLower();
    if (b == QLatin1String("right")) {
        return MouseDwellMove::ArmPurpose::CursorMoveRightClick;
    }
    if (b == QLatin1String("middle")) {
        return MouseDwellMove::ArmPurpose::CursorMoveMiddleClick;
    }
    return MouseDwellMove::ArmPurpose::CursorMoveLeftClick;
}

MouseDwellMove::ArmZoom armZoomFrom(const PageAction& a)
{
    switch (a.zoomMode) {
    case PageZoomMode::Off:
        return MouseDwellMove::ArmZoom::direct();
    case PageZoomMode::Level:
        return MouseDwellMove::ArmZoom::at(double(a.zoomLevel));
    case PageZoomMode::Settings:
        break;
    }
    return MouseDwellMove::ArmZoom::settings();
}

} // namespace

void TypingContext::noteAction(const QString& pageId, const PageAction& action)
{
    switch (action.type) {
    case PageActionType::Command:
        noteCommand(pageId, action.command);
        break;
    case PageActionType::Send:
        noteSend(pageId, action.sendKey, action.sendEdge);
        break;
    case PageActionType::Nav:
    case PageActionType::HostPage:
    case PageActionType::GoBack:
    case PageActionType::Click:
        resetContext();
        break;
    default:
        break;
    }
}

ActionDispatcher::ActionDispatcher(GazerServices& services, QObject* parent)
    : QObject(parent)
    , m_svc(services)
{
    connect(&m_svc.mouseDwellMove(), &MouseDwellMove::movedTo, this,
            [this](QPoint) { m_seq.noteGazeMoved(); });
    connect(&m_svc.mouseDwellMove(), &MouseDwellMove::armedChanged, this, [this](bool armed) {
        if (armed) {
            return;
        }
        if (m_seq.noteGazeDisarmed()) {
            pump();
            return;
        }
        if (m_seq.aborted()) {
            finishCancelled();
        }
    });
    connect(&m_svc.speechEngine(), &SpeechEngine::finished, this, [this]() {
        if (m_seq.noteSpeakFinished()) {
            pump();
        }
    });
}

bool ActionDispatcher::dispatchClick(const PageAction& a, QString* error)
{
    const QString btn = a.button.isEmpty() ? QStringLiteral("left") : a.button;
    switch (a.clickKind) {
    case PageClickKind::Toggle: {
        const bool down = (btn == QLatin1String("right"))   ? !m_svc.mouseAssist().isRightHeld()
                          : (btn == QLatin1String("middle")) ? !m_svc.mouseAssist().isMiddleHeld()
                                                            : !m_svc.mouseAssist().isLeftHeld();
        if (!m_svc.mouseAssist().setHeld(btn, down, error)) {
            return false;
        }
        if (down) {
            m_seq.noteButtonDown(btn);
        } else {
            m_seq.noteButtonUp(btn);
        }
        return true;
    }
    case PageClickKind::Down:
        if (!m_svc.mouseAssist().setHeld(btn, true, error)) {
            return false;
        }
        m_seq.noteButtonDown(btn);
        return true;
    case PageClickKind::Up:
        if (!m_svc.mouseAssist().setHeld(btn, false, error)) {
            return false;
        }
        m_seq.noteButtonUp(btn);
        return true;
    case PageClickKind::Double: {
        const bool ok = MouseInjector::doubleClick(btn, error);
        if (ok) {
            m_svc.mouseAssist().markReleased(btn);
            m_seq.noteButtonUp(btn);
        }
        return ok;
    }
    case PageClickKind::Default:
        break;
    }
    const bool ok = MouseInjector::click(btn, error);
    if (ok) {
        m_svc.mouseAssist().markReleased(btn);
        m_seq.noteButtonUp(btn);
    }
    return ok;
}

void ActionDispatcher::dispatchPage(const QVector<PageAction>& actions, const QString& sourcePageId,
                                    const QString& targetId)
{
    dispatchPage(actions, sourcePageId, targetId, false);
}

void ActionDispatcher::dispatchPage(const QVector<PageAction>& actions, const QString& sourcePageId,
                                    const QString& targetId, bool followTopPage)
{
    if (!m_seq.idle() && m_seq.matchesTarget(sourcePageId, targetId)) {
        cancelSequence();
        return;
    }
    cancelSequence();
    m_followTopPage = followTopPage;
    m_seq.begin(actions, sourcePageId, targetId);
    pump();
}

void ActionDispatcher::dispatchInbound(const QVector<PageAction>& actions)
{
    if (actions.isEmpty()) {
        return;
    }
    dispatchPage(actions, m_svc.pages().topPageId(), {}, true);
}

void ActionDispatcher::finishCancelled()
{
    const QString pageId = m_seq.sourcePageId();
    const QString targetId = m_seq.targetId();
    const QStringList held = m_seq.heldButtons();
    m_followTopPage = false;
    m_seq.cancel();
    for (const QString& btn : held) {
        QString ignored;
        (void)m_svc.mouseAssist().setHeld(btn, false, &ignored);
    }
    emit sequenceCancelled(pageId, targetId);
}

void ActionDispatcher::cancelSequence()
{
    if (m_seq.idle() && m_seq.heldButtons().isEmpty() && !m_seq.aborted()) {
        return;
    }
    const bool waitingGaze = m_seq.wait() == ActionWait::GazeMove;
    finishCancelled();
    if (waitingGaze) {
        m_svc.mouseDwellMove().setArmed(false);
    }
}

void ActionDispatcher::cancelIf(const QString& pageId, const QString& targetId)
{
    if (m_seq.matchesTarget(pageId, targetId)) {
        cancelSequence();
    }
}

void ActionDispatcher::pump()
{
    QVector<PageAction> step;
    while (m_seq.popStep(step)) {
        if (!step.isEmpty() && step.front().type == PageActionType::ShowLayers) {
            runShowLayers(step);
            continue;
        }
        for (const PageAction& a : step) {
            if (runOne(a)) {
                return;
            }
        }
    }
    const QString pageId = m_seq.sourcePageId();
    const QString targetId = m_seq.targetId();
    m_seq.complete();
    emit sequenceFinished(pageId, targetId);
}

void ActionDispatcher::runShowLayers(const QVector<PageAction>& showNav)
{
    QString err;
    if (!m_svc.pages().showLayers(showNav, m_seq.sourcePageId(), m_seq.targetId(), &err)) {
        emit statusMessage(err.isEmpty() ? QStringLiteral("Page action failed") : err);
    }
}

void ActionDispatcher::armGazeMove(const PageAction& a)
{
    MouseDwellMove& dwell = m_svc.mouseDwellMove();
    const auto purpose = a.type == PageActionType::MoveAndClick
                             ? clickPurpose(a.button)
                             : MouseDwellMove::ArmPurpose::CursorMove;
    dwell.setArmed(true, purpose, armZoomFrom(a));
    gateAim(&m_svc.pages(), &dwell, m_seq.sourcePageId(), m_seq.targetId());
}

bool ActionDispatcher::runOne(const PageAction& a)
{
    const QString& sourcePageId = m_seq.sourcePageId();
    const QString& targetId = m_seq.targetId();
    auto notify = [this](const QString& msg) { emit statusMessage(msg); };
    if (m_svc.composeUi().tryHandle(a, sourcePageId)) {
        return false;
    }
    auto committed = [&](bool ok) {
        if (ok) {
            if (TypingContext* typing = m_svc.typing()) {
                typing->noteAction(sourcePageId, a);
            }
        }
        return ok;
    };
    switch (a.type) {
    case PageActionType::Command: {
        QString err;
        if (!committed(m_svc.commands().run({a.command, sourcePageId}, &err))) {
            notify(err.isEmpty() ? QStringLiteral("Command failed: %1").arg(a.command) : err);
        }
        break;
    }
    case PageActionType::Nav:
    case PageActionType::HostPage:
    case PageActionType::GoBack: {
        if (a.type == PageActionType::Nav && a.verb == PageVerb::Close
            && (a.targetScope == PageNavScope::All || a.targetScope == PageNavScope::Others)) {
            m_svc.comboMouse().setEnabled(false);
        }
        QString err;
        if (!committed(m_svc.pages().applyNav(a, sourcePageId, targetId, &err))) {
            notify(err.isEmpty() ? QStringLiteral("Page action failed") : err);
        }
        if (m_followTopPage) {
            m_seq.setSourcePageId(m_svc.pages().topPageId());
        }
        break;
    }
    case PageActionType::Speak: {
        m_svc.speechEngine().speak(a.speakText, SpeakKind::Canned);
        if (!a.speakText.isEmpty()) {
            notify(QStringLiteral("Said: %1").arg(a.speakText));
        }
        const SpeechEngine::Status st = m_svc.speechEngine().status();
        if (st.busy || st.speaking) {
            return m_seq.startWait(a);
        }
        break;
    }
    case PageActionType::Send: {
        KeyStateManager& keys = m_svc.keyState();
        const QString key = KeyGlyphs::overrideSendKey(a.sendKey, a.shiftSendKey,
                                                       keys.isHeld(QStringLiteral("shift")));
        if (key.isEmpty()) {
            break;
        }
        const QString edge = a.sendEdge.trimmed().toLower();
        QString err;
        bool ok = true;
        if (edge == QLatin1String("down")) {
            ok = keys.down(key, &err);
        } else if (edge == QLatin1String("up")) {
            ok = keys.up(key, &err);
        } else if (a.sendDurationMs > 0) {
            ok = keys.hold(key, a.sendDurationMs, &err);
        } else {
            ok = keys.activate(key, &err);
        }
        if (!committed(ok)) {
            notify(err.isEmpty() ? QStringLiteral("Send failed") : err);
        }
        break;
    }
    case PageActionType::Click: {
        QString err;
        if (!committed(dispatchClick(a, &err))) {
            notify(err.isEmpty() ? QStringLiteral("Click failed") : err);
        }
        break;
    }
    case PageActionType::Move: {
        if (a.moveMode == PageMoveMode::Gaze) {
            armGazeMove(a);
            return m_seq.startWait(a);
        }
        QString err;
        bool ok = true;
        if (a.moveMode == PageMoveMode::Direction) {
            const int amount =
                a.moveAmount >= 0 ? a.moveAmount : m_svc.mouseAssist().moveAmountPx();
            const QPoint d = PageDimParse::anchorDelta(a.moveDirection, amount);
            ok = MouseInjector::moveBy(d.x(), d.y(), &err);
        } else {
            const QRect desk = virtualDesktop();
            const QRect screen = overlayScreenGeometry();
            int x = qRound(a.moveX.resolve(desk.width(), desk.height(), screen.width(),
                                           screen.height()));
            int y = qRound(a.moveY.resolve(desk.height(), desk.height(), screen.width(),
                                           screen.height()));
            if (a.moveMode == PageMoveMode::Relative) {
                ok = MouseInjector::moveBy(x, y, &err);
            } else {
                if (a.moveX.isSet() && a.moveX.unit != PageDim::Unit::Pixels) {
                    x += desk.x();
                }
                if (a.moveY.isSet() && a.moveY.unit != PageDim::Unit::Pixels) {
                    y += desk.y();
                }
                ok = MouseInjector::moveTo(x, y, &err);
            }
        }
        if (!ok) {
            notify(err.isEmpty() ? QStringLiteral("Move failed") : err);
        }
        break;
    }
    case PageActionType::MoveAndClick: {
        armGazeMove(a);
        return m_seq.startWait(a);
    }
    case PageActionType::Ahk: {
        QString err;
        if (!m_svc.ahk().run(a.ahkSource, &err)) {
            notify(err.isEmpty() ? QStringLiteral("AHK failed") : err);
        }
        break;
    }
    case PageActionType::Run: {
        SidecarRequest req;
        req.kind = a.runKind == PageRunKind::Ahk ? SidecarKind::Ahk : SidecarKind::Python;
        req.file = a.runFile;
        req.args = a.args;
        req.key = a.runKey;
        req.persist = a.runPersist;
        QStringList extra;
        if (!sourcePageId.isEmpty()) {
            const QString pagePath = m_svc.catalog().pathFor(sourcePageId);
            if (!pagePath.isEmpty()) {
                extra.push_back(QFileInfo(pagePath).absolutePath());
            }
        }
        QString err;
        if (!m_svc.sidecars().run(req, extra, &err)) {
            notify(err.isEmpty() ? QStringLiteral("Run failed") : err);
        }
        break;
    }
    case PageActionType::ShowLayers:
        break;
    case PageActionType::Unknown:
        GAZER_WARN << "Unknown Page action on" << targetId;
        break;
    }
    return false;
}

} // namespace gazer
