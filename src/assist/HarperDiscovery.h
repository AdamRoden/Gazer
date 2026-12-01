#pragma once

#include <QString>
#include <QStringList>
#include <optional>

namespace gazer {

/// Find the official harper-cli the user downloaded. Nothing is bundled.
struct HarperDiscovery {
    /// Tests. An engaged empty path pretends the checker is missing.
    static void setExeOverride(std::optional<QString> path);

    [[nodiscard]] static QString rootDir();
    [[nodiscard]] static QString dictionaryPath();
    [[nodiscard]] static QString findExe();
    [[nodiscard]] static QString describeInstall();
};

} // namespace gazer
