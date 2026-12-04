#include "layout/PageCatalog.h"
#include "layout/PageDim.h"
#include "layout/PageHit.h"
#include "layout/PageLoader.h"
#include "layout/PageResolve.h"
#include "layout/PageWriter.h"
#include "ui/ProgressVisuals.h"

#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <QStringList>
#include <QTemporaryDir>
#include <QtTest>

using namespace gazer;

namespace {

void collectGamepadCommands(const PageGrid& g, QSet<QString>* names)
{
    for (const PageCell& c : g.cells) {
        for (const PageAction& a : c.actions) {
            if (a.type == PageActionType::Command
                && a.command.startsWith(QLatin1String("gamepad."))) {
                names->insert(a.command);
            }
        }
    }
    for (const PageGrid& sg : g.subGrids) {
        collectGamepadCommands(sg, names);
    }
}

template<typename Fn>
void forEachCellIn(const PageGrid& g, const Fn& fn)
{
    for (const PageCell& c : g.cells) {
        fn(c);
    }
    for (const PageGrid& sg : g.subGrids) {
        forEachCellIn(sg, fn);
    }
}

int cellCount(const PageGrid& g)
{
    int n = 0;
    forEachCellIn(g, [&](const PageCell&) { ++n; });
    return n;
}

bool hasSendAction(const PageGrid& g)
{
    bool found = false;
    forEachCellIn(g, [&](const PageCell& c) {
        if (found) {
            return;
        }
        for (const PageAction& a : c.actions) {
            if (a.type == PageActionType::Send) {
                found = true;
                return;
            }
        }
    });
    return found;
}

bool hasDigitSend(const PageGrid& g)
{
    bool found = false;
    forEachCellIn(g, [&](const PageCell& c) {
        if (found) {
            return;
        }
        for (const PageAction& a : c.actions) {
            if (a.type == PageActionType::Send && a.sendKey.size() == 1 && a.sendKey[0].isDigit()) {
                found = true;
                return;
            }
        }
    });
    return found;
}

} // namespace

class PageLoaderTest final : public QObject {
    Q_OBJECT

private slots:
    void expressionSizeRoundTrip();
    void clampSizeRoundTrip();
    void loadFixture();
    void ahkCdataRoundTrip();
    void inheritStyleAndDwell();
    void namedColorTokensRoundTrip();
    void pageChromeDefaults();
    void zoneDwellDefaultsAndOffset();
    void rejectMissingPageId();
    void rejectUnknownChild();
    void rejectNonPageRoot();
    void rejectRemovedActionAliases();
    void loadMainPage();
    void loadComposePage();
    void findCellMutateDoesNotShareCopy();
    void loadQwertyXml();
    void loadQwertyPadXml();
    void loadFileKeysXml();
    void layersAttribute();
    void nestedLayersInheritParent();
    void rejectInvalidLayers();
    void rejectInvalidIntAndBoolAttrs();
    void cellDropsShellAndInteractive();
    void loadConvertedBoards();
    void gamepadBoardWiresInjection();
    void keyboardMainOpensDrawer();
    void pageWriterRoundTripMain();
    void starRowHeightsRoundTrip();
    void trackSizesRoundTrip();
    void flowBoxOmitsIndexes();
    void gridSpanIsColumnSpan();
    void unnamedButtonGetsSlotId();
    void sessionKeyPrefixedAfterPageId();
    void catalogUserCopyWinsPath();
    void catalogMarksInlinedHostPages();
};

void PageLoaderTest::expressionSizeRoundTrip()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="g" size="A_ScreenHeight/9*16, A_ScreenHeight">
    <Cell id="c" label="X"/>
  </Grid>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids[0].size.x.unit, PageDim::Unit::Expression);
    QCOMPARE(doc.grids[0].size.y.unit, PageDim::Unit::Expression);
    PageDocument written;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), written, &err), qPrintable(err));
    QCOMPARE(PageDimParse::token(written.grids[0].size.x), QStringLiteral("A_ScreenHeight/9*16"));
    QCOMPARE(PageDimParse::token(written.grids[0].size.y), QStringLiteral("A_ScreenHeight"));
}

void PageLoaderTest::clampSizeRoundTrip()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="g" size="clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth), A_ScreenHeight">
    <Cell id="c" label="X"/>
  </Grid>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids[0].size.x.unit, PageDim::Unit::Expression);
    QCOMPARE(doc.grids[0].size.y.unit, PageDim::Unit::Expression);
    QCOMPARE(doc.grids[0].size.x.resolve(0, 0, 3440, 1440), 2592.0);
    PageDocument written;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), written, &err), qPrintable(err));
    QCOMPARE(PageDimParse::token(written.grids[0].size.x),
             QStringLiteral("clamp(1.8*A_ScreenHeight, 1080, A_ScreenWidth)"));
    QCOMPARE(PageDimParse::token(written.grids[0].size.y), QStringLiteral("A_ScreenHeight"));
}

void PageLoaderTest::loadFixture()
{
    PageDocument doc;
    QString err;
    const QString fixture =
        QStringLiteral(GAZER_TEST_FIXTURES) + QStringLiteral("/example_page.xml");
    QVERIFY2(PageLoader::loadFromFile(fixture, doc, &err), qPrintable(err));
    QCOMPARE(doc.id, QStringLiteral("Example Page"));
    QCOMPARE(doc.grids.size(), 1);
    QCOMPARE(doc.zones.size(), 1);
    const PageGrid* g = doc.findGrid(QStringLiteral("Quick Settings"));
    QVERIFY(g);
    QCOMPARE(g->desktopMode, true);
    QCOMPARE(g->rows, 1);
    QCOMPARE(g->columns, 2);
    QCOMPARE(g->size.x.value, 1920.0);
    QCOMPARE(g->size.x.unit, PageDim::Unit::Pixels);
    QCOMPARE(g->subGrids.size(), 1);
    QCOMPARE(g->cells.size(), 1);
    QCOMPARE(g->subGrids[0].id, QStringLiteral("splitter"));
    QCOMPARE(g->subGrids[0].cells.size(), 2);
    QCOMPARE(g->subGrids[0].cells[0].actions.size(), 1);
    QCOMPARE(g->subGrids[0].cells[0].actions[0].type, PageActionType::Ahk);
    QVERIFY(g->subGrids[0].cells[0].actions[0].ahkSource.contains(QStringLiteral("LAlt")));
    QCOMPARE(g->subGrids[0].cells[1].actions[0].type, PageActionType::Command);
    QCOMPARE(g->subGrids[0].cells[1].actions[0].command, QStringLiteral("Sleep"));
    QCOMPARE(g->cells[0].actions.size(), 2);
    QCOMPARE(g->cells[0].actions[0].type, PageActionType::Nav);
    QCOMPARE(g->cells[0].actions[0].verb, PageVerb::Open);
    QCOMPARE(g->cells[0].actions[0].targetScope, PageNavScope::Id);
    QCOMPARE(g->cells[0].actions[0].targetId, QStringLiteral("uw_qwerty"));
    QCOMPARE(g->cells[0].actions[1].type, PageActionType::Send);
    QCOMPARE(g->cells[0].actions[1].sendKey, QStringLiteral("Enter"));
    QCOMPARE(g->cells[0].actions[1].sendEdge, QStringLiteral("Down"));
    QCOMPARE(g->cells[0].actions[1].sendDurationMs, 50);

    const PageZone* z = doc.findZone(QStringLiteral("edge"));
    QVERIFY(z);
    QCOMPARE(z->suspendExempt, true);
    QCOMPARE(z->dwellOffset.y.value, 240.0);
    QCOMPARE(z->dwellSize.x.value, 300.0);
    QCOMPARE(z->actions[0].type, PageActionType::ShowLayers);
    QCOMPARE(z->actions[0].layers, (QVector<int>{1, 2}));

    QVERIFY(doc.styles.contains(QStringLiteral("stl")));
    QVERIFY(doc.dwells.contains(QStringLiteral("dwl")));
    QCOMPARE(doc.dwells.value(QStringLiteral("dwl")).activation->size(), 9);
    QCOMPARE(doc.dwells.value(QStringLiteral("dwl")).activation->at(0), 0);
}

void PageLoaderTest::ahkCdataRoundTrip()
{
    PageDocument doc;
    QString err;
    const QString fixture =
        QStringLiteral(GAZER_TEST_FIXTURES) + QStringLiteral("/example_page.xml");
    QVERIFY2(PageLoader::loadFromFile(fixture, doc, &err), qPrintable(err));
    const QByteArray written = PageWriter::toBytes(doc);
    QVERIFY(QString::fromUtf8(written).contains(QStringLiteral("<![CDATA[")));
    PageDocument round;
    QVERIFY2(PageLoader::loadFromXml(written, round, &err), qPrintable(err));
    const PageGrid* g = round.findGrid(QStringLiteral("Quick Settings"));
    QVERIFY(g);
    QVERIFY(!g->subGrids.isEmpty());
    QVERIFY(!g->subGrids[0].cells.isEmpty());
    QCOMPARE(g->subGrids[0].cells[0].actions[0].type, PageActionType::Ahk);
    QVERIFY(g->subGrids[0].cells[0].actions[0].ahkSource.contains(QStringLiteral("LAlt")));
}

void PageLoaderTest::pageChromeDefaults()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="g" size="100,100">
    <Cell id="c" label="X"/>
  </Grid>
  <Zone id="z" size="80,40"/>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QVERIFY(!doc.grids.isEmpty());
    QVERIFY(!doc.grids[0].style.thickness.has_value());
    QVERIFY(!doc.grids[0].style.radius.has_value());
    const PageChrome grid = PageResolve::style(doc, doc.grids[0].styleId, doc.grids[0].style);
    QCOMPARE(grid.resolvedThickness().first(), PageChrome::kDefaultThickness);
    QCOMPARE(grid.resolvedRadius().first(), PageChrome::kDefaultRadius);
    QVERIFY(!grid.thickness.has_value());
    QVERIFY(!grid.radius.has_value());
    const PageChrome cell =
        PageResolve::style(doc, doc.grids[0].cells[0].styleId, doc.grids[0].cells[0].style);
    QCOMPARE(cell.resolvedThickness().first(), PageChrome::kDefaultThickness);
    QCOMPARE(cell.resolvedRadius().first(), PageChrome::kDefaultRadius);
    QVERIFY(!cell.thickness.has_value());
    QVERIFY(!doc.zones.isEmpty());
    const PageChrome zone = PageResolve::zoneStyle(doc, doc.zones[0]);
    QCOMPARE(zone.resolvedThickness().first(), PageChrome::kDefaultThickness);
    QCOMPARE(zone.resolvedRadius().first(), PageChrome::kDefaultRadius);
    QVERIFY(!zone.radius.has_value());
}

