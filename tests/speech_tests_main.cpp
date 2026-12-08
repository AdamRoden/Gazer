#include "utils/Log.h"

#include <QCoreApplication>
#include <QFile>
#include <QStringList>
#include <QTest>
#include <QTextStream>

#include <cstdio>
#include <memory>

Q_LOGGING_CATEGORY(lcGazer, "gazer")

QObject* createElevenRequestTest();
QObject* createVoiceStylesTest();
QObject* createComposeBufferTest();
QObject* createVoiceCatalogTest();
QObject* createSoundboardStoreTest();
QObject* createSpeechHistoryTest();
QObject* createAudioGainTest();
QObject* createAudioOutputTest();
QObject* createSystemVolumeTest();
QObject* createSpeechStreamTest();
QObject* createPcmFxTest();
QObject* createHarperLintTest();
QObject* createComposeAutoTypeTest();
QObject* createSharedGoldenTest();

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
    // buffered, so a failed suite otherwise leaves an empty log.
    setvbuf(stdout, nullptr, _IONBF, 0);
    setvbuf(stderr, nullptr, _IONBF, 0);

    QCoreApplication app(argc, argv);
    int status = 0;
    const QStringList baseArgs = argsWithoutDashO(argc, argv);
    const QString outDir = QCoreApplication::applicationDirPath();
    QFile suiteLog(outDir + QStringLiteral("/GazerSpeechTests-suites.txt"));
    (void)suiteLog.open(QIODevice::WriteOnly | QIODevice::Truncate | QIODevice::Text);
    auto runSuite = [&](const char* name, QObject* obj) {
        const QString report = outDir + QStringLiteral("/GazerSpeechTests-")
                               + QString::fromLatin1(name) + QStringLiteral(".txt");
        QStringList args = baseArgs;
        args << QStringLiteral("-o") << QStringLiteral("-,txt");
        args << QStringLiteral("-o") << (report + QStringLiteral(",txt"));
        const int s = QTest::qExec(obj, args);
        QTextStream(&suiteLog) << name << ' ' << s << '\n';
        suiteLog.flush();
        if (s != 0) {
            fprintf(stderr, "GazerSpeechTests suite %s failed status=%d report=%s\n", name, s,
                    qPrintable(report));
            fflush(stderr);
        }
        status |= s;
    };
    std::unique_ptr<QObject> req(createElevenRequestTest());
    runSuite("ElevenRequestTest", req.get());
    std::unique_ptr<QObject> styles(createVoiceStylesTest());
    runSuite("VoiceStylesTest", styles.get());
    std::unique_ptr<QObject> buf(createComposeBufferTest());
    runSuite("ComposeBufferTest", buf.get());
    std::unique_ptr<QObject> voices(createVoiceCatalogTest());
    runSuite("VoiceCatalogTest", voices.get());
    std::unique_ptr<QObject> board(createSoundboardStoreTest());
    runSuite("SoundboardStoreTest", board.get());
    std::unique_ptr<QObject> hist(createSpeechHistoryTest());
    runSuite("SpeechHistoryTest", hist.get());
    std::unique_ptr<QObject> gain(createAudioGainTest());
    runSuite("AudioGainTest", gain.get());
    std::unique_ptr<QObject> output(createAudioOutputTest());
    runSuite("AudioOutputTest", output.get());
    std::unique_ptr<QObject> volume(createSystemVolumeTest());
    runSuite("SystemVolumeTest", volume.get());
    std::unique_ptr<QObject> stream(createSpeechStreamTest());
    runSuite("SpeechStreamTest", stream.get());
    std::unique_ptr<QObject> fx(createPcmFxTest());
    runSuite("PcmFxTest", fx.get());
    std::unique_ptr<QObject> harper(createHarperLintTest());
    runSuite("HarperLintTest", harper.get());
    std::unique_ptr<QObject> typing(createComposeAutoTypeTest());
    runSuite("ComposeAutoTypeTest", typing.get());
    std::unique_ptr<QObject> golden(createSharedGoldenTest());
    runSuite("SharedGoldenTest", golden.get());
    return status;
}
