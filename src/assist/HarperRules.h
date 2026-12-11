#pragma once

#include <QString>
#include <QStringList>
#include <QVector>

namespace gazer {

inline constexpr int kMaxHarperDictionary = 2000;
inline constexpr int kMaxHarperReplacements = 64;

/// Short form that expands when a space or . ? ! closes it.
struct HarperReplacement {
    QString from;
    QString to;

    [[nodiscard]] bool operator==(const HarperReplacement& o) const
    {
        return from == o.from && to == o.to;
    }
};

inline const QStringList& harperDialects()
{
    static const QStringList kDialects = {QStringLiteral("American"), QStringLiteral("British"),
                                          QStringLiteral("Canadian"), QStringLiteral("Australian"),
                                          QStringLiteral("Indian")};
    return kDialects;
}

/// Known dialect name, or American when `raw` is empty or not a Harper dialect.
/// Implemented in `HarperLint.cpp` with the shared `gazer-core` rules.
[[nodiscard]] QString canonicalHarperDialect(const QString& raw);

[[nodiscard]] inline bool harperIsWordChar(QChar c)
{
    return c.isLetter() || c.isDigit() || c == QLatin1Char('\'') || c == QLatin1Char('-');
}

[[nodiscard]] inline bool harperIsCloser(QChar c)
{
    return c == QLatin1Char(' ') || c == QLatin1Char('.') || c == QLatin1Char('?')
           || c == QLatin1Char('!');
}

/// Every UTF-16 unit is a Harper word character. Empty text is not a token.
/// Implemented in `HarperLint.cpp` with the shared `gazer-core` rules.
[[nodiscard]] bool harperIsWordToken(const QString& text);

[[nodiscard]] inline bool harperHasDictionaryWord(const QStringList& words, const QString& word)
{
    for (const QString& have : words) {
        if (have.compare(word, Qt::CaseInsensitive) == 0) {
            return true;
        }
    }
    return false;
}

[[nodiscard]] inline bool harperHasShortForm(const QVector<HarperReplacement>& rules, const QString& from)
{
    for (const HarperReplacement& rule : rules) {
        if (rule.from.compare(from, Qt::CaseInsensitive) == 0) {
            return true;
        }
    }
    return false;
}

/// Lowercase, unique, in-order dictionary words. Drops anything that is not one token.
/// Implemented in `HarperLint.cpp` with the shared `gazer-core` rules.
[[nodiscard]] QStringList normalizeHarperDictionary(const QStringList& words);

/// Trimmed abbreviations. The first casing of a short form wins. `from` stays as typed.
/// Implemented in `HarperLint.cpp` with the shared `gazer-core` rules.
[[nodiscard]] QVector<HarperReplacement> normalizeHarperReplacements(
    const QVector<HarperReplacement>& rules);

} // namespace gazer