void PageLoaderTest::inheritStyleAndDwell()
{
    const QByteArray xml = R"xml(
<Page id="p" background="#FF000000" radius="4" scanGrace="300" activation="800">
  <Style id="pageStl" background="#111111" radius="2"/>
  <Style id="cellStl" foreground="#FFFFFFFF"/>
  <Dwell id="slow" scanGrace="999" activation="50"/>
  <Grid id="g" style="pageStl" dwell="slow" rows="1" columns="1" size="100,100">
    <Cell id="c" style="cellStl" radius="12" scanGrace="50" label="X"/>
  </Grid>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QVERIFY(!doc.grids.isEmpty());
    const PageGrid& g = doc.grids[0];
    QVERIFY(!g.cells.isEmpty());
    const PageCell& cell = g.cells[0];
    const PageChrome st = PageResolve::style(doc, cell.styleId, cell.style);
    QVERIFY(st.background.isSet());
    QCOMPARE(st.background.parsed().rgb(), QColor(QStringLiteral("#FF000000")).rgb());
    QVERIFY(st.foreground.isSet());
    QCOMPARE(st.radius ? st.radius->first() : 0.0, 12.0);
    QVERIFY(!st.thickness.has_value());
    QCOMPARE(st.resolvedThickness().first(), PageChrome::kDefaultThickness);
    QVERIFY(!st.progressStyle.has_value());
    const PageChrome gridSt = PageResolve::gridStyle(doc, g.styleId, g.style);
    QCOMPARE(gridSt.background.parsed().rgb(), QColor(QStringLiteral("#111111")).rgb());
    QCOMPARE(gridSt.radius ? gridSt.radius->first() : 0.0, 2.0);
    QVERIFY(!gridSt.foreground.isSet());
    QVERIFY(!gridSt.progressStyle.has_value());
    QVERIFY(!gridSt.progressColor.isSet());

    PageChrome sides;
    sides.thickness = PageBox::fromToken(QStringLiteral("1,2,3,4"));
    sides.radius = PageBox::fromToken(QStringLiteral("8,4"));
    QCOMPARE(sides.thickness->at(0), 1.0);
    QCOMPARE(sides.thickness->at(1), 2.0);
    QCOMPARE(sides.thickness->at(2), 3.0);
    QCOMPARE(sides.thickness->at(3), 4.0);
    QCOMPARE(sides.radius->at(0), 8.0);
    QCOMPARE(sides.radius->at(1), 4.0);
    QCOMPARE(sides.radius->at(2), 8.0);
    QCOMPARE(sides.radius->at(3), 4.0);
    QCOMPARE(PageBox::fromToken(QStringLiteral("5")).toToken(), QStringLiteral("5"));

    const QByteArray styleXml = R"xml(
<Page id="p">
  <Style id="chip" radius="0,0,12,12" progressStyle="fillup" progressColor="#00DCFF"/>
  <Zone id="z" style="chip" size="100,40"/>
</Page>
)xml";
    PageDocument styled;
    QVERIFY2(PageLoader::loadFromXml(styleXml, styled, &err), qPrintable(err));
    const PageChrome named = styled.styles.value(QStringLiteral("chip"));
    QVERIFY(named.progressStyle.has_value());
    QCOMPARE(named.progressStyle->toCsv(), QStringLiteral("fillup"));
    QVERIFY(named.progressColor.isSet());
    QCOMPARE(named.progressColor.parsed().name(QColor::HexRgb).toUpper(), QStringLiteral("#00DCFF"));
    QCOMPARE(named.radius ? named.radius->at(0) : -1.0, 0.0);
    QCOMPARE(named.radius ? named.radius->at(1) : -1.0, 0.0);
    QCOMPARE(named.radius ? named.radius->at(2) : -1.0, 12.0);
    QCOMPARE(named.radius ? named.radius->at(3) : -1.0, 12.0);
    QVERIFY(!styled.zones.isEmpty());
    const PageChrome zst = PageResolve::zoneStyle(styled, styled.zones[0]);
    QVERIFY(zst.progressStyle.has_value());
    QCOMPARE(zst.progressStyle->toCsv(), QStringLiteral("fillup"));
    QVERIFY(zst.progressColor.isSet());
    QCOMPARE(zst.progressColor.parsed().name(QColor::HexRgb).toUpper(), QStringLiteral("#00DCFF"));
    QCOMPARE(zst.radius ? zst.radius->at(2) : -1.0, 12.0);

    PageDocument gridInherit;
    QVERIFY2(PageLoader::loadFromXml(R"xml(
<Page id="p">
  <Style id="chip" foreground="#ffffff" progressStyle="fillup" progressColor="#00DCFF"
         background="#111111"/>
  <Grid id="g" style="chip" size="100,100" foreground="#ff0000" progressStyle="pie"/>
</Page>
)xml",
                                    gridInherit, &err),
            qPrintable(err));
    QVERIFY(gridInherit.grids[0].style.foreground.isSet());
    QVERIFY(gridInherit.grids[0].style.progressStyle.has_value());
    const PageChrome resolvedGrid =
        PageResolve::gridStyle(gridInherit, gridInherit.grids[0].styleId, gridInherit.grids[0].style);
    QVERIFY(resolvedGrid.background.isSet());
    QVERIFY(!resolvedGrid.foreground.isSet());
    QVERIFY(!resolvedGrid.progressStyle.has_value());
    QVERIFY(!resolvedGrid.progressColor.isSet());
    const QString gridXml = QString::fromUtf8(PageWriter::toBytes(gridInherit));
    for (const QString& line : gridXml.split(QLatin1Char('\n'))) {
        if (line.contains(QLatin1String("<Grid"))) {
            QVERIFY(!line.contains(QLatin1String("foreground")));
            QVERIFY(!line.contains(QLatin1String("progressStyle")));
        }
    }

    PageDocument written;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(styled), written, &err), qPrintable(err));
    QCOMPARE(written.styles.value(QStringLiteral("chip")).progressStyle->toCsv(),
             QStringLiteral("fillup"));
    QCOMPARE(written.styles.value(QStringLiteral("chip")).progressColor.parsed().name(QColor::HexRgb).toUpper(),
             QStringLiteral("#00DCFF"));
    QCOMPARE(written.styles.value(QStringLiteral("chip")).radius->toToken(),
             QStringLiteral("0,0,12,12"));

    ProgressVisuals pv;
    pv.setStylesFromCsv(QStringLiteral("fillup,border"));
    QVERIFY(pv.style.fillBackground);
    QVERIFY(!pv.style.radial);
    QCOMPARE(pv.style.fillDir, ProgressFillDir::Up);
    QCOMPARE(pv.stylesCsv(), QStringLiteral("fillup"));
    pv.setStylesFromCsv(QStringLiteral("fillleft"));
    QCOMPARE(pv.style.fillDir, ProgressFillDir::Left);
    pv.setStylesFromCsv(QStringLiteral("pie"));
    QVERIFY(pv.style.pie);
    QVERIFY(!pv.style.radial);
    QVERIFY(!pv.style.fillBackground);
    QCOMPARE(pv.stylesCsv(), QStringLiteral("pie"));
    pv.setStylesFromCsv(QStringLiteral("radial,pie"));
    QVERIFY(pv.style.radial);
    QVERIFY(pv.style.pie);
    QCOMPARE(pv.stylesCsv(), QStringLiteral("radial,pie"));

    const PageDwell dw = PageResolve::dwell(doc, cell.dwellId, cell.dwell);
    QCOMPARE(dw.scanGrace.value_or(-1), 50);
    QVERIFY(!dw.dwellGrace.has_value());
    QVERIFY(dw.activation.has_value());
    QCOMPARE(dw.activation->at(0), 800);
    const PageDwell gridDw = PageResolve::dwell(doc, g.dwellId, g.dwell);
    QCOMPARE(gridDw.scanGrace.value_or(-1), 999);
    QCOMPARE(gridDw.activation->at(0), 50);
}

void PageLoaderTest::namedColorTokensRoundTrip()
{
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(R"xml(
<Page id="p" background="accent" foreground="foreground" border="bg80"
      progressColor="progress">
  <Style id="brand" background="accent60" foreground="foreground"/>
  <Grid id="g" size="100,100" background="bg90">
    <Cell id="c" label="X"/>
  </Grid>
</Page>
)xml",
                                    doc, &err),
            qPrintable(err));
    QCOMPARE(doc.style.background.token, QStringLiteral("accent"));
    QCOMPARE(doc.style.foreground.token, QStringLiteral("foreground"));
    QCOMPARE(doc.style.borderColor.token, QStringLiteral("bg80"));
    QCOMPARE(doc.style.progressColor.token, QStringLiteral("progress"));
    QCOMPARE(doc.styles.value(QStringLiteral("brand")).background.token, QStringLiteral("accent60"));
    QCOMPARE(doc.grids[0].style.background.token, QStringLiteral("bg90"));
    PageDocument written;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), written, &err), qPrintable(err));
    QCOMPARE(written.style.background.token, QStringLiteral("accent"));
    QCOMPARE(written.style.progressColor.token, QStringLiteral("progress"));
    QCOMPARE(written.styles.value(QStringLiteral("brand")).background.token,
             QStringLiteral("accent60"));
}

void PageLoaderTest::zoneDwellDefaultsAndOffset()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Zone id="z" anchor="Bottom" size="300,150"/>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.zones.size(), 1);
    QCOMPARE(doc.zones[0].dwellSize.x.value, 300.0);
    QCOMPARE(doc.zones[0].dwellOffset.y.value, 0.0);
    QCOMPARE(doc.zones[0].size.y.value, 150.0);
}

void PageLoaderTest::rejectMissingPageId()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(QByteArray("<Page></Page>"), doc, &err));
    QVERIFY(err.contains(QStringLiteral("id")));
}

