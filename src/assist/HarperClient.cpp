#include "assist/HarperClient.h"

#include "assist/HarperDiscovery.h"
#include "utils/Log.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QTimer>

namespace gazer {

namespace {

bool writeDictionary(const QString& path, const QStringList& lines)
{
    QDir().mkpath(QFileInfo(path).absolutePath());
    QFile file(path);
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        return false;
    }
    for (const QString& line : lines) {
        file.write(line.toUtf8());
        file.write("\n", 1);
    }
    return true;
}

} // namespace

HarperClient::HarperClient(QObject* parent)
    : QObject(parent)
    , m_timer(new QTimer(this))
{
    m_timer->setSingleShot(true);
    m_timer->setInterval(400);
    connect(m_timer, &QTimer::timeout, this, &HarperClient::onDebounce);
}

HarperClient::~HarperClient()
{
    if (m_proc) {
        m_proc->kill();
    }
}

void HarperClient::cancel()
{
    ++m_gen;
    m_timer->stop();
    m_restart = false;
    if (m_proc && m_proc->state() != QProcess::NotRunning) {
        m_proc->kill();
    }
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

void HarperClient::onDebounce()
{
    if (m_proc && m_proc->state() != QProcess::NotRunning) {
        m_restart = true;
        m_proc->kill();
        return;
    }
    startPending();
}

void HarperClient::startPending()
{
    m_restart = false;
    const quint64 gen = m_gen;
    const HarperRequest req = m_pending;
    const QString exe = HarperDiscovery::findExe();
    if (req.phrase.isEmpty() || exe.isEmpty()) {
        if (gen == m_gen) {
            publish(req.phrase, {});
        }
        return;
    }
    const QString dictPath = HarperDiscovery::dictionaryPath();
    const QStringList lines = harperDictionaryLines(req.words);
    if (!writeDictionary(dictPath, lines)) {
        GAZER_WARN << "Could not write Harper dictionary" << dictPath;
    }
    if (!m_proc) {
        m_proc = new QProcess(this);
        m_proc->setProcessChannelMode(QProcess::SeparateChannels);
        connect(m_proc, &QProcess::started, this, [this]() {
            if (!m_proc || m_runningGen != m_gen) {
                return;
            }
            m_proc->write(m_runningPhrase.toUtf8());
            m_proc->closeWriteChannel();
        });
        connect(m_proc, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
            if (error != QProcess::FailedToStart || m_runningGen != m_gen) {
                return;
            }
            m_runningGen = 0;
            GAZER_WARN << "Harper did not start";
            publish(m_runningPhrase, {});
        });
        connect(m_proc, &QProcess::finished, this,
                [this](int exitCode, QProcess::ExitStatus status) { onFinished(exitCode, int(status)); });
    }
    m_runningGen = gen;
    m_runningPhrase = req.phrase;
    m_proc->setProgram(exe);
    m_proc->setArguments({QStringLiteral("lint"), QStringLiteral("--format"), QStringLiteral("json"),
                          QStringLiteral("--dialect"), req.dialect, QStringLiteral("--user-dict-path"),
                          dictPath, QStringLiteral("--quiet")});
    m_proc->start();
}

void HarperClient::onFinished(int exitCode, int status)
{
    Q_UNUSED(exitCode);
    Q_UNUSED(status);
    if (m_restart) {
        m_restart = false;
        startPending();
        return;
    }
    if (m_runningGen != m_gen) {
        return;
    }
    const QByteArray out = m_proc ? m_proc->readAllStandardOutput() : QByteArray();
    QString err;
    QVector<HarperLint> lints = parseHarperLints(out, &err);
    if (!err.isEmpty() && out.trimmed().isEmpty()) {
        GAZER_WARN << "Harper lint failed:" << err;
        lints.clear();
    }
    publish(m_runningPhrase, std::move(lints));
}

} // namespace gazer
