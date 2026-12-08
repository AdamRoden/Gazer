#include "ui/BoardPaint.h"

#include "assist/PieOverlay.h"
#include "ui/LookToPiePreview.h"
#include "ui/KeySymbols.h"
#include "ui/MaterialIcons.h"
#include "ui/PhraseLayout.h"
#include "ui/ProgressPaint.h"
#include "layout/RoundBox.h"
#include "ui/ColorField.h"
#include "ui/PoseChart.h"
#include "ui/ScrollBar.h"
#include "ui/SliderTrack.h"

#include <QByteArray>
#include <QFont>
#include <QFontMetricsF>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QtMath>

namespace gazer {
namespace {

bool paintIcon(QPainter& p, const QString& name, const QRectF& r, const QColor& color)
{
    return KeySymbols::paint(p, name, r, color) || MaterialIcons::paint(p, name, r, color);
}

} // namespace

namespace BoardPaint {

QString segoeFamily()
{
    return QStringLiteral("Segoe UI");
}

int fontPxToFit(const QString& family, int weight, int startPx, int minPx, const QString& text,
                const QRectF& box, int flags)
{
    return fitFontPx(family, weight, startPx, minPx, text, box, flags);
}

namespace {

void paintLabelText(QPainter& p, const QRectF& box, const QFont& font, int flags,
                    const QString& text, const QColor& color, int caretIndex,
                    int selectionStart = -1, int selectionEnd = -1, int caretLine = -1,
                    bool forceLayout = false, int growStart = -1, int growEnd = -1,
                    double growScale = 1.0, const QColor& growCover = {},
                    const QVector<PhraseProofSpan>& proof = {}, const QColor& proofColor = {})
{
    if (box.isEmpty() || !color.isValid()) {
        return;
    }
    const bool phraseInk = forceLayout || caretIndex >= 0
                           || (selectionStart >= 0 && selectionEnd > selectionStart)
                           || growEnd > growStart || !proof.isEmpty();
    if (phraseInk) {
        paintPhraseLayout(p, box, text, font, flags, color, caretIndex, selectionStart,
                          selectionEnd, PhraseWrap::Words, caretLine, growStart, growEnd,
                          growScale, growCover, proof, proofColor);
        return;
    }
    p.setPen(color);
    p.setFont(font);
    p.drawText(box, flags, text);
}

int fontPixelsToFill(const QString& family, int weight, const QString& text, const QRectF& box,
                     int flags, int minPx = 10)
{
    int px = qMax(minPx, qRound(qMin(box.width(), box.height()) * 0.72));
    while (px > minPx) {
        QFont f(family, -1, weight);
        f.setPixelSize(px);
        const QRectF br = QFontMetricsF(f).boundingRect(box, flags, text);
        if (br.width() <= box.width() + 0.5 && br.height() <= box.height() + 0.5) {
            break;
        }
        --px;
    }
    return qMax(minPx, px);
}

/// `textStyle="row"`: icon on the left, one elided line. A caption follows the label
/// on that same line. An icon with no label is centered.
bool paintRowStyle(QPainter& p, const PageTarget& t, const QRectF& r, const QColor& fg,
                   const QColor& metaFg)
{
    if (t.textStyle.compare(QLatin1String("row"), Qt::CaseInsensitive) != 0) {
        return false;
    }
    const qreal padX = qBound(8.0, r.width() * 0.02, 14.0);
    const QRectF box = r.adjusted(padX, 4.0, -padX, -4.0);
    if (box.isEmpty()) {
        return true;
    }
    const bool hasIcon = !t.icon.isEmpty();
    const bool hasText = !t.label.isEmpty();
    if (!hasIcon && !hasText) {
        return true;
    }
    if (hasIcon && !hasText) {
        const qreal side = qBound(16.0, qMin(box.width(), box.height()) * 0.55, 28.0);
        const QRectF iconR(box.center().x() - side / 2.0, box.center().y() - side / 2.0, side,
                           side);
        paintIcon(p, t.icon, iconR, fg);
        return true;
    }
    qreal textLeft = box.left();
    if (hasIcon) {
        const qreal side = qBound(16.0, box.height() * 0.62, 28.0);
        const QRectF iconR(box.left(), box.center().y() - side / 2.0, side, side);
        paintIcon(p, t.icon, iconR, fg);
        textLeft = iconR.right() + 10.0;
    }
    QFont nameFont(segoeFamily(), 16, QFont::DemiBold);
    const QFontMetricsF nameFm(nameFont);
    const QRectF nameR(textLeft, box.top(), qMax(0.0, box.right() - textLeft), box.height());
    const QString caption = t.caption.trimmed();
    qreal nameLimit = nameR.width();
    qreal metaW = 0.0;
    constexpr qreal gap = 10.0;
    QFont metaFont(segoeFamily(), 13);
    const QFontMetricsF metaFm(metaFont);
    if (!caption.isEmpty() && nameR.width() > gap + 48.0) {
        const qreal naturalMeta = metaFm.horizontalAdvance(caption);
        const qreal naturalName = nameFm.horizontalAdvance(t.label);
        if (naturalName + gap + naturalMeta <= nameR.width()) {
            nameLimit = naturalName;
            metaW = naturalMeta;
        } else {
            metaW = qMin(naturalMeta, qMax(48.0, nameR.width() * 0.40));
            metaW = qMin(metaW, nameR.width() - 24.0 - gap);
            nameLimit = qMax(24.0, nameR.width() - metaW - gap);
        }
    }
    const QString name = nameFm.elidedText(t.label, Qt::ElideRight, qMax(0.0, nameLimit));
    p.setPen(fg);
    p.setFont(nameFont);
    p.drawText(QRectF(textLeft, box.top(), qMax(1.0, nameLimit), box.height()),
               int(Qt::AlignLeft | Qt::AlignVCenter), name);
    if (metaW > 1.0) {
        const qreal used = qMin(nameFm.horizontalAdvance(name), nameLimit);
        const QRectF metaR(textLeft + used + gap, box.top(), metaW, box.height());
        QColor ink = metaFg.isValid() ? metaFg : fg;
        p.setPen(ink);
        p.setFont(metaFont);
        p.drawText(metaR, int(Qt::AlignLeft | Qt::AlignVCenter),
                   metaFm.elidedText(caption, Qt::ElideRight, metaW));
    }
    return true;
}

} // namespace

void fillRound(QPainter& p, const QRectF& r, double radius, const QColor& bg)
{
    fillRound(p, r, PageBox::all(radius), bg);
}

void fillRound(QPainter& p, const QRectF& r, const PageBox& radii, const QColor& bg)
{
    if (!bg.isValid() || bg.alpha() <= 0 || r.isEmpty()) {
        return;
    }
    p.setPen(Qt::NoPen);
    p.setBrush(bg);
    p.drawPath(roundedBoxPath(r, radii));
}

void strokeRound(QPainter& p, const QRectF& r, double radius, const QColor& color, double width)
{
    strokeRound(p, r, PageBox::all(radius), color, PageBox::all(width));
}

void strokeRound(QPainter& p, const QRectF& r, const PageBox& radii, const QColor& color,
                 const PageBox& width)
{
    if (!color.isValid() || color.alpha() <= 0 || r.isEmpty()) {
        return;
    }
    const double t = width.at(0);
    const double ri = width.at(1);
    const double btm = width.at(2);
    const double l = width.at(3);
    if (t <= 0.0 && ri <= 0.0 && btm <= 0.0 && l <= 0.0) {
        return;
    }
    if (width.uniform() && t > 0.0) {
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(color, t, Qt::SolidLine, Qt::FlatCap, Qt::MiterJoin));
        const double h = t / 2.0;
        p.drawPath(roundedBoxPath(r.adjusted(h, h, -h, -h), radii));
        return;
    }
    const QPainterPath outer = roundedBoxPath(r, radii);
    const QRectF innerRect = r.adjusted(l, t, -ri, -btm);
    p.setPen(Qt::NoPen);
    p.setBrush(color);
    if (innerRect.width() <= 0.5 || innerRect.height() <= 0.5) {
        p.drawPath(outer);
        return;
    }
    const PageBox fitted = fitCornerRadii(r, radii);
    const PageBox innerRadii = PageBox::of(qMax(0.0, fitted.at(0) - qMax(t, l)),
                                           qMax(0.0, fitted.at(1) - qMax(t, ri)),
                                           qMax(0.0, fitted.at(2) - qMax(btm, ri)),
                                           qMax(0.0, fitted.at(3) - qMax(btm, l)));
    QPainterPath ring = outer;
    ring.setFillRule(Qt::OddEvenFill);
    ring.addPath(roundedBoxPath(innerRect, innerRadii));
    p.drawPath(ring);
}

void paintFilenameField(QPainter& p, const QRectF& pad, const PageTarget& t, const QColor& fg,
                        const ThemeColors& theme, const QColor& fill)
{
    const QFont font(segoeFamily(), kFileNameFontPx, QFont::Normal);
    const bool caption = !t.caption.isEmpty();
    const QRectF line = fileNameLineRect(font, pad, caption);
    paintFileNameLine(p, line, t.label, font, fg, t.caretIndex, t.selectionStart, t.selectionEnd,
                      t.gazeWordStart, t.gazeWordEnd, t.gazeWordScale, fill);
    if (!caption) {
        return;
    }
    const QRectF capR(pad.left(), line.bottom() + 2.0, pad.width(),
                      qMax(1.0, pad.bottom() - line.bottom() - 2.0));
    const int capFlags = int(Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap);
    const int capPx = fontPxToFit(segoeFamily(), QFont::Normal, 12, 9, t.caption, capR, capFlags);
    p.setPen(theme.textSecondary);
    p.setFont(QFont(segoeFamily(), capPx));
    p.drawText(capR, capFlags, t.caption);
}

void paintLabel(QPainter& p, const PageTarget& t, const QRectF& r, const ThemeColors& theme,
                const QColor& canvas)
{
    const QString family = segoeFamily();
    const QString ts = t.textStyle.toLower();
    if (ts == QLatin1String("row")) {
        const QColor fill = theme.resolveFill(t.chrome.background.token, canvas, false, false);
        const QColor fg = theme.readableForeground(fill, t.chrome.foreground.token, canvas);
        const QColor meta = theme.textSecondary.isValid() ? theme.textSecondary : fg;
        paintRowStyle(p, t, r, fg, meta);
        return;
    }
    const QRectF pad = phrasePad(r);
    if (pad.isEmpty()) {
        return;
    }
    if (ts == QLatin1String("section")) {
        p.setPen(Qt::NoPen);
        p.setBrush(theme.accent);
        p.drawRoundedRect(QRectF(pad.left(), pad.center().y() - 7.0, 4.0, 14.0), 2.0, 2.0);
        p.setPen(theme.text.isValid() ? theme.text : theme.textSecondary);
        p.setFont(QFont(family, 13, QFont::DemiBold));
        p.drawText(pad.adjusted(16, 0, 0, 0), Qt::AlignLeft | Qt::AlignVCenter, t.label);
        return;
    }

    const bool valueLabel = t.role.compare(QLatin1String("value"), Qt::CaseInsensitive) == 0;
    const QColor fill = theme.resolveFill(t.chrome.background.token, canvas, false, false);
    QColor titleFg = theme.readableForeground(fill, t.chrome.foreground.token, canvas);
    if (ts == QLatin1String("caption") && t.chrome.foreground.token.trimmed().isEmpty()) {
        titleFg = theme.textSecondary;
    }
    if (ts == QLatin1String("filename")) {
        paintFilenameField(p, pad, t, titleFg, theme, fill);
        return;
    }
    if (t.label.isEmpty() && t.caption.isEmpty() && !t.icon.isEmpty()) {
        const qreal side = qMax(16.0, qMin(pad.width(), pad.height()) * 0.62);
        const QRectF iconR(pad.center().x() - side / 2.0, pad.center().y() - side / 2.0, side,
                           side);
        paintIcon(p, t.icon, iconR, titleFg);
        return;
    }
    const bool phraseCell = localIdOf(t) == QLatin1String("phrase");
    const bool phraseInk = phraseCell || t.caretIndex >= 0
                           || (t.selectionStart >= 0 && t.selectionEnd > t.selectionStart);
    const PhraseTextFrame frame =
        phraseTextFrame(family, r, t.label, t.caption, ts, t.role, phraseInk, !phraseCell);
    if (!frame.valid) {
        return;
    }
    const QVector<PhraseProofSpan> proof = phraseCell ? t.proofSpans : QVector<PhraseProofSpan>{};
    QColor proofColor = theme.danger.isValid() ? theme.danger : QColor(198, 40, 40);
    if (t.caption.isEmpty()) {
        paintLabelText(p, frame.textRect, frame.font, frame.flags, t.label, titleFg, t.caretIndex,
                       t.selectionStart, t.selectionEnd, t.caretLine, phraseCell, t.gazeWordStart,
                       t.gazeWordEnd, t.gazeWordScale, fill, proof, proofColor);
        return;
    }

    const int capFlags =
        int((valueLabel ? Qt::AlignHCenter : Qt::AlignLeft) | Qt::AlignTop | Qt::TextWordWrap);
    const QRectF capR(pad.left(), frame.textRect.bottom() + 2.0, pad.width(),
                      qMax(1.0, pad.bottom() - frame.textRect.bottom() - 2.0));
    const int capPx = fontPxToFit(family, QFont::Normal, 12, 9, t.caption, capR, capFlags);
    paintLabelText(p, frame.textRect, frame.font, frame.flags, t.label, titleFg, t.caretIndex,
                   t.selectionStart, t.selectionEnd, t.caretLine, phraseCell, t.gazeWordStart,
                   t.gazeWordEnd, t.gazeWordScale, fill, proof, proofColor);
    p.setPen(theme.textSecondary);
    p.setFont(QFont(family, capPx));
    p.drawText(capR, capFlags, t.caption);
}

void paintTab(QPainter& p, const PageTarget& t, const QRectF& r, const ThemeColors& theme,
              const QColor& canvas, bool hovered, bool selected, double progress)
{
    const double radius = qMax(8.0, t.chrome.resolvedRadius().first());
    const QRectF pill = r.adjusted(4, 4, -4, 6);
    const QColor fill =
        theme.resolveFill(t.chrome.background.token, canvas, hovered && !selected, selected);
    if (selected || hovered) {
        QColor painted = fill;
        if (!selected) {
            painted.setAlpha(qBound(24, painted.alpha(), 80));
        }
        fillRound(p, pill, radius, painted);
    }
    const QColor fg = selected ? theme.readableForeground(fill, t.chrome.foreground.token, canvas)
                               : theme.textSecondary;
    const QRectF content = r.adjusted(8, 4, -8, -12);
    if (!t.icon.isEmpty()) {
        paintIconAndText(p, t, content, fg, theme);
    } else {
        const QString family = segoeFamily();
        const int flags = int(Qt::AlignCenter | Qt::TextWordWrap);
        const int px = fontPxToFit(family, selected ? QFont::DemiBold : QFont::Normal, 14, 11,
                                   t.label, content, flags);
        p.setPen(fg);
        p.setFont(QFont(family, px, selected ? QFont::DemiBold : QFont::Normal));
        p.drawText(content, flags, t.label);
    }
    const double tBar = selected ? 1.0 : progress;
    if (tBar > 0.01) {
        const double maxW = qMax(24.0, r.width() - 36.0);
        const double barW = maxW * tBar;
        const QRectF bar(r.center().x() - barW * 0.5, r.bottom() - 7.0, barW, selected ? 3.0 : 2.0);
        fillRound(p, bar, 1.5, theme.accent);
    }
}

void paintIconAndText(QPainter& p, const PageTarget& t, const QRectF& r, const QColor& fg,
                      const ThemeColors& theme)
{
    Q_UNUSED(theme);
    if (paintRowStyle(p, t, r, fg, theme.textSecondary)) {
        return;
    }
    const QString family = segoeFamily();
    const bool hasText = !t.label.isEmpty();
    const bool hasIcon = !t.icon.isEmpty();
    const bool hasCap = !t.caption.isEmpty();
    if (!hasText && !hasIcon) {
        return;
    }
    const qreal w = r.width();
    const qreal h = r.height();
    const qreal pad = qBound(6.0, qMin(w, h) * 0.08, 14.0);
    const bool keyGlyph =
        !hasIcon && t.textStyle.compare(QLatin1String("key"), Qt::CaseInsensitive) == 0;
    const bool inlineIcon =
        hasIcon && hasText
        && t.textStyle.compare(QLatin1String("title"), Qt::CaseInsensitive) == 0;
    const int weight = keyGlyph ? QFont::Normal : QFont::DemiBold;

    QRectF iconR;
    QRectF textR = r.adjusted(pad, pad, -pad, -pad);
    QRectF capR;
    int flags = int(Qt::AlignCenter | Qt::TextWordWrap);
    int capFlags = int(Qt::AlignHCenter | Qt::AlignTop | Qt::TextWordWrap);
    int startPx = 14;
    bool paintedIcon = false;

    if (inlineIcon) {
        const QRectF padBox = r.adjusted(pad, pad, -pad, -pad);
        if (padBox.isEmpty()) {
            return;
        }
        int px = 24;
        QFont tFont(family, px, weight);
        flags = int(Qt::AlignLeft | Qt::AlignVCenter | Qt::TextWordWrap);
        const qreal gap = 12.0;
        auto textSize = [&]() { return QFontMetricsF(tFont).boundingRect(t.label).size(); };
        qreal side = QFontMetricsF(tFont).height();
        while (px > 12) {
            side = QFontMetricsF(tFont).height();
            const QSizeF ts = textSize();
            if (side + gap + ts.width() <= padBox.width() + 0.5
                && qMax(side, ts.height()) <= padBox.height() + 0.5) {
                break;
            }
            --px;
            tFont.setPointSize(px);
        }
        side = QFontMetricsF(tFont).height();
        const QSizeF ts = textSize();
        const qreal totalW = side + gap + ts.width();
        const qreal totalH = qMax(side, ts.height());
        const qreal x0 = padBox.left() + qMax(0.0, (padBox.width() - totalW) * 0.5);
        const qreal y0 = padBox.top() + qMax(0.0, (padBox.height() - totalH) * 0.5);
        iconR = QRectF(x0, y0 + (totalH - side) * 0.5, side, side);
        paintedIcon = paintIcon(p, t.icon, iconR, fg);
        textR = QRectF(iconR.right() + gap, y0, ts.width(), totalH);
        paintLabelText(p, textR, tFont, flags, t.label, fg, t.caretIndex, t.selectionStart,
                       t.selectionEnd);
        return;
    }

    if (hasIcon && hasText && h >= 52.0 && w >= 40.0) {
        const qreal capBand = hasCap ? qBound(14.0, h * 0.20, 22.0) : 0.0;
        const qreal labelBand = qBound(18.0, h * 0.28, 30.0);
        const QRectF iconArea(r.left() + pad, r.top() + pad, w - 2.0 * pad,
                              qMax(8.0, h - 2.0 * pad - labelBand - capBand - 2.0));
        const qreal side = qMax(8.0, qMin(iconArea.width(), iconArea.height()));
        iconR = QRectF(iconArea.center().x() - side / 2.0, iconArea.center().y() - side / 2.0, side,
                       side);
        paintedIcon = paintIcon(p, t.icon, iconR, fg);
        if (hasCap) {
            capR = QRectF(r.left() + 6.0, r.bottom() - pad - capBand, w - 12.0, capBand);
            textR = QRectF(r.left() + 6.0, capR.top() - labelBand, w - 12.0, labelBand);
        } else {
            textR = QRectF(r.left() + 6.0, r.bottom() - pad - labelBand, w - 12.0, labelBand);
        }
        flags = int(Qt::AlignHCenter | Qt::AlignVCenter | Qt::TextWordWrap);
        startPx = 13;
    } else if (hasIcon && hasText) {
        const qreal side = qMax(8.0, qMin(h - 2.0 * pad, w * 0.38));
        iconR = QRectF(r.left() + pad, r.center().y() - side / 2.0, side, side);
        paintedIcon = paintIcon(p, t.icon, iconR, fg);
        textR = QRectF(iconR.right() + 8.0, r.top() + pad, r.right() - pad - iconR.right() - 8.0,
                       h - 2.0 * pad);
        flags = int(Qt::AlignLeft | Qt::AlignVCenter | Qt::TextWordWrap);
        startPx = 13;
        if (hasCap) {
            const qreal capBand = qBound(12.0, textR.height() * 0.38, 20.0);
            capR = QRectF(textR.left(), textR.bottom() - capBand, textR.width(), capBand);
            textR.setHeight(qMax(8.0, textR.height() - capBand - 2.0));
            capFlags = int(Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap);
        }
    } else if (hasIcon) {
        const qreal side = qMax(8.0, qMin(w, h) - 2.0 * pad);
        iconR = QRectF(r.center().x() - side / 2.0, r.center().y() - side / 2.0, side, side);
        paintedIcon = paintIcon(p, t.icon, iconR, fg);
    } else if (hasText && hasCap) {
        const QRectF box = phrasePad(r);
        if (box.isEmpty()) {
            return;
        }
        flags = int(Qt::AlignLeft | Qt::AlignVCenter | Qt::TextWordWrap);
        capFlags = int(Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap);
        QFont tFont(family, startPx, weight);
        auto titleH = [&]() {
            return QFontMetricsF(tFont).boundingRect(box, flags, t.label).height();
        };
        const double capLine = QFontMetricsF(QFont(family, 12)).lineSpacing();
        while (tFont.pointSize() > 11 && titleH() + capLine + 4.0 > box.height()) {
            tFont.setPointSize(tFont.pointSize() - 1);
        }
        const double th =
            qBound(QFontMetricsF(tFont).lineSpacing(), titleH(),
                   qMax(QFontMetricsF(tFont).lineSpacing(), box.height() - capLine - 2.0));
        textR = QRectF(box.left(), box.top(), box.width(), th);
        capR = QRectF(box.left(), textR.bottom() + 2.0, box.width(),
                      qMax(1.0, box.bottom() - textR.bottom() - 2.0));
    }

    if (hasText && !(paintedIcon && textR.height() < 10.0)) {
        QFont textFont;
        if (keyGlyph) {
            textFont = QFont(family, -1, weight);
            textFont.setPixelSize(fontPixelsToFill(family, weight, t.label, textR, flags));
        } else {
            textFont = QFont(family, fontPxToFit(family, weight, startPx, 10, t.label, textR, flags),
                             weight);
        }
        paintLabelText(p, textR, textFont, flags, t.label, fg, t.caretIndex, t.selectionStart,
                       t.selectionEnd);
        if (!capR.isEmpty() && hasCap) {
            p.setPen(fg);
            p.setFont(QFont(family, fontPxToFit(family, QFont::Normal, 12, 9, t.caption, capR,
                                                capFlags)));
            p.drawText(capR, capFlags, t.caption);
        }
    } else if (!paintedIcon && hasIcon) {
        p.setPen(fg);
        const int px = fontPxToFit(family, QFont::DemiBold, 14, 10, t.icon, textR, flags);
        p.setFont(QFont(family, px, QFont::DemiBold));
        p.drawText(textR, flags, t.icon);
    }
}

void paintSurface(QPainter& p, const QRectF& r, const PageChrome& chrome, const ThemeColors& theme,
                  GlassBackdrop* glass, bool grid, bool hovered, bool active, bool interactive,
                  const QColor& canvas)
{
    if (r.isEmpty()) {
        return;
    }
    const PageBox radii = chrome.resolvedRadius();
    const std::optional<QColor> fillColor = theme.resolveToken(chrome.background.token, canvas);
    const std::optional<QColor> borderColor = theme.resolveToken(chrome.borderColor.token, canvas);
    // Authored colors keep their alpha. Unset chrome still uses an opaque theme fill
    // so a board without a background stays a solid overlay.
    const bool authoredFill =
        fillColor && fillColor->isValid() && fillColor->alpha() > 0;
    const bool authoredThickness = chrome.thickness.has_value();
    const bool hover = hovered && interactive;
    QColor bg = theme.resolveFill(chrome.background.token, canvas, hover, active);
    QColor border = borderColor.value_or(theme.border);
    PageBox thickness = chrome.resolvedThickness();

    if (active) {
        border = theme.accentHover.isValid() ? theme.accentHover : theme.accent;
        if (thickness.first() < 1.5) {
            thickness = PageBox::all(1.5);
        }
    } else if (!grid && !authoredFill && !authoredThickness && thickness.first() <= 0.0) {
        thickness = PageBox::all(1.0);
        border = theme.border;
        border.setAlpha(qBound(28, border.alpha(), 70));
    }

    if (chrome.hasBlur() && glass) {
        const QColor tint = (bg.isValid() && bg.alpha() > 0) ? bg : QColor();
        glass->paint(p, r, radii, tint);
    } else if (bg.isValid() && bg.alpha() > 0) {
        fillRound(p, r, radii, bg);
    }
    strokeRound(p, r, radii, border, thickness);
}

namespace {

void paintLockRadio(QPainter& p, const QRectF& r, const QColor& color)
{
    const double d = qBound(8.0, qMin(r.width(), r.height()) * 0.22, 16.0);
    if (d < 6.0 || r.width() < d + 6.0 || r.height() < d + 6.0) {
        return;
    }
    const QRectF outer(r.right() - d - 3.5, r.top() + 3.5, d, d);
    QColor ring = color.isValid() ? color : QColor(255, 255, 255);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(ring, qMax(1.3, d * 0.14), Qt::SolidLine, Qt::RoundCap));
    p.drawEllipse(outer);
    const double inset = d * 0.28;
    p.setPen(Qt::NoPen);
    p.setBrush(ring);
    p.drawEllipse(outer.adjusted(inset, inset, -inset, -inset));
}

double controlMarkWidth(const QRectF& r)
{
    return qBound(28.0, qMin(r.width() * 0.22, r.height() * 0.85), 56.0);
}

void paintChoiceRadio(QPainter& p, const QRectF& r, const ThemeColors& theme, bool on)
{
    const double d = qBound(12.0, qMin(r.width(), r.height()) * 0.28, 22.0);
    if (d < 8.0 || r.width() < d + 16.0 || r.height() < d + 8.0) {
        return;
    }
    const QRectF outer(r.right() - d - 10.0, r.center().y() - d * 0.5, d, d);
    const QColor ring = on ? (theme.accent.isValid() ? theme.accent : theme.text)
                           : (theme.textSecondary.isValid() ? theme.textSecondary : theme.text);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(ring, qMax(1.6, d * 0.12), Qt::SolidLine, Qt::RoundCap));
    p.drawEllipse(outer);
    if (on) {
        const double inset = d * 0.28;
        p.setPen(Qt::NoPen);
        p.setBrush(ring);
        p.drawEllipse(outer.adjusted(inset, inset, -inset, -inset));
    }
}