void PageLoaderTest::rejectUnknownChild()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(QByteArray("<Page id=\"p\"><Nope/></Page>"), doc, &err));
    QVERIFY(err.contains(QStringLiteral("Nope")));
}

void PageLoaderTest::rejectNonPageRoot()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(QByteArray("<Keyboard></Keyboard>"), doc, &err));
    QVERIFY(err.contains(QStringLiteral("Page")));
}

void PageLoaderTest::rejectRemovedActionAliases()
{
    const QStringList ids = {QStringLiteral("MouseClick"), QStringLiteral("MouseMove"),
                             QStringLiteral("MouseMoveAndClick"), QStringLiteral("ShowGrid"),
                             QStringLiteral("HideGrid"), QStringLiteral("ToggleGrid")};
    for (const QString& id : ids) {
        const QByteArray xml =
            QByteArray("<Page id=\"p\"><Grid id=\"g\"><Cell id=\"c\">"
                       "<Action id=\"")
            + id.toUtf8() + QByteArray("\" value=\"left\"/></Cell></Grid></Page>");
        PageDocument doc;
        QString err;
        QVERIFY2(!PageLoader::loadFromXml(xml, doc, &err), qPrintable(id));
        QVERIFY2(err.contains(QStringLiteral("Unknown Action id")), qPrintable(err));
    }
}

void PageLoaderTest::loadConvertedBoards()
{
    const QStringList ids = {QStringLiteral("example_mouse"), QStringLiteral("example_assist"),
                             QStringLiteral("example_gamepad"), QStringLiteral("uw_qwerty"),
                             QStringLiteral("main_settings_dwell")};
    for (const QString& id : ids) {
        PageDocument doc;
        QString err;
        const QString path = QStringLiteral(GAZER_SOURCE_DIR)
                             + QStringLiteral("/resources/layouts/") + id + QStringLiteral(".xml");
        QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
        QCOMPARE(doc.id, id);
        QVERIFY(!doc.grids.isEmpty());
        if (id == QLatin1String("main_settings_dwell")) {
            QVERIFY(doc.findCell(QStringLiteral("page_title")));
            QVERIFY(doc.findCell(QStringLiteral("tab_done")));
            QCOMPARE(doc.grids[0].anchor, PageAnchor::Top);
            QVERIFY(!doc.grids[0].style.background.isSet());
            QVERIFY(!doc.findGrid(QStringLiteral("tabs")));
        } else {
            QVERIFY(cellCount(doc.grids[0]) > 0);
        }
    }
}

void PageLoaderTest::gamepadBoardWiresInjection()
{
    PageDocument doc;
    QString err;
    const QString path = QStringLiteral(GAZER_SOURCE_DIR)
                         + QStringLiteral("/resources/layouts/example_gamepad.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.id, QStringLiteral("example_gamepad"));
    QVERIFY(doc.findGrid(QStringLiteral("board")));
    QVERIFY(doc.findGrid(QStringLiteral("left_stick")));
    QVERIFY(doc.findGrid(QStringLiteral("right_stick")));
    QVERIFY(doc.findGrid(QStringLiteral("face")));
    QVERIFY(doc.findGrid(QStringLiteral("dpad")));

    const PageCell* a = doc.findCell(QStringLiteral("btn_a"));
    const PageCell* ls = doc.findCell(QStringLiteral("ls_hub"));
    const PageCell* rs = doc.findCell(QStringLiteral("rs_hub"));
    const PageCell* center = doc.findCell(QStringLiteral("analog_center"));
    QVERIFY(a);
    QVERIFY(ls);
    QVERIFY(rs);
    QVERIFY(center);
    QCOMPARE(a->actions.size(), 1);
    QCOMPARE(a->actions[0].command, QStringLiteral("gamepad.a"));
    QCOMPARE(ls->actions[0].command, QStringLiteral("lookToLeftStick"));
    QCOMPARE(rs->actions[0].command, QStringLiteral("lookToRightStick"));
    QCOMPARE(center->actions.size(), 3);
    QCOMPARE(center->actions[0].command, QStringLiteral("lookTo.leftStick.quit"));
    QCOMPARE(center->actions[1].command, QStringLiteral("lookTo.rightStick.quit"));
    QCOMPARE(center->actions[2].command, QStringLiteral("gamepad.analog.center"));
    QCOMPARE(doc.findCell(QStringLiteral("dpad_up"))->actions[0].command,
             QStringLiteral("gamepad.dpad.up"));
    QCOMPARE(doc.findCell(QStringLiteral("lt"))->actions[0].command, QStringLiteral("gamepad.lt"));

    QSet<QString> names;
    for (const PageGrid& g : doc.grids) {
        collectGamepadCommands(g, &names);
    }
    QVERIFY(names.size() >= 20);

    QFile mapFile(QStringLiteral(GAZER_SOURCE_DIR)
                  + QStringLiteral("/resources/mappings/default.json"));
    QVERIFY(mapFile.open(QIODevice::ReadOnly));
    const QJsonObject commands =
        QJsonDocument::fromJson(mapFile.readAll()).object().value(QStringLiteral("commands")).toObject();
    for (const QString& name : names) {
        QVERIFY2(commands.contains(name), qPrintable(name));
    }
}

void PageLoaderTest::loadQwertyXml()
{
    PageDocument doc;
    QString err;
    const QString path =
        QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/uw_qwerty.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.id, QStringLiteral("uw_qwerty"));
    QCOMPARE(doc.grids.size(), 4);
    const PageGrid* board = doc.findGrid(QStringLiteral("board"));
    const PageGrid* fn = doc.findGrid(QStringLiteral("fn"));
    const PageGrid* vert1 = doc.findGrid(QStringLiteral("vert1"));
    const PageGrid* vert2 = doc.findGrid(QStringLiteral("vert2"));
    QVERIFY(board);
    QVERIFY(fn);
    QVERIFY(vert1);
    QVERIFY(vert2);
    QVERIFY(cellCount(*board) > 40);
    QCOMPARE(board->flow, PageFlow::Column);
    QCOMPARE(board->subGrids.size(), 4);
    QCOMPARE(board->layers, (QVector<int>{1, 3}));
    QCOMPARE(board->subGrids[0].layers, (QVector<int>{1, 3}));
    QCOMPARE(doc.findGrid(QStringLiteral("edge"))->layers, (QVector<int>{1, 3}));
    QCOMPARE(doc.findGrid(QStringLiteral("keyboard"))->layers, QVector<int>({2}));
    QCOMPARE(fn->layers, QVector<int>({3}));
    QCOMPARE(fn->flow, PageFlow::Row);
    QCOMPARE(fn->rows, 1);
    QCOMPARE(fn->columns, 17);
    QCOMPARE(fn->columnTracks.size(), 17);
    QCOMPARE(fn->columnTracks.at(0).star, 9.0);
    QCOMPARE(fn->columnTracks.at(12).star, 11.0);
    QCOMPARE(fn->columnTracks.at(13).star, 6.0);
    QCOMPARE(fn->columnTracks.at(14).star, 4.0);
    QCOMPARE(fn->columnTracks.at(15).star, 6.0);
    QCOMPARE(fn->columnTracks.at(16).star, 4.0);
    QCOMPARE(vert1->layers, (QVector<int>{1, 2, 3}));
    QCOMPARE(vert2->layers, QVector<int>({2}));
    QVERIFY(!doc.findCell(QStringLiteral("comboMouse")));
    const PageCell* grave = doc.findCell(QStringLiteral("grave"));
    const PageCell* f1 = doc.findCell(QStringLiteral("f1"));
    const PageCell* f12 = doc.findCell(QStringLiteral("f12"));
    const PageCell* slash = doc.findCell(QStringLiteral("bkslash"));
    const PageCell* vol = doc.findCell(QStringLiteral("vol_track"));
    const PageCell* volUp = doc.findCell(QStringLiteral("vol_up"));
    const PageCell* volDown = doc.findCell(QStringLiteral("vol_down"));
    QVERIFY(grave && f1 && f12 && slash && vol && volUp && volDown);
    QCOMPARE(grave->col, 0);
    QCOMPARE(grave->actions.at(0).sendKey, QStringLiteral("`"));
    QCOMPARE(f1->col, 1);
    QCOMPARE(f1->actions.at(0).sendKey, QStringLiteral("F1"));
    QCOMPARE(f12->col, 12);
    QCOMPARE(f12->colSpan, 1);
    QCOMPARE(slash->col, 13);
    QCOMPARE(slash->actions.at(0).sendKey, QStringLiteral("\\"));
    QCOMPARE(vol->col, 15);
    QCOMPARE(vol->colSpan, 1);
    QCOMPARE(vol->role, QStringLiteral("slider"));
    QCOMPARE(vol->caption, QStringLiteral("volume"));
    QVERIFY(!vol->isInteractive());
    QVERIFY(!vol->dwell.scanGrace.has_value());
    QCOMPARE(volUp->actions.at(0).command, QStringLiteral("volume.inc"));
    QCOMPARE(volDown->col, 14);
    QCOMPARE(volDown->colSpan, 1);
    QCOMPARE(volDown->icon, QStringLiteral("ArrowLeft"));
    QCOMPARE(volDown->actions.at(0).command, QStringLiteral("volume.dec"));
    QCOMPARE(volUp->col, 16);
    QCOMPARE(volUp->colSpan, 1);
    QCOMPARE(volUp->icon, QStringLiteral("ArrowRight"));
    const PageCell* fnOff = doc.findCell(QStringLiteral("fn_off"));
    QVERIFY(fnOff);
    QCOMPARE(fnOff->actions.at(0).type, PageActionType::ShowLayers);
    QCOMPARE(fnOff->actions.at(0).layers, QVector<int>({3}));
    QVERIFY(doc.zones.isEmpty());
    QVERIFY(hasSendAction(*board));
    const PageCell* kq = doc.findCell(QStringLiteral("k_q"));
    QVERIFY(kq);
    QCOMPARE(kq->textStyle, QStringLiteral("key"));
    QCOMPARE(vert1->cells[1].actions.size(), 1);
    QCOMPARE(vert1->cells[1].actions[0].type, PageActionType::MoveAndClick);
    QCOMPARE(vert1->cells[1].actions[0].button, QStringLiteral("left"));
    QCOMPARE(vert1->cells[1].actions[0].zoomMode, PageZoomMode::Settings);
}

