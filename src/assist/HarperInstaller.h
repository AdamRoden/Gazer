#pragma once

#include <QFile>
#include <QObject>
#include <QString>

class QNetworkAccessManager;
class QNetworkReply;
class QProcess;
class QUrl;

namespace gazer {

/// Downloads the official Windows harper-cli zip and unpacks it under AppData.
/// No UAC. The checker is not bundled with Gazer.
class HarperInstaller final : public QObject {
    Q_OBJECT

public:
    explicit HarperInstaller(QObject* parent = nullptr);
    ~HarperInstaller() override;

    [[nodiscard]] bool isBusy() const { return m_busy; }
    [[nodiscard]] QString statusLine() const { return m_status; }

    void start();

signals:
    void statusChanged();
    void finished(bool ok, const QString& message);

private:
    void setStatus(const QString& line);
    void fail(const QString& message);
    void abortReply();
    void fetchLatestRelease();
    void downloadZip(const QUrl& url);
    void onReleaseFinished();
    void onDownloadFinished();
    void unpackZip();
    void onUnpackFinished(int exitCode, int status);

    QNetworkAccessManager* m_nam = nullptr;
    QNetworkReply* m_reply = nullptr;
    QProcess* m_unpack = nullptr;
    QFile m_file;
    bool m_busy = false;
    QString m_status;
    QString m_zipPath;
    QString m_stageDir;
};

} // namespace gazer
