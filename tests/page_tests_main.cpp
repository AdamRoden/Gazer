#include "utils/Log.h"

#include <QGuiApplication>
#include <QFile>
#include <QStringList>
#include <QTest>
#include <QTextStream>

#include <cstdio>
#include <memory>

Q_LOGGING_CATEGORY(lcGazer, "gazer")

QObject* createPageLoaderTest();
QObject* createPageLoaderActionTest();
QObject* createPageDimTest();
QObject* createPageNavTest();
QObject* createPageHitTest();
QObject* createPageHitLiveTest();
QObject* createVolumeBoardTest();
QObject* createPageComposeTest();
QObject* createSettingsLayoutTest();
QObject* createAppSettingsTest();
QObject* createMaterialPaletteTest();
QObject* createMouseDwellMoveTest();
QObject* createMouseLeftDragTest();
QObject* createProgressPaintTest();
QObject* createScrollBarTest();
QObject* createPhraseCaretChooseTest();
QObject* createFileBrowserFaceTest();
QObject* createComboMouseTest();
QObject* createLookToScrollTest();
QObject* createAhkLauncherTest();
QObject* createSidecarHostTest();
QObject* createVirtualGamepadTest();
QObject* createInboundActionsTest();
QObject* createActionChannelTest();
QObject* createHeartbeatTest();
QObject* createLogRotateTest();
QObject* createInjectGateTest();
QObject* createWinProcessTest();
QObject* createActionLoopServiceTest();
QObject* createActionSequenceTest();
QObject* createKeyStateManagerTest();
QObject* createColorPickerHexTest();
QObject* createHeadPoseMapperTest();
QObject* createKeyGravityTest();
QObject* createSettingsMigrationTest();
QObject* createSettingsInstallPolicyTest();
QObject* createSettingsCatalogTest();
QObject* createUpdateReleaseTest();
QObject* createTrackingWatchTest();

namespace {

QStringList argsWithoutDashO(int argc, char** argv)
{
    QStringList args;
    for (int i = 0; i < argc; ++i) {
        const QString a = QString::fromLocal8Bit(argv[i]);
        if (a == QLatin1String("-o")) {
            ++i;
            continue;
        }
        if (a.startsWith(QLatin1String("-o"))) {
            continue;
        }
        args.push_back(a);
    }
    return args;
}

} // namespace