void paintThemeCard(QPainter& p, const PageTarget& t, const QRectF& r, const ThemeColors& theme,
                    GlassBackdrop* glass, const QColor& canvas, bool hovered, double progress,
                    bool active)
{
    PageChrome chrome = t.chrome;
    const QColor window = theme.resolveToken(chrome.background.token, canvas).value_or(theme.bgMain);
    const QColor surface = theme.resolveToken(chrome.borderColor.token, canvas)
                               .value_or(ThemeColors::mix(window, theme.text, 0.08));
    const QColor accent = theme.resolveToken(chrome.foreground.token, canvas)
                              .value_or(theme.accent.isValid() ? theme.accent : theme.text);
    const QColor progressCol = theme.resolveToken(chrome.progressColor.token, canvas).value_or(accent);
    if (active) {
        chrome.borderColor = accent;
        chrome.thickness = PageBox::all(qMax(2.4, chrome.resolvedThickness().first()));
    }
    paintSurface(p, r, chrome, theme, glass, false, hovered, active, true, canvas);

    const double pad = qBound(6.0, qMin(r.width(), r.height()) * 0.06, 12.0);
    const double labelH = t.label.isEmpty() ? 0.0 : qBound(18.0, r.height() * 0.22, 28.0);
    const QRectF mock(r.left() + pad, r.top() + pad, r.width() - 2.0 * pad,
                      qMax(16.0, r.height() - 2.0 * pad - labelH - (labelH > 0.0 ? 4.0 : 0.0)));
    if (mock.height() >= 24.0 && mock.width() >= 40.0) {
        const double rad = qBound(6.0, mock.height() * 0.10, 10.0);
        fillRound(p, mock, rad, window);
        const QRectF panel = mock.adjusted(mock.width() * 0.08, mock.height() * 0.12,
                                           -mock.width() * 0.08, -mock.height() * 0.10);
        fillRound(p, panel, qMax(4.0, rad - 2.0), surface);
        const double gap = qBound(4.0, panel.width() * 0.06, 8.0);
        const double inset = qBound(4.0, panel.width() * 0.06, 6.0);
        const double cellH = qBound(18.0, panel.height() * 0.72, panel.height() - 8.0);
        const double cellW = qMax(12.0, (panel.width() - inset * 2.0 - gap) * 0.5);
        const double cellY = panel.center().y() - cellH * 0.5;
        const QRectF kb(panel.left() + inset, cellY, cellW, cellH);
        const QRectF mouse(kb.right() + gap, cellY, cellW, cellH);
        const double cellRad = qBound(4.0, cellH * 0.16, 8.0);
        const double borderW = qBound(1.6, cellH * 0.08, 2.8);
        const double iconSide = qMax(10.0, qMin(cellW, cellH) * 0.56);
        auto iconAt = [&](const QRectF& cell) {
            return QRectF(cell.center().x() - iconSide * 0.5, cell.center().y() - iconSide * 0.5,
                          iconSide, iconSide);
        };

        const QColor tintedBg = ThemeColors::mix(surface, accent, 0.38);
        fillRound(p, kb, cellRad, tintedBg);
        strokeRound(p, kb, cellRad, accent, borderW);
        paintIcon(p, QStringLiteral("keyboardKeys"), iconAt(kb),
                          ThemeColors::contrastOn(tintedBg));

        fillRound(p, mouse, cellRad, surface);
        strokeRound(p, mouse, cellRad, progressCol, borderW);
        paintIcon(p, QStringLiteral("mouse"), iconAt(mouse), accent);
    }

    if (labelH > 0.0) {
        const QRectF labelR(r.left() + 8.0, r.bottom() - pad - labelH, r.width() - 16.0, labelH);
        const QString family = segoeFamily();
        const int flags = int(Qt::AlignHCenter | Qt::AlignVCenter | Qt::TextWordWrap);
        const int px = fontPxToFit(family, active ? QFont::DemiBold : QFont::Normal, 14, 10,
                                   t.label, labelR, flags);
        p.setPen(ThemeColors::contrastOn(window));
        p.setFont(QFont(family, px, active ? QFont::DemiBold : QFont::Normal));
        p.drawText(labelR, flags, t.label);
    }

    if (progress > 0.0 && t.interactive) {
        const PageBox radii = t.chrome.resolvedRadius();
        const QColor buttonFill =
            theme.resolveFill(chrome.background.token, canvas, hovered, active);
        const QColor ink = ThemeColors::contrastOn(window);
        ProgressVisuals ring;
        ring.progressColor = accent;
        paintProgress(p, r, progress, ring.onFill(buttonFill, ink, canvas),
                      ProgressShape::RoundedRect, radii);
    }
}

