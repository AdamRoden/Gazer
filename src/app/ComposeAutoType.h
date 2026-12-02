#pragma once

#include <QString>
#include <QStringView>

namespace gazer {

/// One span to write instead of a plain insert or backspace.
/// `apply` false means the caller should do the normal edit.
/// `punctUndo` means the next backspace should put the typed space back.
struct AutoTypeEdit {
    bool apply = false;
    int start = 0;
    int end = 0;
    QString text;
    int caret = 0;
    bool punctUndo = false;
};

[[nodiscard]] inline bool autoTypeSentenceEnd(QChar ch)
{
    return ch == QLatin1Char('.') || ch == QLatin1Char('?') || ch == QLatin1Char('!');
}

[[nodiscard]] inline bool autoTypeStuckPunct(QChar ch)
{
    return ch == QLatin1Char('.') || ch == QLatin1Char(',') || ch == QLatin1Char(';')
           || ch == QLatin1Char(':') || ch == QLatin1Char('?') || ch == QLatin1Char('!');
}

[[nodiscard]] inline bool autoTypeWordChar(QChar ch)
{
    return ch.isLetterOrNumber() || ch == QLatin1Char('\'') || ch == QChar(0x2019);
}

[[nodiscard]] inline bool autoTypeCloser(QChar ch)
{
    return ch.isSpace() || ch == QLatin1Char('\'') || ch == QChar(0x2019) || autoTypeStuckPunct(ch);
}

/// Caret is ready for the first letter of a sentence.
[[nodiscard]] inline bool autoTypeAtSentenceStart(const QString& text, int caret)
{
    int i = caret;
    while (i > 0 && text.at(i - 1).isSpace()) {
        --i;
    }
    if (i <= 0) {
        return true;
    }
    return autoTypeSentenceEnd(text.at(i - 1));
}

/// Index of the letter run that ends at `end`.
[[nodiscard]] inline int autoTypeLetterStart(const QString& text, int end)
{
    int i = end;
    while (i > 0 && text.at(i - 1).isLetter()) {
        --i;
    }
    return i;
}

[[nodiscard]] inline bool autoTypeAllLower(QStringView word)
{
    if (word.isEmpty()) {
        return false;
    }
    for (QChar ch : word) {
        if (!ch.isLetter() || !ch.isLower()) {
            return false;
        }
    }
    return true;
}

/// First letter upper, every later letter lower. This is the shape we write.
[[nodiscard]] inline bool autoTypeTitleCase(QStringView word)
{
    if (word.isEmpty() || !word.at(0).isUpper()) {
        return false;
    }
    for (int i = 1; i < word.size(); ++i) {
        if (!word.at(i).isLower()) {
            return false;
        }
    }
    return true;
}

[[nodiscard]] inline QString autoTypeCapitalize(QStringView word)
{
    QString out = word.toString();
    if (!out.isEmpty()) {
        out[0] = out.at(0).toUpper();
    }
    return out;
}

/// Lowercase `i`, a lexicon name, or the first word of a sentence.
template <class IsProper>
[[nodiscard]] inline bool wantsCapital(const QString& text, int tokenStart, QStringView word, IsProper isProper)
{
    if (!autoTypeAllLower(word)) {
        return false;
    }
    if (word == QLatin1String("i") || autoTypeAtSentenceStart(text, tokenStart)) {
        return true;
    }
    return word.size() >= 3 && isProper(word);
}

template <class IsProper>
[[nodiscard]] inline AutoTypeEdit planPhraseInsert(const QString& text, int caret, QChar ch, IsProper isProper)
{
    AutoTypeEdit out;
    out.caret = caret;
    if (caret < 0 || caret > text.size()) {
        return out;
    }
    auto hit = [&](int start, const QString& with, bool punctUndo) {
        out.apply = true;
        out.start = start;
        out.end = caret;
        out.text = with;
        out.caret = start + with.size();
        out.punctUndo = punctUndo;
    };
    const int wordAt = autoTypeLetterStart(text, caret);
    const QStringView word = QStringView(text).mid(wordAt, caret - wordAt);
    if (autoTypeStuckPunct(ch) && caret >= 2 && text.at(caret - 1).isSpace()
        && autoTypeWordChar(text.at(caret - 2))) {
        const int nameAt = autoTypeLetterStart(text, caret - 1);
        const QStringView name = QStringView(text).mid(nameAt, caret - 1 - nameAt);
        const QString mark = QString(ch) + QLatin1Char(' ');
        if (wantsCapital(text, nameAt, name, isProper)) {
            hit(nameAt, autoTypeCapitalize(name) + mark, true);
        } else {
            hit(caret - 1, mark, true);
        }
        return out;
    }
    if (ch == QLatin1Char(' ') && word.compare(QLatin1String("im"), Qt::CaseInsensitive) == 0) {
        hit(wordAt, QStringLiteral("I'm "), false);
        return out;
    }
    if ((ch == QLatin1Char(' ') || ch == QLatin1Char('\'')) && wantsCapital(text, wordAt, word, isProper)) {
        hit(wordAt, autoTypeCapitalize(word) + ch, false);
    }
    return out;
}

[[nodiscard]] inline AutoTypeEdit planPhraseInsert(const QString& text, int caret, QChar ch)
{
    return planPhraseInsert(text, caret, ch, [](QStringView) { return false; });
}

/// Plan a backspace. A hit drops the closer and the capital we added.
template <class IsProper>
[[nodiscard]] inline AutoTypeEdit planPhraseBackspace(const QString& text, int caret, bool punctUndo,
                                                      IsProper isProper)
{
    AutoTypeEdit out;
    out.caret = caret;
    if (caret <= 0 || caret > text.size()) {
        return out;
    }
    if (punctUndo && caret >= 2 && text.at(caret - 1).isSpace() && autoTypeStuckPunct(text.at(caret - 2))
        && (caret < 3 || autoTypeWordChar(text.at(caret - 3)))) {
        out.apply = true;
        out.start = caret - 2;
        out.end = caret;
        out.text = QStringLiteral(" ");
        out.caret = caret - 1;
        out.punctUndo = false;
        return out;
    }
    if (!autoTypeCloser(text.at(caret - 1))) {
        return out;
    }
    const int tokenEnd = caret - 1;
    const int start = autoTypeLetterStart(text, tokenEnd);
    const QStringView word = QStringView(text).mid(start, tokenEnd - start);
    if (!autoTypeTitleCase(word)) {
        return out;
    }
    const QString lower = word.toString().toLower();
    if (!wantsCapital(text, start, lower, isProper)) {
        return out;
    }
    out.apply = true;
    out.start = start;
    out.end = caret;
    out.text = lower;
    out.caret = start + lower.size();
    return out;
}

[[nodiscard]] inline AutoTypeEdit planPhraseBackspace(const QString& text, int caret, bool punctUndo)
{
    return planPhraseBackspace(text, caret, punctUndo, [](QStringView) { return false; });
}

} // namespace gazer
