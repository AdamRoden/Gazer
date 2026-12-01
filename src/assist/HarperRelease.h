#pragma once

#include <QByteArray>
#include <QString>

namespace gazer {

constexpr const char kHarperLatestApi[] =
    "https://api.github.com/repos/Automattic/harper/releases/latest";

constexpr const char kHarperCliZipName[] = "harper-cli-x86_64-pc-windows-msvc.zip";

/// `browser_download_url` for the official Windows harper-cli zip.
[[nodiscard]] QString harperCliZipUrlFromReleaseJson(const QByteArray& json,
                                                     QString* error = nullptr);

} // namespace gazer
