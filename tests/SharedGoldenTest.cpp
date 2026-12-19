#include "app/ComposeAutoType.h"
#include "assist/ComposeBuffer.h"
#include "assist/ElevenRequest.h"
#include "assist/GazerCoreText.h"
#include "assist/SoundboardAction.h"
#include "assist/SoundboardStore.h"

#include <QtTest>

#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QSet>

#include <cmath>

using namespace gazer;

namespace {

QString sourceRoot()
{
    return QString::fromUtf8(GAZER_SOURCE_DIR);
}

QString readUtf8(const QString& path, QString* error)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        if (error) {
            *error = QStringLiteral("cannot read ") + path;
        }
        return {};
    }
    return QString::fromUtf8(file.readAll());
}

QString normNewlines(QString text)
{
    text.replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
    text.replace(QLatin1Char('\r'), QLatin1Char('\n'));
    return text;
}

QJsonValue num(double v)
{
    if (!std::isfinite(v)) {
        return QJsonValue::Null;
    }
    const double rounded = std::round(v);
    if (std::fabs(v - rounded) < 1e-9 && std::fabs(v) < 1e12) {
        return static_cast<int>(rounded);
    }
    return v;
}

bool isNumber(const QJsonValue& v)
{
    return v.isDouble();
}

QString dump(const QJsonValue& v)
{
    if (v.isObject()) {
        return QString::fromUtf8(QJsonDocument(v.toObject()).toJson(QJsonDocument::Compact));
    }
    if (v.isArray()) {
        return QString::fromUtf8(QJsonDocument(v.toArray()).toJson(QJsonDocument::Compact));
    }
    return QString::fromUtf8(QJsonDocument(QJsonArray{v}).toJson(QJsonDocument::Compact));
}

bool sameValue(const QJsonValue& actual, const QJsonValue& expect, QString* why, const QString& path)
{
    if (isNumber(actual) && isNumber(expect)) {
        if (std::fabs(actual.toDouble() - expect.toDouble()) > 1e-6) {
            if (why) {
                *why = path + QStringLiteral(" number ") + QString::number(actual.toDouble())
                       + QStringLiteral(" != ") + QString::number(expect.toDouble());
            }
            return false;
        }
        return true;
    }
    if (actual.type() != expect.type()) {
        if (why) {
            *why = path + QStringLiteral(" type mismatch ") + dump(actual) + QStringLiteral(" != ")
                   + dump(expect);
        }
        return false;
    }
    if (actual.isArray()) {
        const QJsonArray a = actual.toArray();
        const QJsonArray e = expect.toArray();
        if (a.size() != e.size()) {
            if (why) {
                *why = path + QStringLiteral(" length ") + QString::number(a.size())
                       + QStringLiteral(" != ") + QString::number(e.size()) + QStringLiteral(" ")
                       + dump(actual);
            }
            return false;
        }
        for (int i = 0; i < a.size(); ++i) {
            if (!sameValue(a.at(i), e.at(i), why, path + QStringLiteral("[") + QString::number(i)
                                                           + QStringLiteral("]"))) {
                return false;
            }
        }
        return true;
    }
    if (actual.isObject()) {
        const QJsonObject a = actual.toObject();
        const QJsonObject e = expect.toObject();
        if (a.size() != e.size()) {
            if (why) {
                *why = path + QStringLiteral(" keys ") + dump(actual) + QStringLiteral(" != ")
                       + dump(expect);
            }
            return false;
        }
        for (auto it = e.begin(); it != e.end(); ++it) {
            if (!a.contains(it.key())) {
                if (why) {
                    *why = path + QStringLiteral(" missing ") + it.key();
                }
                return false;
            }
            if (!sameValue(a.value(it.key()), it.value(), why,
                           path + QStringLiteral(".") + it.key())) {
                return false;
            }
        }
        return true;
    }
    if (actual != expect) {
        if (why) {
            *why = path + QStringLiteral(" ") + dump(actual) + QStringLiteral(" != ") + dump(expect);
        }
        return false;
    }
    return true;
}