void PageLoaderTest::loadQwertyPadXml()
{
    PageDocument doc;
    QString err;
    const QString path =
        QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/uw_qwerty_pad.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.id, QStringLiteral("uw_qwerty_pad"));
    const PageGrid* board = doc.findGrid(QStringLiteral("board"));
    const PageGrid* numpad = doc.findGrid(QStringLiteral("numpad"));
    const PageGrid* nav = doc.findGrid(QStringLiteral("nav"));
    const PageGrid* vert1 = doc.findGrid(QStringLiteral("vert1"));
    QVERIFY(board && numpad && nav && vert1);
    QCOMPARE(board->rows, 3);
    QCOMPARE(board->flow, PageFlow::Column);
    QCOMPARE(board->subGrids.size(), 3);
    QCOMPARE(board->subGrids[0].columns, 14);
    QCOMPARE(board->subGrids[0].columnTracks.at(1).star, 12.0);
    QCOMPARE(board->size.x.value, 1600.0);
    QCOMPARE(board->size.y.value, 300.0);
    QCOMPARE(board->offset.x.value, 500.0);
    QCOMPARE(board->offset.y.value, 740.0);
    const PageCell* q = doc.findCell(QStringLiteral("k_q"));
    QVERIFY(q);
    QCOMPARE(q->colSpan, 1);
    QVERIFY(!hasDigitSend(*board));
    QCOMPARE(board->subGrids[0].layers, (QVector<int>{1, 3}));
    QCOMPARE(vert1->offset.x.value, 2000.0);
    QCOMPARE(vert1->size.x.value, 100.0);
    QCOMPARE(numpad->offset.x.value, 2100.0);
    QCOMPARE(nav->offset.x.value, 2100.0);
    QVERIFY(numpad->offset.y.value + numpad->size.y.value <= nav->offset.y.value);
    QCOMPARE(numpad->flow, PageFlow::Column);
    QCOMPARE(numpad->rows, 5);
    QCOMPARE(numpad->subGrids.size(), 5);
    QCOMPARE(numpad->subGrids[0].columns, 3);
    QCOMPARE(nav->flow, PageFlow::Column);
    QCOMPARE(nav->rows, 4);
    QCOMPARE(nav->subGrids.size(), 4);
    QCOMPARE(nav->subGrids[0].columns, 3);
    const PageCell* zero = doc.findCell(QStringLiteral("n0"));
    const PageCell* esc = doc.findCell(QStringLiteral("esc"));
    QVERIFY(zero && esc);
    QCOMPARE(zero->colSpan, 1);
    QCOMPARE(esc->actions.at(0).command, QStringLiteral("escape"));
    QCOMPARE(doc.findCell(QStringLiteral("del"))->actions.at(0).command, QStringLiteral("delete"));
    QCOMPARE(doc.findCell(QStringLiteral("enter"))->actions.at(0).command, QStringLiteral("enter"));
}

void PageLoaderTest::loadFileKeysXml()
{
    auto load = [](const char* name, PageDocument* doc) {
        QString err;
        const QString path = QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/")
                             + QLatin1String(name);
        return PageLoader::loadFromFile(path, *doc, &err) ? QString() : err;
    };
    PageDocument keys;
    PageDocument file;
    const QString keyErr = load("qwerty_main.xml", &keys);
    const QString fileErr = load("qwerty_file.xml", &file);
    QVERIFY2(keyErr.isEmpty(), qPrintable(keyErr));
    QVERIFY2(fileErr.isEmpty(), qPrintable(fileErr));
    QCOMPARE(file.id, QStringLiteral("qwerty_file"));
    QCOMPARE(file.name, QStringLiteral("File keys"));
    QCOMPARE(keys.id, QStringLiteral("qwerty_main"));

    struct Walker {
        static void walk(const PageGrid& grid, QStringList* out)
        {
            out->push_back(grid.id);
            for (const PageCell& cell : grid.cells) {
                out->push_back(cell.id);
            }
            for (const PageGrid& sub : grid.subGrids) {
                walk(sub, out);
            }
        }
    };
    QStringList fromKeys;
    QStringList fromFile;
    for (const PageGrid& grid : keys.grids) {
        Walker::walk(grid, &fromKeys);
    }
    for (const PageGrid& grid : file.grids) {
        Walker::walk(grid, &fromFile);
    }
    QCOMPARE(fromFile, fromKeys);
    const PageGrid* board = file.findGrid(QStringLiteral("board"));
    QVERIFY(board);
    QCOMPARE(board->anchor, PageAnchor::Bottom);
    QCOMPARE(file.findGrid(QStringLiteral("vert1"))->anchor, PageAnchor::TopRight);
}

void PageLoaderTest::layersAttribute()
{
    PageDocument doc;
    QString err;
    const QByteArray xml = R"xml(
<Page id="p" showLayers="2">
  <Grid id="shown" size="100,100">
    <Cell id="cshow"/>
    <Cell id="cexem" dwellExempt="true"/>
    <Cell id="csus" suspendExempt="true"/>
  </Grid>
  <Grid id="hidden" size="100,100" layers="2"/>
  <Zone id="zshow" size="80,40"/>
  <Zone id="zhide" size="80,40" layers="2"/>
</Page>
)xml";
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.showLayers, QVector<int>({2}));
    QCOMPARE(doc.findGrid(QStringLiteral("shown"))->layers, QVector<int>({1}));
    QCOMPARE(doc.findGrid(QStringLiteral("hidden"))->layers, QVector<int>({2}));
    QCOMPARE(doc.findCell(QStringLiteral("cexem"))->suspendExempt, true);
    QCOMPARE(doc.findCell(QStringLiteral("csus"))->suspendExempt, true);
    QCOMPARE(doc.findZone(QStringLiteral("zshow"))->layers, QVector<int>({1}));
    QCOMPARE(doc.findZone(QStringLiteral("zhide"))->layers, QVector<int>({2}));
    const QByteArray written = PageWriter::toBytes(doc);
    const QString text = QString::fromUtf8(written);
    QVERIFY(text.contains(QStringLiteral("showLayers=\"2\"")));
    QVERIFY(text.contains(QStringLiteral("layers=\"2\"")));
    QVERIFY(!text.contains(QStringLiteral("show=")));
    QVERIFY(text.contains(QStringLiteral("suspendExempt=\"true\"")));
    QVERIFY(!text.contains(QStringLiteral("dwellExempt")));
    PageDocument round;
    QVERIFY2(PageLoader::loadFromXml(written, round, &err), qPrintable(err));
    QCOMPARE(round.showLayers, QVector<int>({2}));
    QCOMPARE(round.findGrid(QStringLiteral("hidden"))->layers, QVector<int>({2}));
    QCOMPARE(round.findGrid(QStringLiteral("shown"))->layers, QVector<int>({1}));
}

void PageLoaderTest::nestedLayersInheritParent()
{
    PageDocument doc;
    QString err;
    const QByteArray xml = R"xml(
<Page id="p">
  <Column id="host" layers="1,3">
    <Row id="child"/>
    <Row id="face" layers="1"/>
    <Row id="other" layers="2"/>
  </Column>
</Page>
)xml";
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.findGrid(QStringLiteral("host"))->layers, (QVector<int>{1, 3}));
    QCOMPARE(doc.findGrid(QStringLiteral("child"))->layers, (QVector<int>{1, 3}));
    QCOMPARE(doc.findGrid(QStringLiteral("face"))->layers, QVector<int>({1}));
    QCOMPARE(doc.findGrid(QStringLiteral("other"))->layers, QVector<int>({2}));

    const QString text = QString::fromUtf8(PageWriter::toBytes(doc));
    QString childLine;
    QString faceLine;
    for (const QString& line : text.split(QLatin1Char('\n'))) {
        if (line.contains(QLatin1String("id=\"child\""))) {
            childLine = line;
        }
        if (line.contains(QLatin1String("id=\"face\""))) {
            faceLine = line;
        }
    }
    QVERIFY(!childLine.isEmpty());
    QVERIFY(!faceLine.isEmpty());
    QVERIFY(!childLine.contains(QLatin1String("layers=")));
    QVERIFY(faceLine.contains(QLatin1String("layers=\"1\"")));
    QVERIFY(text.contains(QStringLiteral("layers=\"1,3\"")));
    QVERIFY(text.contains(QStringLiteral("layers=\"2\"")));

    PageDocument round;
    QVERIFY2(PageLoader::loadFromXml(PageWriter::toBytes(doc), round, &err), qPrintable(err));
    QCOMPARE(round.findGrid(QStringLiteral("child"))->layers, (QVector<int>{1, 3}));
    QCOMPARE(round.findGrid(QStringLiteral("face"))->layers, QVector<int>({1}));
    QCOMPARE(round.findGrid(QStringLiteral("other"))->layers, QVector<int>({2}));
}

void PageLoaderTest::rejectInvalidLayers()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p"><Grid id="g" size="10,10" layers="nope"><Cell id="c"/></Grid></Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("layers")));
    err.clear();
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p" showLayers="1,foo"><Grid id="g" size="10,10"><Cell id="c"/></Grid></Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("showLayers")));
}

void PageLoaderTest::rejectInvalidIntAndBoolAttrs()
{
    PageDocument doc;
    QString err;
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p"><Grid id="g" size="10,10"><Cell id="c" row="x"/></Grid></Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("row")));
    err.clear();
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p"><Grid id="g" size="10,10"><Cell id="c" scanGrace="200ms"/></Grid></Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("scanGrace")));
    err.clear();
    QVERIFY(!PageLoader::loadFromXml(R"xml(
<Page id="p" master="tru"><Grid id="g" size="10,10"><Cell id="c"/></Grid></Page>
)xml",
                                    doc, &err));
    QVERIFY(err.contains(QStringLiteral("master")));
}

