#include "app/ComposeAutoType.h"

#include <QtTest>

using namespace gazer;

class ComposeAutoTypeTest final : public QObject {
    Q_OBJECT

private slots:
    void pullsPunctuationOntoTheWord();
    void backspaceRestoresTheSpaceThenDeletesIt();
    void capitalizesClosedI();
    void backspaceLowersALoneI();
    void capitalizesUnambiguousNames();
    void capitalizesTheFirstWord();
    void backspaceLowersAClosedName();
    void sentenceStartFollowsPeriodAndAClearedWord();
};

void ComposeAutoTypeTest::pullsPunctuationOntoTheWord()
{
    const AutoTypeEdit edited = planPhraseInsert(QStringLiteral("see hello "), 10, QLatin1Char('.'));
    QVERIFY(edited.apply);
    QCOMPARE(edited.start, 9);
    QCOMPARE(edited.text, QStringLiteral(". "));
    QCOMPARE(edited.caret, 11);
    QVERIFY(edited.punctUndo);
    const AutoTypeEdit comma = planPhraseInsert(QStringLiteral("see hello "), 10, QLatin1Char(','));
    QCOMPARE(comma.text, QStringLiteral(", "));
    QCOMPARE(comma.caret, 11);
    QVERIFY(!planPhraseInsert(QStringLiteral("see hello"), 9, QLatin1Char('.')).apply);
}

void ComposeAutoTypeTest::backspaceRestoresTheSpaceThenDeletesIt()
{
    const AutoTypeEdit first = planPhraseBackspace(QStringLiteral("hello. "), 7, true);
    QVERIFY(first.apply);
    QCOMPARE(first.start, 5);
    QCOMPARE(first.text, QStringLiteral(" "));
    QCOMPARE(first.caret, 6);
    QVERIFY(!first.punctUndo);
    QVERIFY(!planPhraseBackspace(QStringLiteral("hello "), 6, false).apply);
}

void ComposeAutoTypeTest::capitalizesClosedI()
{
    const AutoTypeEdit spaced = planPhraseInsert(QStringLiteral("see i"), 5, QLatin1Char(' '));
    QVERIFY(spaced.apply);
    QCOMPARE(spaced.text, QStringLiteral("I "));
    QCOMPARE(spaced.caret, 6);
    const AutoTypeEdit im = planPhraseInsert(QStringLiteral("see im"), 6, QLatin1Char(' '));
    QVERIFY(im.apply);
    QCOMPARE(im.text, QStringLiteral("I'm "));
    QCOMPARE(im.caret, 8);
    const AutoTypeEdit capital = planPhraseInsert(QStringLiteral("see Im"), 6, QLatin1Char(' '));
    QVERIFY(capital.apply);
    QCOMPARE(capital.text, QStringLiteral("I'm "));
    QCOMPARE(capital.caret, 8);
    const AutoTypeEdit tick = planPhraseInsert(QStringLiteral("see i"), 5, QLatin1Char('\''));
    QVERIFY(tick.apply);
    QCOMPARE(tick.text, QStringLiteral("I'"));
    const AutoTypeEdit start = planPhraseInsert(QStringLiteral("i"), 1, QLatin1Char('\''));
    QVERIFY(start.apply);
    QCOMPARE(start.text, QStringLiteral("I'"));
}

void ComposeAutoTypeTest::backspaceLowersALoneI()
{
    const AutoTypeEdit lowered = planPhraseBackspace(QStringLiteral("see I "), 6, false);
    QVERIFY(lowered.apply);
    QCOMPARE(lowered.start, 4);
    QCOMPARE(lowered.text, QStringLiteral("i"));
    QCOMPARE(lowered.caret, 5);
    QVERIFY(!planPhraseBackspace(QStringLiteral("see I'm"), 7, false).apply);
}

void ComposeAutoTypeTest::capitalizesUnambiguousNames()
{
    const auto name = [](QStringView word) {
        return word == QLatin1String("london") || word == QLatin1String("june");
    };
    const AutoTypeEdit spaced = planPhraseInsert(QStringLiteral("to london"), 9, QLatin1Char(' '), name);
    QVERIFY(spaced.apply);
    QCOMPARE(spaced.start, 3);
    QCOMPARE(spaced.text, QStringLiteral("London "));
    QCOMPARE(spaced.caret, 10);
    QVERIFY(!spaced.punctUndo);
    const AutoTypeEdit tick = planPhraseInsert(QStringLiteral("to london"), 9, QLatin1Char('\''), name);
    QVERIFY(tick.apply);
    QCOMPARE(tick.text, QStringLiteral("London'"));
    const AutoTypeEdit pulled = planPhraseInsert(QStringLiteral("to london "), 10, QLatin1Char('.'), name);
    QVERIFY(pulled.apply);
    QCOMPARE(pulled.start, 3);
    QCOMPARE(pulled.text, QStringLiteral("London. "));
    QCOMPARE(pulled.caret, 11);
    QVERIFY(pulled.punctUndo);
    QVERIFY(!planPhraseInsert(QStringLiteral("to may"), 6, QLatin1Char(' '), name).apply);
    QVERIFY(!planPhraseInsert(QStringLiteral("to mark"), 7, QLatin1Char(' '), name).apply);
    QVERIFY(!planPhraseInsert(QStringLiteral("to him"), 6, QLatin1Char(' '), name).apply);
    QVERIFY(!planPhraseInsert(QStringLiteral("to london"), 9, QLatin1Char(' ')).apply);
}

