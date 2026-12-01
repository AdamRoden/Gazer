#pragma once

#include "assist/HarperLint.h"

#include <QObject>
#include <QString>
#include <QStringList>
#include <QVector>

class QProcess;
class QTimer;

namespace gazer {

struct HarperRequest {
    QString phrase;
    QString dialect;
    QStringList words;
};

/// One harper-cli process at a time. Debounced. Stale replies are dropped.
/// Call it when the phrase changes, not from a gaze sample.
class HarperClient final : public QObject {
    Q_OBJECT

public:
    explicit HarperClient(QObject* parent = nullptr);
    ~HarperClient() override;

    void request(const HarperRequest& request);
    void cancel();

    [[nodiscard]] QString resultPhrase() const { return m_resultPhrase; }
    [[nodiscard]] QVector<HarperLint> resultLints() const { return m_resultLints; }

signals:
    void ready();

private:
    void onDebounce();
    void startPending();
    void onFinished(int exitCode, int status);
    void publish(const QString& phrase, QVector<HarperLint> lints);

    QTimer* m_timer = nullptr;
    QProcess* m_proc = nullptr;
    HarperRequest m_pending;
    quint64 m_gen = 0;
    quint64 m_runningGen = 0;
    bool m_restart = false;
    QString m_runningPhrase;
    QString m_resultPhrase;
    QVector<HarperLint> m_resultLints;
};

} // namespace gazer
