#include "assist/ElevenRequest.h"

#include <QRegularExpression>
#include <QUrl>
#include <QUrlQuery>
#include <algorithm>
#include <cmath>

namespace gazer {
namespace ElevenRequest {
namespace {

const QRegularExpression& tagRe()
{
    static const QRegularExpression re(QStringLiteral(R"(\[[^\]]*\])"));
    return re;
}

double clampOrDefault(double v, double lo, double hi, double fallback)
{
    if (!std::isfinite(v)) {
        v = fallback;
    }
    return std::clamp(v, lo, hi);
}

bool isRetiredEleven(const QString& s)
{
    return s == QLatin1String("eleven_v3") || s == QLatin1String("eleven_flash_v2_5")
           || s == QLatin1String("eleven_flash_v2") || s == QLatin1String("eleven_multilingual_v2")
           || s == QLatin1String("eleven_turbo_v2") || s == QLatin1String("eleven_turbo_v2_5");
}

} // namespace

QString normalizeModelId(QStringView id)
{
    const QString s = id.toString();
    if (s == kModelSapi || s == kModelV4 || s == kModelTurbo) {
        return s;
    }
    if (isRetiredEleven(s)) {
        return kModelTurbo.toString();
    }
    return kModelSapi.toString();
}

bool isElevenModel(QStringView id)
{
    const QString model = normalizeModelId(id);
    return model == kModelV4 || model == kModelTurbo;
}

bool phraseHasInlineTags(QStringView text)
{
    return tagRe().matchView(text).hasMatch();
}

QString stripInlineTags(QStringView text)
{
    QString s(text);
    s.replace(tagRe(), QStringLiteral(" "));
    return s.simplified();
}

bool hasNonTagSpeechContent(QStringView text)
{
    return !stripInlineTags(text).isEmpty();
}

QString normalizeStandingTag(QStringView raw)
{
    QString t = raw.toString().trimmed();
    if (t.size() >= 2 && t.startsWith(QLatin1Char('[')) && t.endsWith(QLatin1Char(']'))) {
        t = t.mid(1, t.size() - 2).trimmed();
    }
    t.remove(QLatin1Char('['));
    t.remove(QLatin1Char(']'));
    return t.simplified();
}

QString applyStandingTag(QStringView phrase, QStringView tag)
{
    const QString clean = normalizeStandingTag(tag);
    const QString text = phrase.toString();
    if (clean.isEmpty()) {
        return text;
    }
    const QString wrapped = QLatin1Char('[') + clean + QLatin1Char(']');
    int lead = 0;
    while (lead < text.size() && text.at(lead).isSpace()) {
        ++lead;
    }
    const QStringView head = QStringView(text).mid(lead);
    if (head.size() >= wrapped.size()
        && head.left(wrapped.size()).compare(QStringView(wrapped), Qt::CaseInsensitive) == 0) {
        return text;
    }
    return wrapped + QLatin1Char(' ') + text;
}

namespace {

bool isDigitChar(QChar ch)
{
    return ch >= QLatin1Char('0') && ch <= QLatin1Char('9');
}

bool isAsciiLetter(QChar ch)
{
    return (ch >= QLatin1Char('A') && ch <= QLatin1Char('Z'))
           || (ch >= QLatin1Char('a') && ch <= QLatin1Char('z'));
}

bool isClosingMark(QChar ch)
{
    return ch == QLatin1Char('"') || ch == QLatin1Char('\'') || ch == QLatin1Char(')')
           || ch == QLatin1Char(']') || ch == QChar(0x201D) || ch == QChar(0x2019);
}

bool isSentenceEnd(const QString& text, int index)
{
    const QChar ch = text.at(index);
    if (ch != QLatin1Char('.') && ch != QLatin1Char('!') && ch != QLatin1Char('?')) {
        return false;
    }
    const QChar prev = index > 0 ? text.at(index - 1) : QChar();
    const QChar next = index + 1 < text.size() ? text.at(index + 1) : QChar();
    if (ch == QLatin1Char('.')) {
        if (isDigitChar(prev) && isDigitChar(next)) {
            return false;
        }
        if (isAsciiLetter(prev) && isAsciiLetter(next)) {
            return false;
        }
        if (prev == QLatin1Char('.') || next == QLatin1Char('.')) {
            return false;
        }
    }
    return true;
}

QStringList splitSentences(const QString& src)
{
    QStringList parts;
    QString buf;
    int depth = 0;
    const auto push = [&]() {
        const QString piece = buf.trimmed();
        buf.clear();
        if (!piece.isEmpty()) {
            parts.push_back(piece);
        }
    };
    for (int i = 0; i < src.size(); ++i) {
        const QChar ch = src.at(i);
        if (ch == QLatin1Char('[')) {
            ++depth;
        }
        if (depth > 0) {
            buf += ch;
            if (ch == QLatin1Char(']')) {
                --depth;
            }
            continue;
        }
        buf += ch;
        if (!isSentenceEnd(src, i)) {
            continue;
        }
        const QString marks = QStringLiteral("!?");
        while (i + 1 < src.size() && marks.contains(src.at(i + 1))) {
            ++i;
            buf += src.at(i);
        }
        while (i + 1 < src.size() && isClosingMark(src.at(i + 1))) {
            ++i;
            buf += src.at(i);
        }
        push();
    }
    push();
    return parts;
}

QString gluePieces(const QString& left, const QString& right)
{
    if (!left.isEmpty() && !right.isEmpty()) {
        return (left + QLatin1Char(' ') + right).trimmed();
    }
    return (left.isEmpty() ? right : left).trimmed();
}

QStringList sentenceParts(const QString& text)
{
    const QStringList raw = splitSentences(text);
    QStringList parts;
    QString held;
    for (const QString& piece : raw) {
        const QString combined = gluePieces(held, piece);
        held.clear();
        if (!hasNonTagSpeechContent(combined)) {
            held = combined;
            continue;
        }
        parts.push_back(combined);
    }
    if (!held.isEmpty()) {
        if (!parts.isEmpty()) {
            parts.last() = gluePieces(parts.last(), held);
        } else {
            parts.push_back(held);
        }
    }
    return parts;
}

QList<Send> withContinuity(const QStringList& texts)
{
    QList<Send> out;
    out.reserve(texts.size());
    for (int i = 0; i < texts.size(); ++i) {
        Send send;
        send.text = texts.at(i);
        if (i > 0) {
            send.previousText = texts.mid(0, i).join(QLatin1Char(' '));
        }
        if (i + 1 < texts.size()) {
            send.nextText = texts.mid(i + 1).join(QLatin1Char(' '));
        }
        out.push_back(send);
    }
    return out;
}

} // namespace

QList<Send> taggedSends(QStringView phrase, QStringView tag)
{
    const QString text = phrase.toString();
    const QString clean = normalizeStandingTag(tag);
    const QStringList parts = sentenceParts(text);
    if (parts.size() <= 1) {
        return withContinuity({applyStandingTag(text, clean)});
    }
    QStringList sends;
    for (const QString& part : parts) {
        const QString body = part.trimmed();
        if (!hasNonTagSpeechContent(body)) {
            continue;
        }
        sends.push_back(applyStandingTag(body, clean));
    }
    if (sends.isEmpty()) {
        return withContinuity({applyStandingTag(text, clean)});
    }
    return withContinuity(sends);
}

QString keyHandoffUrl(QStringView challenge, QStringView state)
{
    QUrl url(QStringLiteral("https://elevenlabs.io/app/oauth/authorize"));
    QUrlQuery query;
    query.addQueryItem(QStringLiteral("response_type"), QStringLiteral("code"));
    query.addQueryItem(QStringLiteral("client_id"),
                       QStringLiteral("c9c18126-5718-406a-8a12-21b69e5a888d"));
    query.addQueryItem(QStringLiteral("redirect_uri"),
                       QStringLiteral("http://localhost:8484/callback"));
    query.addQueryItem(QStringLiteral("scope"),
                       QStringLiteral("text_to_speech voices_read user_read"));
    query.addQueryItem(QStringLiteral("state"), state.toString());
    query.addQueryItem(QStringLiteral("code_challenge"), challenge.toString());
    query.addQueryItem(QStringLiteral("code_challenge_method"), QStringLiteral("S256"));
    query.addQueryItem(QStringLiteral("key_handoff"), QStringLiteral("clipboard"));
    url.setQuery(query);
    return url.toString(QUrl::FullyEncoded);
}

QString keyQuickstartUrl()
{
    return QStringLiteral("https://elevenlabs.io/app/api/api-keys?quickstart=true");
}

Prepared prepareSpeakRequest(QStringView phrase, QStringView selectedModel, double speed,
                                 double pitch)
{
    const QString phraseStr(phrase);
    const QString modelId = normalizeModelId(selectedModel);
    Prepared out;
    out.modelId = modelId;
    const bool eleven = isElevenModel(modelId);
    out.text = eleven ? phraseStr : stripInlineTags(phraseStr);
    out.localSpeed = clampOrDefault(speed, kDesiredSpeedMin, kDesiredSpeedMax, 1.0);
    double pitchValue = pitch;
    if (!std::isfinite(pitchValue) || pitchValue == 0.0) {
        pitchValue = 1.0;
    }
    out.localPitch = std::clamp(pitchValue, 0.5, 2.0);
    out.pitchApplies = eleven;
    return out;
}

} // namespace ElevenRequest
} // namespace gazer
