#include "app/ActionSequence.h"

#include <QtTest>

using namespace gazer;

class ActionSequenceTest final : public QObject {
    Q_OBJECT

private slots:
    void waitKind();
    void popBatchesShowLayers();
    void gazeMovedThenDisarmContinues();
    void gazeDisarmWithoutMoveAborts();
    void speakFinishedContinues();
    void cancelClearsQueue();
    void sameTargetMatch();
    void tracksHeldButtons();
};

void ActionSequenceTest::waitKind()
{
    PageAction move;
    move.type = PageActionType::Move;
    move.moveMode = PageMoveMode::Gaze;
    QCOMPARE(actionWaitKind(move), ActionWait::GazeMove);

    PageAction nudge;
    nudge.type = PageActionType::Move;
    nudge.moveMode = PageMoveMode::Direction;
    QCOMPARE(actionWaitKind(nudge), ActionWait::None);

    PageAction clickAt;
    clickAt.type = PageActionType::MoveAndClick;
    QCOMPARE(actionWaitKind(clickAt), ActionWait::GazeMove);

    PageAction speak;
    speak.type = PageActionType::Speak;
    QCOMPARE(actionWaitKind(speak), ActionWait::Speak);

    PageAction click;
    click.type = PageActionType::Click;
    QCOMPARE(actionWaitKind(click), ActionWait::None);

    PageAction dragGaze;
    dragGaze.type = PageActionType::LeftDrag;
    dragGaze.moveMode = PageMoveMode::Gaze;
    QCOMPARE(actionWaitKind(dragGaze), ActionWait::None);

    PageAction dragPoint;
    dragPoint.type = PageActionType::LeftDrag;
    dragPoint.moveMode = PageMoveMode::Absolute;
    QCOMPARE(actionWaitKind(dragPoint), ActionWait::None);
}

void ActionSequenceTest::popBatchesShowLayers()
{
    ActionSequence seq;
    PageAction a;
    a.type = PageActionType::ShowLayers;
    PageAction b = a;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({a, b, click}, QStringLiteral("p"), QStringLiteral("c"));
    QVector<PageAction> step;
    QVERIFY(seq.popStep(step));
    QCOMPARE(step.size(), 2);
    QCOMPARE(step[0].type, PageActionType::ShowLayers);
    QVERIFY(seq.popStep(step));
    QCOMPARE(step.size(), 1);
    QCOMPARE(step[0].type, PageActionType::Click);
    QVERIFY(!seq.popStep(step));
}

void ActionSequenceTest::gazeMovedThenDisarmContinues()
{
    ActionSequence seq;
    PageAction move;
    move.type = PageActionType::Move;
    move.moveMode = PageMoveMode::Gaze;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({move, click}, QStringLiteral("p"), QStringLiteral("c"));
    QVector<PageAction> step;
    QVERIFY(seq.popStep(step));
    QVERIFY(seq.startWait(move));
    QVERIFY(!seq.popStep(step));
    seq.noteGazeMoved();
    QVERIFY(seq.noteGazeDisarmed());
    QVERIFY(!seq.aborted());
    QVERIFY(seq.popStep(step));
    QCOMPARE(step[0].type, PageActionType::Click);
    QVERIFY(!seq.popStep(step));
    seq.complete();
    QVERIFY(seq.idle());
}

void ActionSequenceTest::gazeDisarmWithoutMoveAborts()
{
    ActionSequence seq;
    PageAction move;
    move.type = PageActionType::Move;
    move.moveMode = PageMoveMode::Gaze;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({move, click}, QStringLiteral("p"), QStringLiteral("c"));
    QVector<PageAction> step;
    QVERIFY(seq.popStep(step));
    QVERIFY(seq.startWait(move));
    QVERIFY(!seq.noteGazeDisarmed());
    QVERIFY(seq.aborted());
    QVERIFY(!seq.popStep(step));
    QVERIFY(seq.idle());
}

void ActionSequenceTest::speakFinishedContinues()
{
    ActionSequence seq;
    PageAction speak;
    speak.type = PageActionType::Speak;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({speak, click}, QStringLiteral("p"), QStringLiteral("c"));
    QVector<PageAction> step;
    QVERIFY(seq.popStep(step));
    QVERIFY(seq.startWait(speak));
    QVERIFY(seq.noteSpeakFinished());
    QVERIFY(seq.popStep(step));
    QCOMPARE(step[0].type, PageActionType::Click);
}

void ActionSequenceTest::cancelClearsQueue()
{
    ActionSequence seq;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({click}, QStringLiteral("p"), QStringLiteral("c"));
    seq.noteButtonDown(QStringLiteral("left"));
    seq.cancel();
    QVERIFY(seq.idle());
    QVERIFY(seq.heldButtons().isEmpty());
    QVERIFY(!seq.matchesTarget(QStringLiteral("p"), QStringLiteral("c")));
}

void ActionSequenceTest::sameTargetMatch()
{
    ActionSequence seq;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({click}, QStringLiteral("p"), QStringLiteral("c"));
    QVERIFY(seq.matchesTarget(QStringLiteral("p"), QStringLiteral("c")));
    QVERIFY(!seq.matchesTarget(QStringLiteral("p"), QStringLiteral("other")));
    QVERIFY(!seq.matchesTarget(QStringLiteral("p"), QString()));
}

void ActionSequenceTest::tracksHeldButtons()
{
    ActionSequence seq;
    PageAction click;
    click.type = PageActionType::Click;
    seq.begin({click}, QStringLiteral("p"), QStringLiteral("c"));
    seq.noteButtonDown(QStringLiteral("left"));
    seq.noteButtonDown(QStringLiteral("left"));
    QCOMPARE(seq.heldButtons().size(), 1);
    seq.noteButtonUp(QStringLiteral("left"));
    QVERIFY(seq.heldButtons().isEmpty());
}

QObject* createActionSequenceTest()
{
    return new ActionSequenceTest;
}

#include "ActionSequenceTest.moc"