int main(int argc, char** argv)
{
    // ctest captures stdout through a pipe. On Windows that stream is fully
    // buffered, so QTest's fprintf lines never reach the log unless we flush
    // every write. The per-suite -o file is the copy that still exists if the
    // pipe is lost.
    setvbuf(stdout, nullptr, _IONBF, 0);
    setvbuf(stderr, nullptr, _IONBF, 0);

    QGuiApplication app(argc, argv);
    int status = 0;
    const QStringList baseArgs = argsWithoutDashO(argc, argv);
    // Next to the exe (the build dir in CI) so the windows-test-logs artifact
    // can collect it. Temp is outside that upload.
    const QString outDir = QCoreApplication::applicationDirPath();
    const QString suitePath = outDir + QStringLiteral("/GazerPageTests-suites.txt");
    QFile suiteLog(suitePath);
    (void)suiteLog.open(QIODevice::WriteOnly | QIODevice::Truncate | QIODevice::Text);
    auto runSuite = [&](const char* name, QObject* obj) {
        const QString report = outDir + QStringLiteral("/GazerPageTests-")
                               + QString::fromLatin1(name) + QStringLiteral(".txt");
        QStringList args = baseArgs;
        args << QStringLiteral("-o") << QStringLiteral("-,txt");
        args << QStringLiteral("-o") << (report + QStringLiteral(",txt"));
        const int s = QTest::qExec(obj, args);
        QTextStream(&suiteLog) << name << ' ' << s << '\n';
        suiteLog.flush();
        if (s != 0) {
            fprintf(stderr, "GazerPageTests suite %s failed status=%d report=%s\n", name, s,
                    qPrintable(report));
            fflush(stderr);
        }
        status |= s;
    };
    std::unique_ptr<QObject> pages(createPageLoaderTest());
    runSuite("PageLoaderTest", pages.get());
    std::unique_ptr<QObject> pageActions(createPageLoaderActionTest());
    runSuite("PageLoaderActionTest", pageActions.get());
    std::unique_ptr<QObject> dims(createPageDimTest());
    runSuite("PageDimTest", dims.get());
    std::unique_ptr<QObject> nav(createPageNavTest());
    runSuite("PageNavTest", nav.get());
    std::unique_ptr<QObject> hits(createPageHitTest());
    runSuite("PageHitTest", hits.get());
    std::unique_ptr<QObject> volumeBoard(createVolumeBoardTest());
    runSuite("VolumeBoardTest", volumeBoard.get());
    std::unique_ptr<QObject> hitLive(createPageHitLiveTest());
    runSuite("PageHitLiveTest", hitLive.get());
    std::unique_ptr<QObject> compose(createPageComposeTest());
    runSuite("PageComposeTest", compose.get());
    std::unique_ptr<QObject> settings(createSettingsLayoutTest());
    runSuite("SettingsLayoutTest", settings.get());
    std::unique_ptr<QObject> appSettings(createAppSettingsTest());
    runSuite("AppSettingsTest", appSettings.get());
    std::unique_ptr<QObject> materialPal(createMaterialPaletteTest());
    runSuite("MaterialPaletteTest", materialPal.get());
    std::unique_ptr<QObject> mouseDwell(createMouseDwellMoveTest());
    runSuite("MouseDwellMoveTest", mouseDwell.get());
    std::unique_ptr<QObject> mouseLeftDrag(createMouseLeftDragTest());
    runSuite("MouseLeftDragTest", mouseLeftDrag.get());
    std::unique_ptr<QObject> progress(createProgressPaintTest());
    runSuite("ProgressPaintTest", progress.get());
    std::unique_ptr<QObject> scroll(createScrollBarTest());
    runSuite("ScrollBarTest", scroll.get());
    std::unique_ptr<QObject> phraseCaret(createPhraseCaretChooseTest());
    runSuite("PhraseCaretChooseTest", phraseCaret.get());
    std::unique_ptr<QObject> fileFace(createFileBrowserFaceTest());
    runSuite("FileBrowserFaceTest", fileFace.get());
    std::unique_ptr<QObject> combo(createComboMouseTest());
    runSuite("ComboMouseTest", combo.get());
    std::unique_ptr<QObject> lts(createLookToScrollTest());
    runSuite("LookToScrollTest", lts.get());
    std::unique_ptr<QObject> ahk(createAhkLauncherTest());
    runSuite("AhkLauncherTest", ahk.get());
    std::unique_ptr<QObject> sidecar(createSidecarHostTest());
    runSuite("SidecarHostTest", sidecar.get());
    std::unique_ptr<QObject> gamepad(createVirtualGamepadTest());
    runSuite("VirtualGamepadTest", gamepad.get());
    std::unique_ptr<QObject> inbound(createInboundActionsTest());
    runSuite("InboundActionsTest", inbound.get());
    std::unique_ptr<QObject> channel(createActionChannelTest());
    runSuite("ActionChannelTest", channel.get());
    std::unique_ptr<QObject> heartbeat(createHeartbeatTest());
    runSuite("HeartbeatTest", heartbeat.get());
    std::unique_ptr<QObject> logRotate(createLogRotateTest());
    runSuite("LogRotateTest", logRotate.get());
    std::unique_ptr<QObject> injectGate(createInjectGateTest());
    runSuite("InjectGateTest", injectGate.get());
    std::unique_ptr<QObject> winProc(createWinProcessTest());
    runSuite("WinProcessTest", winProc.get());
    std::unique_ptr<QObject> loops(createActionLoopServiceTest());
    runSuite("ActionLoopServiceTest", loops.get());
    std::unique_ptr<QObject> actionSeq(createActionSequenceTest());
    runSuite("ActionSequenceTest", actionSeq.get());
    std::unique_ptr<QObject> keys(createKeyStateManagerTest());
    runSuite("KeyStateManagerTest", keys.get());
    std::unique_ptr<QObject> colorHex(createColorPickerHexTest());
    runSuite("ColorPickerHexTest", colorHex.get());
    std::unique_ptr<QObject> headPose(createHeadPoseMapperTest());
    runSuite("HeadPoseMapperTest", headPose.get());
    std::unique_ptr<QObject> gravity(createKeyGravityTest());
    runSuite("KeyGravityTest", gravity.get());
    std::unique_ptr<QObject> settingsMigration(createSettingsMigrationTest());
    runSuite("SettingsMigrationTest", settingsMigration.get());
    std::unique_ptr<QObject> installPolicy(createSettingsInstallPolicyTest());
    runSuite("SettingsInstallPolicyTest", installPolicy.get());
    std::unique_ptr<QObject> settingsCatalog(createSettingsCatalogTest());
    runSuite("SettingsCatalogTest", settingsCatalog.get());
    std::unique_ptr<QObject> updateRelease(createUpdateReleaseTest());
    runSuite("UpdateReleaseTest", updateRelease.get());
    std::unique_ptr<QObject> tracking(createTrackingWatchTest());
    runSuite("TrackingWatchTest", tracking.get());
    fprintf(stderr, "GazerPageTests overall=%d log=%s\n", status, qPrintable(suitePath));
    fflush(stderr);
    return status;
}