QJsonObject projectButton(const SoundboardButton& b)
{
    QJsonObject o;
    o.insert(QStringLiteral("id"), b.id);
    o.insert(QStringLiteral("label"), b.label);
    o.insert(QStringLiteral("symbol"), b.icon);
    o.insert(QStringLiteral("color"), b.color);
    o.insert(QStringLiteral("sourceText"),
             b.sourceText.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(b.sourceText));
    o.insert(QStringLiteral("utteranceText"),
             b.utteranceText.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(b.utteranceText));
    o.insert(QStringLiteral("effectsBaked"), b.effectsBaked);
    o.insert(QStringLiteral("col"), b.col);
    o.insert(QStringLiteral("row"), b.row);
    o.insert(QStringLiteral("colSpan"), b.colSpan);
    o.insert(QStringLiteral("rowSpan"), b.rowSpan);
    return o;
}

QJsonArray projectTopics(const QVector<SoundboardTopic>& topics)
{
    QJsonArray out;
    for (const SoundboardTopic& topic : topics) {
        QJsonObject o;
        o.insert(QStringLiteral("id"), topic.id);
        o.insert(QStringLiteral("name"), topic.name);
        o.insert(QStringLiteral("icon"), topic.icon);
        o.insert(QStringLiteral("color"), topic.color);
        o.insert(QStringLiteral("gridCols"), topic.gridCols);
        o.insert(QStringLiteral("gridRows"), topic.gridRows);
        QJsonArray buttons;
        for (const SoundboardButton& button : topic.buttons) {
            buttons.append(projectButton(button));
        }
        o.insert(QStringLiteral("buttons"), buttons);
        out.append(o);
    }
    return out;
}

QString normalizeSpeechTagMirror(QString raw)
{
    raw = raw.trimmed();
    if (raw.startsWith(QLatin1Char('[')) && raw.endsWith(QLatin1Char(']')) && raw.size() >= 2) {
        raw = raw.mid(1, raw.size() - 2).trimmed();
    }
    raw.remove(QLatin1Char('['));
    raw.remove(QLatin1Char(']'));
    return raw.simplified();
}

struct LiveSpeech {
    QString model = QStringLiteral("sapi");
    double speed = 1;
    double pitch = 1;
    double volume = 1;
};

QJsonObject liveObject(const SoundboardStore& store, const LiveSpeech& live)
{
    QJsonObject o;
    o.insert(QStringLiteral("activeTopicId"), store.activeTopicId());
    o.insert(QStringLiteral("topics"), projectTopics(store.topics()));
    o.insert(QStringLiteral("model"), live.model);
    o.insert(QStringLiteral("speed"), num(live.speed));
    o.insert(QStringLiteral("pitch"), num(live.pitch));
    o.insert(QStringLiteral("volume"), num(live.volume));
    return o;
}

struct ImportResult {
    bool ok = false;
    QString error;
    QJsonObject view;
    QJsonObject live;
    SoundboardStore store;
    LiveSpeech speech;
    explicit ImportResult(QString root)
        : store(std::move(root))
    {
    }
};

ImportResult importWorkspace(const QJsonObject& doc, const QString& rootDir)
{
    ImportResult result(rootDir);
    SoundboardStore::WorkspaceImportedSettings imported;
    QString error;
    if (!result.store.importWorkspace(doc, SoundboardStore::WorkspaceMode::Replace, &imported,
                                      &error)) {
        result.ok = false;
        result.error = error;
        QJsonObject view;
        view.insert(QStringLiteral("ok"), false);
        view.insert(QStringLiteral("error"), error);
        result.view = view;
        return result;
    }
    if (imported.hasModel) {
        result.speech.model = ElevenRequest::normalizeModelId(imported.model);
    }
    if (imported.hasSpeed) {
        result.speech.speed = qBound(0.25, imported.speed, 4.0);
    }
    if (imported.hasPitch) {
        result.speech.pitch = qBound(0.5, imported.pitch, 2.0);
    }
    if (imported.hasVolume) {
        result.speech.volume = qBound(1.0, imported.volume, 5.0);
    }
    QJsonObject settings;
    if (imported.hasModel) {
        settings.insert(QStringLiteral("model"), result.speech.model);
    }
    if (imported.hasSpeed) {
        settings.insert(QStringLiteral("speed"), num(result.speech.speed));
    }
    if (imported.hasPitch) {
        settings.insert(QStringLiteral("pitch"), num(result.speech.pitch));
    }
    if (imported.hasVolume) {
        settings.insert(QStringLiteral("volume"), num(result.speech.volume));
    }
    if (imported.hasTheme) {
        settings.insert(QStringLiteral("theme"), imported.theme);
    }
    if (imported.hasAccent) {
        settings.insert(QStringLiteral("accentColor"), imported.accentColor);
    }
    if (imported.hasFontSize) {
        settings.insert(QStringLiteral("fontSize"), imported.fontSize);
    }
    QJsonObject view;
    view.insert(QStringLiteral("ok"), true);
    view.insert(QStringLiteral("activeTopicId"), result.store.activeTopicId());
    view.insert(QStringLiteral("topics"), projectTopics(result.store.topics()));
    view.insert(QStringLiteral("settings"), settings);
    result.view = view;
    result.live = liveObject(result.store, result.speech);
    result.ok = true;
    return result;
}