void paintColorSwatch(QPainter& p, const PageTarget& t, const QRectF& r, const ThemeColors& theme,
                      const QColor& canvas, bool hovered, double progress, bool active,
                      const ProgressVisuals& pv, const QColor& fg, bool roundedRect)
{
    const QColor fill = theme.resolveToken(t.chrome.background.token, canvas).value_or(theme.accent);
    if (!fill.isValid() || r.isEmpty()) {
        return;
    }
    QRectF well;
    double rad = 0.0;
    ProgressShape shape = ProgressShape::Ellipse;
    if (roundedRect) {
        const double pad = qBound(1.5, qMin(r.width(), r.height()) * 0.06, 5.0);
        well = r.adjusted(pad, pad, -pad, -pad);
        rad = qBound(3.0, qMin(well.width(), well.height()) * 0.28, 10.0);
        shape = ProgressShape::RoundedRect;
    } else {
        const double pad = qBound(4.0, qMin(r.width(), r.height()) * 0.14, 16.0);
        const double d = qMax(8.0, qMin(r.width(), r.height()) - 2.0 * pad);
        well = QRectF(r.center().x() - d * 0.5, r.center().y() - d * 0.5, d, d);
        rad = d * 0.5;
    }
    if (well.isEmpty()) {
        return;
    }
    const QColor ink = fg.isValid() ? fg : ThemeColors::contrastOn(fill);
    const double ringW = active ? qBound(2.0, rad * 0.35, 3.2) : (hovered ? 1.5 : 1.0);
    const QColor ring = active ? ink : ThemeColors::mix(fill, ink, 0.22);
    fillRound(p, well, rad, fill);
    strokeRound(p, well, rad, ring, ringW);
    if (progress > 0.0 && t.interactive) {
        paintProgress(p, well.adjusted(-3.0, -3.0, 3.0, 3.0), progress,
                      pv.onFill(fill, ink, canvas), shape, PageBox::all(rad));
    }
}