void PageLoaderTest::cellDropsShellAndInteractive()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="g" size="100,100" shell="true">
    <Cell id="btn" shell="true" interactive="false"/>
    <Cell id="lab" role="label"/>
    <Cell id="cur" role="tab"/>
    <Cell id="nav" role="tab" openPage="other"/>
  </Grid>
  <Zone id="chip" size="40,20" shell="true"/>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.findGrid(QStringLiteral("g"))->shell, true);
    QCOMPARE(doc.findCell(QStringLiteral("btn"))->shell, false);
    QVERIFY(doc.findCell(QStringLiteral("btn"))->isInteractive());
    QVERIFY(!doc.findCell(QStringLiteral("lab"))->isInteractive());
    QVERIFY(!doc.findCell(QStringLiteral("cur"))->isInteractive());
    QVERIFY(doc.findCell(QStringLiteral("nav"))->isInteractive());
    QCOMPARE(doc.findZone(QStringLiteral("chip"))->shell, true);
    const QString text = QString::fromUtf8(PageWriter::toBytes(doc));
    QVERIFY(!text.contains(QStringLiteral("interactive")));
    QVERIFY(text.contains(QStringLiteral("shell=\"true\"")));
    for (const QString& line : text.split(QLatin1Char('\n'))) {
        if (line.contains(QLatin1String("<Cell"))) {
            QVERIFY(!line.contains(QLatin1String("shell=")));
        }
    }
}

