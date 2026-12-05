#include "app/ActionSequence.h"

namespace gazer {

void ActionSequence::resetWait()
{
    m_wait = ActionWait::None;
    m_gazeMoved = false;
}

void ActionSequence::begin(QVector<PageAction> actions, QString sourcePageId, QString targetId)
{
    m_actions = std::move(actions);
    m_sourcePageId = std::move(sourcePageId);
    m_targetId = std::move(targetId);
    m_heldButtons.clear();
    m_aborted = false;
    resetWait();
}

void ActionSequence::cancel()
{
    m_actions.clear();
    m_heldButtons.clear();
    m_aborted = false;
    m_sourcePageId.clear();
    m_targetId.clear();
    resetWait();
}

void ActionSequence::complete()
{
    m_heldButtons.clear();
    m_aborted = false;
    resetWait();
}

bool ActionSequence::matchesTarget(const QString& pageId, const QString& targetId) const
{
    if (targetId.isEmpty() || m_targetId.isEmpty()) {
        return false;
    }
    return m_sourcePageId == pageId && m_targetId == targetId;
}

bool ActionSequence::popStep(QVector<PageAction>& step)
{
    step.clear();
    if (m_wait != ActionWait::None || m_actions.isEmpty()) {
        return false;
    }
    if (m_actions.front().type == PageActionType::ShowLayers) {
        while (!m_actions.isEmpty() && m_actions.front().type == PageActionType::ShowLayers) {
            step.push_back(m_actions.takeFirst());
        }
        return true;
    }
    step.push_back(m_actions.takeFirst());
    return true;
}

bool ActionSequence::startWait(const PageAction& a)
{
    m_wait = actionWaitKind(a);
    m_gazeMoved = false;
    return m_wait != ActionWait::None;
}

void ActionSequence::noteButtonDown(const QString& button)
{
    if (button.isEmpty() || m_heldButtons.contains(button)) {
        return;
    }
    m_heldButtons.push_back(button);
}

void ActionSequence::noteButtonUp(const QString& button)
{
    m_heldButtons.removeAll(button);
}

void ActionSequence::noteGazeMoved()
{
    if (m_wait == ActionWait::GazeMove) {
        m_gazeMoved = true;
    }
}

bool ActionSequence::noteGazeDisarmed()
{
    if (m_wait != ActionWait::GazeMove) {
        return false;
    }
    m_wait = ActionWait::None;
    if (!m_gazeMoved) {
        m_actions.clear();
        m_aborted = true;
        return false;
    }
    m_gazeMoved = false;
    return true;
}

bool ActionSequence::noteSpeakFinished()
{
    if (m_wait != ActionWait::Speak) {
        return false;
    }
    m_wait = ActionWait::None;
    return true;
}

} // namespace gazer
