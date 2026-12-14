#pragma once

#include "assist/HarperLint.h"

#include <QObject>
#include <QString>
#include <QStringList>
#include <QVector>

class QThread;
class QTimer;

namespace gazer {

class HarperWorker;

struct HarperRequest {
    QString phrase;
    QString dialect;
    QStringList words;
};

/// In-process Harper engine on one worker thread. Debounced. Stale replies are dropped.
/// Call it when the phrase changes, not from a gaze sample.
class HarperClient final : public QObject {
    Q_OBJECT

public:
    explicit HarperClient(QObject* parent = nullptr);
    ~HarperClient() override;

    void request(const HarperRequest& request);
    void cancel();
    /// Spelling replacements for one word, on the Harper worker. `spelled` drops stale replies.
    void spell(const QString& word);

    [[nodiscard]] QString resultPhrase() const { return m_resultPhrase; }
    [[nodiscard]] QVector<HarperLint> resultLints() const { return m_resultLints; }

signals:
    void ready();
    void spelled(const QString& word, const QStringList& suggestions);

private:
    void onDebounce();
    void ensureWorker();
    void publish(const QString& phrase, QVector<HarperLint> lints);

    QTimer* m_timer = nullptr;
    QThread* m_thread = nullptr;
    HarperWorker* m_worker = nullptr;
    HarperRequest m_pending;
    quint64 m_gen = 0;
    quint64 m_spellGen = 0;
    QString m_resultPhrase;
    QVector<HarperLint> m_resultLints;
};

} // namespace gazer
