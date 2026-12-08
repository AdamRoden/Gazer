#include "assist/ComboMouseHit.h"
#include "assist/LookToMap.h"
#include "assist/LtsMenu.h"
#include "ui/LookToPiePreview.h"
#include "assist/LtsScrollMode.h"
#include "assist/LtsSpeed.h"
#include "input/PixelScroller.h"

#include <QtTest>

using namespace gazer;

class LookToScrollTest final : public QObject {
    Q_OBJECT

private slots:
    void speedLadder();
    void falloffEaseAndHysteresis();
    void axisAccelReset();
    void scrollModeCycle();
    void pieActionsFromHit();
    void ltsRegionOrders();
    void pieLayoutCountAndOrder();
    void piePreviewPlaces();
    void wheelLeftoverQuantize();
    void highResWheelClassNames();
    void analogGainRings();
};

void LookToScrollTest::speedLadder()
{
    QCOMPARE(snapLtsSpeed(3.2), 4.0);
    QCOMPARE(snapLtsSpeed(0.7), 0.5);
    QCOMPARE(snapLtsSpeed(0.8), 1.0);
    QCOMPARE(snapLtsSpeed(2.0), 2.0);
    QCOMPARE(snapLtsSpeed(1.0), 1.0);
    QCOMPARE(snapLtsSpeed(0.5), 0.5);
    QCOMPARE(nudgeLtsSpeed(4.0, +1), 8.0);
    QCOMPARE(nudgeLtsSpeed(4.0, -1), 2.0);
    QCOMPARE(nudgeLtsSpeed(2.0, -1), 1.0);
    QCOMPARE(nudgeLtsSpeed(1.0, -1), 0.5);
    QCOMPARE(nudgeLtsSpeed(0.5, -1), 0.5);
    QCOMPARE(nudgeLtsSpeed(8.0, +1), 8.0);
    QCOMPARE(snapLtsSpeed(50.0), 8.0);
    QCOMPARE(snapLtsSpeed(20.0), 8.0);
}

void LookToScrollTest::falloffEaseAndHysteresis()
{
    QCOMPARE(easeLtsFalloff(0.0), 0.0);
    QCOMPARE(easeLtsFalloff(1.0), 1.0);
    QCOMPARE(easeLtsFalloff(0.5), 0.5);
    QVERIFY(easeLtsFalloff(0.2) > 0.19);
    QCOMPARE(ltsDeadzoneHysteresisPx(110), 27);
    QCOMPARE(ltsDeadzoneHysteresisPx(20), 16);
    QCOMPARE(ltsDeadzoneHysteresisPx(400), 40);
    QVERIFY(!ltsKeepScrolling(false, 110.0, 110));
    QVERIFY(ltsKeepScrolling(false, 110.1, 110));
    QVERIFY(ltsKeepScrolling(true, 90.0, 110));
    QVERIFY(!ltsKeepScrolling(true, 83.0, 110));
    QVERIFY(kLtsMinEngagedPxPerSec >= 12.0);
}

void LookToScrollTest::axisAccelReset()
{
    QCOMPARE(ltsDeadzoneHysteresisPx(80), 20);
    QVERIFY(!ltsAxisAccelActive(0.0, 80));
    QVERIFY(!ltsAxisAccelActive(20.0, 80));
    QVERIFY(ltsAxisAccelActive(20.1, 80));
    QVERIFY(ltsAxisAccelActive(-21.0, 80));

    double sec = 1.5;
    stepLtsAxisAccelSec(sec, false, true, 0.016);
    QCOMPARE(sec, 0.0);

    sec = 1.5;
    stepLtsAxisAccelSec(sec, true, false, 0.016);
    QCOMPARE(sec, 1.5);

    stepLtsAxisAccelSec(sec, true, true, 0.5);
    QCOMPARE(sec, 2.0);
}

