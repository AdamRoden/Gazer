#pragma once

#include "app/SettingsPageBuild.h"

namespace gazer {
namespace LookToPage {

inline void addLookToChrome(PageDocument& doc)
{
    auto put = [&](const char* id, const char* bg, const PageBox& radius) {
        PageChrome c;
        c.background.token = QLatin1String(bg);
        c.thickness = PageBox::all(0.0);
        c.radius = radius;
        doc.styles.insert(QLatin1String(id), c);
    };
    put("group", "bg95", PageBox::all(16.0));
    put("row", "transparent", PageBox::all(0.0));
    put("plain", "transparent", PageBox::all(0.0));
    put("join", "transparent", PageBox::all(0.0));
    put("joinLeft", "transparent", PageBox::of(10.0, 0.0, 0.0, 10.0));
    put("joinRight", "transparent", PageBox::of(0.0, 10.0, 10.0, 0.0));
    put("button", "transparent", PageBox::all(10.0));
}

[[nodiscard]] inline const char* segmentStyle(int index, int count)
{
    if (count > 1 && index == 0) {
        return "joinLeft";
    }
    if (count > 1 && index == count - 1) {
        return "joinRight";
    }
    return "join";
}

[[nodiscard]] inline PageTrackSize pxRow(double px)
{
    return PageTrackSize::fromDim(PageDim::pixels(px));
}

inline PageGrid choiceRow(const QString& id, const char* const* ids, const char* const* labs, int n,
                          const QString& cmdPrefix, const QString& activePrefix)
{
    PageGrid g = SettingsPageBuild::makeNested(id, 0, 0, 1, n, 0);
    g.styleId = QStringLiteral("row");
    for (int i = 0; i < n; ++i) {
        const QString stem = QLatin1String(ids[i]);
        PageCell c = SettingsPageBuild::cell(id + QStringLiteral("_") + stem, QLatin1String(labs[i]),
                                             0, i, cmdPrefix + stem, {}, 1, QStringLiteral("choice"));
        c.activeState = activePrefix + stem;
        c.styleId = QLatin1String(segmentStyle(i, n));
        g.cells.push_back(c);
    }
    return g;
}

inline PageGrid groupBox(const QString& id, const QString& title, QVector<PageGrid> rows)
{
    PageGrid g = SettingsPageBuild::makeNested(id, 0, 0, rows.size() + 1, 1, 6);
    g.styleId = QStringLiteral("group");
    g.marginPx = 6;
    QVector<double> weights;
    weights.push_back(1.0);
    for (int i = 0; i < rows.size(); ++i) {
        weights.push_back(2.0);
    }
    g.rowTracks = starTracks(weights);
    PageCell h = SettingsPageBuild::cell(id + QStringLiteral("_h"), title, 0, 0, {}, {}, 1,
                                         QStringLiteral("label"));
    h.textStyle = QStringLiteral("section");
    h.styleId = QStringLiteral("plain");
    g.cells.push_back(h);
    for (int i = 0; i < rows.size(); ++i) {
        rows[i].row = i + 1;
        rows[i].col = 0;
        g.subGrids.push_back(std::move(rows[i]));
    }
    return g;
}

} // namespace LookToPage
} // namespace gazer
