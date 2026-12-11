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

namespace compose_core {

using KnownWordFn = bool (*)(void* ctx, const char* utf8, qsizetype utf8Bytes);

[[nodiscard]] AutoTypeEdit planPhraseInsertCore(const QString& text, int caret, QChar ch, KnownWordFn fn, void* ctx);
[[nodiscard]] AutoTypeEdit planPhraseBackspaceCore(const QString& text, int caret, bool punctUndo, KnownWordFn fn,
                                                   void* ctx);

/// Adapts any callable to the `IsKnownWord` subclass in ComposeAutoType.cpp.
template <class IsProper>
[[nodiscard]] inline bool consultKnownWord(void* ctx, const char* utf8, qsizetype utf8Bytes)
{
    auto* isProper = static_cast<IsProper*>(ctx);
    if (utf8 == nullptr || utf8Bytes <= 0) {
        return static_cast<bool>((*isProper)(QStringView()));
    }
    const QString word = QString::fromUtf8(utf8, utf8Bytes);
    return static_cast<bool>((*isProper)(QStringView(word)));
}

} // namespace compose_core

template <class IsProper>
[[nodiscard]] inline AutoTypeEdit planPhraseInsert(const QString& text, int caret, QChar ch, IsProper isProper)
{
    return compose_core::planPhraseInsertCore(text, caret, ch, &compose_core::consultKnownWord<IsProper>, &isProper);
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
    return compose_core::planPhraseBackspaceCore(text, caret, punctUndo, &compose_core::consultKnownWord<IsProper>,
                                                 &isProper);
}

[[nodiscard]] inline AutoTypeEdit planPhraseBackspace(const QString& text, int caret, bool punctUndo)
{
    return planPhraseBackspace(text, caret, punctUndo, [](QStringView) { return false; });
}

} // namespace gazer