void LookToScrollTest::scrollModeCycle()
{
    QCOMPARE(cycleLtsScrollMode(LtsScrollMode::Vertical), LtsScrollMode::Horizontal);
    QCOMPARE(cycleLtsScrollMode(LtsScrollMode::Horizontal), LtsScrollMode::Both);
    QCOMPARE(cycleLtsScrollMode(LtsScrollMode::Both), LtsScrollMode::Vertical);
    QCOMPARE(ltsScrollModeFromInt(-1), LtsScrollMode::Vertical);
    QCOMPARE(ltsScrollModeFromInt(99), LtsScrollMode::Both);
    QCOMPARE(QLatin1String(ltsScrollModeIcon(LtsScrollMode::Vertical)),
             QLatin1String("lookToScrollVertical"));
    QCOMPARE(QLatin1String(ltsScrollModeIcon(LtsScrollMode::Horizontal)),
             QLatin1String("lookToScrollHorizontal"));
    QCOMPARE(QLatin1String(ltsScrollModeIcon(LtsScrollMode::Both)),
             QLatin1String("lookToScroll"));

    double v = 3.0;
    double h = 4.0;
    applyLtsScrollMode(LtsScrollMode::Vertical, v, h);
    QCOMPARE(v, 3.0);
    QCOMPARE(h, 0.0);
    v = 3.0;
    h = 4.0;
    applyLtsScrollMode(LtsScrollMode::Horizontal, v, h);
    QCOMPARE(v, 0.0);
    QCOMPARE(h, 4.0);
    v = 3.0;
    h = 4.0;
    applyLtsScrollMode(LtsScrollMode::Both, v, h);
    QCOMPARE(v, 3.0);
    QCOMPARE(h, 4.0);
}

void LookToScrollTest::pieActionsFromHit()
{
    const QPointF o(0, 0);
    auto at = [&](double x, double y) {
        return ComboMouseHit::hit(QPointF(x, y), o, 40, 70, 120);
    };
    const auto top = at(0, -100);
    QCOMPARE(ltsMenuActionFromHit(top.band, top.wedge), LtsMenuAction::Faster);
    const auto right = at(100, 40);
    QCOMPARE(ltsMenuActionFromHit(right.band, right.wedge), LtsMenuAction::Reset);
    const auto bottom = at(0, 100);
    QCOMPARE(ltsMenuActionFromHit(bottom.band, bottom.wedge), LtsMenuAction::Quit);
    const auto left = at(-100, 0);
    QCOMPARE(ltsMenuActionFromHit(left.band, left.wedge), LtsMenuAction::CycleMode);
    const auto topLeft = at(-70, -70);
    QCOMPARE(ltsMenuActionFromHit(topLeft.band, topLeft.wedge), LtsMenuAction::Slower);
    QCOMPARE(ltsMenuActionFromHit(ComboMouseHit::Band::Deadzone, 0), LtsMenuAction::None);
    QCOMPARE(ltsMenuActionFromHit(ComboMouseHit::Band::Drift, 0), LtsMenuAction::None);
    QCOMPARE(ltsMenuActionFromHit(ComboMouseHit::Band::None, 0), LtsMenuAction::None);
    QCOMPARE(QLatin1String(ltsMenuActionId(LtsMenuAction::Resume)), QLatin1String("resume"));
    QCOMPARE(QLatin1String(ltsMenuActionId(LtsMenuAction::Edit)), QLatin1String("edit"));
    QCOMPARE(ltsMenuActionFromId(QStringLiteral("cycle")), LtsMenuAction::CycleMode);
    QCOMPARE(ltsMenuActionFromId(QStringLiteral("edit")), LtsMenuAction::Edit);
    QCOMPARE(ltsMenuActionFromId(QStringLiteral("nope")), LtsMenuAction::None);

    const LookToPieLayout pie = defaultLookToPieLayout();
    const char* icons[ComboMouseHit::kMaxWedgeCount] = {};
    fillLtsSliceIcons(LtsScrollMode::Horizontal, pie, icons);
    int cycle = -1;
    int quit = -1;
    int reset = -1;
    for (int i = 0; i < pie.count; ++i) {
        if (pie.buttons[i] == LtsMenuAction::CycleMode) {
            cycle = i;
        }
        if (pie.buttons[i] == LtsMenuAction::Quit) {
            quit = i;
        }
        if (pie.buttons[i] == LtsMenuAction::Reset) {
            reset = i;
        }
    }
    QVERIFY(cycle >= 0 && quit >= 0 && reset >= 0);
    QCOMPARE(QLatin1String(icons[cycle]), QLatin1String("lookToScrollHorizontal"));
    QCOMPARE(QLatin1String(icons[quit]), QLatin1String("close"));
    QCOMPARE(QLatin1String(icons[reset]), QLatin1String("cycle"));
    QCOMPARE(QLatin1String(ltsMenuActionIcon(LtsMenuAction::Resume, LtsScrollMode::Both)),
             QLatin1String("playArrow"));
    QCOMPARE(QLatin1String(ltsMenuActionIcon(LtsMenuAction::Edit, LtsScrollMode::Both)),
             QLatin1String("editSquare"));
}