void PageLoaderTest::keyboardMainOpensDrawer()
{
    PageDocument doc;
    QString err;
    const QString path = QStringLiteral(GAZER_SOURCE_DIR)
                         + QStringLiteral("/resources/layouts/example_keyboard.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids.size(), 4);
    QCOMPARE(doc.findGrid(QStringLiteral("board"))->layers, QVector<int>({1}));
    QCOMPARE(doc.findGrid(QStringLiteral("board_shift"))->layers, QVector<int>({2}));
    QCOMPARE(doc.findGrid(QStringLiteral("board"))->subGrids[0].layers, QVector<int>({1}));
    QCOMPARE(doc.findGrid(QStringLiteral("board_shift"))->subGrids[0].layers, QVector<int>({2}));
    QCOMPARE(doc.findGrid(QStringLiteral("board_sym"))->layers, QVector<int>({3}));
    QCOMPARE(doc.findGrid(QStringLiteral("board_sym_shift"))->layers, QVector<int>({4}));
    const PageCell* shift = doc.findCell(QStringLiteral("shift"));
    const PageCell* sym = doc.findCell(QStringLiteral("sym"));
    QVERIFY(shift);
    QVERIFY(sym);
    QCOMPARE(shift->actions[0].type, PageActionType::ShowLayers);
    QCOMPARE(shift->actions[0].layers, QVector<int>({2}));
    QCOMPARE(sym->actions[0].layers, QVector<int>({3}));
    const PageZone* z = doc.findZone(QStringLiteral("edge_main"));
    QVERIFY(z);
    QCOMPARE(z->layers, (QVector<int>{1, 2, 3, 4}));
    QVERIFY(z->actions.size() >= 2);
    QCOMPARE(z->actions.last().type, PageActionType::ShowLayers);
    QCOMPARE(z->actions.last().layers, (QVector<int>{1, 2}));
}

void PageLoaderTest::loadComposePage()
{
    PageDocument doc;
    QString err;
    const QString path =
        QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/compose.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.id, QStringLiteral("compose"));
    QVERIFY(doc.findGrid(QStringLiteral("board")));
    QCOMPARE(doc.findGrid(QStringLiteral("board"))->size.x.unit, PageDim::Unit::Expression);
    QCOMPARE(PageDimParse::token(doc.findGrid(QStringLiteral("board"))->size.x),
             QStringLiteral("1.5*A_ScreenHeight"));
    QVERIFY(doc.findGrid(QStringLiteral("keys")));
    QCOMPARE(doc.findGrid(QStringLiteral("keys"))->rows, 3);
    QCOMPARE(doc.findGrid(QStringLiteral("keys"))->columns, 1);
    QCOMPARE(doc.findGrid(QStringLiteral("keys"))->cells.size(), 0);
    QCOMPARE(doc.findGrid(QStringLiteral("keys"))->subGrids.size(), 3);
    QCOMPARE(doc.findGrid(QStringLiteral("board"))->layers,
             (QVector<int>{1, 2, 3}));
    QCOMPARE(doc.findGrid(QStringLiteral("compose"))->rows, 1);
    const PageGrid* keys = doc.findGrid(QStringLiteral("keys"));
    QVERIFY(keys);
    const std::optional<PageDimParse::StarBand> band =
        PageDimParse::starBandBeforeRow(doc.grids[0], keys->row);
    QVERIFY(band);
    QCOMPARE(band->partsBefore, 8.0);
    QCOMPARE(band->topExpr, QStringLiteral("(A_ScreenHeight-40)*8/12+24"));
    QCOMPARE(doc.findGrid(QStringLiteral("keys"))->layers, (QVector<int>{1}));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_row0"))->layers, QVector<int>({1}));
    QVERIFY(!doc.findGrid(QStringLiteral("keys_shift")));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_sym"))->layers, QVector<int>({2}));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_sym_row0"))->layers, QVector<int>({2}));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_cmd"))->layers, QVector<int>({3}));
    QVERIFY(!doc.findGrid(QStringLiteral("keys_sym_shift")));
    QVERIFY(doc.findCell(QStringLiteral("phrase")));
    QCOMPARE(doc.findCell(QStringLiteral("phrase"))->isInteractive(), false);
    QCOMPARE(doc.findCell(QStringLiteral("phrase"))->textStyle, QStringLiteral("body"));
    QVERIFY(!doc.findCell(QStringLiteral("done")));
    QVERIFY(!doc.findGrid(QStringLiteral("title")));
    QVERIFY(!doc.findCell(QStringLiteral("page_title")));
    QVERIFY(!doc.findCell(QStringLiteral("editPins")));
    QVERIFY(!doc.findGrid(QStringLiteral("sys_vol")));
    QVERIFY(!doc.findCell(QStringLiteral("vol_speech")));
    QVERIFY(!doc.findCell(QStringLiteral("vol_speech_down")));
    QVERIFY(!doc.findCell(QStringLiteral("vol_val")));
    QVERIFY(!doc.findGrid(QStringLiteral("keys_vol")));
    QVERIFY(!doc.findGrid(QStringLiteral("keys_import")));
    QVERIFY(!doc.findCell(QStringLiteral("vol_back")));
    QVERIFY(!doc.findCell(QStringLiteral("cmd_clear")));
    QVERIFY(!doc.findCell(QStringLiteral("cmd_volume")));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_cmd"))->columns, 7);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_import"))->row, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_import"))->col, 5);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_import"))->actions[0].command,
             QStringLiteral("compose.importFile"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_export"))->row, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_export"))->col, 6);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_export"))->actions[0].command,
             QStringLiteral("compose.exportFile"));
    const PageGrid* keysCmd = doc.findGrid(QStringLiteral("keys_cmd"));
    QVERIFY(keysCmd);
    bool trackOnCmd = false;
    for (const PageCell& c : keysCmd->cells) {
        if (c.id == QLatin1String("vol_track")) {
            trackOnCmd = true;
        }
    }
    QVERIFY(trackOnCmd);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_pin"))->row, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_pin"))->col, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_undo"))->row, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_undo"))->col, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_redo"))->row, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_redo"))->col, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_select"))->row, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_select"))->col, 2);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_deselect"))->row, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_deselect"))->col, 3);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_deselect"))->label, QStringLiteral("Deselect"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_deselect"))->icon, QStringLiteral("close"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_deselect"))->actions[0].command,
             QStringLiteral("compose.deselect"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_cut"))->col, 4);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_copy"))->col, 5);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_paste"))->col, 6);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_keys"))->row, 2);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_keys"))->col, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_keys"))->actions[0].type, PageActionType::ShowLayers);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_keys"))->actions[0].layers, QVector<int>({1}));
    QVERIFY(doc.findCell(QStringLiteral("vol_down")));
    QCOMPARE(doc.findCell(QStringLiteral("vol_down"))->row, 2);
    QCOMPARE(doc.findCell(QStringLiteral("vol_down"))->col, 1);
    QCOMPARE(doc.findCell(QStringLiteral("vol_down"))->actions[0].command,
             QStringLiteral("volume.dec"));
    QVERIFY(doc.findCell(QStringLiteral("vol_track")));
    QCOMPARE(doc.findCell(QStringLiteral("vol_track"))->row, 2);
    QCOMPARE(doc.findCell(QStringLiteral("vol_track"))->col, 2);
    QCOMPARE(doc.findCell(QStringLiteral("vol_track"))->role, QStringLiteral("slider"));
    QCOMPARE(doc.findCell(QStringLiteral("vol_track"))->caption, QStringLiteral("volume"));
    QVERIFY(!doc.findCell(QStringLiteral("vol_track"))->isInteractive());
    QVERIFY(!doc.findCell(QStringLiteral("vol_track"))->dwell.scanGrace.has_value());
    QVERIFY(doc.findCell(QStringLiteral("vol_up")));
    QCOMPARE(doc.findCell(QStringLiteral("vol_track"))->colSpan, 4);
    QCOMPARE(doc.findCell(QStringLiteral("vol_up"))->col, 6);
    QCOMPARE(doc.findCell(QStringLiteral("vol_up"))->actions[0].command,
             QStringLiteral("volume.inc"));
    QVERIFY(!doc.findCell(QStringLiteral("cmd_files")));
    QVERIFY(!doc.findCell(QStringLiteral("topic_new")));
    QVERIFY(!doc.findCell(QStringLiteral("delword")));
    QVERIFY(!doc.findGrid(QStringLiteral("actions")));
    QVERIFY(!doc.findGrid(QStringLiteral("edit_keys")));
    QVERIFY(!doc.findGrid(QStringLiteral("speak_keys")));
    QVERIFY(!doc.findGrid(QStringLiteral("chips")));
    QCOMPARE(doc.findGrid(QStringLiteral("compose"))->columns, 1);
    QCOMPARE(doc.findGrid(QStringLiteral("compose"))->rows, 1);
    QCOMPARE(doc.findGrid(QStringLiteral("predict"))->row, 2);
    QCOMPARE(doc.findGrid(QStringLiteral("predict"))->col, 0);
    const PageGrid* phraseGrid = doc.findGrid(QStringLiteral("phrase"));
    QVERIFY(phraseGrid);
    QCOMPARE(phraseGrid->row, 0);
    QCOMPARE(phraseGrid->rowSpan, 1);
    QCOMPARE(phraseGrid->columns, 3);
    QCOMPARE(phraseGrid->columnTracks.size(), 3);
    QVERIFY(phraseGrid->columnTracks.at(0).isStar());
    QVERIFY(!phraseGrid->columnTracks.at(1).isStar());
    QVERIFY(!phraseGrid->columnTracks.at(2).isStar());
    QVERIFY(phraseGrid->style.thickness.has_value());
    QCOMPARE(phraseGrid->style.thickness->first(), 1.0);
    QCOMPARE(doc.findCell(QStringLiteral("phrase"))->col, 0);
    QCOMPARE(doc.findCell(QStringLiteral("phrase"))->colSpan, 1);
    QVERIFY(doc.findCell(QStringLiteral("phrase"))->style.thickness.has_value());
    QCOMPARE(doc.findCell(QStringLiteral("phrase"))->style.thickness->first(), 0.0);
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->col, 1);
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->colSpan, 1);
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->styleId, QStringLiteral("plain"));
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->icon, QStringLiteral("close"));
    QCOMPARE(doc.findCell(QStringLiteral("speak"))->col, 2);
    QCOMPARE(doc.findCell(QStringLiteral("speak"))->colSpan, 1);
    QCOMPARE(doc.findCell(QStringLiteral("speak"))->styleId, QStringLiteral("plain"));
    QCOMPARE(doc.findCell(QStringLiteral("speak"))->icon, QStringLiteral("Speak"));
    QCOMPARE(doc.findCell(QStringLiteral("speak"))->label, QString());
    QVERIFY(!doc.findCell(QStringLiteral("undo")));
    QVERIFY(!doc.findCell(QStringLiteral("redo")));
    QVERIFY(!doc.findCell(QStringLiteral("voices")));
    QVERIFY(!doc.findCell(QStringLiteral("history")));
    QCOMPARE(doc.findGrid(QStringLiteral("phrase"))->col, 0);
    const QVector<int> allLayers{1, 2, 3};
    QCOMPARE(doc.findGrid(QStringLiteral("compose"))->layers, allLayers);
    QCOMPARE(doc.findGrid(QStringLiteral("phrase"))->layers, allLayers);
    QCOMPARE(doc.findGrid(QStringLiteral("predict"))->layers, allLayers);
    QCOMPARE(doc.findGrid(QStringLiteral("board"))->rows, 2);
    QCOMPARE(doc.findGrid(QStringLiteral("keys"))->row, 1);
    QCOMPARE(doc.findGrid(QStringLiteral("rail"))->row, 0);
    QCOMPARE(doc.findGrid(QStringLiteral("soundboard"))->row, 0);
    const PageGrid* stage = doc.findGrid(QStringLiteral("stage"));
    QVERIFY(stage);
    QCOMPARE(stage->rows, 3);
    QCOMPARE(stage->rowTracks.size(), 3);
    QVERIFY(stage->rowTracks.at(0).isStar());
    QCOMPARE(stage->rowTracks.at(1).dim.unit, PageDim::Unit::Pixels);
    QCOMPARE(stage->rowTracks.at(1).dim.value, 96.0);
    QCOMPARE(stage->rowTracks.at(2).dim.unit, PageDim::Unit::Pixels);
    QCOMPARE(stage->rowTracks.at(2).dim.value, 72.0);
    QCOMPARE(doc.findGrid(QStringLiteral("compose"))->row, 1);
    QVERIFY(!doc.findCell(QStringLiteral("actions")));
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->actions[0].command,
             QStringLiteral("compose.clear"));
    QCOMPARE(doc.findCell(QStringLiteral("speak"))->actions[0].command,
             QStringLiteral("compose.speak"));
    QVERIFY(doc.findGrid(QStringLiteral("rail")));
    QVERIFY(doc.findGrid(QStringLiteral("soundboard")));
    QVERIFY(doc.findCell(QStringLiteral("cmd_undo")));
    QVERIFY(!doc.findCell(QStringLiteral("pin")));
    QVERIFY(!doc.findCell(QStringLiteral("cmd_edit")));
    QCOMPARE(doc.findCell(QStringLiteral("edit"))->label, QStringLiteral("Edit"));
    QCOMPARE(doc.findCell(QStringLiteral("edit"))->icon, QStringLiteral("edit"));
    QVERIFY(doc.findCell(QStringLiteral("edit"))->actions.isEmpty());
    QCOMPARE(doc.findCell(QStringLiteral("edit"))->row, 0);
    QCOMPARE(doc.findCell(QStringLiteral("edit"))->col, 0);
    QVERIFY(!doc.findCell(QStringLiteral("cmd_actions")));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_pin"))->actions[0].command,
             QStringLiteral("compose.pin"));
    QVERIFY(doc.findCell(QStringLiteral("cmd_voice")));
    QVERIFY(doc.findCell(QStringLiteral("cmd_history")));
    const PageCell* delivery = doc.findCell(QStringLiteral("delivery"));
    QVERIFY(delivery);
    QCOMPARE(delivery->label, QStringLiteral("Actions"));
    QCOMPARE(delivery->icon, QStringLiteral("graphicEq"));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_row2"))->row, 2);
    QCOMPARE(delivery->row, 0);
    QCOMPARE(delivery->col, 0);
    QCOMPARE(delivery->colSpan, 1);
    QCOMPARE(delivery->actions[0].type, PageActionType::ShowLayers);
    QCOMPARE(delivery->actions[0].layers, QVector<int>({3}));
    QVERIFY(!doc.findCell(QStringLiteral("delivery_s")));
    QVERIFY(doc.findCell(QStringLiteral("delivery_sym")));
    QVERIFY(!doc.findCell(QStringLiteral("delivery_ss")));
    QVERIFY(doc.findGrid(QStringLiteral("keys_cmd")));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_cmd"))->layers, QVector<int>({3}));
    QCOMPARE(doc.findGrid(QStringLiteral("keys_cmd"))->row, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_select"))->actions[0].command,
             QStringLiteral("compose.selectAll"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_style"))->actions[0].command,
             QStringLiteral("compose.openStyles"));
    QVERIFY(!doc.findGrid(QStringLiteral("keys_style")));
    QVERIFY(doc.findCell(QStringLiteral("cmd_tag")));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_tag"))->label, QStringLiteral("Tag"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_tag"))->icon, QStringLiteral("sell"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_tag"))->row, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_tag"))->col, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_tag"))->colSpan, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_tag"))->actions[0].command,
             QStringLiteral("compose.openTags"));
    QCOMPARE(doc.findCell(QStringLiteral("cmd_undo"))->col, 0);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_style"))->col, 2);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_style"))->colSpan, 1);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_voice"))->col, 3);
    QCOMPARE(doc.findCell(QStringLiteral("cmd_history"))->col, 4);
    for (const PageCell& c : keysCmd->cells) {
        if (c.role == QLatin1String("slider")) {
            continue;
        }
        QVERIFY2(!c.icon.isEmpty(), qPrintable(c.id));
    }
    QVERIFY(!doc.findGrid(QStringLiteral("keys_tags")));
    QVERIFY(!doc.findCell(QStringLiteral("tags")));
    QVERIFY(doc.findCell(QStringLiteral("speak")));
    QCOMPARE(doc.findCell(QStringLiteral("sym"))->icon, QStringLiteral("numbers"));
    const auto winTab = [](const PageGrid& g) {
        for (const PageCell& c : g.cells) {
            for (const PageAction& a : c.actions) {
                if (a.command == QLatin1String("tab") || a.command == QLatin1String("leftWin")) {
                    return c.id;
                }
            }
        }
        return QString();
    };
    for (const char* gid : {"keys", "keys_sym", "keys_cmd"}) {
        const PageGrid* g = doc.findGrid(QLatin1String(gid));
        QVERIFY2(g, gid);
        QVERIFY2(winTab(*g).isEmpty(), qPrintable(winTab(*g)));
        for (const PageGrid& sub : g->subGrids) {
            QVERIFY2(winTab(sub).isEmpty(), qPrintable(winTab(sub)));
        }
    }
    for (const char* gid : {"keys_row0", "keys_row1", "keys_row2", "keys_sym_row0", "keys_sym_row1",
                            "keys_sym_row2"}) {
        const PageGrid* row = doc.findGrid(QLatin1String(gid));
        QVERIFY2(row, gid);
        QCOMPARE(row->rows, 1);
        QCOMPARE(row->columns, row->cells.size());
        for (int i = 0; i < row->cells.size(); ++i) {
            QCOMPARE(row->cells.at(i).row, 0);
            QCOMPARE(row->cells.at(i).col, i);
            QCOMPARE(row->cells.at(i).colSpan, 1);
        }
    }
    const PageGrid* letterRow = doc.findGrid(QStringLiteral("keys_row0"));
    QVERIFY(letterRow);
    const PageCell* qKey = &letterRow->cells.at(1);
    QVERIFY(qKey);
    QCOMPARE(qKey->label, QString());
    QCOMPARE(qKey->icon, QString());
    QCOMPARE(qKey->actions[0].type, PageActionType::Send);
    QCOMPARE(qKey->actions[0].sendKey, QStringLiteral("q"));
    QCOMPARE(qKey->actions[0].shiftSendKey, QString());
    QCOMPARE(qKey->col, 1);
    QCOMPARE(qKey->colSpan, 1);
    const PageCell* pKey = &letterRow->cells.at(10);
    const PageCell* minus = doc.findCell(QStringLiteral("minus"));
    const PageCell* bksp = doc.findCell(QStringLiteral("bksp"));
    QVERIFY(pKey);
    QVERIFY(minus);
    QVERIFY(bksp);
    QCOMPARE(minus->col, pKey->col + pKey->colSpan);
    QCOMPARE(bksp->col, minus->col + minus->colSpan);
    QCOMPARE(minus->colSpan, 1);
    QCOMPARE(minus->label, QString());
    QCOMPARE(minus->actions[0].sendKey, QStringLiteral("-"));
    QCOMPARE(minus->actions[0].shiftSendKey, QStringLiteral("_"));
    const PageGrid* homeRow = doc.findGrid(QStringLiteral("keys_row1"));
    QVERIFY(homeRow);
    const PageCell* lKey = &homeRow->cells.at(9);
    const PageCell* semi = doc.findCell(QStringLiteral("semicolon"));
    const PageCell* quote = doc.findCell(QStringLiteral("quote"));
    const PageCell* wordBksp = doc.findCell(QStringLiteral("bksp_word"));
    QVERIFY(lKey);
    QVERIFY(semi);
    QVERIFY(quote);
    QVERIFY(wordBksp);
    QCOMPARE(semi->col, lKey->col + lKey->colSpan);
    QCOMPARE(quote->col, semi->col + semi->colSpan);
    QCOMPARE(wordBksp->col, quote->col + quote->colSpan);
    QCOMPARE(semi->colSpan, 1);
    QCOMPARE(quote->colSpan, 1);
    QCOMPARE(wordBksp->colSpan, 1);
    QCOMPARE(semi->actions[0].sendKey, QStringLiteral(";"));
    QCOMPARE(semi->actions[0].shiftSendKey, QStringLiteral(":"));
    QCOMPARE(quote->actions[0].sendKey, QStringLiteral("'"));
    QCOMPARE(quote->actions[0].shiftSendKey, QStringLiteral("\""));
    QCOMPARE(wordBksp->actions[0].command, QStringLiteral("compose.deleteWord"));
    const PageGrid* bottomRow = doc.findGrid(QStringLiteral("keys_row2"));
    QVERIFY(bottomRow);
    const PageCell* mKey = &bottomRow->cells.at(9);
    const PageCell* comma = doc.findCell(QStringLiteral("comma"));
    const PageCell* period = doc.findCell(QStringLiteral("period"));
    QVERIFY(mKey);
    QVERIFY(comma);
    QVERIFY(period);
    QCOMPARE(comma->col, mKey->col + mKey->colSpan);
    QCOMPARE(period->col, comma->col + comma->colSpan);
    QCOMPARE(comma->colSpan, 1);
    QCOMPARE(period->colSpan, 1);
    const PageCell* vKey = &bottomRow->cells.at(5);
    const PageCell* bKey = &bottomRow->cells.at(7);
    const PageCell* space = doc.findCell(QStringLiteral("space"));
    QVERIFY(vKey);
    QVERIFY(bKey);
    QVERIFY(space);
    QCOMPARE(space->col, vKey->col + vKey->colSpan);
    QCOMPARE(bKey->col, space->col + space->colSpan);
    const PageCell* shift = doc.findCell(QStringLiteral("shift"));
    const PageCell* sym = doc.findCell(QStringLiteral("sym"));
    QVERIFY(shift);
    QVERIFY(sym);
    QCOMPARE(shift->actions[0].type, PageActionType::Command);
    QCOMPARE(shift->actions[0].command, QStringLiteral("leftShift"));
    QCOMPARE(shift->activeState, QStringLiteral("mod.shift"));
    QCOMPARE(sym->col, 1);
    QCOMPARE(sym->colSpan, 1);
    QCOMPARE(sym->actions[0].layers, QVector<int>({2}));
    QVERIFY(usesRapidDwell(shift->actions, shift->phases));
    QCOMPARE(comma->actions[0].sendKey, QStringLiteral(","));
    QCOMPARE(comma->actions[0].shiftSendKey, QStringLiteral("!"));
    QCOMPARE(period->actions[0].sendKey, QStringLiteral("."));
    QCOMPARE(period->actions[0].shiftSendKey, QStringLiteral("?"));
    QVERIFY(!doc.findCell(QStringLiteral("chip_0")));
    QVERIFY(!doc.findCell(QStringLiteral("chip_11")));
}

