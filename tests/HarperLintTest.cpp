#include "assist/HarperClient.h"
#include "assist/HarperCore.h"
#include "assist/HarperEngineMap.h"
#include "assist/HarperLint.h"

#include <QSignalSpy>
#include <QtTest>

using namespace gazer;

namespace {

QByteArray sampleJson()
{
    return QByteArray(
        R"([{"file":"<stdin>","lint_count":3,"lints":[
            {"rule":"SpellCheck","kind":"Spelling","span":{"char_start":0,"char_end":3},
             "message":"Did you mean?","priority":63,
             "suggestions":["the","tea","ten","tech","tell","them"],"matched_text":"teh"},
            {"rule":"Capitalize","kind":"Capitalization","span":{"char_start":4,"char_end":7},
             "message":"Capitalize","suggestions":["Cat"],"matched_text":"cat"},
            {"rule":"Style","kind":"Style","span":{"char_start":8,"char_end":12},
             "message":"Wordy","suggestions":["go"],"matched_text":"head"}
        ]}])");
}

} // namespace

class HarperLintTest final : public QObject {
    Q_OBJECT

private slots:
    void parsesSuggestionsAndSpans();
    void openTokenHidesTheWordBeingTyped();
    void completedWordStays();
    void groupsDropStyleByDefault();
    void ruleNamesFollowTheSwitches();
    void ruleNamesAreExact();
    void dictionaryDropsSpellingOnly();
    void chipsCapAtFive();
    void fixAllAppliesFromTheEnd();
    void fixAllNeedsTwoProblems();
    void displaySuggestionIsTheReplacement();
    void autoReplaceLongestClosedToken();
    void autoReplaceDoesNotChain();
    void dictionaryLinesSplitAndDedupe();
    void engineKeepsRemovalAndInsertion();
    void embeddedEngineDialectIgnoredAndCaret();
    void clientLintsSpellingDialectAndIgnoredWords();
    void clientDropsCancelledAndStaleReplies();
};

void HarperLintTest::parsesSuggestionsAndSpans()
{
    QString err;
    const QVector<HarperLint> lints = parseHarperLints(sampleJson(), &err);
    QVERIFY(err.isEmpty());
    QCOMPARE(lints.size(), 3);
    QCOMPARE(lints[0].span.start, 0);
    QCOMPARE(lints[0].span.end, 3);
    QCOMPARE(lints[0].suggestions.size(), 6);
    QCOMPARE(lints[0].matched, QStringLiteral("teh"));
    QCOMPARE(lints[2].kind, QStringLiteral("Style"));
}

void HarperLintTest::openTokenHidesTheWordBeingTyped()
{
    int start = -1;
    int end = -1;
    QVERIFY(harperOpenToken(QStringLiteral("teh"), 3, &start, &end));
    QCOMPARE(start, 0);
    QCOMPARE(end, 3);
    const QVector<HarperLint> raw = {parseHarperLints(sampleJson()).front()};
    const QVector<HarperLint> hidden = visibleHarperLints(raw, QStringLiteral("teh"), 3, {}, {});
    QCOMPARE(hidden.size(), 0);
}

void HarperLintTest::completedWordStays()
{
    int start = 0;
    int end = 0;
    QVERIFY(!harperOpenToken(QStringLiteral("teh "), 4, &start, &end));
    QVERIFY(!harperOpenToken(QStringLiteral("teh."), 4, &start, &end));
    QVERIFY(harperOpenToken(QStringLiteral("teh cat"), 7, &start, &end));
    QCOMPARE(start, 4);
    QCOMPARE(end, 7);
    HarperLint lint;
    lint.kind = QStringLiteral("Spelling");
    lint.span = {0, 3};
    lint.matched = QStringLiteral("teh");
    lint.suggestions = {QStringLiteral("the")};
    const QVector<HarperLint> kept =
        visibleHarperLints({lint}, QStringLiteral("teh cat"), 7, {}, {});
    QCOMPARE(kept.size(), 1);
}

void HarperLintTest::groupsDropStyleByDefault()
{
    HarperLintFilter filter;
    const QString phrase = QStringLiteral("teh cat head.");
    const QVector<HarperLint> lints =
        visibleHarperLints(parseHarperLints(sampleJson()), phrase, phrase.size(), filter, {});
    QCOMPARE(lints.size(), 2);
    QCOMPARE(lints[0].kind, QStringLiteral("Spelling"));
    QCOMPARE(lints[1].kind, QStringLiteral("Capitalization"));
    filter.style = true;
    QCOMPARE(visibleHarperLints(parseHarperLints(sampleJson()), phrase, phrase.size(), filter, {}).size(),
             3);
}

