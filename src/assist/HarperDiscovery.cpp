#include "assist/HarperDiscovery.h"

#include <QCoreApplication>
#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QStandardPaths>

namespace gazer {

namespace {

std::optional<QString> g_exeOverride;

QString exeUnder(const QString& dir, const QString& name)
{
    if (dir.trimmed().isEmpty()) {
        return {};
    }
    return QDir(dir).filePath(name);
}

QString firstExisting(const QStringList& paths)
{
    for (const QString& path : paths) {
        if (!path.isEmpty() && QFileInfo::exists(path) && QFileInfo(path).isFile()) {
            return QDir::cleanPath(path);
        }
    }
    return {};
}

QString findUnderRoot(const QString& root)
{
    if (root.isEmpty() || !QDir(root).exists()) {
        return {};
    }
    const QString direct = firstExisting({exeUnder(root, QStringLiteral("harper-cli.exe")),
                                          exeUnder(root, QStringLiteral("harper.exe"))});
    if (!direct.isEmpty()) {
        return direct;
    }
    QString fallback;
    QDirIterator it(root, {QStringLiteral("harper-cli.exe"), QStringLiteral("harper.exe")},
                    QDir::Files, QDirIterator::Subdirectories);
    while (it.hasNext()) {
        const QString path = it.next();
        if (path.endsWith(QStringLiteral("harper-cli.exe"), Qt::CaseInsensitive)) {
            return QDir::cleanPath(path);
        }
        if (fallback.isEmpty()) {
            fallback = path;
        }
    }
    return fallback.isEmpty() ? QString() : QDir::cleanPath(fallback);
}

} // namespace

void HarperDiscovery::setExeOverride(std::optional<QString> path)
{
    g_exeOverride = std::move(path);
}

QString HarperDiscovery::rootDir()
{
    const QString base = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    return QDir(base).filePath(QStringLiteral("harper"));
}

QString HarperDiscovery::dictionaryPath()
{
    return QDir(rootDir()).filePath(QStringLiteral("dictionary.txt"));
}

QString HarperDiscovery::findExe()
{
    if (g_exeOverride.has_value()) {
        const QString path = g_exeOverride->trimmed();
        if (path.isEmpty() || !QFileInfo::exists(path) || !QFileInfo(path).isFile()) {
            return {};
        }
        return QDir::cleanPath(path);
    }
    const QString env = qEnvironmentVariable("GAZER_HARPER").trimmed();
    if (!env.isEmpty()) {
        const QString fromEnv = firstExisting({env});
        if (!fromEnv.isEmpty()) {
            return fromEnv;
        }
    }
    const QString installed = findUnderRoot(rootDir());
    if (!installed.isEmpty()) {
        return installed;
    }
    const QString appDir = QCoreApplication::applicationDirPath();
    return firstExisting({exeUnder(appDir, QStringLiteral("harper-cli.exe")),
                          exeUnder(appDir, QStringLiteral("harper.exe"))});
}

QString HarperDiscovery::describeInstall()
{
    if (findExe().isEmpty()) {
        return QStringLiteral("Not installed. Dwell Download to get the official Harper checker.");
    }
    return QStringLiteral("Ready — Harper grammar checker linked.");
}

} // namespace gazer
