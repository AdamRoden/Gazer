#include "assist/HarperInstaller.h"

#include "assist/HarperDiscovery.h"
#include "assist/HarperRelease.h"
#include "utils/Log.h"

#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QProcess>
#include <QStandardPaths>
#include <QTimer>
#include <QUrl>

namespace gazer {

namespace {

QString findStagedExe(const QString& root)
{
    const QString directCli = QDir(root).filePath(QStringLiteral("harper-cli.exe"));
    if (QFileInfo::exists(directCli)) {
        return directCli;
    }
    const QString direct = QDir(root).filePath(QStringLiteral("harper.exe"));
    if (QFileInfo::exists(direct)) {
        return direct;
    }
    QString fallback;
    QDirIterator it(root, {QStringLiteral("harper-cli.exe"), QStringLiteral("harper.exe")},
                    QDir::Files, QDirIterator::Subdirectories);
    while (it.hasNext()) {
        const QString path = it.next();
        if (path.endsWith(QStringLiteral("harper-cli.exe"), Qt::CaseInsensitive)) {
            return path;
        }
        if (fallback.isEmpty()) {
            fallback = path;
        }
    }
    return fallback;
}

} // namespace

HarperInstaller::HarperInstaller(QObject* parent)
    : QObject(parent)
    , m_nam(new QNetworkAccessManager(this))
{
}

HarperInstaller::~HarperInstaller()
{
    abortReply();
    if (m_unpack) {
        m_unpack->kill();
        m_unpack->deleteLater();
        m_unpack = nullptr;
    }
}

void HarperInstaller::setStatus(const QString& line)
{
    m_status = line;
    emit statusChanged();
}

void HarperInstaller::fail(const QString& message)
{
    if (m_file.isOpen()) {
        m_file.close();
    }
    if (!m_zipPath.isEmpty()) {
        QFile::remove(m_zipPath);
        m_zipPath.clear();
    }
    if (!m_stageDir.isEmpty()) {
        QDir(m_stageDir).removeRecursively();
        m_stageDir.clear();
    }
    m_busy = false;
    m_status.clear();
    emit statusChanged();
    emit finished(false, message);
}

void HarperInstaller::abortReply()
{
    if (!m_reply) {
        return;
    }
    QNetworkReply* prev = m_reply;
    m_reply = nullptr;
    prev->disconnect(this);
    prev->abort();
    prev->deleteLater();
}

void HarperInstaller::start()
{
    if (m_busy) {
        return;
    }
    m_busy = true;
    setStatus(QStringLiteral("Looking up the latest Harper release…"));
    fetchLatestRelease();
}

void HarperInstaller::fetchLatestRelease()
{
    abortReply();
    const QUrl apiUrl(QString::fromUtf8(kHarperLatestApi));
    QNetworkRequest req(apiUrl);
    req.setRawHeader("User-Agent", "Gazer");
    req.setRawHeader("Accept", "application/vnd.github+json");
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                     QNetworkRequest::NoLessSafeRedirectPolicy);
    m_reply = m_nam->get(req);
    QTimer::singleShot(20000, m_reply, [reply = m_reply]() {
        if (reply) {
            reply->abort();
        }
    });
    connect(m_reply, &QNetworkReply::finished, this, &HarperInstaller::onReleaseFinished);
}

void HarperInstaller::onReleaseFinished()
{
    auto* reply = qobject_cast<QNetworkReply*>(sender());
    if (!reply) {
        return;
    }
    if (m_reply == reply) {
        m_reply = nullptr;
    }
    reply->deleteLater();
    if (reply->error() != QNetworkReply::NoError) {
        fail(QStringLiteral("Could not look up Harper: %1").arg(reply->errorString()));
        return;
    }
    QString parseErr;
    const QString picked = harperCliZipUrlFromReleaseJson(reply->readAll(), &parseErr);
    if (picked.isEmpty()) {
        fail(parseErr.isEmpty() ? QStringLiteral("Harper release has no Windows checker") : parseErr);
        return;
    }
    setStatus(QStringLiteral("Downloading Harper…"));
    downloadZip(QUrl(picked));
}

