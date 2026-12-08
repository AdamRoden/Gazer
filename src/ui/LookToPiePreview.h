#pragma once

#include "assist/LtsMenu.h"

#include <QString>
#include <QStringList>

namespace gazer {

/// `place|selected|icon,icon,…` for the dial-editor preview cell.
[[nodiscard]] inline QString lookToPiePreviewCaption(ComboMouseHit::Region place, int selected,
                                                     const LookToPieLayout& pie, LtsScrollMode mode)
{
    QStringList icons;
    const int n = qBound(0, pie.count, kLookToPieMaxButtons);
    for (int i = 0; i < n; ++i) {
        icons.push_back(QLatin1String(ltsMenuActionIcon(pie.buttons[i], mode)));
    }
    return QStringLiteral("%1|%2|%3")
        .arg(QLatin1String(lookToPiePlaceSpec(place).id))
        .arg(selected)
        .arg(icons.join(QLatin1Char(',')));
}

struct LookToPiePreviewCaption {
    ComboMouseHit::Region place = ComboMouseHit::Region::Full;
    int selected = -1;
    QStringList icons;
};

[[nodiscard]] inline bool lookToPiePreviewFromCaption(const QString& caption,
                                                      LookToPiePreviewCaption& out)
{
    const QStringList parts = caption.split(QLatin1Char('|'));
    if (parts.size() != 3) {
        return false;
    }
    out.place = lookToPiePlaceFromId(parts.at(0));
    bool ok = false;
    out.selected = parts.at(1).toInt(&ok);
    if (!ok) {
        out.selected = -1;
    }
    out.icons = parts.at(2).isEmpty() ? QStringList{} : parts.at(2).split(QLatin1Char(','));
    return !out.icons.isEmpty();
}

} // namespace gazer
