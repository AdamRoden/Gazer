#pragma once

#include "assist/HarperRules.h"

#include <QString>
#include <QStringList>
#include <QStringView>
#include <QVector>

namespace gazer {

/// One problem from `harper-cli lint --format json`.
/// `span` is a Unicode scalar range. For everyday English that matches a QString index.
struct HarperSpan {
    int start = 0;
    int end = 0;

    [[nodiscard]] bool operator==(const HarperSpan& o) const
    {
        return start == o.start && end == o.end;
    }
};

struct HarperEdit {
    int start = 0;
    int end = 0;
    QString text;
    QString label;
};

struct HarperLint {
    QString rule;
    QString kind;
    HarperSpan span;
    QString message;
    QString matched;
    /// Display strings. JSON and older callers still use these.
    QStringList suggestions;
    /// Structured edits from the in-process engine. Empty means derive them from `suggestions`.
    QVector<HarperEdit> edits;
    int priority = 0;
};

struct HarperLintFilter {
    bool spelling = true;
    bool grammar = true;
    bool capitalization = true;
    bool punctuation = true;
    bool style = false;
};

struct HarperAutoReplace {
    bool matched = false;
    int start = 0;
    int end = 0;
    QString text;
};

struct HarperFixAll {
    bool available = false;
    QString phrase;
};

struct HarperChip {
    QString label;
    QString replacement;
    int spanStart = 0;
    int spanEnd = 0;
};

[[nodiscard]] inline bool harperSpansOverlap(int a0, int a1, int b0, int b1)
{
    return a0 < b1 && b0 < a1;
}

/// Parse harper-cli `--format json` stdout. Exit status is ignored by the caller.
[[nodiscard]] QVector<HarperLint> parseHarperLints(const QByteArray& json, QString* error = nullptr);

/// The unfinished token at `caret`, if the caret is inside it or at its end with no closer after it.
[[nodiscard]] bool harperOpenToken(const QString& phrase, int caret, int* start, int* end);

/// Spelling or grammar. Capitalization, punctuation, and style do not count.
[[nodiscard]] bool harperBlocksPhraseMemory(const HarperLint& lint);

/// Drop the open token, disabled groups, and spelling hits already in `dictionary`.
[[nodiscard]] QVector<HarperLint> visibleHarperLints(const QVector<HarperLint>& raw,
                                                    const QString& phrase, int caret,
                                                    const HarperLintFilter& filter,
                                                    const QStringList& dictionary);

/// Turn Harper's display string (`Replace with: “the”`, `Insert “,”`, `Remove error`)
/// into the edit that string describes. A plain string replaces the span as-is.
[[nodiscard]] HarperEdit harperEditForSuggestion(const QString& display, int spanStart, int spanEnd);

/// Structured edits when the engine supplied them, otherwise the display strings.
/// At most five. Empty labels are dropped. An empty replacement is a removal.
[[nodiscard]] QVector<HarperEdit> harperEditsForLint(const HarperLint& lint);

/// Up to five replacements for one lint.
[[nodiscard]] QVector<HarperChip> harperChipsForLint(const HarperLint& lint);

/// First suggestion of each lint, applied from the end. Empty when nothing changes.
[[nodiscard]] HarperFixAll harperFixAll(const QString& phrase, const QVector<HarperLint>& lints);

/// Expand one abbreviation when `inserted` is a single closer. The closer is not in `phrase` yet.
[[nodiscard]] HarperAutoReplace matchHarperAutoReplace(const QString& phrase, int caret,
                                                       QStringView inserted,
                                                       const QVector<HarperReplacement>& rules);

/// One dictionary token per line: lowercase, unique, split on whitespace.
[[nodiscard]] QStringList harperDictionaryLines(const QStringList& words);

} // namespace gazer