void PageLoaderTest::findCellMutateDoesNotShareCopy()
{
    PageDocument doc;
    QString err;
    const QString path =
        QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/compose.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.findCell(QStringLiteral("delivery"))->label, QStringLiteral("Actions"));
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->label, QString());
    QCOMPARE(doc.findGrid(QStringLiteral("phrase"))->cells.size(), 3);

    PageDocument copy = doc;
    PageCell* delivery = copy.findCell(QStringLiteral("delivery"));
    QVERIFY(delivery);
    delivery->label = QStringLiteral("Save");
    delivery->actions.clear();
    PageCell* clear = copy.findCell(QStringLiteral("clear"));
    QVERIFY(clear);
    clear->label = QStringLiteral("Color");
    PageGrid* phrase = copy.findGrid(QStringLiteral("phrase"));
    QVERIFY(phrase);
    phrase->cells.clear();
    phrase->rows = 2;

    QCOMPARE(doc.findCell(QStringLiteral("delivery"))->label, QStringLiteral("Actions"));
    QCOMPARE(doc.findCell(QStringLiteral("delivery"))->actions[0].type, PageActionType::ShowLayers);
    QCOMPARE(doc.findCell(QStringLiteral("delivery"))->actions[0].layers, QVector<int>({3}));
    QCOMPARE(doc.findCell(QStringLiteral("clear"))->label, QString());
    QCOMPARE(doc.findGrid(QStringLiteral("phrase"))->cells.size(), 3);
    QCOMPARE(doc.findGrid(QStringLiteral("phrase"))->rows, 1);
}

void PageLoaderTest::loadMainPage()
{
    PageDocument doc;
    QString err;
    const QString path =
        QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/main.xml");
    QVERIFY2(PageLoader::loadFromFile(path, doc, &err), qPrintable(err));
    QCOMPARE(doc.id, QStringLiteral("main"));
    QCOMPARE(doc.master, true);
    QCOMPARE(doc.zones.size(), 4);
    QCOMPARE(doc.grids.size(), 3);
    QVERIFY(doc.findZone(QStringLiteral("show")));
    QVERIFY(doc.findZone(QStringLiteral("hide")));
    QCOMPARE(doc.findZone(QStringLiteral("hide"))->layers, (QVector<int>{2, 4}));
    QVERIFY(doc.findZone(QStringLiteral("sleep")));
    QCOMPARE(doc.findZone(QStringLiteral("sleep"))->layers, (QVector<int>{1, 2, 4}));
    const PageZone* rescue = doc.findZone(QStringLiteral("rescue"));
    QVERIFY(rescue);
    QCOMPARE(rescue->anchor, PageAnchor::BottomLeft);
    QCOMPARE(rescue->actions[0].command, QStringLiteral("rescue.reset"));
    QVERIFY(rescue->dwell.activation.has_value());
    QCOMPARE(*rescue->dwell.activation, QVector<int>({600}));
    QVERIFY(doc.findGrid(QStringLiteral("drawer")));
    QVERIFY(doc.findGrid(QStringLiteral("more")));
    QVERIFY(doc.findGrid(QStringLiteral("quit")));
    QCOMPARE(doc.findGrid(QStringLiteral("drawer"))->layers, QVector<int>({2}));
    QCOMPARE(doc.findGrid(QStringLiteral("more"))->layers, QVector<int>({4}));
    QCOMPARE(doc.findGrid(QStringLiteral("quit"))->layers, QVector<int>({3}));
    QCOMPARE(doc.showLayers, QVector<int>({1}));
    QCOMPARE(doc.findGrid(QStringLiteral("drawer"))->cells.size(), 5);
    QCOMPARE(doc.findGrid(QStringLiteral("drawer"))->columns, 5);
    QCOMPARE(doc.findGrid(QStringLiteral("more"))->cells.size(), 8);
    QCOMPARE(doc.findCell(QStringLiteral("open_more"))->actions[0].type, PageActionType::ShowLayers);
    QCOMPARE(doc.findCell(QStringLiteral("open_more"))->actions[0].layers, QVector<int>({4}));
    QCOMPARE(doc.findCell(QStringLiteral("more_back"))->actions[0].layers, QVector<int>({2}));
    QCOMPARE(doc.findCell(QStringLiteral("open_right"))->actions[0].targetId,
             QStringLiteral("uw_qwerty"));
    QCOMPARE(doc.findCell(QStringLiteral("open_pad"))->actions[0].targetId,
             QStringLiteral("uw_qwerty_pad"));
    QCOMPARE(doc.findCell(QStringLiteral("open_gamepad"))->actions[0].targetId,
             QStringLiteral("example_gamepad"));
    QCOMPARE(doc.findCell(QStringLiteral("open_compose"))->actions[0].command,
             QStringLiteral("compose.open"));
    QCOMPARE(doc.zones[0].actions[1].type, PageActionType::ShowLayers);
    QCOMPARE(doc.zones[0].actions[1].layers, QVector<int>({2}));
    QVERIFY(doc.zones[0].suspendExempt);
    QVERIFY(doc.zones[1].suspendExempt);
    QVERIFY(doc.zones[2].suspendExempt);
    const PageCell* pause = nullptr;
    for (const PageCell& c : doc.findGrid(QStringLiteral("drawer"))->cells) {
        if (c.id == QLatin1String("dwell_suspend")) {
            pause = &c;
        }
    }
    QVERIFY(pause);
    QVERIFY(pause->suspendExempt);
    QCOMPARE(pause->actions[0].command, QStringLiteral("toggleDwellSuspend"));
    QCOMPARE(doc.findGrid(QStringLiteral("quit"))->cells[0].isInteractive(), false);
    QVERIFY(doc.findGrid(QStringLiteral("drawer"))->shell);
    QVERIFY(doc.findGrid(QStringLiteral("quit"))->shell);
    QVERIFY(doc.zones[0].shell);
}

void PageLoaderTest::pageWriterRoundTripMain()
{
    PageDocument src;
    QString err;
    const QString path =
        QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/main.xml");
    QVERIFY2(PageLoader::loadFromFile(path, src, &err), qPrintable(err));
    const QByteArray xml = PageWriter::toBytes(src);
    PageDocument dst;
    QVERIFY2(PageLoader::loadFromXml(xml, dst, &err), qPrintable(err));
    QCOMPARE(dst.id, src.id);
    QCOMPARE(dst.master, src.master);
    QCOMPARE(dst.grids.size(), src.grids.size());
    QCOMPARE(dst.zones.size(), src.zones.size());
    QCOMPARE(dst.findZone(QStringLiteral("show")) != nullptr, true);
    QCOMPARE(dst.findGrid(QStringLiteral("drawer")) != nullptr, true);
    QCOMPARE(dst.findGrid(QStringLiteral("drawer"))->layers, QVector<int>({2}));
    QCOMPARE(dst.findGrid(QStringLiteral("quit"))->layers, QVector<int>({3}));
    const QString roundText = QString::fromUtf8(xml);
    QVERIFY(!roundText.contains(QStringLiteral("chrome=")));
}

