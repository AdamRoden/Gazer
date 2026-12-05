#include "layout/PageLoader.h"
#include "layout/PageWriter.h"

#include <QStringList>
#include <QtTest>

using namespace gazer;

class PageLoaderActionTest final : public QObject {
    Q_OBJECT

private slots:
    void actionExtrasRoundTrip();
    void actionEmptyEdgeRoundTrip();
    void parseClickDownAsEdge();
    void parseSendDurationWithoutEdge();
    void rejectNonIntegerClickCount();
    void cellSendAttribute();
    void cellShiftSendAttribute();
    void rejectTwoActionAttributes();
    void parseSpecificActionElements();
    void parseMoveVariants();
    void parseLeftDragFrom();
    void parseLeftDragTo();
    void parseOpenPageBreadcrumb();
    void parseHostPage();
    void rejectInvalidShowLayers();
    void parseCloseSpecialsAndGoBack();
    void genericActionAttribute();
    void rapidDwellClassification();
    void parseRunAction();
    void parseDwellPhases();
    void rejectDwellPhaseMixedActions();
    void rejectEmptyPhase();
};

void PageLoaderActionTest::actionExtrasRoundTrip()
{
    PageDocument doc;
    doc.id = QStringLiteral("t");
    PageGrid g;
    g.id = QStringLiteral("g");
    PageCell c;
    c.id = QStringLiteral("c");
    c.styleId = QStringLiteral("chip");
    PageAction send;
    send.type = PageActionType::Send;
    send.sendKey = QStringLiteral("a");
    send.sendEdge = QStringLiteral("Down");
    send.sendDurationMs = 40;
    PageAction mv;
    mv.type = PageActionType::Move;
    mv.moveMode = PageMoveMode::Gaze;
    mv.zoomMode = PageZoomMode::Level;
    mv.zoomLevel = 2;
    PageAction mac;
    mac.type = PageActionType::MoveAndClick;
    mac.button = QStringLiteral("right");
    mac.zoomMode = PageZoomMode::Level;
    mac.zoomLevel = 1;
    PageAction cmd;
    cmd.type = PageActionType::Command;
    cmd.command = QStringLiteral("quitApp");
    cmd.args = QStringLiteral("now");
    c.actions = {send, mv, mac, cmd};
    g.cells.push_back(c);
    doc.grids.push_back(g);
    doc.styles.insert(QStringLiteral("chip"), PageChrome{});

    QString err;
    PageDocument out;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), out, &err), qPrintable(err));
    const PageGrid* grid = out.findGrid(QStringLiteral("g"));
    QVERIFY(grid);
    QCOMPARE(grid->cells.size(), 1);
    QCOMPARE(grid->cells[0].styleId, QStringLiteral("chip"));
    QCOMPARE(grid->cells[0].actions.size(), 4);
    QCOMPARE(grid->cells[0].actions[0].sendDurationMs, 40);
    QCOMPARE(grid->cells[0].actions[0].sendEdge, QStringLiteral("Down"));
    QCOMPARE(grid->cells[0].actions[1].moveMode, PageMoveMode::Gaze);
    QCOMPARE(grid->cells[0].actions[1].zoomMode, PageZoomMode::Level);
    QCOMPARE(grid->cells[0].actions[1].zoomLevel, 2);
    QCOMPARE(grid->cells[0].actions[2].zoomMode, PageZoomMode::Level);
    QCOMPARE(grid->cells[0].actions[2].zoomLevel, 1);
    QCOMPARE(grid->cells[0].actions[3].command, QStringLiteral("quitApp"));
    QCOMPARE(grid->cells[0].actions[3].args, QStringLiteral("now"));
}

namespace {

bool loadOneAction(const QByteArray& actionXml, PageAction& out, QString* err)
{
    if (err) {
        err->clear();
    }
    const QByteArray xml = QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\">") + actionXml
                           + QByteArray("</Cell></Grid></Page>");
    PageDocument doc;
    if (!PageLoader::loadFromXml(xml, doc, err)) {
        return false;
    }
    if (doc.grids.isEmpty() || doc.grids[0].cells.isEmpty()
        || doc.grids[0].cells[0].actions.isEmpty()) {
        if (err) {
            *err = QStringLiteral("no action");
        }
        return false;
    }
    out = doc.grids[0].cells[0].actions[0];
    return true;
}

} // namespace