void LookToScrollTest::ltsRegionOrders()
{
    const QRectF screen(0, 0, 1920, 1080);
    const double dead = 60;
    const double ring = 120;
    const double pieR = 200;
    using A = LtsMenuAction;
    const LookToPieLayout pie = defaultLookToPieLayout();
    struct Case {
        QPointF o;
        double fillStart;
        bool clockwise;
        double span;
        double outer;
    };
    const Case cases[] = {
        {{960, 540}, 0.0, true, 360.0, pieR},
        {{0, 540}, 0.0, true, 180.0, pieR},
        {{1919, 540}, 180.0, true, 180.0, pieR},
        {{960, 0}, 90.0, true, 180.0, pieR},
        {{960, 1079}, 270.0, true, 180.0, pieR},
        {{0, 0}, 90.0, true, 90.0, pieR * 2.0},
        {{1919, 0}, 180.0, true, 90.0, pieR * 2.0},
        {{1919, 1079}, 270.0, true, 90.0, pieR * 2.0},
        {{0, 1079}, 0.0, true, 90.0, pieR * 2.0},
    };
    const A actions[kLookToPieDefaultButtons] = {A::Faster, A::Reset, A::Quit, A::CycleMode,
                                                 A::Slower};
    for (const auto& c : cases) {
        const auto L = makeLtsLayout(c.o, screen, dead, ring, pieR, pie);
        QCOMPARE(L.arcSpanDeg, c.span);
        QCOMPARE(L.pieOuter, c.outer);
        QCOMPARE(L.wedgeCount, pie.count);
        const double sliceDeg = c.span / double(pie.count);
        const double r = (L.ringOuter + L.pieOuter) * 0.5;
        for (int i = 0; i < pie.count; ++i) {
            const double cw = c.clockwise ? c.fillStart + (double(i) + 0.5) * sliceDeg
                                          : c.fillStart - (double(i) + 0.5) * sliceDeg;
            const auto h = ComboMouseHit::hit(ComboMouseHit::pointOnRay(c.o, cw, r), c.o, L);
            QCOMPARE(h.band, ComboMouseHit::Band::Slice);
            QCOMPARE(h.wedge, i);
            QCOMPARE(ltsMenuActionFromHit(h.band, h.wedge, pie), actions[i]);
        }
    }
}