void PageLoaderTest::starRowHeightsRoundTrip()
{
    PageDocument src;
    src.id = QStringLiteral("p");
    PageGrid g;
    g.id = QStringLiteral("g");
    g.rows = 3;
    g.columns = 1;
    g.rowTracks = starTracks({1.0, 2.0, 2.0});
    src.grids.push_back(g);
    const QByteArray xml = PageWriter::toBytes(src);
    QVERIFY(QString::fromUtf8(xml).contains(QStringLiteral("rowHeights=\"*,2*,2*\"")));
    QString err;
    PageDocument dst;
    QVERIFY2(PageLoader::loadFromXml(xml, dst, &err), qPrintable(err));
    QCOMPARE(PageDimParse::tokenList(dst.grids[0].rowTracks), QStringLiteral("*,2*,2*"));
}

void PageLoaderTest::trackSizesRoundTrip()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="g" rows="3" columns="3"
        rowHeights="80px,*,120" columnWidths="200,2*,*">
    <Cell id="c" label="X"/>
  </Grid>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids[0].rowTracks.size(), 3);
    QCOMPARE(doc.grids[0].rowTracks[0].dim.unit, PageDim::Unit::Pixels);
    QCOMPARE(doc.grids[0].rowTracks[0].dim.value, 80.0);
    QCOMPARE(doc.grids[0].rowTracks[1].kind, PageTrackSize::Kind::Star);
    QCOMPARE(doc.grids[0].columnTracks[1].star, 2.0);
    PageDocument written;
    const QByteArray out = PageWriter::toBytes(doc);
    QVERIFY2(PageLoader::loadFromXml(out, written, &err), qPrintable(err));
    QCOMPARE(PageDimParse::tokenList(written.grids[0].rowTracks), QStringLiteral("80,*,120"));
    QCOMPARE(PageDimParse::tokenList(written.grids[0].columnTracks), QStringLiteral("200,2*,*"));
    QVERIFY(QString::fromUtf8(out).contains(QStringLiteral("rowHeights=")));
    QVERIFY(QString::fromUtf8(out).contains(QStringLiteral("columnWidths=")));
    QVERIFY(!QString::fromUtf8(out).contains(QStringLiteral("columnWeights")));
}

void PageLoaderTest::flowBoxOmitsIndexes()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Row id="keys" columns="3" gap="4">
    <Button label="q" send="q"/>
    <Button label="w" send="w"/>
    <Button label="e" send="e"/>
  </Row>
  <Column id="stack" rows="2" padding="8">
    <Label label="Title" textStyle="title"/>
    <Button bind="dwellSuspend" command="toggleDwellSuspend"/>
  </Column>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.grids[0].flow, PageFlow::Row);
    QCOMPARE(doc.grids[0].cells[2].col, 2);
    QCOMPARE(doc.grids[0].cells[0].role, QString());
    QVERIFY(!doc.grids[0].cells[0].authoredId);
    QCOMPARE(doc.grids[1].flow, PageFlow::Column);
    QCOMPARE(doc.grids[1].marginPx, 8);
    QCOMPARE(doc.grids[1].cells[0].role, QStringLiteral("label"));
    QCOMPARE(doc.grids[1].cells[0].row, 0);
    QCOMPARE(doc.grids[1].cells[1].row, 1);
    QCOMPARE(doc.grids[1].cells[1].activeState, QStringLiteral("dwellSuspend"));
    QVERIFY(doc.grids[1].cells[1].suspendExempt);
    const QString written = QString::fromUtf8(PageWriter::toBytes(doc));
    QVERIFY(written.contains(QStringLiteral("<Row")));
    QVERIFY(written.contains(QStringLiteral("<Button")));
    QVERIFY(written.contains(QStringLiteral("<Label")));
    QVERIFY(written.contains(QStringLiteral("padding=\"8\"")));
    QVERIFY(written.contains(QStringLiteral("bind=\"dwellSuspend\"")));
    QVERIFY(!written.contains(QStringLiteral("id=\"q\"")));
    PageDocument again;
    QVERIFY2(PageLoader::loadFromXml(written.toUtf8(), again, &err), qPrintable(err));
    QCOMPARE(again.grids[0].cells[2].col, 2);
    QCOMPARE(again.grids[1].cells[1].row, 1);
}

void PageLoaderTest::gridSpanIsColumnSpan()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="board" rows="4" columns="6">
    <Row id="title" span="6" columns="2">
      <Label label="Title"/>
      <Button label="Close"/>
    </Row>
    <Card id="body" row="1" span="5" rows="2">
      <Label label="A"/>
    </Card>
  </Grid>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.findGrid(QStringLiteral("title"))->colSpan, 6);
    QCOMPARE(doc.findGrid(QStringLiteral("title"))->row, 0);
    QCOMPARE(doc.findGrid(QStringLiteral("body"))->colSpan, 5);
    QCOMPARE(doc.findGrid(QStringLiteral("body"))->row, 1);
    const QString path = QStringLiteral(GAZER_SOURCE_DIR) + QStringLiteral("/resources/layouts/main_settings_defaults.xml");
    PageDocument defaults;
    QVERIFY2(PageLoader::loadFromFile(path, defaults, &err), qPrintable(err));
    QCOMPARE(defaults.findGrid(QStringLiteral("titlebar"))->colSpan, 6);
    QCOMPARE(defaults.findGrid(QStringLiteral("scroller"))->colSpan, 5);
    const QString headPath = QStringLiteral(GAZER_SOURCE_DIR)
                             + QStringLiteral("/resources/layouts/main_settings_head_pose.xml");
    PageDocument head;
    QVERIFY2(PageLoader::loadFromFile(headPath, head, &err), qPrintable(err));
    QCOMPARE(head.findGrid(QStringLiteral("sec_preview"))->colSpan, 8);
    QCOMPARE(head.findGrid(QStringLiteral("sec_maps"))->col, 8);
    QCOMPARE(head.findGrid(QStringLiteral("sec_maps"))->colSpan, 8);
}

void PageLoaderTest::unnamedButtonGetsSlotId()
{
    const QByteArray xml = R"xml(
<Page id="p">
  <Grid id="board" rows="1" columns="1">
    <Button label="Go" command="resumeDwell"/>
  </Grid>
</Page>
)xml";
    PageDocument doc;
    QString err;
    QVERIFY2(PageLoader::loadFromXml(xml, doc, &err), qPrintable(err));
    QCOMPARE(doc.findCell(QStringLiteral("board/0,0"))->label, QStringLiteral("Go"));
    QVERIFY(!doc.findCell(QStringLiteral("board/0,0"))->authoredId);
    QVERIFY(!QString::fromUtf8(PageWriter::toBytes(doc)).contains(QStringLiteral("id=\"board/0,0\"")));
}

void PageLoaderTest::sessionKeyPrefixedAfterPageId()
{
    PageTarget t;
    t.pageId = QStringLiteral("main");
    t.id = QStringLiteral("sleep");
    QCOMPARE(sessionKey(t), QStringLiteral("main/sleep"));
    t.pageId.clear();
    QCOMPARE(sessionKey(t), QStringLiteral("sleep"));
}

void PageLoaderTest::catalogUserCopyWinsPath()
{
    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString shipped = tmp.path() + QStringLiteral("/shipped");
    const QString user = tmp.path() + QStringLiteral("/user");
    QVERIFY(QDir().mkpath(shipped));
    QVERIFY(QDir().mkpath(user));
    auto write = [](const QString& path, const QString& body) {
        QFile f(path);
        if (!f.open(QIODevice::WriteOnly | QIODevice::Text)) {
            return false;
        }
        return f.write(body.toUtf8()) > 0;
    };
    QVERIFY(write(shipped + QStringLiteral("/kb.xml"),
                  QStringLiteral("<Page id=\"kb\" name=\"Shipped\"><Grid id=\"g\"/></Page>")));
    QCOMPARE(PageCatalog::resolvePath(QStringLiteral("kb"), user, shipped),
             QDir(shipped).filePath(QStringLiteral("kb.xml")));
    QVERIFY(write(user + QStringLiteral("/kb.xml"),
                  QStringLiteral("<Page id=\"kb\" name=\"User\"><Grid id=\"g\"/></Page>")));
    QCOMPARE(PageCatalog::resolvePath(QStringLiteral("kb"), user, shipped),
             QDir(user).filePath(QStringLiteral("kb.xml")));
}

void PageLoaderTest::catalogMarksInlinedHostPages()
{
    QTemporaryDir tmp;
    QVERIFY(tmp.isValid());
    const QString dir = tmp.path();
    auto write = [](const QString& path, const QString& body) {
        QFile f(path);
        if (!f.open(QIODevice::WriteOnly | QIODevice::Text)) {
            return false;
        }
        return f.write(body.toUtf8()) > 0;
    };
    QVERIFY(write(dir + QStringLiteral("/host.xml"), QStringLiteral(
        "<Page id=\"host\" name=\"Host\">"
        "<Grid id=\"board\" size=\"100,100\">"
        "<SubGrid id=\"body\" src=\"speed\"/>"
        "<Cell id=\"t\" hostPage=\"theme\"/>"
        "</Grid></Page>")));
    QVERIFY(write(dir + QStringLiteral("/speed.xml"),
                  QStringLiteral("<Page id=\"speed\" name=\"Speed\"><Grid id=\"g\"/></Page>")));
    QVERIFY(write(dir + QStringLiteral("/theme.xml"),
                  QStringLiteral("<Page id=\"theme\" name=\"Theme\"><Grid id=\"g\"/></Page>")));
    QVERIFY(write(dir + QStringLiteral("/hub.xml"),
                  QStringLiteral("<Page id=\"hub\" name=\"Hub\"><Grid id=\"g\"/></Page>")));
    PageCatalog cat;
    cat.setDirectory(dir);
    QCOMPARE(cat.scan(), 4);
    QVERIFY(cat.isInlined(QStringLiteral("speed")));
    QVERIFY(cat.isInlined(QStringLiteral("theme")));
    QVERIFY(!cat.isInlined(QStringLiteral("host")));
    QVERIFY(!cat.isInlined(QStringLiteral("hub")));
}

QObject* createPageLoaderTest()
{
    return new PageLoaderTest;
}

#include "PageLoaderTest.moc"