QStringList defaultTagNames(QString* error)
{
    const QString header = normNewlines(readUtf8(
        QDir(sourceRoot()).filePath(QStringLiteral("src/app/AppSettings.h")), error));
    const QString sig = QStringLiteral("defaultSavedSpeechTags()");
    int at = -1;
    int search = 0;
    while (search >= 0) {
        const int found = header.indexOf(sig, search);
        if (found < 0) {
            break;
        }
        int i = found + sig.size();
        while (i < header.size() && header.at(i).isSpace()) {
            ++i;
        }
        if (i < header.size() && header.at(i) == QLatin1Char('{')) {
            at = found;
            break;
        }
        search = found + sig.size();
    }
    const int ret = at < 0 ? -1 : header.indexOf(QStringLiteral("return out;"), at);
    if (at < 0 || ret < 0) {
        if (error) {
            *error = QStringLiteral("defaultSavedSpeechTags not found");
        }
        return {};
    }
    const QString body = header.mid(at, ret - at);
    if (!body.contains(QStringLiteral("t.favorite = true"))) {
        if (error) {
            *error = QStringLiteral("defaultSavedSpeechTags does not star built-in tags");
        }
        return {};
    }
    QStringList names;
    static const QRegularExpression re(QStringLiteral("QStringLiteral\\(\"([^\"]*)\"\\)"));
    auto it = re.globalMatch(body);
    while (it.hasNext()) {
        names.push_back(it.next().captured(1));
    }
    return names;
}

