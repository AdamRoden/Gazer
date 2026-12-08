#pragma once

#include "assist/ComboMouseHit.h"
#include "ui/OverlaySurface.h"
#include "ui/Theme.h"

#include <QColor>
#include <QPoint>
#include <QPointF>
#include <QRectF>
#include <QString>

class QPainter;

namespace gazer {

/// Shared ComboMouse / LTS command pie: wedges, inner ring, optional hub label.
class PieOverlay final : public OverlaySurface {
public:
    struct Appearance {
        ComboMouseHit::Layout layout;
        ComboMouseHit::Band band = ComboMouseHit::Band::None;
        /// Wedge id under the gaze. Meaningful when `band` is Slice.
        int wedge = -1;
        double dwellProg = 0.0;
        QColor accent;
        ThemeColors theme = ThemeColors::darkPreset();
        QColor innerColor = ComboMouseHit::kDefaultInnerFill;
        QColor outerColor = ComboMouseHit::kDefaultOuterFill;
        const char* sliceIcons[ComboMouseHit::kMaxWedgeCount] = {};
        QString hubLabel;
        bool innerActive = false;
        QPointF driftDir;
        bool armed = false;
        /// Wedge id drawn as the selected slice. -1 when nothing is armed.
        int armedWedge = -1;
    };

    PieOverlay();

    void setAppearance(const Appearance& a);
    void place(const QPoint& origin, const QRectF& screen);

protected:
    void paintEvent(QPaintEvent*) override;

private:
    Appearance m_a;
    QPointF m_originLocal;
};

/// Draw `a` with its origin at `origin`. The dial editor uses this inside a cell.
void paintPieAppearance(QPainter& p, const QPointF& origin, const PieOverlay::Appearance& a);

} // namespace gazer