struct ToggleGeom {
    QRectF text;
    QRectF track;
};

/// Label on the left of the switch, switch on the right, both vertically centered.
ToggleGeom toggleGeom(const QRectF& cell)
{
    const double pad = 10.0;
    const double gap = 8.0;
    double h = qBound(14.0, qMin(cell.height() * 0.42, 22.0), 22.0);
    if (cell.height() < h + 8.0) {
        h = qMax(8.0, cell.height() - 8.0);
    }
    double w = h * 1.8;
    const double maxTrack = qMax(0.0, cell.width() - pad * 2.0 - gap);
    if (w > maxTrack) {
        w = maxTrack;
        h = w / 1.8;
    }
    ToggleGeom g;
    g.track = QRectF(cell.right() - pad - w, cell.center().y() - h * 0.5, qMax(0.0, w), h);
    g.text = QRectF(cell.left() + pad, cell.top(),
                    qMax(0.0, g.track.left() - gap - (cell.left() + pad)), cell.height());
    return g;
}

void paintToggleSwitch(QPainter& p, const QRectF& track, const ThemeColors& theme,
                       const QColor& canvas, bool on)
{
    if (track.width() < 16.0 || track.height() < 10.0) {
        return;
    }
    const QColor seed = canvas.isValid() ? canvas : theme.bgMain;
    QColor fill = on ? theme.accent : ThemeColors::mixTone(seed, 80);
    if (!fill.isValid()) {
        fill = ThemeColors::mixTone(seed, 80);
    }
    fillRound(p, track, track.height() * 0.5, fill);
    const double d = qMax(8.0, track.height() - 6.0);
    const double x = on ? track.right() - d - 3.0 : track.left() + 3.0;
    fillRound(p, QRectF(x, track.center().y() - d * 0.5, d, d), d * 0.5,
              ThemeColors::contrastOn(fill));
}

} // namespace