QJsonObject runCase(const QJsonObject& entry, QString* error)
{
    const QString op = entry.value(QStringLiteral("op")).toString();
    const QJsonObject input = entry.value(QStringLiteral("input")).toObject();
    if (op == QLatin1String("tokenize")) {
        ComposeBuffer buf;
        buf.load(input.value(QStringLiteral("text")).toString());
        QJsonArray tokens;
        for (const ComposeBuffer::Token& token : buf.tokens()) {
            QJsonObject t;
            t.insert(QStringLiteral("text"), token.text);
            t.insert(QStringLiteral("start"), token.start);
            t.insert(QStringLiteral("end"), token.end);
            tokens.append(t);
        }
        QJsonObject out;
        out.insert(QStringLiteral("tokens"), tokens);
        return out;
    }
    if (op == QLatin1String("padInsert")) {
        const QString text = input.value(QStringLiteral("text")).toString();
        const int start = input.value(QStringLiteral("start")).toInt();
        const QString insert = input.value(QStringLiteral("insert")).toString();
        QString piece;
        if (!insert.isEmpty()) {
            ComposeBuffer buf;
            buf.load(text);
            buf.setCaret(start);
            const int before = buf.text().size();
            buf.insertPadded(insert);
            piece = buf.text().mid(start, buf.text().size() - before);
        }
        QJsonObject out;
        out.insert(QStringLiteral("text"), piece);
        return out;
    }
    if (op == QLatin1String("removeWord")) {
        const QString text = input.value(QStringLiteral("text")).toString();
        ComposeBuffer buf;
        buf.load(text);
        buf.removeVisibleWord(input.value(QStringLiteral("index")).toInt());
        QJsonObject out;
        out.insert(QStringLiteral("text"), buf.text());
        out.insert(QStringLiteral("caret"), buf.caret());
        return out;
    }
    if (op == QLatin1String("deleteWordBefore")) {
        ComposeBuffer buf;
        buf.load(input.value(QStringLiteral("text")).toString());
        buf.setCaret(input.value(QStringLiteral("caret")).toInt());
        buf.deleteWord();
        QJsonObject out;
        out.insert(QStringLiteral("text"), buf.text());
        out.insert(QStringLiteral("caret"), buf.caret());
        return out;
    }
    if (op == QLatin1String("phraseInsert") || op == QLatin1String("phraseBackspace")) {
        const QString text = input.value(QStringLiteral("text")).toString();
        const int caret = input.value(QStringLiteral("caret")).toInt();
        QStringList names;
        for (const QJsonValue& name : input.value(QStringLiteral("proper")).toArray()) {
            names.push_back(name.toString());
        }
        const auto isProper = [&](QStringView word) { return names.contains(word.toString()); };
        QString next = text;
        int nextCaret = caret;
        if (op == QLatin1String("phraseInsert")) {
            const QString chs = input.value(QStringLiteral("ch")).toString();
            if (chs.size() != 1) {
                if (error) {
                    *error = QStringLiteral("phraseInsert ch must be one character");
                }
                return {};
            }
            const AutoTypeEdit edit = planPhraseInsert(text, caret, chs.at(0), isProper);
            if (edit.apply) {
                next.replace(edit.start, edit.end - edit.start, edit.text);
                nextCaret = edit.caret;
            } else {
                next.insert(caret, chs);
                nextCaret = caret + chs.size();
            }
        } else {
            const AutoTypeEdit edit = planPhraseBackspace(
                text, caret, input.value(QStringLiteral("punctUndo")).toBool(), isProper);
            if (edit.apply) {
                next.replace(edit.start, edit.end - edit.start, edit.text);
                nextCaret = edit.caret;
            } else if (caret > 0) {
                next.remove(caret - 1, 1);
                nextCaret = caret - 1;
            }
        }
        QJsonObject out;
        out.insert(QStringLiteral("text"), next);
        out.insert(QStringLiteral("caret"), nextCaret);
        return out;
    }
    if (op == QLatin1String("normalizeModel")) {
        QJsonObject out;
        out.insert(QStringLiteral("modelId"),
                   ElevenRequest::normalizeModelId(input.value(QStringLiteral("model")).toString()));
        return out;
    }
    if (op == QLatin1String("speakPlan") || op == QLatin1String("prepareSpeak")) {
        const QString phrase = input.value(QStringLiteral("phrase")).toString();
        const QString model = input.value(QStringLiteral("model")).toString();
        const double speed = input.value(QStringLiteral("speed")).toDouble(1);
        const double pitch = input.value(QStringLiteral("pitch")).toDouble(1);
        const ElevenRequest::Prepared prepared =
            ElevenRequest::prepareSpeakRequest(phrase, model, speed, pitch);
        if (op == QLatin1String("prepareSpeak")) {
            QJsonObject out;
            out.insert(QStringLiteral("modelId"), prepared.modelId);
            out.insert(QStringLiteral("text"), prepared.text);
            out.insert(QStringLiteral("speed"), num(prepared.localSpeed));
            if (prepared.pitchApplies) {
                out.insert(QStringLiteral("pitch"), num(prepared.localPitch));
                QJsonObject body;
                body.insert(QStringLiteral("text"), prepared.text);
                body.insert(QStringLiteral("modelId"), prepared.modelId);
                out.insert(QStringLiteral("body"), body);
            } else {
                out.insert(QStringLiteral("pitch"), QJsonValue::Null);
                out.insert(QStringLiteral("body"), QJsonValue::Null);
            }
            return out;
        }
        const QString voiceId = input.value(QStringLiteral("voiceId")).toString();
        QJsonObject out;
        out.insert(QStringLiteral("modelId"), prepared.modelId);
        out.insert(QStringLiteral("voiceId"), voiceId);
        out.insert(QStringLiteral("speed"), num(prepared.localSpeed));
        if (!ElevenRequest::isElevenModel(prepared.modelId)) {
            out.insert(QStringLiteral("route"), QStringLiteral("sapi"));
            out.insert(QStringLiteral("spokenText"), prepared.text);
            out.insert(QStringLiteral("requests"), QJsonArray());
            return out;
        }
        out.insert(QStringLiteral("route"), QStringLiteral("eleven"));
        out.insert(QStringLiteral("spokenText"), QJsonValue::Null);
        QJsonArray requests;
        const QString tag = input.value(QStringLiteral("tag")).toString();
        const QList<ElevenRequest::Send> sends = ElevenRequest::taggedSends(phrase, tag);
        for (const ElevenRequest::Send& send : sends) {
            QJsonObject req;
            req.insert(QStringLiteral("text"), send.text);
            req.insert(QStringLiteral("modelId"), prepared.modelId);
            req.insert(QStringLiteral("voiceId"), voiceId);
            if (!send.previousText.isEmpty()) {
                req.insert(QStringLiteral("previousText"), send.previousText);
            }
            if (!send.nextText.isEmpty()) {
                req.insert(QStringLiteral("nextText"), send.nextText);
            }
            requests.append(req);
        }
        out.insert(QStringLiteral("requests"), requests);
        return out;
    }
    if (op == QLatin1String("defaultTagNames")) {
        QString err;
        const QStringList names = defaultTagNames(&err);
        if (!err.isEmpty() && error) {
            *error = err;
        }
        QJsonArray arr;
        for (const QString& name : names) {
            arr.append(name);
        }
        QJsonObject out;
        out.insert(QStringLiteral("names"), arr);
        return out;
    }
    if (op == QLatin1String("defaultTagFavorites")) {
        QString err;
        const QStringList names = defaultTagNames(&err);
        if (!err.isEmpty() && error) {
            *error = err;
        }
        QJsonArray arr;
        for (const QString& name : names) {
            arr.append(name);
        }
        QJsonObject out;
        out.insert(QStringLiteral("favorites"), arr);
        return out;
    }
    if (op == QLatin1String("normalizeTag")) {
        QJsonObject out;
        out.insert(QStringLiteral("name"),
                   normalizeSpeechTagMirror(input.value(QStringLiteral("raw")).toString()));
        return out;
    }
    if (op == QLatin1String("normalizeButton") || op == QLatin1String("planButton")) {
        QByteArray raw;
        if (input.size() == 1 && input.contains(QStringLiteral("raw"))) {
            raw = input.value(QStringLiteral("raw")).toString().toUtf8();
        } else {
            raw = QJsonDocument(input).toJson(QJsonDocument::Compact);
        }
        const rust::String out = op == QLatin1String("normalizeButton")
                                     ? core_ffi::normalize_button_json(core_text::viewUtf8(raw))
                                     : core_ffi::plan_button_json(core_text::viewUtf8(raw));
        const QJsonDocument doc = QJsonDocument::fromJson(QByteArray(out.data(), int(out.size())));
        if (!doc.isObject()) {
            if (error) {
                *error = QStringLiteral("button plan was not an object");
            }
            return {};
        }
        return doc.object();
    }
    if (op == QLatin1String("importReplace")) {
        ImportResult imported = importWorkspace(input, QDir::temp().filePath(QStringLiteral("gazer-golden-a")));
        if (imported.ok && entry.value(QStringLiteral("roundTrip")).toBool()) {
            SoundboardStore::WorkspaceExportSettings exp;
            exp.model = imported.speech.model;
            exp.speed = imported.speech.speed;
            exp.pitch = imported.speech.pitch;
            exp.volumeStop = qRound(imported.speech.volume);
            const QByteArray bytes = imported.store.exportWorkspace(exp, nullptr, 0, {});
            const QJsonDocument doc = QJsonDocument::fromJson(bytes);
            if (!doc.isObject()) {
                if (error) {
                    *error = QStringLiteral("export was not a JSON object");
                }
                return imported.view;
            }
            ImportResult again =
                importWorkspace(doc.object(), QDir::temp().filePath(QStringLiteral("gazer-golden-b")));
            QString why;
            if (!again.ok || !sameValue(again.live, imported.live, &why, QStringLiteral("roundTrip"))) {
                if (error) {
                    *error = QStringLiteral("round trip: ")
                             + (again.ok ? why : again.error);
                }
            }
        }
        return imported.view;
    }
    if (error) {
        *error = QStringLiteral("unknown op ") + op;
    }
    return {};
}

