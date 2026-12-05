#pragma once

#include "layout/PageTypes.h"

#include <QString>
#include <QStringList>
#include <QVector>

namespace gazer {

enum class ActionWait { None, GazeMove, Speak };

[[nodiscard]] inline ActionWait actionWaitKind(const PageAction& a)
{
    switch (a.type) {
    case PageActionType::Move:
        return a.moveMode == PageMoveMode::Gaze ? ActionWait::GazeMove : ActionWait::None;
    case PageActionType::MoveAndClick:
        return ActionWait::GazeMove;
    case PageActionType::Speak:
        return ActionWait::Speak;
    default:
        return ActionWait::None;
    }
}

/// One cell (or inbound payload) of actions. Sync steps run immediately; GazeMove
/// and Speak pause until the predecessor finishes.
class ActionSequence {
public:
    void begin(QVector<PageAction> actions, QString sourcePageId, QString targetId);
    void cancel();
    void complete();

    [[nodiscard]] bool idle() const
    {
        return m_wait == ActionWait::None && m_actions.isEmpty();
    }
    [[nodiscard]] bool isWaiting() const { return m_wait != ActionWait::None; }
    [[nodiscard]] ActionWait wait() const { return m_wait; }
    [[nodiscard]] bool aborted() const { return m_aborted; }
    [[nodiscard]] const QString& sourcePageId() const { return m_sourcePageId; }
    [[nodiscard]] const QString& targetId() const { return m_targetId; }
    [[nodiscard]] bool matchesTarget(const QString& pageId, const QString& targetId) const;
    [[nodiscard]] const QStringList& heldButtons() const { return m_heldButtons; }

    void setSourcePageId(const QString& id) { m_sourcePageId = id; }

    /// Consecutive ShowLayers are one step. False when waiting or empty.
    [[nodiscard]] bool popStep(QVector<PageAction>& step);

    /// Pause for GazeMove / Speak. True when a wait started.
    bool startWait(const PageAction& a);

    void noteButtonDown(const QString& button);
    void noteButtonUp(const QString& button);

    void noteGazeMoved();
    /// True: move finished, run the next step. False: not waiting, or aborted.
    [[nodiscard]] bool noteGazeDisarmed();
    [[nodiscard]] bool noteSpeakFinished();

private:
    void resetWait();

    QVector<PageAction> m_actions;
    QString m_sourcePageId;
    QString m_targetId;
    QStringList m_heldButtons;
    ActionWait m_wait = ActionWait::None;
    bool m_gazeMoved = false;
    bool m_aborted = false;
};

} // namespace gazer