void paintTarget(QPainter& p, const PageTarget& t, const QRectF& r, const ThemeColors& theme,
                 const QColor& canvas, GlassBackdrop* glass, bool hovered, double progress,
                 bool flashing, bool active, const ProgressVisuals& pv, const Live& live,
                 bool locked)
{
    if (r.isEmpty()) {
        return;
    }
    const PageBox radii = t.chrome.resolvedRadius();
    const double radius = radii.first();
    ProgressVisuals vis = pv;
    if (t.chrome.progressStyle) {
        vis.applyStyle(*t.chrome.progressStyle);
    }
    if (const std::optional<QColor> pc = theme.resolveToken(t.chrome.progressColor.token, canvas)) {
        if (pc->isValid()) {
            vis.progressColor = *pc;
        }
    }
    const QColor fillForFg =
        theme.resolveFill(t.chrome.background.token, canvas, hovered, active);
    QColor fg = theme.readableForeground(fillForFg, t.chrome.foreground.token, canvas);
    if (active && !t.activeState.isEmpty()) {
        const QColor accent = theme.accent.isValid() ? theme.accent : fg;
        fg = ThemeColors::contrastRatio(accent, fillForFg) >= ThemeColors::kReadableContrast
                 ? accent
                 : ThemeColors::contrastOn(fillForFg);
    }
    const QString role = t.role.toLower();
    const bool scrubbing = !live.sliderScrubId.isEmpty()
                           && (sessionKey(t) == live.sliderScrubId || t.id == live.sliderScrubId
                               || t.id.endsWith(QLatin1Char('/') + live.sliderScrubId));
    if (role == QLatin1String("slider")) {
        paintSurface(p, r, t.chrome, theme, glass, false, false, false, false, canvas);
        const QString channel = t.caption.isEmpty() ? t.id : t.caption;
        SliderTrack::paint(p, r, theme, vis, live.previewColor, channel, t.label, hovered, progress,
                           scrubbing, live.sliderScrubT, live.sliderScrubValue,
                           live.sliderScrubProgress);
    } else if (role == QLatin1String("colorfield")) {
        ColorField::paint(p, r, live.previewColor);
    } else if (role == QLatin1String("scrollbar")) {
        paintSurface(p, r, t.chrome, theme, glass, false, false, false, false, canvas);
        ScrollBar::paint(p, r, theme, ScrollBar::parseSpec(t.caption), -1.0, vis,
                         scrubbing ? live.sliderScrubProgress : 0.0);
    } else if (role == QLatin1String("preview")) {
        SliderTrack::paintPreview(p, r, radius, live.previewColor);
        paintLabel(p, t, r, theme, canvas);
    } else if (role == QLatin1String("headpreview")) {
        if (!live.headPreview.isNull()) {
            p.setRenderHint(QPainter::SmoothPixmapTransform, true);
            p.drawImage(r, live.headPreview);
        } else {
            paintSurface(p, r, t.chrome, theme, glass, false, false, false, false, canvas);
            paintLabel(p, t, r, theme, canvas);
        }
    } else if (role == QLatin1String("curvefield")) {
        const QVector<HeadPoseCurvePoint> pts =
            live.curvePoints.isEmpty() ? PoseChart::parseCaption(t.caption) : live.curvePoints;
        PoseChart::paintCurve(p, r, theme, pts, live.curveSelected, live.curveLiveIn,
                              live.curveLiveOn);
    } else if (role == QLatin1String("piepreview")) {
        paintSurface(p, r, t.chrome, theme, glass, false, false, false, false, canvas);
        LookToPiePreviewCaption spec;
        if (!lookToPiePreviewFromCaption(t.caption, spec)) {
            return;
        }
        LookToPieLayout pie;
        pie.count = qBound(1, spec.icons.size(), kLookToPieMaxButtons);
        QPointF origin;
        const ComboMouseHit::Layout layout =
            lookToPiePreviewLayout(QRectF(0, 0, r.width(), r.height()), spec.place, pie, &origin);
        PieOverlay::Appearance a;
        a.layout = layout;
        a.theme = theme;
        a.accent = theme.accent.isValid() ? theme.accent : ThemeColors::defaultProgressColor();
        QVector<QByteArray> iconBytes;
        iconBytes.reserve(pie.count);
        for (int i = 0; i < pie.count; ++i) {
            iconBytes.push_back(spec.icons.at(i).toUtf8());
        }
        for (int i = 0; i < pie.count; ++i) {
            a.sliceIcons[i] = iconBytes.at(i).constData();
        }
        if (spec.selected >= 0 && spec.selected < pie.count) {
            a.armed = true;
            a.armedWedge = spec.selected;
        }
        if (live.pieHoverSlice >= 0 && live.pieHoverSlice < pie.count) {
            a.band = ComboMouseHit::Band::Slice;
            a.wedge = live.pieHoverSlice;
            a.dwellProg = live.pieHoverProg;
        }
        p.save();
        p.setClipRect(r, Qt::IntersectClip);
        p.setRenderHint(QPainter::Antialiasing, true);
        paintPieAppearance(p, r.topLeft() + origin, a);
        p.restore();
    } else if (role == QLatin1String("tab")) {
        paintTab(p, t, r, theme, canvas, hovered, active || t.actions.isEmpty(), progress);
    } else if (role == QLatin1String("face")) {
        paintSurface(p, r, t.chrome, theme, glass, false, false, false, false, canvas);
        paintIconAndText(p, t, r, fg, theme);
    } else if (role == QLatin1String("label") || role == QLatin1String("value")
               || role == QLatin1String("display")) {
        paintSurface(p, r, t.chrome, theme, glass, false, false, false, false, canvas);
        paintLabel(p, t, r, theme, canvas);
    } else if (role == QLatin1String("swatch") || role == QLatin1String("swatchrect")) {
        const bool on = active && !t.activeState.isEmpty();
        paintColorSwatch(p, t, r, theme, canvas, hovered, progress, on, vis, fg,
                         role == QLatin1String("swatchrect"));
    } else {
        const bool on = active && !t.activeState.isEmpty();
        const bool choice = role == QLatin1String("choice");
        const bool toggle = role == QLatin1String("toggle");
        const bool schemeChoice = choice && theme.resolveToken(t.chrome.progressColor.token, canvas)
                                  && theme.resolveToken(t.chrome.background.token, canvas);
        if (schemeChoice) {
            paintThemeCard(p, t, r, theme, glass, canvas, hovered, progress, on);
        } else {
            paintSurface(p, r, t.chrome, theme, glass, false, hovered, on, t.interactive, canvas);
            if (progress > 0.0 && t.interactive) {
                const QColor buttonFill = theme.resolveFill(t.chrome.background.token, canvas,
                                                           hovered && t.interactive, on);
                paintProgress(p, r, progress,
                              vis.onFill(buttonFill, fg, canvas).withItemFlash(fg),
                              ProgressShape::RoundedRect, radii);
            }
            if (toggle) {
                const ToggleGeom geom = toggleGeom(r);
                if (t.icon.isEmpty()) {
                    if (!t.label.isEmpty() && geom.text.width() > 2.0) {
                        const int flags = int(Qt::AlignRight | Qt::AlignVCenter);
                        const QString family = segoeFamily();
                        const int px = fontPxToFit(family, QFont::DemiBold, 13, 10, t.label,
                                                   geom.text, flags);
                        paintLabelText(p, geom.text, QFont(family, px, QFont::DemiBold), flags,
                                       t.label, fg, t.caretIndex, t.selectionStart,
                                       t.selectionEnd);
                    }
                } else {
                    paintIconAndText(p, t, geom.text, fg, theme);
                }
                paintToggleSwitch(p, geom.track, theme, canvas, on);
            } else {
                QRectF content = r;
                if (choice) {
                    content.adjust(0.0, 0.0, -controlMarkWidth(r), 0.0);
                }
                paintIconAndText(p, t, content, fg, theme);
                if (t.phaseIndex >= 0 && t.phases.size() > 1) {
                    const int n = t.phases.size();
                    const double d = 7.0;
                    const double gap = 5.0;
                    const double w = n * d + (n - 1) * gap;
                    double x = r.center().x() - w * 0.5;
                    const double y = r.bottom() - 10.0;
                    for (int i = 0; i < n; ++i) {
                        const QRectF pip(x, y, d, d);
                        const bool pipOn = i == t.phaseIndex;
                        fillRound(p, pip, d * 0.5,
                                  pipOn ? fg : ThemeColors::mix(fg, QColor(0, 0, 0), 0.55));
                        x += d + gap;
                    }
                }
                if (choice) {
                    paintChoiceRadio(p, r, theme, on);
                }
            }
        }
    }
    if (hovered && t.interactive && pv.hoverBorderWidth > 0.0 && pv.hoverBorder.isValid()) {
        strokeRound(p, r, radii, pv.hoverBorder, PageBox::all(pv.hoverBorderWidth));
    }
    if (flashing) {
        const QColor fc = vis.resolvedFlashColor(fg);
        fillRound(p, r, radii, fc);
        strokeRound(p, r, radii, fc, PageBox::all(3.5));
    }
    if (locked) {
        paintLockRadio(p, r, theme.accent.isValid() ? theme.accent : fg);
    }
}

} // namespace BoardPaint
} // namespace gazer
