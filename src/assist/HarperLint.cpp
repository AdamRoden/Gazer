#include "assist/HarperLint.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>

#include <algorithm>

namespace gazer {

namespace {

enum class Group { None, Spelling, Grammar, Capitalization, Punctuation, Style };

bool kindIs(const QString& kind, std::initializer_list<const char*> names)
{
    for (const char* name : names) {
        if (kind.compare(QLatin1String(name), Qt::CaseInsensitive) == 0) {
            return true;
        }
    }
    return false;
}

Group lintGroup(const QString& kind)
{
    const QString k = kind.trimmed();
    if (kindIs(k, {"Spelling", "Typo", "Eggcorn", "Malapropism"})) {
        return Group::Spelling;
    }
    if (kindIs(k, {"Grammar", "Agreement", "Usage", "WordChoice"})) {
        return Group::Grammar;
    }
    if (kindIs(k, {"Capitalization"})) {
        return Group::Capitalization;
    }
    if (kindIs(k, {"Punctuation", "Formatting", "BoundaryError"})) {
        return Group::Punctuation;
    }
    if (kindIs(k, {"Style", "Readability", "Redundancy", "Repetition", "Enhancement", "Regionalism",
                   "Nonstandard", "Miscellaneous"})) {
        return Group::Style;
    }
    // harper-ls labels a diagnostic with the rule name, not the lint kind.
    if (k.compare(QLatin1String("SpellCheck"), Qt::CaseInsensitive) == 0) {
        return Group::Spelling;
    }
    if (k.contains(QLatin1String("Capital"), Qt::CaseInsensitive)) {
        return Group::Capitalization;
    }
    if (k.contains(QLatin1String("Punct"), Qt::CaseInsensitive)
        || k.compare(QLatin1String("UnclosedQuotes"), Qt::CaseInsensitive) == 0
        || k.compare(QLatin1String("Spaces"), Qt::CaseInsensitive) == 0) {
        return Group::Punctuation;
    }
    if (k.contains(QLatin1String("Style"), Qt::CaseInsensitive)
        || k.compare(QLatin1String("LongSentences"), Qt::CaseInsensitive) == 0
        || k.compare(QLatin1String("RepeatedWords"), Qt::CaseInsensitive) == 0) {
        return Group::Style;
    }
    // A harper-ls rule name we do not recognize is dropped. It is not grammar.
    return Group::None;
}

bool groupEnabled(Group group, const HarperLintFilter& filter)
{
    switch (group) {
    case Group::Spelling:
        return filter.spelling;
    case Group::Grammar:
        return filter.grammar;
    case Group::Capitalization:
        return filter.capitalization;
    case Group::Punctuation:
        return filter.punctuation;
    case Group::Style:
        return filter.style;
    case Group::None:
        return false;
    }
    return false;
}

QString firstToken(const QString& raw)
{
    QString word;
    for (const QChar c : raw.trimmed()) {
        if (c.isSpace()) {
            break;
        }
        if (harperIsWordChar(c)) {
            word.append(c.toLower());
        }
    }
    return word;
}

HarperLint lintFromJson(const QJsonObject& o)
{
    HarperLint lint;
    lint.rule = o.value(QStringLiteral("rule")).toString();
    lint.kind = o.value(QStringLiteral("kind")).toString();
    lint.message = o.value(QStringLiteral("message")).toString();
    lint.matched = o.value(QStringLiteral("matched_text")).toString();
    lint.priority = o.value(QStringLiteral("priority")).toInt();
    const QJsonObject span = o.value(QStringLiteral("span")).toObject();
    lint.span.start = span.value(QStringLiteral("char_start")).toInt(-1);
    lint.span.end = span.value(QStringLiteral("char_end")).toInt(-1);
    const QJsonArray suggestions = o.value(QStringLiteral("suggestions")).toArray();
    for (const QJsonValue& v : suggestions) {
        if (!v.isString()) {
            continue;
        }
        const QString text = v.toString();
        if (!text.isEmpty()) {
            lint.suggestions.push_back(text);
        }
    }
    return lint;
}

} // namespace

QVector<HarperLint> parseHarperLints(const QByteArray& json, QString* error)
{
    QJsonParseError pe{};
    const QJsonDocument doc = QJsonDocument::fromJson(json, &pe);
    if (pe.error != QJsonParseError::NoError || !doc.isArray()) {
        if (error) {
            *error = pe.error == QJsonParseError::NoError
                         ? QStringLiteral("Harper JSON is not a list")
                         : QStringLiteral("Harper JSON parse error: %1").arg(pe.errorString());
        }
        return {};
    }
    QVector<HarperLint> out;
    for (const QJsonValue& fileValue : doc.array()) {
        if (!fileValue.isObject()) {
            continue;
        }
        const QJsonObject file = fileValue.toObject();
        const QJsonArray lints = file.value(QStringLiteral("lints")).toArray();
        for (const QJsonValue& lintValue : lints) {
            if (!lintValue.isObject()) {
                continue;
            }
            HarperLint lint = lintFromJson(lintValue.toObject());
            if (lint.span.start < 0 || lint.span.end <= lint.span.start) {
                continue;
            }
            out.push_back(std::move(lint));
        }
    }
    if (error) {
        error->clear();
    }
    return out;
}

bool harperOpenToken(const QString& phrase, int caret, int* start, int* end)
{
    const int n = phrase.size();
    caret = qBound(0, caret, n);
    int i = 0;
    while (i < n) {
        if (!harperIsWordChar(phrase.at(i))) {
            ++i;
            continue;
        }
        const int wordStart = i;
        while (i < n && harperIsWordChar(phrase.at(i))) {
            ++i;
        }
        const int wordEnd = i;
        const bool inside = caret > wordStart && caret < wordEnd;
        const bool unfinished = caret == wordEnd && (wordEnd == n || !harperIsCloser(phrase.at(wordEnd)));
        if (inside || unfinished) {
            if (start) {
                *start = wordStart;
            }
            if (end) {
                *end = wordEnd;
            }
            return true;
        }
    }
    return false;
}

QVector<HarperLint> visibleHarperLints(const QVector<HarperLint>& raw, const QString& phrase,
                                       int caret, const HarperLintFilter& filter,
                                       const QStringList& dictionary)
{
    int openStart = 0;
    int openEnd = 0;
    const bool open = harperOpenToken(phrase, caret, &openStart, &openEnd);
    QSet<QString> dict;
    for (const QString& word : dictionary) {
        const QString key = word.trimmed().toLower();
        if (!key.isEmpty()) {
            dict.insert(key);
        }
    }
    QVector<HarperLint> out;
    out.reserve(raw.size());
    for (const HarperLint& lint : raw) {
        const Group group = lintGroup(lint.kind);
        if (!groupEnabled(group, filter)) {
            continue;
        }
        if (lint.span.end <= lint.span.start) {
            continue;
        }
        if (open && harperSpansOverlap(lint.span.start, lint.span.end, openStart, openEnd)) {
            continue;
        }
        if (group == Group::Spelling) {
            const QString word = firstToken(lint.matched);
            if (!word.isEmpty() && dict.contains(word)) {
                continue;
            }
        }
        out.push_back(lint);
    }
    return out;
}

HarperEdit harperEditForSuggestion(const QString& display, int spanStart, int spanEnd)
{
    HarperEdit edit;
    edit.start = spanStart;
    edit.end = spanEnd;
    const QString text = display.trimmed();
    const QChar curlyClose(0x201D);
    auto peel = [&](const QString& prefix, QString* inner) {
        if (!text.startsWith(prefix)) {
            return false;
        }
        const QString rest = text.mid(prefix.size());
        if (rest.isEmpty()) {
            return false;
        }
        const QChar close = rest.back();
        if (close != curlyClose && close != QLatin1Char('"')) {
            return false;
        }
        *inner = rest.left(rest.size() - 1);
        return true;
    };
    QString inner;
    if (text == QLatin1String("Remove error")) {
        edit.label = QStringLiteral("Remove");
        return edit;
    }
    if (peel(QString::fromUtf8("Replace with: \u201c"), &inner)
        || peel(QStringLiteral("Replace with: \""), &inner)) {
        edit.text = inner;
        edit.label = inner.isEmpty() ? QStringLiteral("Remove") : inner;
        return edit;
    }
    if (peel(QString::fromUtf8("Insert \u201c"), &inner) || peel(QStringLiteral("Insert \""), &inner)) {
        edit.start = spanEnd;
        edit.end = spanEnd;
        edit.text = inner;
        edit.label = inner.isEmpty() ? QStringLiteral("Insert") : QStringLiteral("Insert %1").arg(inner);
        return edit;
    }
    edit.text = text;
    edit.label = text;
    return edit;
}

QVector<HarperChip> harperChipsForLint(const HarperLint& lint)
{
    QVector<HarperChip> out;
    int count = 0;
    for (const QString& suggestion : lint.suggestions) {
        if (suggestion.trimmed().isEmpty()) {
            continue;
        }
        if (count >= 5) {
            break;
        }
        const HarperEdit edit =
            harperEditForSuggestion(suggestion, lint.span.start, lint.span.end);
        if (edit.label.isEmpty()) {
            continue;
        }
        HarperChip chip;
        chip.label = edit.label;
        chip.replacement = edit.text;
        chip.spanStart = edit.start;
        chip.spanEnd = edit.end;
        out.push_back(chip);
        ++count;
    }
    return out;
}

HarperFixAll harperFixAll(const QString& phrase, const QVector<HarperLint>& lints)
{
    HarperFixAll result;
    if (lints.isEmpty()) {
        return result;
    }
    struct Edit {
        int start = 0;
        int end = 0;
        QString text;
    };
    QVector<Edit> edits;
    for (const HarperLint& lint : lints) {
        if (lint.suggestions.isEmpty() || lint.span.end < lint.span.start) {
            continue;
        }
        const HarperEdit edit = harperEditForSuggestion(lint.suggestions.front(), lint.span.start,
                                                        lint.span.end);
        if (edit.label.isEmpty()) {
            continue;
        }
        edits.push_back(Edit{edit.start, edit.end, edit.text});
    }
    if (edits.isEmpty()) {
        return result;
    }
    std::sort(edits.begin(), edits.end(), [](const Edit& a, const Edit& b) {
        return a.start > b.start;
    });
    QString out = phrase;
    int guard = out.size();
    for (const Edit& edit : edits) {
        const int start = qBound(0, edit.start, out.size());
        const int end = qBound(start, edit.end, out.size());
        if (end > guard) {
            continue;
        }
        out.replace(start, end - start, edit.text);
        guard = start;
    }
    if (out == phrase) {
        return result;
    }
    result.available = true;
    result.phrase = out;
    return result;
}

HarperAutoReplace matchHarperAutoReplace(const QString& phrase, int caret, QStringView inserted,
                                         const QVector<HarperReplacement>& rules)
{
    HarperAutoReplace result;
    if (inserted.size() != 1 || !harperIsCloser(inserted.front())) {
        return result;
    }
    if (caret < 0 || caret > phrase.size()) {
        return result;
    }
    int start = caret;
    while (start > 0 && harperIsWordChar(phrase.at(start - 1))) {
        --start;
    }
    if (start == caret) {
        return result;
    }
    const QString token = phrase.mid(start, caret - start);
    const HarperReplacement* best = nullptr;
    for (const HarperReplacement& rule : rules) {
        if (!harperIsWordToken(rule.from) || rule.to.trimmed().isEmpty()) {
            continue;
        }
        if (token.compare(rule.from, Qt::CaseInsensitive) != 0) {
            continue;
        }
        if (best == nullptr || rule.from.size() > best->from.size()) {
            best = &rule;
        }
    }
    if (best == nullptr) {
        return result;
    }
    result.matched = true;
    result.start = start;
    result.end = caret;
    result.text = best->to.trimmed();
    result.text.append(inserted.front());
    return result;
}

QStringList harperDictionaryLines(const QStringList& words)
{
    QStringList out;
    QSet<QString> seen;
    for (const QString& raw : words) {
        QString token;
        auto push = [&]() {
            if (token.isEmpty() || seen.contains(token)) {
                token.clear();
                return;
            }
            if (out.size() >= 5000) {
                token.clear();
                return;
            }
            seen.insert(token);
            out.push_back(token);
            token.clear();
        };
        for (const QChar c : raw) {
            if (harperIsWordChar(c)) {
                token.append(c.toLower());
            } else {
                push();
            }
        }
        push();
        if (out.size() >= 5000) {
            break;
        }
    }
    return out;
}

} // namespace gazer