void HarperInstaller::downloadZip(const QUrl& url)
{
    abortReply();
    const QString dir = QStandardPaths::writableLocation(QStandardPaths::TempLocation);
    QDir().mkpath(dir);
    m_zipPath = QDir(dir).filePath(QStringLiteral("Gazer-harper-cli.zip"));
    m_file.setFileName(m_zipPath);
    if (!m_file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        fail(QStringLiteral("Cannot write Harper download to %1").arg(m_zipPath));
        return;
    }
    QNetworkRequest req(url);
    req.setRawHeader("User-Agent", "Gazer");
    req.setAttribute(QNetworkRequest::RedirectPolicyAttribute,
                     QNetworkRequest::NoLessSafeRedirectPolicy);
    m_reply = m_nam->get(req);
    QTimer::singleShot(120000, m_reply, [reply = m_reply]() {
        if (reply) {
            reply->abort();
        }
    });
    connect(m_reply, &QNetworkReply::readyRead, this, [this]() {
        if (m_reply && m_file.isOpen()) {
            m_file.write(m_reply->readAll());
        }
    });
    connect(m_reply, &QNetworkReply::finished, this, &HarperInstaller::onDownloadFinished);
}

void HarperInstaller::onDownloadFinished()
{
    auto* reply = qobject_cast<QNetworkReply*>(sender());
    if (!reply) {
        return;
    }
    if (m_reply == reply) {
        m_reply = nullptr;
    }
    reply->deleteLater();
    if (m_file.isOpen()) {
        if (reply->error() == QNetworkReply::NoError) {
            m_file.write(reply->readAll());
        }
        m_file.close();
    }
    if (reply->error() != QNetworkReply::NoError) {
        fail(QStringLiteral("Harper download failed: %1").arg(reply->errorString()));
        return;
    }
    const QFileInfo fi(m_zipPath);
    if (!fi.exists() || fi.size() < 100 * 1024) {
        fail(QStringLiteral("Harper download was empty"));
        return;
    }
    setStatus(QStringLiteral("Unpacking Harper…"));
    unpackZip();
}

void HarperInstaller::unpackZip()
{
    const QString root = HarperDiscovery::rootDir();
    QDir().mkpath(root);
    m_stageDir = QDir(root).filePath(QStringLiteral("incoming"));
    QDir(m_stageDir).removeRecursively();
    QDir().mkpath(m_stageDir);
    if (m_unpack) {
        m_unpack->kill();
        m_unpack->deleteLater();
        m_unpack = nullptr;
    }
    m_unpack = new QProcess(this);
    m_unpack->setProgram(QStringLiteral("tar"));
    m_unpack->setArguments({QStringLiteral("-xf"), m_zipPath, QStringLiteral("-C"), m_stageDir});
    connect(m_unpack, &QProcess::finished, this,
            [this](int exitCode, QProcess::ExitStatus status) { onUnpackFinished(exitCode, int(status)); });
    connect(m_unpack, &QProcess::errorOccurred, this, [this](QProcess::ProcessError) {
        if (!m_busy) {
            return;
        }
        fail(QStringLiteral("Could not unpack Harper. Windows tar is required."));
    });
    m_unpack->start();
}

void HarperInstaller::onUnpackFinished(int exitCode, int status)
{
    if (!m_busy) {
        return;
    }
    QString errText;
    if (m_unpack) {
        errText = QString::fromLocal8Bit(m_unpack->readAllStandardError()).trimmed();
    }
    if (status != int(QProcess::NormalExit) || exitCode != 0) {
        const QString why = errText.isEmpty() ? QStringLiteral("tar failed") : errText;
        fail(QStringLiteral("Could not unpack Harper: %1").arg(why));
        return;
    }
    const QString found = findStagedExe(m_stageDir);
    if (found.isEmpty()) {
        fail(QStringLiteral("The Harper download did not contain harper-cli.exe"));
        return;
    }
    const QString dest = QDir(HarperDiscovery::rootDir()).filePath(QStringLiteral("harper-cli.exe"));
    if (QFileInfo(found).absoluteFilePath().compare(QFileInfo(dest).absoluteFilePath(),
                                                    Qt::CaseInsensitive)
        != 0) {
        QFile::remove(dest);
        if (!QFile::copy(found, dest)) {
            fail(QStringLiteral("Could not link Harper at %1").arg(dest));
            return;
        }
    }
    QDir(m_stageDir).removeRecursively();
    m_stageDir.clear();
    QFile::remove(m_zipPath);
    m_zipPath.clear();
    m_busy = false;
    m_status.clear();
    emit statusChanged();
    if (HarperDiscovery::findExe().isEmpty()) {
        emit finished(false, QStringLiteral("Harper unpacked, but the checker was not found."));
        return;
    }
    GAZER_INFO << "Harper linked at" << HarperDiscovery::findExe();
    emit finished(true, QStringLiteral("Harper is ready. Speak can check grammar."));
}

} // namespace gazer