void ComposeAutoTypeTest::capitalizesTheFirstWord()
{
    const AutoTypeEdit first = planPhraseInsert(QStringLiteral("hello"), 5, QLatin1Char(' '));
    QVERIFY(first.apply);
    QCOMPARE(first.start, 0);
    QCOMPARE(first.text, QStringLiteral("Hello "));
    QCOMPARE(first.caret, 6);
    const AutoTypeEdit next = planPhraseInsert(QStringLiteral("Hello. there"), 12, QLatin1Char(' '));
    QVERIFY(next.apply);
    QCOMPARE(next.start, 7);
    QCOMPARE(next.text, QStringLiteral("There "));
    const AutoTypeEdit pulled = planPhraseInsert(QStringLiteral("hello "), 6, QLatin1Char('.'));
    QVERIFY(pulled.apply);
    QCOMPARE(pulled.start, 0);
    QCOMPARE(pulled.text, QStringLiteral("Hello. "));
    QVERIFY(!planPhraseInsert(QStringLiteral("see hello"), 9, QLatin1Char(' ')).apply);
    const AutoTypeEdit lowered = planPhraseBackspace(QStringLiteral("Hello "), 6, false);
    QVERIFY(lowered.apply);
    QCOMPARE(lowered.start, 0);
    QCOMPARE(lowered.text, QStringLiteral("hello"));
    QCOMPARE(lowered.caret, 5);
}

void ComposeAutoTypeTest::backspaceLowersAClosedName()
{
    const auto name = [](QStringView word) {
        return word == QLatin1String("london") || word == QLatin1String("june");
    };
    const AutoTypeEdit lowered = planPhraseBackspace(QStringLiteral("to London "), 10, false, name);
    QVERIFY(lowered.apply);
    QCOMPARE(lowered.start, 3);
    QCOMPARE(lowered.text, QStringLiteral("london"));
    QCOMPARE(lowered.caret, 9);
    QVERIFY(!planPhraseBackspace(QStringLiteral("to May "), 7, false, name).apply);
    const AutoTypeEdit afterComma = planPhraseBackspace(QStringLiteral("hello,London "), 13, false, name);
    QVERIFY(afterComma.apply);
    QCOMPARE(afterComma.text, QStringLiteral("london"));
    const AutoTypeEdit sentence = planPhraseBackspace(QStringLiteral("London "), 7, false, name);
    QVERIFY(sentence.apply);
    QCOMPARE(sentence.text, QStringLiteral("london"));
    const AutoTypeEdit afterPeriod = planPhraseBackspace(QStringLiteral("Hello. London "), 14, false, name);
    QVERIFY(afterPeriod.apply);
    QCOMPARE(afterPeriod.start, 7);
    QCOMPARE(afterPeriod.text, QStringLiteral("london"));
    QVERIFY(!planPhraseBackspace(QStringLiteral("to London "), 10, false).apply);
    const AutoTypeEdit mark = planPhraseBackspace(QStringLiteral("to London. "), 11, true, name);
    QVERIFY(mark.apply);
    QCOMPARE(mark.text, QStringLiteral(" "));
    QVERIFY(!mark.punctUndo);
}

void ComposeAutoTypeTest::sentenceStartFollowsPeriodAndAClearedWord()
{
    QVERIFY(autoTypeAtSentenceStart(QStringLiteral("Hello."), 6));
    QVERIFY(autoTypeAtSentenceStart(QStringLiteral("Hello. "), 7));
    QVERIFY(autoTypeAtSentenceStart(QString(), 0));
    QVERIFY(!autoTypeAtSentenceStart(QStringLiteral("Hello"), 5));
    QVERIFY(!autoTypeAtSentenceStart(QStringLiteral("Hello. W"), 8));
}

QObject* createComposeAutoTypeTest()
{
    return new ComposeAutoTypeTest;
}

#include "ComposeAutoTypeTest.moc"
