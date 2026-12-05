#pragma once

#include "app/ActionSequence.h"
#include "layout/PageTypes.h"

#include <QObject>
#include <QString>
#include <QVector>

namespace gazer {

class GazerServices;

/// Routes page actions using GazerServices.
class ActionDispatcher final : public QObject {
    Q_OBJECT

public:
    explicit ActionDispatcher(GazerServices& services, QObject* parent = nullptr);

    void dispatchPage(const QVector<PageAction>& actions, const QString& sourcePageId,
                      const QString& targetId = {});
    /// Same handlers as `dispatchPage`. After OpenPage / HostPage, later ShowLayers use
    /// the new top page (cell ShowLayers still retargets the source page).
    void dispatchInbound(const QVector<PageAction>& actions);

    void cancelSequence();
    void cancelIf(const QString& pageId, const QString& targetId);
    [[nodiscard]] bool sequenceBusy() const { return !m_seq.idle(); }

signals:
    void statusMessage(const QString& message);
    void sequenceFinished(const QString& pageId, const QString& targetId);
    void sequenceCancelled(const QString& pageId, const QString& targetId);

private:
    [[nodiscard]] bool dispatchClick(const PageAction& a, QString* error);
    void dispatchPage(const QVector<PageAction>& actions, const QString& sourcePageId,
                      const QString& targetId, bool followTopPage);
    void pump();
    /// True when this action started an async wait.
    [[nodiscard]] bool runOne(const PageAction& a);
    void runShowLayers(const QVector<PageAction>& showNav);
    void armGazeMove(const PageAction& a);
    void finishCancelled();

    GazerServices& m_svc;
    ActionSequence m_seq;
    bool m_followTopPage = false;
};

} // namespace gazer