QJsonValue expectForDesktop(const QJsonObject& entry, QString* error)
{
    const QJsonValue expect = entry.value(QStringLiteral("expect"));
    if (!expect.isObject()) {
        return expect;
    }
    const QJsonObject obj = expect.toObject();
    if (obj.contains(QStringLiteral("desktop")) || obj.contains(QStringLiteral("web"))) {
        if (!obj.contains(QStringLiteral("desktop")) || !obj.contains(QStringLiteral("web"))) {
            if (error) {
                *error = QStringLiteral("split expect needs both web and desktop");
            }
        }
        return obj.value(QStringLiteral("desktop"));
    }
    return expect;
}

void lockSources(QStringList* failures)
{
    QString err;
    const QString settings = normNewlines(
        readUtf8(QDir(sourceRoot()).filePath(QStringLiteral("src/app/AppSettings.cpp")), &err));
    const QString header = normNewlines(
        readUtf8(QDir(sourceRoot()).filePath(QStringLiteral("src/app/AppSettings.h")), &err));
    if (!err.isEmpty()) {
        failures->push_back(err);
        return;
    }
    const auto need = [&](const QString& hay, const QString& needle) {
        if (!hay.contains(needle)) {
            failures->push_back(QStringLiteral("source missing: ") + needle);
        }
    };
    need(settings, QStringLiteral("&AppSettings::speechSpeed, 0.25, 4.0"));
    need(settings, QStringLiteral("&AppSettings::speechPitch, 0.5, 2.0"));
    need(settings, QStringLiteral("&AppSettings::speechVolume, 1.0, 5.0"));
    need(settings, QStringLiteral("speechModel = ElevenRequest::normalizeModelId(speechModel);"));
    need(settings, QStringLiteral("speechPitch = qBound(0.5, speechPitch, 2.0);"));
    need(header, QStringLiteral("QString speechModel = QStringLiteral(\"sapi\");"));
    const int at = settings.indexOf(QStringLiteral("QString AppSettings::normalizeSpeechTag"));
    const int brace = settings.indexOf(QLatin1Char('{'), at);
    int depth = 0;
    int end = -1;
    for (int i = brace; i >= 0 && i < settings.size(); ++i) {
        if (settings.at(i) == QLatin1Char('{')) {
            ++depth;
        } else if (settings.at(i) == QLatin1Char('}')) {
            --depth;
            if (depth == 0) {
                end = i;
                break;
            }
        }
    }
    const QString got = settings.mid(at, end - at + 1);
    const QString want = QStringLiteral(
        "QString AppSettings::normalizeSpeechTag(QString raw)\n"
        "{\n"
        "    raw = raw.trimmed();\n"
        "    if (raw.startsWith(QLatin1Char('[')) && raw.endsWith(QLatin1Char(']')) && raw.size() >= 2) {\n"
        "        raw = raw.mid(1, raw.size() - 2).trimmed();\n"
        "    }\n"
        "    raw.remove(QLatin1Char('['));\n"
        "    raw.remove(QLatin1Char(']'));\n"
        "    return raw.simplified();\n"
        "}");
    if (got != want) {
        failures->push_back(QStringLiteral("normalizeSpeechTag changed; update the desktop mirror\n")
                            + got);
    }
}

} // namespace

