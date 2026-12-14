#include "assist/HarperClient.h"

#include "assist/HarperCore.h"
#include "assist/HarperEngineMap.h"

#include <QMetaObject>
#include <QPointer>
#include <QThread>
#include <QTimer>

namespace gazer {

namespace {

constexpr int kDebounceMs = 400;

} // namespace

class HarperWorker final : public QObject {
public:
    ~HarperWorker() override { delete m_engine; }

    [[nodiscard]] QVector<HarperLint> run(const HarperRequest& request)
    {
        if (m_engine == nullptr) {
            m_engine = new rust::Box<core_ffi::HarperEngine>(core_ffi::new_harper_engine());
        }
        core_ffi::HarperLintConfig config;
        config.dialect = harper_core::rustString(request.dialect);
        // Category switches are applied later by visibleHarperLints, so the raw
        // list stays valid when those switches change without another lint.
        config.spelling = true;
        config.grammar = true;
        config.capitalization = true;
        config.punctuation = true;
        config.style = true;
        config.ignored_words = harper_core::rustStrings(request.words);
        const QByteArray utf8 = request.phrase.toUtf8();
        const rust::Vec<core_ffi::HarperEngineLint> found =
            (*m_engine)->lint(core_text::viewUtf8(utf8), -1, config);
        QVector<HarperLint> lints;
        lints.reserve(static_cast<qsizetype>(found.size()));
        for (const core_ffi::HarperEngineLint& lint : found) {
            lints.push_back(harperLintFromEngine(request.phrase, lint));
        }
        return lints;
    }

    [[nodiscard]] QStringList spell(const QString& word)
    {
        if (word.isEmpty()) {
            return {};
        }
        if (m_engine == nullptr) {
            m_engine = new rust::Box<core_ffi::HarperEngine>(core_ffi::new_harper_engine());
        }
        const QByteArray utf8 = word.toUtf8();
        const rust::Vec<rust::String> found = (*m_engine)->spell(core_text::viewUtf8(utf8));
        QStringList out;
        out.reserve(static_cast<qsizetype>(found.size()));
        for (const rust::String& hit : found) {
            out.push_back(core_text::qFromRust(hit));
        }
        return out;
    }

private:
    rust::Box<core_ffi::HarperEngine>* m_engine = nullptr;
};

HarperClient::HarperClient(QObject* parent)
    : QObject(parent)
    , m_timer(new QTimer(this))
{
    m_timer->setSingleShot(true);
    m_timer->setInterval(kDebounceMs);
    connect(m_timer, &QTimer::timeout, this, &HarperClient::onDebounce);
}

HarperClient::~HarperClient()
{
    if (m_timer != nullptr) {
        m_timer->stop();
    }
    ++m_gen;
    if (m_thread == nullptr) {
        return;
    }
    QThread* thread = m_thread;
    HarperWorker* worker = m_worker;
    m_thread = nullptr;
    m_worker = nullptr;
    // Delete the engine on the worker thread, then stop that thread. quit()
    // from here would race the queued delete.
    QMetaObject::invokeMethod(
        worker,
        [worker, thread]() {
            delete worker;
            thread->quit();
        },
        Qt::QueuedConnection);
    thread->wait();
    delete thread;
}

void HarperClient::cancel()
{
    ++m_gen;
    ++m_spellGen;
    m_timer->stop();
}

void HarperClient::spell(const QString& word)
{
    const quint64 gen = ++m_spellGen;
    if (word.isEmpty()) {
        return;
    }
    ensureWorker();
    const QPointer<HarperClient> self(this);
    QMetaObject::invokeMethod(
        m_worker,
        [worker = m_worker, gen, word, self]() {
            const QStringList suggestions = worker->spell(word);
            if (self.isNull()) {
                return;
            }
            QMetaObject::invokeMethod(
                self.data(),
                [self, gen, word, suggestions]() {
                    if (self.isNull() || gen != self->m_spellGen) {
                        return;
                    }
                    emit self->spelled(word, suggestions);
                },
                Qt::QueuedConnection);
        },
        Qt::QueuedConnection);
}

void HarperClient::request(const HarperRequest& request)
{
    m_pending = request;
    m_pending.dialect = canonicalHarperDialect(m_pending.dialect);
    ++m_gen;
    m_timer->start();
}

void HarperClient::publish(const QString& phrase, QVector<HarperLint> lints)
{
    m_resultPhrase = phrase;
    m_resultLints = std::move(lints);
    emit ready();
}

void HarperClient::ensureWorker()
{
    if (m_thread != nullptr) {
        return;
    }
    m_thread = new QThread();
    m_worker = new HarperWorker();
    m_worker->moveToThread(m_thread);
    m_thread->start();
}

void HarperClient::onDebounce()
{
    const quint64 gen = m_gen;
    const HarperRequest req = m_pending;
    if (req.phrase.isEmpty()) {
        publish(req.phrase, {});
        return;
    }
    ensureWorker();
    const QPointer<HarperClient> self(this);
    QMetaObject::invokeMethod(
        m_worker,
        [worker = m_worker, gen, req, self]() {
            const QVector<HarperLint> lints = worker->run(req);
            if (self.isNull()) {
                return;
            }
            QMetaObject::invokeMethod(
                self.data(),
                [self, gen, phrase = req.phrase, lints]() {
                    if (self.isNull() || gen != self->m_gen) {
                        return;
                    }
                    self->publish(phrase, lints);
                },
                Qt::QueuedConnection);
        },
        Qt::QueuedConnection);
}

} // namespace gazer
