#include "assist/HarperLint.h"

#include "assist/HarperCore.h"
#include "assist/HarperEngineMap.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>

#include <algorithm>

namespace gazer {

namespace {

enum class Group { None, Spelling, Grammar, Capitalization, Punctuation, Style };

// Kind and rule names live in gazer-core (`harper_lint_group`). A name that is
// not in that table is grammar: Harper's `code` is the rule name (`The`, `AnA`),
// and dropping unknowns hid those underlines.
Group lintGroup(const QString& kind)
{
    const QByteArray utf8 = kind.toUtf8();
    switch (core_ffi::harper_lint_group(core_text::viewUtf8(utf8))) {
    case core_ffi::HarperLintGroup::Spelling:
        return Group::Spelling;
    case core_ffi::HarperLintGroup::Grammar:
        return Group::Grammar;
    case core_ffi::HarperLintGroup::Capitalization:
        return Group::Capitalization;
    case core_ffi::HarperLintGroup::Punctuation:
        return Group::Punctuation;
    case core_ffi::HarperLintGroup::Style:
        return Group::Style;
    }
    return Group::Grammar;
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
    const QByteArray utf8 = phrase.toUtf8();
    const core_ffi::HarperOpenToken token =
        core_ffi::harper_open_token(core_text::viewUtf8(utf8), caret);
    if (!token.open) {
        return false;
    }
    if (start) {
        *start = token.start;
    }
    if (end) {
        *end = token.end;
    }
    return true;
}

bool harperBlocksPhraseMemory(const HarperLint& lint)
{
    const Group group = lintGroup(lint.kind);
    return group == Group::Spelling || group == Group::Grammar;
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

namespace {

QString suggestionDisplay(const HarperEdit& edit)
{
    if (edit.start == edit.end) {
        return QString::fromUtf8("Insert \u201c") + edit.text + QString::fromUtf8("\u201d");
    }
    if (edit.text.isEmpty()) {
        return QStringLiteral("Remove error");
    }
    return edit.text;
}

} // namespace

QVector<HarperEdit> harperEditsForLint(const HarperLint& lint)
{
    QVector<HarperEdit> out;
    if (!lint.edits.isEmpty()) {
        for (const HarperEdit& edit : lint.edits) {
            if (edit.label.trimmed().isEmpty()) {
                continue;
            }
            out.push_back(edit);
            if (out.size() >= 5) {
                break;
            }
        }
        return out;
    }
    for (const QString& suggestion : lint.suggestions) {
        if (suggestion.trimmed().isEmpty()) {
            continue;
        }
        const HarperEdit edit = harperEditForSuggestion(suggestion, lint.span.start, lint.span.end);
        if (edit.label.isEmpty()) {
            continue;
        }
        out.push_back(edit);
        if (out.size() >= 5) {
            break;
        }
    }
    return out;
}

QVector<HarperChip> harperChipsForLint(const HarperLint& lint)
{
    QVector<HarperChip> out;
    const QVector<HarperEdit> edits = harperEditsForLint(lint);
    out.reserve(edits.size());
    for (const HarperEdit& edit : edits) {
        HarperChip chip;
        chip.label = edit.label;
        chip.replacement = edit.text;
        chip.spanStart = edit.start;
        chip.spanEnd = edit.end;
        out.push_back(chip);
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
        if (lint.span.end < lint.span.start) {
            continue;
        }
        const QVector<HarperEdit> parsed = harperEditsForLint(lint);
        if (parsed.isEmpty()) {
            continue;
        }
        const HarperEdit& edit = parsed.front();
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
    const QByteArray phraseUtf8 = phrase.toUtf8();
    const QString insertedText = inserted.toString();
    const QByteArray insertedUtf8 = insertedText.toUtf8();
    const core_ffi::HarperAutoReplace hit = core_ffi::match_harper_auto_replace(
        core_text::viewUtf8(phraseUtf8), caret, core_text::viewUtf8(insertedUtf8),
        harper_core::rustReplacements(rules));
    HarperAutoReplace result;
    result.matched = hit.matched;
    result.start = hit.start;
    result.end = hit.end;
    result.text = core_text::qFromRust(hit.text);
    return result;
}

QStringList harperDictionaryLines(const QStringList& words)
{
    return harper_core::qStrings(core_ffi::harper_dictionary_lines(harper_core::rustStrings(words)));
}

HarperLint harperLintFromEngine(const QString& phrase, const core_ffi::HarperEngineLint& src)
{
    HarperLint lint;
    lint.rule = core_text::qFromRust(src.rule);
    lint.kind = core_text::qFromRust(src.kind);
    lint.message = core_text::qFromRust(src.message);
    lint.span.start = src.start;
    lint.span.end = src.end;
    if (src.start >= 0 && src.end > src.start && src.end <= phrase.size()) {
        lint.matched = phrase.mid(src.start, src.end - src.start);
    }
    lint.edits.reserve(static_cast<qsizetype>(src.suggestions.size()));
    lint.suggestions.reserve(static_cast<qsizetype>(src.suggestions.size()));
    for (const core_ffi::HarperSuggestionEdit& sug : src.suggestions) {
        HarperEdit edit;
        edit.start = sug.start;
        edit.end = sug.end;
        edit.text = core_text::qFromRust(sug.replacement);
        edit.label = core_text::qFromRust(sug.label);
        if (edit.label.isEmpty()) {
            edit.label = edit.text.isEmpty() ? QStringLiteral("Remove") : edit.text;
        }
        lint.suggestions.push_back(suggestionDisplay(edit));
        lint.edits.push_back(std::move(edit));
    }
    return lint;
}

QString canonicalHarperDialect(const QString& raw)
{
    const QByteArray utf8 = raw.toUtf8();
    return core_text::qFromRust(core_ffi::canonical_harper_dialect(core_text::viewUtf8(utf8)));
}

bool harperIsWordToken(const QString& text)
{
    const QByteArray utf8 = text.toUtf8();
    return core_ffi::harper_is_word_token(core_text::viewUtf8(utf8));
}

QStringList normalizeHarperDictionary(const QStringList& words)
{
    return harper_core::qStrings(
        core_ffi::normalize_harper_dictionary(harper_core::rustStrings(words)));
}

QVector<HarperReplacement> normalizeHarperReplacements(const QVector<HarperReplacement>& rules)
{
    return harper_core::qReplacements(
        core_ffi::normalize_harper_replacements(harper_core::rustReplacements(rules)));
}

} // namespace gazer