void HarperLintTest::ruleNamesFollowTheSwitches()
{
    auto lint = [](const char* kind, int start, int end) {
        HarperLint row;
        row.kind = QString::fromLatin1(kind);
        row.span = {start, end};
        row.matched = QStringLiteral("x");
        row.suggestions = {QStringLiteral("y")};
        return row;
    };
    const QString phrase = QStringLiteral("teh a an i.");
    const QVector<HarperLint> raw = {
        lint("SpellCheck", 0, 3),
        lint("The", 0, 3),
        lint("AnA", 4, 5),
        lint("CapitalizePersonalPronouns", 9, 10),
        lint("RepeatedWords", 0, 3),
        lint("UnclosedQuotes", 0, 1),
    };
    const QVector<HarperLint> shown = visibleHarperLints(raw, phrase, phrase.size(), {}, {});
    QStringList kinds;
    for (const HarperLint& row : shown) {
        kinds.push_back(row.kind);
    }
    QCOMPARE(kinds, QStringList({QStringLiteral("SpellCheck"), QStringLiteral("The"), QStringLiteral("AnA"),
                                 QStringLiteral("CapitalizePersonalPronouns"),
                                 QStringLiteral("UnclosedQuotes")}));
    HarperLintFilter off;
    off.spelling = false;
    off.grammar = false;
    off.capitalization = false;
    off.punctuation = false;
    QCOMPARE(visibleHarperLints(raw, phrase, phrase.size(), off, {}).size(), 0);
    HarperLintFilter style;
    style.style = true;
    QCOMPARE(visibleHarperLints(raw, phrase, phrase.size(), style, {}).size(), shown.size() + 1);
}

void HarperLintTest::ruleNamesAreExact()
{
    auto lint = [](const char* kind, int start, int end) {
        HarperLint row;
        row.kind = QString::fromLatin1(kind);
        row.span = {start, end};
        row.matched = QStringLiteral("x");
        row.suggestions = {QStringLiteral("y")};
        return row;
    };
    const QString phrase = QStringLiteral("teh a an i.");
    const QVector<HarperLint> raw = {
        lint("CapitalCity", 0, 3),
        lint("MyStyle", 4, 5),
        lint("OxfordComma", 6, 7),
        lint("UseGenitive", 9, 10),
    };
    HarperLintFilter capsOnly;
    capsOnly.spelling = false;
    capsOnly.grammar = false;
    capsOnly.punctuation = false;
    capsOnly.style = false;
    QCOMPARE(visibleHarperLints(raw, phrase, phrase.size(), capsOnly, {}).size(), 0);
    HarperLintFilter styleOnly = capsOnly;
    styleOnly.style = true;
    QCOMPARE(visibleHarperLints(raw, phrase, phrase.size(), styleOnly, {}).size(), 0);
    HarperLintFilter grammarOnly = capsOnly;
    grammarOnly.grammar = true;
    QCOMPARE(visibleHarperLints(raw, phrase, phrase.size(), grammarOnly, {}).size(), 4);
}

void HarperLintTest::dictionaryDropsSpellingOnly()
{
    HarperLint spelling;
    spelling.kind = QStringLiteral("Spelling");
    spelling.span = {0, 5};
    spelling.matched = QStringLiteral("Gazer");
    spelling.suggestions = {QStringLiteral("gazer")};
    HarperLint grammar;
    grammar.kind = QStringLiteral("Grammar");
    grammar.span = {6, 11};
    grammar.matched = QStringLiteral("Gazer");
    grammar.suggestions = {QStringLiteral("gazers")};
    const QString phrase = QStringLiteral("Gazer Gazer.");
    const QVector<HarperLint> kept =
        visibleHarperLints({spelling, grammar}, phrase, phrase.size(), {}, {QStringLiteral("gazer")});
    QCOMPARE(kept.size(), 1);
    QCOMPARE(kept[0].kind, QStringLiteral("Grammar"));
}

void HarperLintTest::chipsCapAtFive()
{
    const HarperLint lint = parseHarperLints(sampleJson()).front();
    const QVector<HarperChip> chips = harperChipsForLint(lint);
    QCOMPARE(chips.size(), 5);
    QCOMPARE(chips[0].label, QStringLiteral("the"));
    QCOMPARE(chips[4].label, QStringLiteral("tell"));
}

