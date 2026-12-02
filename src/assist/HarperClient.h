#pragma once

#include "assist/HarperLint.h"

#include <QByteArray>
#include <QJsonArray>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVector>

class QJsonObject;

class QProcess;
class QTimer;

namespace gazer {

struct HarperRequest {
    QString phrase;
    QString dialect;
    QStringList words;
};

/// One resident harper-ls process. The checkers stay loaded between phrases.
/// Debounced. Stale replies are dropped. Call it when the phrase changes, not from a gaze sample.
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
    void startProcess();
    void beginRound();
    void finishRound();
    void onStdout();
    void drain();
    void onMessage(const QJsonObject& msg);
    void onResponse(const QJsonObject& msg);
    void requestNextAction();
    void send(const QJsonObject& msg);
    void publish(const QString& phrase, QVector<HarperLint> lints);
    [[nodiscard]] QString sessionStamp() const;
    [[nodiscard]] static int offsetAt(const QString& text, int line, int character);

    enum class Phase { Idle, WaitDiag, WaitActions };

    QTimer* m_timer = nullptr;
    QProcess* m_proc = nullptr;
    HarperRequest m_pending;
    quint64 m_gen = 0;
    quint64 m_roundEpoch = 0;
    bool m_ready = false;
    bool m_opened = false;
    bool m_relaunch = false;
    bool m_draining = false;
    int m_nextId = 10000;
    int m_docVersion = 0;
    int m_actionIndex = 0;
    int m_actionId = -1;
    QJsonArray m_keptDiagnostics;
    Phase m_phase = Phase::Idle;
    QByteArray m_buf;
    QString m_stamp;
    QString m_uri;
    QString m_runningPhrase;
    QString m_resultPhrase;
    QVector<HarperLint> m_resultLints;
    QVector<HarperLint> m_building;
};

} // namespace gazer
