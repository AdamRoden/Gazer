#include "assist/ActionLoopService.h"
#include "layout/PageTypes.h"

#include <QtTest>

using namespace gazer;

class ActionLoopServiceTest final : public QObject {
    Q_OBJECT

private slots:
    void startStop();
    void waitsForDispatchDone();
    void dispatchesWholeList();
    void cancelDoesNotAdvance();
};

void ActionLoopServiceTest::startStop()
{
    ActionLoopService loops;
    int fires = 0;
    loops.setDispatchFn([&](const QVector<PageAction>&, const QString& page, const QString& target) {
        ++fires;
        loops.notifyPassFinished(page, target);
    });
    PageAction a;
    a.type = PageActionType::Command;
    a.command = QStringLiteral("mouseLeftClick");
    QVERIFY(loops.start(QStringLiteral("p"), QStringLiteral("c"), {a}, {}));
    QVERIFY(loops.isActive(QStringLiteral("p"), QStringLiteral("c")));
    QTRY_VERIFY(fires >= 1);
    loops.stopAll();
    QVERIFY(!loops.anyActive());
}

void ActionLoopServiceTest::waitsForDispatchDone()
{
    ActionLoopService loops;
    int fires = 0;
    QString pendingPage;
    QString pendingTarget;
    loops.setDispatchFn([&](const QVector<PageAction>&, const QString& page, const QString& target) {
        ++fires;
        pendingPage = page;
        pendingTarget = target;
    });
    PageAction a;
    a.type = PageActionType::Command;
    a.command = QStringLiteral("mouseLeftClick");
    QVERIFY(loops.start(QStringLiteral("p"), QStringLiteral("c"), {a}, {}));
    QTRY_COMPARE(fires, 1);
    QTest::qWait(80);
    QCOMPARE(fires, 1);
    loops.notifyPassFinished(pendingPage, pendingTarget);
    QTRY_COMPARE(fires, 2);
    loops.stopAll();
}

void ActionLoopServiceTest::dispatchesWholeList()
{
    ActionLoopService loops;
    int fires = 0;
    int lastSize = 0;
    loops.setDispatchFn([&](const QVector<PageAction>& acts, const QString& page,
                            const QString& target) {
        ++fires;
        lastSize = acts.size();
        loops.notifyPassFinished(page, target);
    });
    PageAction a;
    a.type = PageActionType::Command;
    a.command = QStringLiteral("a");
    PageAction b = a;
    b.command = QStringLiteral("b");
    QVERIFY(loops.start(QStringLiteral("p"), QStringLiteral("c"), {a, b}, {}));
    QTRY_VERIFY(fires >= 1);
    QCOMPARE(lastSize, 2);
    loops.stopAll();
}

void ActionLoopServiceTest::cancelDoesNotAdvance()
{
    ActionLoopService loops;
    int fires = 0;
    loops.setDispatchFn([&](const QVector<PageAction>&, const QString&, const QString&) {
        ++fires;
    });
    PageAction a;
    a.type = PageActionType::Command;
    a.command = QStringLiteral("mouseLeftClick");
    QVERIFY(loops.start(QStringLiteral("p"), QStringLiteral("c"), {a}, {}));
    QTRY_COMPARE(fires, 1);
    loops.stop(QStringLiteral("p"), QStringLiteral("c"));
    loops.notifyPassFinished(QStringLiteral("p"), QStringLiteral("c"));
    QTest::qWait(80);
    QCOMPARE(fires, 1);
    QVERIFY(!loops.anyActive());
}

QObject* createActionLoopServiceTest()
{
    return new ActionLoopServiceTest;
}

#include "ActionLoopServiceTest.moc"