void PageLoaderActionTest::actionEmptyEdgeRoundTrip()
{
    PageDocument doc;
    doc.id = QStringLiteral("t");
    PageGrid g;
    g.id = QStringLiteral("g");
    PageCell c;
    c.id = QStringLiteral("c");
    PageAction send;
    send.type = PageActionType::Send;
    send.sendKey = QStringLiteral("Enter");
    send.sendDurationMs = 40;
    PageAction click;
    click.type = PageActionType::Click;
    click.button = QStringLiteral("left");
    click.clickKind = PageClickKind::Double;
    PageAction mac;
    mac.type = PageActionType::MoveAndClick;
    mac.button = QStringLiteral("right");
    mac.zoomMode = PageZoomMode::Level;
    mac.zoomLevel = 2;
    c.actions = {send, click, mac};
    g.cells.push_back(c);
    doc.grids.push_back(g);

    QString err;
    PageDocument out;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), out, &err), qPrintable(err));
    QCOMPARE(out.grids[0].cells[0].actions.size(), 3);
    QCOMPARE(out.grids[0].cells[0].actions[0].sendKey, QStringLiteral("Enter"));
    QCOMPARE(out.grids[0].cells[0].actions[0].sendEdge, QString());
    QCOMPARE(out.grids[0].cells[0].actions[0].sendDurationMs, 40);
    QCOMPARE(out.grids[0].cells[0].actions[1].clickKind, PageClickKind::Double);
    QCOMPARE(out.grids[0].cells[0].actions[1].button.toLower(), QStringLiteral("left"));
    QCOMPARE(out.grids[0].cells[0].actions[2].zoomMode, PageZoomMode::Level);
    QCOMPARE(out.grids[0].cells[0].actions[2].zoomLevel, 2);
}

void PageLoaderActionTest::parseClickDownAsEdge()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<Action id=\"Click\" value=\"left, Down\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::Click);
    QCOMPARE(a.button, QStringLiteral("left"));
    QCOMPARE(a.clickKind, PageClickKind::Down);
}

void PageLoaderActionTest::parseSendDurationWithoutEdge()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<Action id=\"Send\" value=\"Enter, 40\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.sendKey, QStringLiteral("Enter"));
    QCOMPARE(a.sendEdge, QString());
    QCOMPARE(a.sendDurationMs, 40);
}

