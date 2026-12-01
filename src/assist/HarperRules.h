#pragma once

#include <QSet>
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
[[nodiscard]] inline QString canonicalHarperDialect(const QString& raw)
{
    const QString trimmed = raw.trimmed();
    for (const QString& name : harperDialects()) {
        if (trimmed.compare(name, Qt::CaseInsensitive) == 0) {
            return name;
        }
    }
    return QStringLiteral("American");
}

[[nodiscard]] inline bool harperIsWordChar(QChar c)
{
    return c.isLetter() || c.isDigit() || c == QLatin1Char('\'') || c == QLatin1Char('-');
}

[[nodiscard]] inline bool harperIsCloser(QChar c)
{
    return c == QLatin1Char(' ') || c == QLatin1Char('.') || c == QLatin1Char('?')
           || c == QLatin1Char('!');
}

[[nodiscard]] inline bool harperIsWordToken(const QString& text)
{
    if (text.isEmpty()) {
        return false;
    }
    for (const QChar c : text) {
        if (!harperIsWordChar(c)) {
            return false;
        }
    }
    return true;
}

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

[[nodiscard]] inline QStringList normalizeHarperDictionary(const QStringList& words)
{
    QStringList out;
    QSet<QString> seen;
    for (QString word : words) {
        word = word.trimmed().toLower();
        if (!harperIsWordToken(word) || seen.contains(word)) {
            continue;
        }
        seen.insert(word);
        out.push_back(word);
        if (out.size() >= kMaxHarperDictionary) {
            break;
        }
    }
    return out;
}

[[nodiscard]] inline QVector<HarperReplacement> normalizeHarperReplacements(
    const QVector<HarperReplacement>& rules)
{
    QVector<HarperReplacement> out;
    QSet<QString> seen;
    for (HarperReplacement rule : rules) {
        rule.from = rule.from.trimmed();
        rule.to = rule.to.trimmed();
        const QString key = rule.from.toLower();
        if (!harperIsWordToken(rule.from) || rule.to.isEmpty() || seen.contains(key)) {
            continue;
        }
        seen.insert(key);
        out.push_back(rule);
        if (out.size() >= kMaxHarperReplacements) {
            break;
        }
    }
    return out;
}

} // namespace gazer