void LookToScrollTest::pieLayoutCountAndOrder()
{
    LookToPieLayout p = defaultLookToPieLayout();
    QCOMPARE(p.count, 5);
    QCOMPARE(p.buttons[0], LtsMenuAction::Faster);
    QCOMPARE(p.buttons[4], LtsMenuAction::Slower);

    lookToPieSetCount(p, 6);
    QCOMPARE(p.count, 6);
    QCOMPARE(p.buttons[5], LtsMenuAction::Resume);
    QVERIFY(!lookToPieContains(p, LtsMenuAction::Edit, p.count));

    lookToPieSetCount(p, 7);
    QCOMPARE(p.count, 7);
    QCOMPARE(p.buttons[5], LtsMenuAction::Resume);
    QCOMPARE(p.buttons[6], LtsMenuAction::Edit);

    lookToPieSetCount(p, 4);
    QCOMPARE(p.count, 4);
    QCOMPARE(p.buttons[0], LtsMenuAction::Faster);
    QCOMPARE(p.buttons[3], LtsMenuAction::CycleMode);

    lookToPieSetCount(p, 3);
    QCOMPARE(p.count, 3);
    QCOMPARE(p.buttons[0], LtsMenuAction::Faster);
    QCOMPARE(p.buttons[1], LtsMenuAction::Reset);
    QCOMPARE(p.buttons[2], LtsMenuAction::Quit);
    lookToPieSetCount(p, 2);
    QCOMPARE(p.count, kLookToPieMinButtons);

    p = defaultLookToPieLayout();
    p.buttons[0] = LtsMenuAction::None;
    p.buttons[1] = LtsMenuAction::Faster;
    p.buttons[2] = LtsMenuAction::Faster;
    clampLookToPieLayout(p);
    QCOMPARE(p.buttons[0], LtsMenuAction::Faster);
    QVERIFY(p.buttons[1] != LtsMenuAction::Faster);
    QVERIFY(p.buttons[2] != p.buttons[1]);

    LookToPieLayout custom = defaultLookToPieLayout();
    lookToPieSetCount(custom, 6);
    custom.buttons[0] = LtsMenuAction::Resume;
    custom.buttons[1] = LtsMenuAction::Edit;
    custom.buttons[2] = LtsMenuAction::Quit;
    custom.buttons[3] = LtsMenuAction::Faster;
    custom.buttons[4] = LtsMenuAction::Slower;
    custom.buttons[5] = LtsMenuAction::Reset;
    clampLookToPieLayout(custom);
    const QRectF screen(0, 0, 1920, 1080);
    const QPointF o(960, 540);
    const auto L = makeLtsLayout(o, screen, 60, 120, 200, custom);
    QCOMPARE(L.wedgeCount, 6);
    const double r = (L.ringOuter + L.pieOuter) * 0.5;
    const double sliceDeg = 360.0 / 6.0;
    const LtsMenuAction expect[6] = {LtsMenuAction::Resume, LtsMenuAction::Edit,
                                     LtsMenuAction::Quit,   LtsMenuAction::Faster,
                                     LtsMenuAction::Slower, LtsMenuAction::Reset};
    for (int i = 0; i < 6; ++i) {
        const auto h =
            ComboMouseHit::hit(ComboMouseHit::pointOnRay(o, (double(i) + 0.5) * sliceDeg, r), o, L);
        QCOMPARE(h.band, ComboMouseHit::Band::Slice);
        QCOMPARE(ltsMenuActionFromHit(h.band, h.wedge, custom), expect[i]);
    }

    LookToPieLayout seven = defaultLookToPieLayout();
    lookToPieSetCount(seven, kLookToPieMaxButtons);
    const auto L7 = makeLtsLayout(o, screen, 60, 120, 200, seven);
    QCOMPARE(L7.wedgeCount, kLookToPieMaxButtons);
    const double slice7 = 360.0 / double(kLookToPieMaxButtons);
    const double r7 = (L7.ringOuter + L7.pieOuter) * 0.5;
    const auto hLast = ComboMouseHit::hit(
        ComboMouseHit::pointOnRay(o, (double(kLookToPieMaxButtons) - 0.5) * slice7, r7), o, L7);
    QCOMPARE(hLast.band, ComboMouseHit::Band::Slice);
    QCOMPARE(hLast.wedge, kLookToPieMaxButtons - 1);
    QCOMPARE(ltsMenuActionFromHit(hLast.band, hLast.wedge, seven), LtsMenuAction::Edit);
}

