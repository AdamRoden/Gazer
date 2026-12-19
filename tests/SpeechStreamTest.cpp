#include "assist/PcmRate.h"
#include "assist/PcmWav.h"

#include <QtTest>

using namespace gazer;

class SpeechStreamTest final : public QObject {
    Q_OBJECT

private slots:
    void pcmIdentity();
    void pcmDoubleSpeed();
    void pcmHalfSpeed();
    void wavHeader();
};

void SpeechStreamTest::pcmIdentity()
{
    QByteArray pcm;
    const qint16 samples[] = {0, 1000, -1000, 32000};
    for (qint16 s : samples) {
        pcm.append(reinterpret_cast<const char*>(&s), 2);
    }
    PcmRate::Resampler rate;
    QByteArray out = rate.process(pcm, 1.0);
    out += rate.flush(1.0);
    QCOMPARE(out, pcm);
}

void SpeechStreamTest::pcmDoubleSpeed()
{
    QByteArray pcm;
    const qint16 samples[] = {0, 100, 200, 300};
    for (qint16 s : samples) {
        pcm.append(reinterpret_cast<const char*>(&s), 2);
    }
    PcmRate::Resampler rate;
    QByteArray out = rate.process(pcm, 2.0);
    out += rate.flush(2.0);
    QCOMPARE(out.size(), 4);
    const auto* played = reinterpret_cast<const qint16*>(out.constData());
    QCOMPARE(played[0], qint16(0));
    QCOMPARE(played[1], qint16(200));
}

void SpeechStreamTest::pcmHalfSpeed()
{
    QByteArray pcm;
    const qint16 samples[] = {0, 100, 200, 300};
    for (qint16 s : samples) {
        pcm.append(reinterpret_cast<const char*>(&s), 2);
    }
    PcmRate::Resampler rate;
    QByteArray out = rate.process(pcm, 0.5);
    out += rate.flush(0.5);
    QCOMPARE(out.size(), 16);
}

void SpeechStreamTest::wavHeader()
{
    const QByteArray pcm(4, '\x11');
    const QByteArray wav = PcmWav::wrapPcm16Mono(pcm, PcmWav::kSampleRate);
    QCOMPARE(wav.size(), 48);
    QCOMPARE(wav.left(4), QByteArray("RIFF"));
    QCOMPARE(wav.mid(8, 4), QByteArray("WAVE"));
    QCOMPARE(wav.mid(36, 4), QByteArray("data"));
    QCOMPARE(int(uchar(wav.at(24))), PcmWav::kSampleRate & 0xFF);
    QCOMPARE(wav.right(4), pcm);
}

QObject* createSpeechStreamTest()
{
    return new SpeechStreamTest;
}

#include "SpeechStreamTest.moc"