class SharedGoldenTest final : public QObject {
    Q_OBJECT

private slots:
    void fixtures();
};

void SharedGoldenTest::fixtures()
{
    QStringList failures;
    lockSources(&failures);
    const QStringList files = {QStringLiteral("text-rules.json"),
                               QStringLiteral("eleven-request.json"),
                               QStringLiteral("workspace-aac.json"),
                               QStringLiteral("button-actions.json")};
    for (const QString& file : files) {
        QString err;
        const QString text = readUtf8(
            QDir(sourceRoot()).filePath(QStringLiteral("shared-tests/") + file), &err);
        if (!err.isEmpty()) {
            failures.push_back(err);
            continue;
        }
        const QJsonDocument doc = QJsonDocument::fromJson(text.toUtf8());
        const QJsonArray cases = doc.object().value(QStringLiteral("cases")).toArray();
        QSet<QString> seen;
        for (const QJsonValue& item : cases) {
            const QJsonObject entry = item.toObject();
            const QString id = entry.value(QStringLiteral("id")).toString();
            if (id.isEmpty() || seen.contains(id)) {
                failures.push_back(file + QStringLiteral(" duplicate or missing id ") + id);
                continue;
            }
            seen.insert(id);
            QString runError;
            const QJsonObject actual = runCase(entry, &runError);
            QString expectError;
            const QJsonValue expect = expectForDesktop(entry, &expectError);
            if (!runError.isEmpty()) {
                failures.push_back(id + QStringLiteral(": ") + runError);
            }
            if (!expectError.isEmpty()) {
                failures.push_back(id + QStringLiteral(": ") + expectError);
            }
            QString why;
            if (!sameValue(actual, expect, &why, id)) {
                failures.push_back(id + QStringLiteral(": ") + why);
            }
        }
    }
    if (!failures.isEmpty()) {
        QFAIL(qPrintable(failures.join(QStringLiteral("\n\n"))));
    }
}

QObject* createSharedGoldenTest()
{
    return new SharedGoldenTest;
}

#include "SharedGoldenTest.moc"