void LookToScrollTest::piePreviewPlaces()
{
    const QRectF cell(0, 0, 800, 800);
    const LookToPieLayout pie = defaultLookToPieLayout();
    struct Case {
        ComboMouseHit::Region place;
        double start;
        double span;
    };
    const Case cases[] = {
        {ComboMouseHit::Region::Full, 0.0, 360.0},   {ComboMouseHit::Region::Left, 0.0, 180.0},
        {ComboMouseHit::Region::Right, 180.0, 180.0}, {ComboMouseHit::Region::Top, 90.0, 180.0},
        {ComboMouseHit::Region::Bottom, 270.0, 180.0}, {ComboMouseHit::Region::TL, 90.0, 90.0},
        {ComboMouseHit::Region::TR, 180.0, 90.0},     {ComboMouseHit::Region::BR, 270.0, 90.0},
        {ComboMouseHit::Region::BL, 0.0, 90.0},
    };
    for (const Case& c : cases) {
        QPointF origin;
        const ComboMouseHit::Layout L = lookToPiePreviewLayout(cell, c.place, pie, &origin);
        QVERIFY(qAbs(L.arcStartDeg - c.start) < 0.01);
        QVERIFY(qAbs(L.arcSpanDeg - c.span) < 0.01);
        QCOMPARE(L.wedgeCount, pie.count);
        const double mid = c.start + c.span / double(pie.count) * 0.5;
        const double radius = (L.ringOuter + L.pieOuter) * 0.5;
        const ComboMouseHit::Result h =
            ComboMouseHit::hit(ComboMouseHit::pointOnRay(origin, mid, radius), origin, L);
        QCOMPARE(h.band, ComboMouseHit::Band::Slice);
        QCOMPARE(h.wedge, 0);
        LookToPiePreviewCaption parsed;
        const QString caption =
            lookToPiePreviewCaption(c.place, 2, pie, LtsScrollMode::Both);
        QVERIFY(lookToPiePreviewFromCaption(caption, parsed));
        QCOMPARE(parsed.place, c.place);
        QCOMPARE(parsed.selected, 2);
        QCOMPARE(parsed.icons.size(), pie.count);
    }
}

void LookToScrollTest::wheelLeftoverQuantize()
{
    QCOMPARE(kWheelUnitsPerNotch, 120);
    // 80 px / notch → 1.5 wheel units per px.
    QCOMPARE(120.0 / PixelScroller::kPixelsPerNotch, 1.5);

    double rem = 80.0; // exactly one notch
    QCOMPARE(takeWheelUnits(rem, 1), 120);
    QCOMPARE(rem, 0.0);

    rem = 0.4; // 0.6 units — hold until a whole unit
    QCOMPARE(takeWheelUnits(rem, 1), 0);
    rem = 0.8; // 1.2 units
    QCOMPARE(takeWheelUnits(rem, 1), 1);
    QVERIFY(qAbs(rem - (0.2 / 1.5)) < 1e-9);

    rem = -0.8;
    QCOMPARE(takeWheelUnits(rem, 1), -1);
    QVERIFY(qAbs(rem - (-0.2 / 1.5)) < 1e-9);
}

void LookToScrollTest::highResWheelClassNames()
{
    const QString yes[] = {QStringLiteral("Chrome_WidgetWin_1"),
                           QStringLiteral("Chrome_RenderWidgetHostHWND"),
                           QStringLiteral("chrome_widgetwin_0"),
                           QStringLiteral("MozillaWindowClass"),
                           QStringLiteral("MozillaCompositorWindowClass"),
                           QStringLiteral("IEFrame"),
                           QStringLiteral("Internet Explorer_Server")};
    const QString no[] = {QStringLiteral("Intermediate D3D Window"), QStringLiteral("Scintilla"),
                          QStringLiteral("SysListView32"), QStringLiteral("ScrollBar"),
                          QStringLiteral("ApplicationFrameWindow")};
    for (const QString& c : yes) {
        QVERIFY2(classLooksLikeHighResWheel(c), qPrintable(c));
    }
    for (const QString& c : no) {
        QVERIFY2(!classLooksLikeHighResWheel(c), qPrintable(c));
    }
}

