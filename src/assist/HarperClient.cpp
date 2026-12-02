#include "assist/HarperClient.h"

#include "assist/HarperDiscovery.h"
#include "utils/Log.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QProcess>
#include <QTimer>
#include <QUrl>

namespace gazer {

namespace {

constexpr int kInitId = 1;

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

// harper-ls ignores initializationOptions and blocks until workspace/configuration
// is answered. A `linters` map is omitted: the server replaces its curated set
// with that object, and a missing key turns the rule off.
QJsonObject harperLsSettings(const QString& dialect)
{
    QJsonObject harper;
    harper.insert(QStringLiteral("userDictPath"), QStringLiteral("dictionary.txt"));
    harper.insert(QStringLiteral("dialect"), canonicalHarperDialect(dialect));
    harper.insert(QStringLiteral("diagnosticSeverity"), QStringLiteral("information"));
    harper.insert(QStringLiteral("diagnosticDelayMs"), 0);
    return harper;
}

/// Harper's code-action title is the display string (`Replace with: "the"`).
/// The edit range says which lint it belongs to.
struct HarperAction {
    QString title;
    int start = -1;
    int end = -1;
};

int phraseOffset(const QString& text, int line, int character)
{
    int at = 0;
    int lineNo = 0;
    while (at < text.size() && lineNo < line) {
        if (text.at(at) == QLatin1Char('\n')) {
            ++lineNo;
        }
        ++at;
    }
    return qBound(0, at + qMax(0, character), text.size());
}

HarperAction actionForLint(const QJsonObject& action, const QString& phrase)
{
    HarperAction out;
    const QString title = action.value(QStringLiteral("title")).toString();
    if (title.isEmpty() || title.startsWith(QLatin1String("Ignore"))
        || title.startsWith(QLatin1String("Add "))) {
        return out;
    }
    const QJsonObject edit = action.value(QStringLiteral("edit")).toObject();
    auto take = [&](const QJsonObject& textEdit) {
        const QJsonObject range = textEdit.value(QStringLiteral("range")).toObject();
        const QJsonObject start = range.value(QStringLiteral("start")).toObject();
        const QJsonObject end = range.value(QStringLiteral("end")).toObject();
        if (range.isEmpty()) {
            return false;
        }
        out.title = title;
        out.start = phraseOffset(phrase, start.value(QStringLiteral("line")).toInt(),
                                  start.value(QStringLiteral("character")).toInt());
        out.end = phraseOffset(phrase, end.value(QStringLiteral("line")).toInt(),
                                end.value(QStringLiteral("character")).toInt());
        return true;
    };
    const QJsonObject changes = edit.value(QStringLiteral("changes")).toObject();
    for (auto it = changes.begin(); it != changes.end(); ++it) {
        const QJsonArray edits = it.value().toArray();
        if (!edits.isEmpty() && edits.at(0).isObject() && take(edits.at(0).toObject())) {
            return out;
        }
    }
    const QJsonArray documents = edit.value(QStringLiteral("documentChanges")).toArray();
    for (const QJsonValue& change : documents) {
        if (!change.isObject()) {
            continue;
        }
        const QJsonArray edits = change.toObject().value(QStringLiteral("edits")).toArray();
        if (!edits.isEmpty() && edits.at(0).isObject() && take(edits.at(0).toObject())) {
            return out;
        }
    }
    return out;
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
    m_relaunch = false;
    m_ready = false;
    m_opened = false;
    m_phase = Phase::Idle;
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

QString HarperClient::sessionStamp() const
{
    return m_pending.dialect + QLatin1Char('\n') + m_pending.words.join(QLatin1Char('\n'));
}

int HarperClient::offsetAt(const QString& text, int line, int character)
{
    return phraseOffset(text, line, character);
}

void HarperClient::send(const QJsonObject& msg)
{
    if (!m_proc || m_proc->state() == QProcess::NotRunning) {
        return;
    }
    const QByteArray body = QJsonDocument(msg).toJson(QJsonDocument::Compact);
    QByteArray frame = "Content-Length: " + QByteArray::number(body.size()) + "\r\n\r\n";
    frame += body;
    m_proc->write(frame);
}

void HarperClient::onDebounce()
{
    const QString stamp = sessionStamp();
    if (m_proc && m_proc->state() != QProcess::NotRunning && m_ready && stamp != m_stamp) {
        m_relaunch = true;
        m_proc->kill();
        return;
    }
    if (!m_proc || m_proc->state() == QProcess::NotRunning) {
        startProcess();
        return;
    }
    if (!m_ready || m_phase != Phase::Idle) {
        return;
    }
    beginRound();
}

void HarperClient::startProcess()
{
    m_relaunch = false;
    m_ready = false;
    m_opened = false;
    m_phase = Phase::Idle;
    m_buf.clear();
    m_actionId = -1;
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
    if (!writeDictionary(dictPath, harperDictionaryLines(req.words))) {
        GAZER_WARN << "Could not write Harper dictionary" << dictPath;
    }
    m_stamp = sessionStamp();
    m_uri = QUrl::fromLocalFile(QDir(HarperDiscovery::rootDir()).filePath(QStringLiteral("speak-phrase.txt")))
                .toString(QUrl::FullyEncoded);
    if (!m_proc) {
        m_proc = new QProcess(this);
        m_proc->setProcessChannelMode(QProcess::SeparateChannels);
        connect(m_proc, &QProcess::readyReadStandardOutput, this, &HarperClient::onStdout);
        connect(m_proc, &QProcess::readyReadStandardError, this, [this]() {
            if (!m_proc) {
                return;
            }
            const QByteArray err = m_proc->readAllStandardError();
            if (!err.trimmed().isEmpty()) {
                GAZER_WARN << "Harper" << QString::fromUtf8(err).trimmed();
            }
        });
        connect(m_proc, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
            if (error != QProcess::FailedToStart) {
                return;
            }
            m_ready = false;
            GAZER_WARN << "Harper did not start";
            publish(m_pending.phrase, {});
        });
        connect(m_proc, &QProcess::finished, this, [this](int, QProcess::ExitStatus) {
            const bool inRound = m_phase != Phase::Idle;
            const quint64 epoch = m_roundEpoch;
            const QString phrase = m_runningPhrase;
            m_ready = false;
            m_opened = false;
            m_phase = Phase::Idle;
            m_actionId = -1;
            if (m_relaunch) {
                m_relaunch = false;
                startProcess();
                return;
            }
            if (inRound && epoch == m_gen) {
                publish(phrase, {});
            }
        });
    }
    m_proc->setProgram(exe);
    m_proc->setArguments({QStringLiteral("--stdio")});
    m_proc->start();
    QJsonObject init;
    init.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
    init.insert(QStringLiteral("id"), kInitId);
    init.insert(QStringLiteral("method"), QStringLiteral("initialize"));
    QJsonObject params;
    params.insert(QStringLiteral("processId"), int(QCoreApplication::applicationPid()));
    params.insert(QStringLiteral("rootUri"),
                  QUrl::fromLocalFile(HarperDiscovery::rootDir()).toString(QUrl::FullyEncoded));
    QJsonObject caps;
    QJsonObject textDocument;
    textDocument.insert(QStringLiteral("publishDiagnostics"), QJsonObject{});
    caps.insert(QStringLiteral("textDocument"), textDocument);
    params.insert(QStringLiteral("capabilities"), caps);
    init.insert(QStringLiteral("params"), params);
    send(init);
}

void HarperClient::beginRound()
{
    if (!m_ready || !m_proc || m_proc->state() == QProcess::NotRunning) {
        return;
    }
    const HarperRequest req = m_pending;
    if (req.phrase.isEmpty()) {
        publish(req.phrase, {});
        return;
    }
    m_roundEpoch = m_gen;
    m_runningPhrase = req.phrase;
    m_building.clear();
    m_keptDiagnostics = {};
    m_actionIndex = 0;
    m_actionId = -1;
    ++m_docVersion;
    QJsonObject doc;
    doc.insert(QStringLiteral("uri"), m_uri);
    doc.insert(QStringLiteral("version"), m_docVersion);
    QJsonObject msg;
    msg.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
    if (!m_opened) {
        doc.insert(QStringLiteral("languageId"), QStringLiteral("plaintext"));
        doc.insert(QStringLiteral("text"), req.phrase);
        QJsonObject params;
        params.insert(QStringLiteral("textDocument"), doc);
        msg.insert(QStringLiteral("method"), QStringLiteral("textDocument/didOpen"));
        msg.insert(QStringLiteral("params"), params);
        m_opened = true;
    } else {
        QJsonArray changes;
        QJsonObject change;
        change.insert(QStringLiteral("text"), req.phrase);
        changes.append(change);
        QJsonObject id;
        id.insert(QStringLiteral("uri"), m_uri);
        id.insert(QStringLiteral("version"), m_docVersion);
        QJsonObject params;
        params.insert(QStringLiteral("textDocument"), id);
        params.insert(QStringLiteral("contentChanges"), changes);
        msg.insert(QStringLiteral("method"), QStringLiteral("textDocument/didChange"));
        msg.insert(QStringLiteral("params"), params);
    }
    m_phase = Phase::WaitDiag;
    send(msg);
}

void HarperClient::finishRound()
{
    const quint64 epoch = m_roundEpoch;
    const QString phrase = m_runningPhrase;
    QVector<HarperLint> lints = m_building;
    m_building.clear();
    m_phase = Phase::Idle;
    m_actionId = -1;
    if (epoch != m_gen) {
        beginRound();
        return;
    }
    publish(phrase, std::move(lints));
}

void HarperClient::onStdout()
{
    if (!m_proc) {
        return;
    }
    m_buf += m_proc->readAllStandardOutput();
    drain();
}

void HarperClient::drain()
{
    if (!m_proc || m_draining) {
        return;
    }
    m_draining = true;
    while (true) {
        const int headerEnd = m_buf.indexOf("\r\n\r\n");
        if (headerEnd < 0) {
            break;
        }
        const QByteArray header = m_buf.left(headerEnd);
        int length = -1;
        for (const QByteArray& line : header.split('\n')) {
            const QByteArray trimmed = line.trimmed();
            if (trimmed.startsWith("Content-Length:")) {
                length = trimmed.mid(15).trimmed().toInt();
            }
        }
        const int bodyAt = headerEnd + 4;
        if (length < 0 || m_buf.size() < bodyAt + length) {
            break;
        }
        const QByteArray body = m_buf.mid(bodyAt, length);
        m_buf.remove(0, bodyAt + length);
        const QJsonDocument doc = QJsonDocument::fromJson(body);
        if (doc.isObject()) {
            onMessage(doc.object());
        }
    }
    m_draining = false;
}

void HarperClient::onMessage(const QJsonObject& msg)
{
    const QString method = msg.value(QStringLiteral("method")).toString();
    if (!method.isEmpty() && msg.contains(QStringLiteral("id"))) {
        QJsonObject reply;
        reply.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
        reply.insert(QStringLiteral("id"), msg.value(QStringLiteral("id")));
        // A null result leaves harper-ls waiting, so the phrase is never underlined.
        if (method == QLatin1String("workspace/configuration")) {
            QJsonObject wrapped;
            wrapped.insert(QStringLiteral("harper-ls"), harperLsSettings(m_pending.dialect));
            QJsonArray result;
            result.append(wrapped);
            reply.insert(QStringLiteral("result"), result);
        } else {
            reply.insert(QStringLiteral("result"), QJsonValue::Null);
        }
        send(reply);
        return;
    }
    if (method == QLatin1String("textDocument/publishDiagnostics")) {
        if (m_phase != Phase::WaitDiag || m_roundEpoch != m_gen) {
            if (m_phase == Phase::WaitDiag && m_roundEpoch != m_gen) {
                beginRound();
            }
            return;
        }
        const QJsonArray diagnostics =
            msg.value(QStringLiteral("params")).toObject().value(QStringLiteral("diagnostics")).toArray();
        m_building.clear();
        m_building.reserve(diagnostics.size());
        QJsonArray kept;
        for (const QJsonValue& value : diagnostics) {
            if (!value.isObject()) {
                continue;
            }
            const QJsonObject diagnostic = value.toObject();
            const QJsonObject range = diagnostic.value(QStringLiteral("range")).toObject();
            const QJsonObject start = range.value(QStringLiteral("start")).toObject();
            const QJsonObject end = range.value(QStringLiteral("end")).toObject();
            HarperLint lint;
            lint.span.start = offsetAt(m_runningPhrase, start.value(QStringLiteral("line")).toInt(),
                                       start.value(QStringLiteral("character")).toInt());
            lint.span.end = offsetAt(m_runningPhrase, end.value(QStringLiteral("line")).toInt(),
                                     end.value(QStringLiteral("character")).toInt());
            lint.message = diagnostic.value(QStringLiteral("message")).toString();
            const QJsonValue code = diagnostic.value(QStringLiteral("code"));
            lint.kind = code.isString() ? code.toString() : QString::number(code.toInt());
            if (lint.span.end > lint.span.start) {
                lint.matched = m_runningPhrase.mid(lint.span.start, lint.span.end - lint.span.start);
            }
            m_building.push_back(lint);
            kept.append(diagnostic);
        }
        m_keptDiagnostics = kept;
        if (m_building.isEmpty()) {
            finishRound();
            return;
        }
        m_actionIndex = 0;
        requestNextAction();
        return;
    }
    if (msg.contains(QStringLiteral("id")) && !msg.contains(QStringLiteral("method"))) {
        onResponse(msg);
    }
}

void HarperClient::onResponse(const QJsonObject& msg)
{
    const int id = msg.value(QStringLiteral("id")).toInt();
    if (id == kInitId) {
        if (msg.contains(QStringLiteral("error"))) {
            GAZER_WARN << "Harper refused to start"
                       << msg.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
            publish(m_pending.phrase, {});
            return;
        }
        m_ready = true;
        QJsonObject initialized;
        initialized.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
        initialized.insert(QStringLiteral("method"), QStringLiteral("initialized"));
        initialized.insert(QStringLiteral("params"), QJsonObject{});
        send(initialized);
        beginRound();
        return;
    }
    if (m_phase != Phase::WaitActions || id != m_actionId) {
        return;
    }
    m_actionId = -1;
    if (!msg.contains(QStringLiteral("error"))) {
        const QJsonArray actions = msg.value(QStringLiteral("result")).toArray();
        for (const QJsonValue& value : actions) {
            if (!value.isObject()) {
                continue;
            }
            const HarperAction action = actionForLint(value.toObject(), m_runningPhrase);
            if (action.title.isEmpty()) {
                continue;
            }
            int exact = -1;
            int nearest = -1;
            int nearestDist = -1;
            for (int i = 0; i < m_building.size(); ++i) {
                const HarperLint& lint = m_building.at(i);
                if (lint.span.start == action.start && lint.span.end == action.end) {
                    exact = i;
                    break;
                }
                if (!harperSpansOverlap(lint.span.start, lint.span.end, action.start, action.end)) {
                    continue;
                }
                const int dist = qAbs(lint.span.start - action.start) + qAbs(lint.span.end - action.end);
                if (nearest < 0 || dist < nearestDist) {
                    nearest = i;
                    nearestDist = dist;
                }
            }
            const int at = exact >= 0 ? exact : nearest;
            if (at >= 0) {
                m_building[at].suggestions.push_back(action.title);
            }
        }
    }
    ++m_actionIndex;
    requestNextAction();
}

void HarperClient::requestNextAction()
{
    while (m_actionIndex < m_building.size()
           && m_building.at(m_actionIndex).span.end <= m_building.at(m_actionIndex).span.start) {
        ++m_actionIndex;
    }
    if (m_actionIndex >= m_building.size()) {
        finishRound();
        return;
    }
    const QJsonObject diagnostic = m_actionIndex < m_keptDiagnostics.size()
                                       ? m_keptDiagnostics.at(m_actionIndex).toObject()
                                       : QJsonObject{};
    QJsonObject range = diagnostic.value(QStringLiteral("range")).toObject();
    if (range.isEmpty()) {
        ++m_actionIndex;
        requestNextAction();
        return;
    }
    // generate_code_actions keeps only the first character of the requested range.
    QJsonObject start = range.value(QStringLiteral("start")).toObject();
    QJsonObject end = start;
    end.insert(QStringLiteral("character"), start.value(QStringLiteral("character")).toInt() + 1);
    range.insert(QStringLiteral("end"), end);
    QJsonArray contextDiags;
    contextDiags.append(diagnostic);
    QJsonObject context;
    context.insert(QStringLiteral("diagnostics"), contextDiags);
    QJsonObject textDocument;
    textDocument.insert(QStringLiteral("uri"), m_uri);
    QJsonObject params;
    params.insert(QStringLiteral("textDocument"), textDocument);
    params.insert(QStringLiteral("range"), range);
    params.insert(QStringLiteral("context"), context);
    const int id = m_nextId++;
    m_actionId = id;
    m_phase = Phase::WaitActions;
    QJsonObject request;
    request.insert(QStringLiteral("jsonrpc"), QStringLiteral("2.0"));
    request.insert(QStringLiteral("id"), id);
    request.insert(QStringLiteral("method"), QStringLiteral("textDocument/codeAction"));
    request.insert(QStringLiteral("params"), params);
    send(request);
}

} // namespace gazer