void HarperLintTest::fixAllAppliesFromTheEnd()
{
    const QString phrase = QStringLiteral("helo world");
    HarperLint first;
    first.kind = QStringLiteral("Spelling");
    first.span = {0, 4};
    first.suggestions = {QStringLiteral("hello")};
    first.matched = QStringLiteral("helo");
    HarperLint second;
    second.kind = QStringLiteral("Spelling");
    second.span = {5, 10};
    second.suggestions = {QStringLiteral("word")};
    second.matched = QStringLiteral("world");
    const HarperFixAll fix = harperFixAll(phrase, {first, second});
    QVERIFY(fix.available);
    QCOMPARE(fix.phrase, QStringLiteral("hello word"));
}

void HarperLintTest::fixAllNeedsTwoProblems()
{
    HarperLint one;
    one.span = {0, 3};
    one.suggestions = {QStringLiteral("the")};
    const HarperFixAll fix = harperFixAll(QStringLiteral("teh cat"), {one});
    QVERIFY(fix.available);
    QCOMPARE(fix.phrase, QStringLiteral("the cat"));
}

void HarperLintTest::displaySuggestionIsTheReplacement()
{
    const HarperEdit replace =
        harperEditForSuggestion(QString::fromUtf8("Replace with: \u201cthe\u201d"), 0, 3);
    QCOMPARE(replace.label, QStringLiteral("the"));
    QCOMPARE(replace.text, QStringLiteral("the"));
    QCOMPARE(replace.start, 0);
    QCOMPARE(replace.end, 3);
    const HarperEdit insert = harperEditForSuggestion(QString::fromUtf8("Insert \u201c,\u201d"), 3, 3);
    QCOMPARE(insert.text, QStringLiteral(","));
    QCOMPARE(insert.start, 3);
    QCOMPARE(insert.end, 3);
    const HarperEdit remove = harperEditForSuggestion(QStringLiteral("Remove error"), 0, 3);
    QCOMPARE(remove.label, QStringLiteral("Remove"));
    QVERIFY(remove.text.isEmpty());
    HarperLint lint;
    lint.kind = QStringLiteral("Spelling");
    lint.span = {0, 3};
    lint.matched = QStringLiteral("teh");
    lint.suggestions = {QString::fromUtf8("Replace with: \u201cthe\u201d"),
                        QString::fromUtf8("Replace with: \u201ctea\u201d")};
    const QVector<HarperChip> chips = harperChipsForLint(lint);
    QCOMPARE(chips.first().label, QStringLiteral("the"));
    QCOMPARE(chips.first().replacement, QStringLiteral("the"));
    const HarperFixAll fix = harperFixAll(QStringLiteral("teh"), {lint});
    QCOMPARE(fix.phrase, QStringLiteral("the"));
}

void HarperLintTest::autoReplaceLongestClosedToken()
{
    const QVector<HarperReplacement> rules = {{QStringLiteral("bt"), QStringLiteral("but")},
                                              {QStringLiteral("btw"), QStringLiteral("by the way")}};
    const HarperAutoReplace hit =
        matchHarperAutoReplace(QStringLiteral("see btw"), 7, QStringLiteral(" "), rules);
    QVERIFY(hit.matched);
    QCOMPARE(hit.start, 4);
    QCOMPARE(hit.end, 7);
    QCOMPARE(hit.text, QStringLiteral("by the way "));
    const HarperAutoReplace inside =
        matchHarperAutoReplace(QStringLiteral("see btws"), 8, QStringLiteral(" "), rules);
    QVERIFY(!inside.matched);
    const HarperAutoReplace pasted =
        matchHarperAutoReplace(QStringLiteral("btw"), 3, QStringLiteral("ab"), rules);
    QVERIFY(!pasted.matched);
    const HarperAutoReplace dot =
        matchHarperAutoReplace(QStringLiteral("btw"), 3, QStringLiteral("."), rules);
    QVERIFY(dot.matched);
    QCOMPARE(dot.text, QStringLiteral("by the way."));
}

void HarperLintTest::autoReplaceDoesNotChain()
{
    const QVector<HarperReplacement> rules = {{QStringLiteral("a"), QStringLiteral("b")},
                                              {QStringLiteral("b"), QStringLiteral("c")}};
    const HarperAutoReplace hit = matchHarperAutoReplace(QStringLiteral("a"), 1, QStringLiteral(" "), rules);
    QVERIFY(hit.matched);
    QCOMPARE(hit.text, QStringLiteral("b "));
}

void HarperLintTest::dictionaryLinesSplitAndDedupe()
{
    const QStringList lines = harperDictionaryLines(
        {QStringLiteral("Yes please"), QStringLiteral("yes"), QStringLiteral("don't"), QStringLiteral("  ")});
    QCOMPARE(lines, QStringList({QStringLiteral("yes"), QStringLiteral("please"), QStringLiteral("don't")}));
}