void LookToScrollTest::analogGainRings()
{
    LookToMapSettings c = defaultLookToMapSettings(LookToDest::Scroll);
    c.deadzonePx = 80;
    c.maxPx = 180;
    c.outerDeadzonePx = 340;
    c.outerDeadzoneEnabled = false;
    QCOMPARE(lookToGain(0.0, c), 0.0);
    QCOMPARE(lookToGain(80.0, c), 0.0);
    QVERIFY(lookToGain(130.0, c) > 0.4 && lookToGain(130.0, c) < 0.6);
    QCOMPARE(lookToGain(180.0, c), 1.0);
    QCOMPARE(lookToGain(220.0, c), 1.0);
    QCOMPARE(lookToGain(260.0, c), 1.0);
    QCOMPARE(lookToGain(400.0, c), 1.0);
    c.outerDeadzoneEnabled = true;
    QCOMPARE(lookToGain(261.0, c), 1.0);
    QCOMPARE(lookToGain(340.0, c), 1.0);
    QCOMPARE(lookToGain(341.0, c), 0.0);
    QVERIFY(lookToKeepEngaged(true, 90.0, c));
    QVERIFY(lookToKeepEngaged(true, 261.0, c));
    QVERIFY(!lookToKeepEngaged(true, 341.0, c));
    QCOMPARE(ltsDeadzoneHysteresisPx(80), 20);
    QVERIFY(lookToKeepEngaged(true, 70.0, c));
    QCOMPARE(lookToGain(70.0, c), 0.0);
    QVERIFY(lookToKeepEngaged(true, 61.0, c));
    QVERIFY(!lookToKeepEngaged(true, 59.0, c));
    const double hystRate =
        qMax(kLtsMinEngagedPxPerSec,
             c.maxSpeed * PixelScroller::kPixelsPerNotch * lookToGain(70.0, c));
    QCOMPARE(hystRate, kLtsMinEngagedPxPerSec);
    c.chrome(LookToPart::Inner).border = true;
    c.chrome(LookToPart::Inner).fill = true;
    c.chrome(LookToPart::Max).border = true;
    c.chrome(LookToPart::Max).fill = true;
    c.chrome(LookToPart::Outer).border = true;
    c.chrome(LookToPart::Outer).fill = true;
    c.outerDeadzoneEnabled = false;
    QCOMPARE(lookToOverlayRadiusPx(c), 180);
    c.outerDeadzoneEnabled = true;
    QCOMPARE(lookToOverlayRadiusPx(c), 340);
    QCOMPARE(QLatin1String(lookToDestCommand(LookToDest::Mouse)), QLatin1String("lookToMouse"));
    QCOMPARE(kLookToMouseSpeedDefault, 50.0);
    QCOMPARE(snapLookToSpeed(LookToDest::Mouse, 7.0), 5.0);
    QCOMPARE(snapLookToSpeed(LookToDest::Mouse, 8.0), 10.0);
    QCOMPARE(snapLookToSpeed(LookToDest::Mouse, 800.0), 500.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 1.0, -1), 1.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 1.0, +1), 5.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 10.0, +1), 25.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 25.0, +1), 50.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 50.0, +1), 100.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 100.0, +1), 200.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 200.0, +1), 500.0);
    QCOMPARE(nudgeLookToSpeed(LookToDest::Mouse, 500.0, +1), 500.0);
    QCOMPARE(snapLookToSpeed(LookToDest::LeftStick, 0.6), 0.5);
    LookToMapSettings hub = defaultLookToMapSettings(LookToDest::Scroll);
    QCOMPARE(hub.hubPx, kLookToHubDefaultPx);
    hub.hubPx = 500;
    clampLookToMapSettings(LookToDest::Scroll, hub);
    QCOMPARE(hub.hubPx, hub.deadzonePx);
    hub.hubPx = 1;
    clampLookToMapSettings(LookToDest::Scroll, hub);
    QCOMPARE(hub.hubPx, kLookToHubMinPx);
}

QObject* createLookToScrollTest()
{
    return new LookToScrollTest;
}

#include "LookToScrollTest.moc"
