#include "assist/HarperRelease.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

namespace gazer {

QString harperCliZipUrlFromReleaseJson(const QByteArray& json, QString* error)
{
    QJsonParseError pe{};
    const QJsonDocument doc = QJsonDocument::fromJson(json, &pe);
    if (pe.error != QJsonParseError::NoError || !doc.isObject()) {
        if (error) {
            *error = QStringLiteral("Harper release JSON parse error: %1").arg(pe.errorString());
        }
        return {};
    }
    const QJsonArray assets = doc.object().value(QStringLiteral("assets")).toArray();
    QString exact;
    QString fallback;
    for (const QJsonValue& v : assets) {
        if (!v.isObject()) {
            continue;
        }
        const QJsonObject o = v.toObject();
        const QString name = o.value(QStringLiteral("name")).toString();
        const QString url = o.value(QStringLiteral("browser_download_url")).toString();
        if (url.isEmpty()) {
            continue;
        }
        if (name.compare(QLatin1String(kHarperCliZipName), Qt::CaseInsensitive) == 0) {
            exact = url;
            break;
        }
        const QString lower = name.toLower();
        if (!lower.endsWith(QLatin1String(".zip"))) {
            continue;
        }
        if (!lower.contains(QLatin1String("harper-cli"))) {
            continue;
        }
        if (lower.contains(QLatin1String("windows"))
            && (lower.contains(QLatin1String("x86_64")) || lower.contains(QLatin1String("x64")))) {
            fallback = url;
        }
    }
    const QString url = exact.isEmpty() ? fallback : exact;
    if (url.isEmpty() && error) {
        *error = QStringLiteral("Harper release has no Windows harper-cli zip");
    }
    return url;
}

} // namespace gazer