bool lintMatches(const QVector<HarperLint>& lints, const QString& word)
{
    for (const HarperLint& lint : lints) {
        if (lint.matched == word) {
            return true;
        }
    }
    return false;
}

core_ffi::HarperLintConfig engineConfig(const QString& dialect, const QStringList& words)
{
    core_ffi::HarperLintConfig config;
    config.dialect = harper_core::rustString(dialect);
    config.spelling = true;
    config.grammar = true;
    config.capitalization = true;
    config.punctuation = true;
    config.style = true;
    config.ignored_words = harper_core::rustStrings(words);
    return config;
}

void HarperLintTest::engineKeepsRemovalAndInsertion()
{
    core_ffi::HarperEngineLint src;
    src.rule = harper_core::rustString(QStringLiteral("Punctuation"));
    src.kind = harper_core::rustString(QStringLiteral("Punctuation"));
    src.group = core_ffi::HarperLintGroup::Punctuation;
    src.message = harper_core::rustString(QStringLiteral("fix"));
    src.start = 0;
    src.end = 3;
    core_ffi::HarperSuggestionEdit remove;
    remove.label = harper_core::rustString(QStringLiteral("Remove"));
    remove.replacement = harper_core::rustString(QString());
    remove.start = 0;
    remove.end = 3;
    core_ffi::HarperSuggestionEdit insert;
    insert.label = harper_core::rustString(QStringLiteral("Insert ,"));
    insert.replacement = harper_core::rustString(QStringLiteral(","));
    insert.start = 3;
    insert.end = 3;
    src.suggestions.push_back(std::move(remove));
    src.suggestions.push_back(std::move(insert));

    const HarperLint lint = harperLintFromEngine(QStringLiteral("teh"), src);
    QCOMPARE(lint.matched, QStringLiteral("teh"));
    QCOMPARE(lint.edits.size(), 2);
    QVERIFY(lint.edits.at(0).text.isEmpty());
    QCOMPARE(lint.edits.at(0).start, 0);
    QCOMPARE(lint.edits.at(0).end, 3);
    QCOMPARE(lint.edits.at(1).text, QStringLiteral(","));
    QCOMPARE(lint.edits.at(1).start, 3);
    QCOMPARE(lint.edits.at(1).end, 3);
    const QVector<HarperChip> chips = harperChipsForLint(lint);
    QCOMPARE(chips.size(), 2);
    QVERIFY(chips.at(0).replacement.isEmpty());
    QCOMPARE(chips.at(0).spanEnd, 3);
    QCOMPARE(chips.at(1).replacement, QStringLiteral(","));
    QCOMPARE(chips.at(1).spanStart, 3);
    const HarperFixAll fix = harperFixAll(QStringLiteral("teh"), {lint});
    QVERIFY(fix.available);
    QCOMPARE(fix.phrase, QString());
}

void HarperLintTest::embeddedEngineDialectIgnoredAndCaret()
{
    rust::Box<core_ffi::HarperEngine> engine = core_ffi::new_harper_engine();
    const QString colour = QStringLiteral("Do you like the colour?");
    const QByteArray colourUtf8 = colour.toUtf8();
    const rust::Vec<core_ffi::HarperEngineLint> american =
        engine->lint(core_text::viewUtf8(colourUtf8), -1, engineConfig(QStringLiteral("American"), {}));
    bool colourHit = false;
    for (const core_ffi::HarperEngineLint& lint : american) {
        const HarperLint mapped = harperLintFromEngine(colour, lint);
        if (mapped.matched != QLatin1String("colour")) {
            continue;
        }
        colourHit = true;
        const QVector<HarperChip> chips = harperChipsForLint(mapped);
        QVERIFY(!chips.isEmpty());
        QCOMPARE(chips.first().replacement, QStringLiteral("color"));
        QCOMPARE(chips.first().spanStart, mapped.span.start);
        QCOMPARE(chips.first().spanEnd, mapped.span.end);
    }
    QVERIFY(colourHit);
    const rust::Vec<core_ffi::HarperEngineLint> british =
        engine->lint(core_text::viewUtf8(colourUtf8), -1, engineConfig(QStringLiteral("British"), {}));
    for (const core_ffi::HarperEngineLint& lint : british) {
        QVERIFY(harperLintFromEngine(colour, lint).matched != QLatin1String("colour"));
    }

    const QString bare = QStringLiteral("zzqxj");
    const QByteArray bareUtf8 = bare.toUtf8();
    const rust::Vec<core_ffi::HarperEngineLint> open =
        engine->lint(core_text::viewUtf8(bareUtf8), int(bare.size()),
                     engineConfig(QStringLiteral("American"), {}));
    bool openHit = false;
    for (const core_ffi::HarperEngineLint& lint : open) {
        if (harperLintFromEngine(bare, lint).matched == bare) {
            openHit = true;
        }
    }
    QVERIFY(!openHit);
    const rust::Vec<core_ffi::HarperEngineLint> all =
        engine->lint(core_text::viewUtf8(bareUtf8), -1, engineConfig(QStringLiteral("American"), {}));
    bool kept = false;
    for (const core_ffi::HarperEngineLint& lint : all) {
        if (harperLintFromEngine(bare, lint).matched == bare) {
            kept = true;
        }
    }
    QVERIFY(kept);

    const QString word = QStringLiteral("zzqxj.");
    const QByteArray wordUtf8 = word.toUtf8();
    const rust::Vec<core_ffi::HarperEngineLint> ignored = engine->lint(
        core_text::viewUtf8(wordUtf8), -1, engineConfig(QStringLiteral("American"), {QStringLiteral("ZZQXJ")}));
    for (const core_ffi::HarperEngineLint& lint : ignored) {
        QVERIFY(harperLintFromEngine(word, lint).matched != QLatin1String("zzqxj"));
    }
}