void PageLoaderActionTest::rejectNonIntegerClickCount()
{
    PageAction a;
    QString err;
    QVERIFY(!loadOneAction(QByteArray("<Action id=\"Click\" value=\"left, foo\"/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("integer")));
}

void PageLoaderActionTest::cellSendAttribute()
{
    PageDocument doc;
    QString err;
    const QByteArray xml =
        QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" row=\"0\" col=\"9\" "
                   "colSpan=\"10\" label=\"1\" send=\"1\"/></Grid></Page>");
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids[0].cells[0].label, QStringLiteral("1"));
    QCOMPARE(doc.grids[0].cells[0].actions.size(), 1);
    QCOMPARE(doc.grids[0].cells[0].actions[0].type, PageActionType::Send);
    QCOMPARE(doc.grids[0].cells[0].actions[0].sendKey, QStringLiteral("1"));

    PageDocument comma;
    const QByteArray commaXml =
        QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" label=\",\" send=\",\"/>"
                   "</Grid></Page>");
    QVERIFY2(PageLoader::loadFromXml(commaXml, comma, &err), qPrintable(err));
    QCOMPARE(comma.grids[0].cells[0].actions[0].sendKey, QStringLiteral(","));
    PageAction a;
    QVERIFY2(loadOneAction(QByteArray("<Send value=\",\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.sendKey, QStringLiteral(","));
    QVERIFY2(loadOneAction(QByteArray("<Send value=\", Down\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.sendKey, QStringLiteral(","));
    QCOMPARE(a.sendEdge.toLower(), QStringLiteral("down"));

    const QByteArray written = PageWriter::toBytes(doc);
    QVERIFY(QString::fromUtf8(written).contains(QStringLiteral("send=\"1\"")));

    PageDocument mac;
    const QByteArray macXml =
        QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" MoveAndClick=\"left\"/>"
                   "</Grid></Page>");
    QVERIFY2(PageLoader::loadFromXml(macXml, mac, &err), qPrintable(err));
    QCOMPARE(mac.grids[0].cells[0].actions.size(), 1);
    QCOMPARE(mac.grids[0].cells[0].actions[0].type, PageActionType::MoveAndClick);
    QCOMPARE(mac.grids[0].cells[0].actions[0].button, QStringLiteral("left"));
    QCOMPARE(mac.grids[0].cells[0].actions[0].zoomMode, PageZoomMode::Settings);
}

void PageLoaderActionTest::cellShiftSendAttribute()
{
    PageDocument doc;
    QString err;
    const QByteArray xml =
        QByteArray("<Page id=\"p\"><Grid id=\"g\"><Button textStyle=\"key\" "
                   "send=\",\" shiftSend=\"?\"/></Grid></Page>");
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids[0].cells[0].label, QString());
    QCOMPARE(doc.grids[0].cells[0].icon, QString());
    QCOMPARE(doc.grids[0].cells[0].actions.size(), 1);
    QCOMPARE(doc.grids[0].cells[0].actions[0].type, PageActionType::Send);
    QCOMPARE(doc.grids[0].cells[0].actions[0].sendKey, QStringLiteral(","));
    QCOMPARE(doc.grids[0].cells[0].actions[0].shiftSendKey, QStringLiteral("?"));

    const QByteArray written = PageWriter::toBytes(doc);
    const QString text = QString::fromUtf8(written);
    QVERIFY(text.contains(QStringLiteral("send=\",\"")));
    QVERIFY(text.contains(QStringLiteral("shiftSend=\"?\"")));
    QVERIFY(!text.contains(QStringLiteral("label=")));

    PageAction a;
    QVERIFY2(loadOneAction(QByteArray("<Send value=\"-\" shiftSend=\"_\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.sendKey, QStringLiteral("-"));
    QCOMPARE(a.shiftSendKey, QStringLiteral("_"));
    QVERIFY2(loadOneAction(QByteArray("<Action send=\",\" shiftSend=\"?\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.sendKey, QStringLiteral(","));
    QCOMPARE(a.shiftSendKey, QStringLiteral("?"));
    QVERIFY(!loadOneAction(QByteArray("<Send value=\",\" shiftSend=\"?,Down\"/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("shiftSend is a key")));
}

void PageLoaderActionTest::rejectTwoActionAttributes()
{
    PageDocument doc;
    QString err;
    const QByteArray xml =
        QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" send=\"a\" click=\"left\"/>"
                   "</Grid></Page>");
    QVERIFY(!PageLoader::loadFromXml(xml, doc, &err));
    QVERIFY(err.contains(QStringLiteral("1 action attribute")));
}

void PageLoaderActionTest::parseSpecificActionElements()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<Send value=\"a\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::Send);
    QCOMPARE(a.sendKey, QStringLiteral("a"));
    QVERIFY2(loadOneAction(QByteArray("<Click value=\"left\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::Click);
    QCOMPARE(a.button, QStringLiteral("left"));
    QVERIFY2(loadOneAction(QByteArray("<Command value=\"toggleLookToScroll\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.command, QStringLiteral("toggleLookToScroll"));
    QVERIFY2(loadOneAction(QByteArray("<MoveAndClick value=\"left, 3\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::MoveAndClick);
    QCOMPARE(a.button, QStringLiteral("left"));
    QCOMPARE(a.zoomMode, PageZoomMode::Level);
    QCOMPARE(a.zoomLevel, 3);
    QVERIFY2(loadOneAction(QByteArray("<MoveAndClick value=\"right\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.button, QStringLiteral("right"));
    QCOMPARE(a.zoomMode, PageZoomMode::Settings);
    QVERIFY2(loadOneAction(QByteArray("<MoveAndClick value=\"left, 0\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.zoomMode, PageZoomMode::Off);
    QVERIFY2(loadOneAction(QByteArray("<MouseLeftClick value=\"toggle\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::Click);
    QCOMPARE(a.button.toLower(), QStringLiteral("left"));
    QCOMPARE(a.clickKind, PageClickKind::Toggle);
    QVERIFY2(loadOneAction(QByteArray("<MouseRightClick value=\"double\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.button.toLower(), QStringLiteral("right"));
    QCOMPARE(a.clickKind, PageClickKind::Double);
    QVERIFY(!loadOneAction(QByteArray("<MouseLeftClickAtGaze value=\"-1\"/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("Zoom")));
    QVERIFY(!loadOneAction(QByteArray("<MouseMiddleClickAtGaze value=\"-2\"/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("Zoom")));
    QVERIFY2(loadOneAction(QByteArray("<MouseMoveToGaze value=\"0\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::Move);
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QCOMPARE(a.zoomMode, PageZoomMode::Off);
    QVERIFY2(loadOneAction(QByteArray("<MouseMoveByDirection value=\"se, 40\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Direction);
    QCOMPARE(a.moveDirection, PageAnchor::BottomRight);
    QCOMPARE(a.moveAmount, 40);
    QVERIFY2(loadOneAction(QByteArray("<MouseMoveToPoint value=\"100, 200\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QCOMPARE(int(a.moveX.value), 100);
    QCOMPARE(int(a.moveY.value), 200);
}

void PageLoaderActionTest::parseMoveVariants()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"gaze\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QCOMPARE(a.zoomMode, PageZoomMode::Settings);
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"gaze, 0\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QCOMPARE(a.zoomMode, PageZoomMode::Off);
    {
        PageDocument doc;
        doc.id = QStringLiteral("t");
        PageGrid g;
        g.id = QStringLiteral("g");
        PageCell c;
        c.id = QStringLiteral("c");
        c.actions.push_back(a);
        g.cells.push_back(c);
        doc.grids.push_back(g);
        const QString xml = QString::fromUtf8(PageWriter::toBytes(doc));
        QVERIFY(xml.contains(QStringLiteral("mouseMoveToGaze=\"0\""))
                || xml.contains(QStringLiteral("MouseMoveToGaze")));
    }
    QVERIFY(!loadOneAction(QByteArray("<Move value=\"gaze, -1\"/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("Zoom")));
    QVERIFY(!loadOneAction(QByteArray("<Move value=\"gaze, -2\"/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("Zoom")));
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"gaze, 4\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QCOMPARE(a.zoomMode, PageZoomMode::Level);
    QCOMPARE(a.zoomLevel, 4);
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"up\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Direction);
    QCOMPARE(a.moveDirection, PageAnchor::Top);
    QCOMPARE(a.moveAmount, -1);
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"down, 40\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveDirection, PageAnchor::Bottom);
    QCOMPARE(a.moveAmount, 40);
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"TopLeft, 12\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveDirection, PageAnchor::TopLeft);
    QCOMPARE(a.moveAmount, 12);
    QVERIFY2(loadOneAction(QByteArray("<Move value=\"100, 200\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QCOMPARE(int(a.moveX.value), 100);
    QCOMPARE(int(a.moveY.value), 200);
}

void PageLoaderActionTest::parseLeftDragFrom()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::LeftDrag);
    QVERIFY(!a.dragTo);
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QVERIFY(!a.moveX.isSet());
    QVERIFY(!a.moveY.isSet());
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QVERIFY(!a.moveX.isSet());
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"gaze\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::LeftDrag);
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"GAZE\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"100, 200\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QCOMPARE(int(a.moveX.value), 100);
    QCOMPARE(int(a.moveY.value), 200);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"relative, 10, 20\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Relative);
    QCOMPARE(int(a.moveX.value), 10);
    QCOMPARE(int(a.moveY.value), 20);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"not-a-point\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QVERIFY(!a.moveX.isSet());
    QVERIFY2(loadOneAction(QByteArray("<LeftDragFrom value=\"100\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QVERIFY(!a.moveX.isSet());

    PageDocument attr;
    QVERIFY2(PageLoader::loadFromXml(
                 QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" leftDragFrom=\"gaze\"/>"
                            "</Grid></Page>"),
                 attr, &err),
             qPrintable(err));
    QCOMPARE(attr.grids[0].cells[0].actions[0].type, PageActionType::LeftDrag);
    QVERIFY(!attr.grids[0].cells[0].actions[0].dragTo);
    QCOMPARE(attr.grids[0].cells[0].actions[0].moveMode, PageMoveMode::Gaze);

    PageDocument doc;
    doc.id = QStringLiteral("t");
    PageGrid g;
    g.id = QStringLiteral("g");
    PageCell c;
    c.id = QStringLiteral("c");
    PageAction gaze;
    gaze.type = PageActionType::LeftDrag;
    gaze.moveMode = PageMoveMode::Gaze;
    PageAction point;
    point.type = PageActionType::LeftDrag;
    point.moveMode = PageMoveMode::Absolute;
    point.moveX = PageDim::pixels(100);
    point.moveY = PageDim::pixels(200);
    PageAction cursor;
    cursor.type = PageActionType::LeftDrag;
    cursor.moveMode = PageMoveMode::Absolute;
    c.actions = {gaze, point, cursor};
    g.cells.push_back(c);
    doc.grids.push_back(g);
    PageDocument out;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), out, &err), qPrintable(err));
    QCOMPARE(out.grids[0].cells[0].actions.size(), 3);
    QCOMPARE(out.grids[0].cells[0].actions[0].type, PageActionType::LeftDrag);
    QCOMPARE(out.grids[0].cells[0].actions[0].moveMode, PageMoveMode::Gaze);
    QCOMPARE(out.grids[0].cells[0].actions[1].moveMode, PageMoveMode::Absolute);
    QCOMPARE(int(out.grids[0].cells[0].actions[1].moveX.value), 100);
    QCOMPARE(int(out.grids[0].cells[0].actions[1].moveY.value), 200);
    QCOMPARE(out.grids[0].cells[0].actions[2].moveMode, PageMoveMode::Absolute);
    QVERIFY(!out.grids[0].cells[0].actions[2].moveX.isSet());
    QVERIFY(!out.grids[0].cells[0].actions[2].moveY.isSet());

    PageDocument one;
    one.id = QStringLiteral("t");
    PageGrid og;
    og.id = QStringLiteral("g");
    PageCell oc;
    oc.id = QStringLiteral("c");
    oc.actions = {gaze};
    og.cells.push_back(oc);
    one.grids.push_back(og);
    const QString xml = QString::fromUtf8(PageWriter::toBytes(one));
    QVERIFY(xml.contains(QStringLiteral("leftDragFrom=\"gaze\"")));
}

void PageLoaderActionTest::parseLeftDragTo()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<LeftDragTo/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::LeftDrag);
    QVERIFY(a.dragTo);
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QVERIFY(!a.moveX.isSet());
    QVERIFY2(loadOneAction(QByteArray("<LeftDragTo value=\"gaze\"/>"), a, &err), qPrintable(err));
    QVERIFY(a.dragTo);
    QCOMPARE(a.moveMode, PageMoveMode::Gaze);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragTo value=\"100, 200\"/>"), a, &err),
             qPrintable(err));
    QVERIFY(a.dragTo);
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);
    QCOMPARE(int(a.moveX.value), 100);
    QCOMPARE(int(a.moveY.value), 200);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragTo value=\"relative, 8, 4\"/>"), a, &err),
             qPrintable(err));
    QVERIFY(a.dragTo);
    QCOMPARE(a.moveMode, PageMoveMode::Relative);
    QVERIFY2(loadOneAction(QByteArray("<LeftDragTo value=\"nope\"/>"), a, &err), qPrintable(err));
    QVERIFY(a.dragTo);
    QCOMPARE(a.moveMode, PageMoveMode::Absolute);

    PageDocument attr;
    QVERIFY2(PageLoader::loadFromXml(
                 QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" leftDragTo=\"gaze\"/>"
                            "</Grid></Page>"),
                 attr, &err),
             qPrintable(err));
    QVERIFY(attr.grids[0].cells[0].actions[0].dragTo);
    QCOMPARE(attr.grids[0].cells[0].actions[0].moveMode, PageMoveMode::Gaze);

    PageDocument one;
    one.id = QStringLiteral("t");
    PageGrid g;
    g.id = QStringLiteral("g");
    PageCell c;
    c.id = QStringLiteral("c");
    PageAction gaze;
    gaze.type = PageActionType::LeftDrag;
    gaze.dragTo = true;
    gaze.moveMode = PageMoveMode::Gaze;
    c.actions = {gaze};
    g.cells.push_back(c);
    one.grids.push_back(g);
    const QString xml = QString::fromUtf8(PageWriter::toBytes(one));
    QVERIFY(xml.contains(QStringLiteral("leftDragTo=\"gaze\"")));
    QVERIFY(!xml.contains(QStringLiteral("leftDragFrom")));
    PageDocument out;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(one), out, &err), qPrintable(err));
    QVERIFY(out.grids[0].cells[0].actions[0].dragTo);
    QCOMPARE(out.grids[0].cells[0].actions[0].moveMode, PageMoveMode::Gaze);
}

void PageLoaderActionTest::parseHostPage()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<HostPage value=\"main_settings_dwell\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::HostPage);
    QCOMPARE(a.targetId, QStringLiteral("main_settings_dwell"));
    QVERIFY(a.hostId.isEmpty());
    QVERIFY2(loadOneAction(QByteArray("<HostPage value=\"main_settings_host, main_settings_theme\"/>"),
                           a, &err),
             qPrintable(err));
    QCOMPARE(a.hostId, QStringLiteral("main_settings_host"));
    QCOMPARE(a.targetId, QStringLiteral("main_settings_theme"));
    QVERIFY2(loadOneAction(QByteArray("<Action hostPage=\"frag\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::HostPage);
    QCOMPARE(a.targetId, QStringLiteral("frag"));
}

void PageLoaderActionTest::parseOpenPageBreadcrumb()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<OpenPage value=\"uw_qwerty, true\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::Nav);
    QCOMPARE(a.verb, PageVerb::Open);
    QCOMPARE(a.targetScope, PageNavScope::Id);
    QCOMPARE(a.targetId, QStringLiteral("uw_qwerty"));
    QCOMPARE(a.breadcrumb, true);
    QVERIFY2(loadOneAction(QByteArray("<ShowLayers value=\"1,2\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::ShowLayers);
    QCOMPARE(a.layers, (QVector<int>{1, 2}));
    QVERIFY2(loadOneAction(QByteArray("<ShowLayers/>"), a, &err), qPrintable(err));
    QCOMPARE(a.layers, QVector<int>({1}));
    PageAction show;
    QVERIFY2(loadOneAction(QByteArray("<ShowLayers value=\"2\"/>"), show, &err), qPrintable(err));
    PageDocument written;
    written.id = QStringLiteral("t");
    PageGrid g;
    g.id = QStringLiteral("g");
    PageCell c;
    c.id = QStringLiteral("c");
    c.actions.push_back(show);
    g.cells.push_back(c);
    written.grids.push_back(g);
    const QString xml = QString::fromUtf8(PageWriter::toBytes(written));
    QVERIFY(xml.contains(QStringLiteral("showLayers=\"2\"")));
}

void PageLoaderActionTest::rejectInvalidShowLayers()
{
    PageAction a;
    QString err;
    const bool ok = loadOneAction(QByteArray("<ShowLayers value=\"nope\"/>"), a, &err);
    QVERIFY2(!ok, qPrintable(ok ? QStringLiteral("accepted nope") : err));
}

void PageLoaderActionTest::parseCloseSpecialsAndGoBack()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<ClosePage/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::Nav);
    QCOMPARE(a.verb, PageVerb::Close);
    QCOMPARE(a.targetScope, PageNavScope::Self);
    QVERIFY2(loadOneAction(QByteArray("<CloseAllPages/>"), a, &err), qPrintable(err));
    QCOMPARE(a.targetScope, PageNavScope::All);
    QVERIFY2(loadOneAction(QByteArray("<CloseOtherPages/>"), a, &err), qPrintable(err));
    QCOMPARE(a.targetScope, PageNavScope::Others);
    QVERIFY2(loadOneAction(QByteArray("<GoBack/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::GoBack);
}

void PageLoaderActionTest::genericActionAttribute()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<Action send=\"x\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::Send);
    QCOMPARE(a.sendKey, QStringLiteral("x"));
    QVERIFY2(loadOneAction(QByteArray("<Action openPage=\"uw_qwerty, true\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::Nav);
    QCOMPARE(a.targetId, QStringLiteral("uw_qwerty"));
    QCOMPARE(a.breadcrumb, true);
    QVERIFY2(loadOneAction(QByteArray("<Action goBack=\"true\"/>"), a, &err), qPrintable(err));
    QCOMPARE(a.type, PageActionType::GoBack);
}

void PageLoaderActionTest::rapidDwellClassification()
{
    auto cmd = [](const QString& name) {
        PageAction a;
        a.type = PageActionType::Command;
        a.command = name;
        return a;
    };
    PageAction send;
    send.type = PageActionType::Send;
    send.sendKey = QStringLiteral("a");
    QVERIFY(usesRapidDwell({send}));

    PageAction click;
    click.type = PageActionType::Click;
    QVERIFY(!usesRapidDwell({click}));

    PageAction move;
    move.type = PageActionType::Move;
    QVERIFY(!usesRapidDwell({move}));

    PageAction mac;
    mac.type = PageActionType::MoveAndClick;
    QVERIFY(!usesRapidDwell({mac}));

    PageAction ahk;
    ahk.type = PageActionType::Ahk;
    QVERIFY(!usesRapidDwell({ahk}));

    PageAction run;
    run.type = PageActionType::Run;
    run.runFile = QStringLiteral("scripts/t.py");
    QVERIFY(!usesRapidDwell({run}));

    QVERIFY(usesRapidDwell({cmd(QStringLiteral("leftShift"))}));
    QVERIFY(usesRapidDwell({cmd(QStringLiteral("leftCtrl"))}));
    QVERIFY(usesRapidDwell({cmd(QStringLiteral("backspace"))}));
    QVERIFY(usesRapidDwell({cmd(QStringLiteral("arrowLeft"))}));
    QVERIFY(usesRapidDwell({cmd(QStringLiteral("arrowRight"))}));
    QVERIFY(usesRapidDwell({cmd(QStringLiteral("compose.backspace"))}));
    QVERIFY(usesRapidDwell({cmd(QStringLiteral("compose.deleteWord"))}));

    PageAction show;
    show.type = PageActionType::ShowLayers;
    show.layers = {2};
    QVERIFY(!usesRapidDwell({show}));

    PageAction open;
    open.type = PageActionType::Nav;
    QVERIFY(!usesRapidDwell({open}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("settings.dwell.slow"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("mouseLeftClick"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("mouseMoveToGaze"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("cycleMouseMoveAmount"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("toggleLookToScroll"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("lookToScroll"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("lookToMouse"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("mouseLeftDrag"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("leftDragFrom"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("leftDragTo"))}));
    {
        PageAction drag;
        drag.type = PageActionType::LeftDrag;
        drag.moveMode = PageMoveMode::Gaze;
        QVERIFY(!usesRapidDwell({drag}));
    }
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("lookTo.edit.scroll"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("compose.speak"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("quitApp"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("openLogFolder"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("compose.removeWord.3"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("compose.moveEndOfWord.0"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("compose.moveStartOfWord.1"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("headPose.enabled.toggle"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("headPose.chart.axis.yaw"))}));
    QVERIFY(!usesRapidDwell({cmd(QStringLiteral("headPose.addMap"))}));
}

void PageLoaderActionTest::parseRunAction()
{
    PageAction a;
    QString err;
    QVERIFY2(loadOneAction(QByteArray("<Run value=\"python,scripts/t.py\"/>"), a, &err),
             qPrintable(err));
    QCOMPARE(a.type, PageActionType::Run);
    QCOMPARE(a.runKind, PageRunKind::Python);
    QCOMPARE(a.runFile, QStringLiteral("scripts/t.py"));
    QVERIFY(!a.runPersist);

    QVERIFY2(loadOneAction(QByteArray("<Run value=\"ahk,snap.ahk,persist,win\" args=\"--once\"/>"),
                           a, &err),
             qPrintable(err));
    QCOMPARE(a.runKind, PageRunKind::Ahk);
    QCOMPARE(a.runFile, QStringLiteral("snap.ahk"));
    QVERIFY(a.runPersist);
    QCOMPARE(a.runKey, QStringLiteral("win"));
    QCOMPARE(a.args, QStringLiteral("--once"));

    PageDocument attr;
    QVERIFY2(PageLoader::loadFromXml(
                 QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\" "
                            "run=\"python,scripts/t.py,persist,pred\"/></Grid></Page>"),
                 attr, &err),
             qPrintable(err));
    QCOMPARE(attr.grids[0].cells[0].actions[0].type, PageActionType::Run);
    QCOMPARE(attr.grids[0].cells[0].actions[0].runFile, QStringLiteral("scripts/t.py"));
    QVERIFY(attr.grids[0].cells[0].actions[0].runPersist);
    QCOMPARE(attr.grids[0].cells[0].actions[0].runKey, QStringLiteral("pred"));

    QVERIFY(!loadOneAction(QByteArray("<Run/>"), a, &err));
    QVERIFY(err.contains(QStringLiteral("file")));

    PageDocument round;
    err.clear();
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(attr), round, &err), qPrintable(err));
    QCOMPARE(round.grids[0].cells[0].actions[0].runFile, QStringLiteral("scripts/t.py"));
    QVERIFY(round.grids[0].cells[0].actions[0].runPersist);
    QCOMPARE(round.grids[0].cells[0].actions[0].runKey, QStringLiteral("pred"));
}

void PageLoaderActionTest::parseDwellPhases()
{
    QString err;
    PageDocument doc;
    QVERIFY2(PageLoader::loadFromXml(R"xml(
<Page id="p">
  <Grid id="g" size="100,100">
    <Cell id="chip_0" row="0" col="0">
      <Phase command="compose.moveEndOfWord.0"/>
      <Phase command="compose.moveStartOfWord.0"/>
      <Phase command="compose.removeWord.0"/>
    </Cell>
  </Grid>
</Page>
)xml",
                                    doc, &err),
            qPrintable(err));
    const PageCell* c = doc.findCell(QStringLiteral("chip_0"));
    QVERIFY(c);
    QCOMPARE(c->actions.size(), 0);
    QCOMPARE(c->phases.size(), 3);
    QCOMPARE(c->phases[0].actions.size(), 1);
    QCOMPARE(c->phases[0].actions[0].command, QStringLiteral("compose.moveEndOfWord.0"));
    QCOMPARE(c->phases[1].actions[0].command, QStringLiteral("compose.moveStartOfWord.0"));
    QCOMPARE(c->phases[2].actions[0].command, QStringLiteral("compose.removeWord.0"));
    QVERIFY(!usesRapidDwell(c->actions, c->phases));

    PageDocument round;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), round, &err), qPrintable(err));
    QCOMPARE(round.findCell(QStringLiteral("chip_0"))->phases.size(), 3);
    QCOMPARE(round.findCell(QStringLiteral("chip_0"))->phases[2].actions[0].command,
             QStringLiteral("compose.removeWord.0"));
}

void PageLoaderActionTest::rejectDwellPhaseMixedActions()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p">
  <Grid id="g" size="100,100">
    <Cell id="c" row="0" col="0" command="compose.speak">
      <Phase command="compose.moveEndOfWord.0"/>
    </Cell>
  </Grid>
</Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("<Phase> children replace")));
}

void PageLoaderActionTest::rejectEmptyPhase()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p">
  <Grid id="g" size="100,100">
    <Cell id="c" row="0" col="0">
      <Phase/>
    </Cell>
  </Grid>
</Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("Empty <Phase>")));
}


QObject* createPageLoaderActionTest()
{
    return new PageLoaderActionTest;
}

#include "PageLoaderActionTest.moc"