void HarperLintTest::clientLintsSpellingDialectAndIgnoredWords()
{
    HarperClient client;
    QSignalSpy spy(&client, &HarperClient::ready);
    auto ask = [&](const QString& phrase, const QString& dialect, const QStringList& words) {
        const int before = spy.count();
        HarperRequest req;
        req.phrase = phrase;
        req.dialect = dialect;
        req.words = words;
        client.request(req);
        return spy.wait(60000) && spy.count() == before + 1 && client.resultPhrase() == phrase;
    };

    QVERIFY(ask(QStringLiteral("teh."), QStringLiteral("American"), {}));
    QVERIFY(lintMatches(client.resultLints(), QStringLiteral("teh")));
    bool suggested = false;
    for (const HarperLint& lint : client.resultLints()) {
        if (lint.matched != QLatin1String("teh")) {
            continue;
        }
        for (const HarperChip& chip : harperChipsForLint(lint)) {
            if (chip.replacement == QLatin1String("the")) {
                suggested = true;
                QCOMPARE(chip.spanStart, lint.span.start);
                QCOMPARE(chip.spanEnd, lint.span.end);
            }
        }
    }
    QVERIFY(suggested);

    const QString colour = QStringLiteral("Do you like the colour?");
    QVERIFY(ask(colour, QStringLiteral("American"), {}));
    QVERIFY(lintMatches(client.resultLints(), QStringLiteral("colour")));
    QVERIFY(ask(colour, QStringLiteral("British"), {}));
    QVERIFY(!lintMatches(client.resultLints(), QStringLiteral("colour")));

    QVERIFY(ask(QStringLiteral("zzqxj."), QStringLiteral("American"), {QStringLiteral("zzqxj")}));
    QVERIFY(!lintMatches(client.resultLints(), QStringLiteral("zzqxj")));

    const QString bare = QStringLiteral("zzqxj");
    QVERIFY(ask(bare, QStringLiteral("American"), {}));
    QVERIFY(lintMatches(client.resultLints(), bare));
    QCOMPARE(visibleHarperLints(client.resultLints(), bare, bare.size(), {}, {}).size(), 0);
}

void HarperLintTest::clientDropsCancelledAndStaleReplies()
{
    HarperClient client;
    QSignalSpy spy(&client, &HarperClient::ready);
    HarperRequest first;
    first.phrase = QStringLiteral("teh.");
    first.dialect = QStringLiteral("American");
    client.request(first);
    client.cancel();
    QTest::qWait(700);
    QCOMPARE(spy.count(), 0);
    QCOMPARE(client.resultPhrase(), QString());

    client.request(first);
    QVERIFY(spy.wait(60000));
    QCOMPARE(spy.count(), 1);
    QCOMPARE(client.resultPhrase(), first.phrase);

    HarperRequest dropped;
    dropped.phrase = QStringLiteral("helo world.");
    dropped.dialect = QStringLiteral("American");
    client.request(dropped);
    QTest::qWait(200);
    client.request(first);
    QVERIFY(spy.wait(60000));
    QCOMPARE(spy.count(), 2);
    QCOMPARE(client.resultPhrase(), first.phrase);
}

QObject* createHarperLintTest()
{
    return new HarperLintTest;
}

#include "HarperLintTest.moc"
