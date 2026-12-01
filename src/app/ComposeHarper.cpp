#include "app/ComposeUi.h"

#include "assist/HarperClient.h"
#include "assist/SoundboardStore.h"
#include "layout/PageHit.h"
#include "layout/PageSession.h"
#include "ui/BoardPaint.h"
#include "ui/OverlaySurface.h"
#include "ui/PageHostWindow.h"
#include "ui/PhraseCaretChoose.h"
#include "ui/Theme.h"

#include <QFont>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QPainter>
#include <QPen>
#include <QScreen>

namespace gazer {

constexpr int kHarperAcceptId = 1000;
constexpr int kHarperDismissId = 1001;

struct HarperBubbleButton {
    int id = -1;
    QString label;
    QRectF local;
};

class HarperBubbleOverlay final : public OverlaySurface {
public:
    struct View {
        bool shown = false;
        QRectF bounds;
        QRectF card;
        QVector<HarperBubbleButton> buttons;
        QString message;
        QRectF messageLocal;
        QColor fill;
        QColor buttonFill;
        QColor buttonHot;
        QColor border;
        QColor text;
        QColor progressColor;
        int hotId = -1;
        double progress = 0.0;

        [[nodiscard]] QRectF cardScreen() const
        {
            if (!shown || card.isEmpty()) {
                return {};
            }
            return card.translated(bounds.topLeft());
        }
    };

    void setView(const View& view)
    {
        m_view = view;
        if (!view.shown || view.bounds.isEmpty()) {
            hide();
            return;
        }
        setGeometry(view.bounds.toAlignedRect());
        showOverlay();
        update();
    }

    [[nodiscard]] bool containsScreen(const QPointF& screen) const
    {
        return m_view.cardScreen().contains(screen);
    }

    [[nodiscard]] QRectF cardScreen() const { return m_view.cardScreen(); }

    [[nodiscard]] int buttonAt(const QPointF& screen) const
    {
        if (!m_view.shown) {
            return -1;
        }
        const QPointF local = screen - m_view.bounds.topLeft();
        for (const HarperBubbleButton& button : m_view.buttons) {
            if (button.local.contains(local)) {
                return button.id;
            }
        }
        return -1;
    }

protected:
    void paintEvent(QPaintEvent*) override
    {
        if (!m_view.shown) {
            return;
        }
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing, true);
        const QRectF card = m_view.card;
        const QColor fill = m_view.fill.isValid() ? m_view.fill : QColor(0x1E, 0x1E, 0x1E);
        const QColor border = m_view.border.isValid() ? m_view.border : QColor(0x3A, 0x3A, 0x3A);
        const QColor text = m_view.text.isValid() ? m_view.text : QColor(0xF5, 0xF5, 0xF5);
        const QColor hotFill = m_view.buttonHot.isValid() ? m_view.buttonHot : fill;
        const QColor buttonFill = m_view.buttonFill.isValid() ? m_view.buttonFill : fill;
        const QColor arc = m_view.progressColor.isValid() ? m_view.progressColor : QColor(0, 220, 255);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(0, 0, 0, 70));
        p.drawRoundedRect(card.adjusted(0, 3, 0, 5), 8, 8);
        p.setBrush(fill);
        p.setPen(QPen(border, 1.0));
        p.drawRoundedRect(card, 8, 8);
        if (!m_view.message.isEmpty() && !m_view.messageLocal.isEmpty()) {
            p.setPen(text);
            p.setFont(QFont(BoardPaint::segoeFamily(), 15));
            p.drawText(m_view.messageLocal, int(Qt::AlignLeft | Qt::AlignVCenter | Qt::TextWordWrap),
                       m_view.message);
        }
        const QFont buttonFont(BoardPaint::segoeFamily(), 16, QFont::DemiBold);
        for (const HarperBubbleButton& button : m_view.buttons) {
            const bool hot = button.id == m_view.hotId;
            p.setPen(QPen(hot ? arc : border, hot ? 1.6 : 1.0));
            p.setBrush(hot ? hotFill : buttonFill);
            p.drawRoundedRect(button.local, 8, 8);
            if (hot && m_view.progress > 0.001) {
                p.setPen(QPen(arc, 2.5, Qt::SolidLine, Qt::RoundCap));
                p.setBrush(Qt::NoBrush);
                p.drawArc(button.local.adjusted(3, 3, -3, -3), 90 * 16,
                          int(-m_view.progress * 360.0 * 16.0));
            }
            p.setPen(text);
            p.setFont(buttonFont);
            p.drawText(button.local, int(Qt::AlignCenter), button.label);
        }
    }

private:
    View m_view;
};

QRectF screenAround(const QPointF& p)
{
    QScreen* screen = QGuiApplication::screenAt(p.toPoint());
    if (screen == nullptr) {
        screen = QGuiApplication::primaryScreen();
    }
    return screen != nullptr ? QRectF(screen->geometry()) : QRectF(0, 0, 1920, 1080);
}

HarperBubbleOverlay::View layoutHarperBubble(const QRectF& anchor, const QString& message,
                                            const ThemeColors& theme, int hotId, double progress)
{
    HarperBubbleOverlay::View view;
    view.hotId = hotId;
    view.progress = progress;
    view.message = message;
    view.fill = theme.defaultCell();
    view.buttonFill = theme.defaultHover();
    view.buttonHot = theme.defaultActive();
    view.border = theme.border;
    view.text = theme.text;
    view.progressColor = theme.progress.isValid() ? theme.progress : ThemeColors::defaultProgressColor();
    constexpr double kShadow = 10.0;
    constexpr double kPad = 16.0;
    constexpr double kGap = 8.0;
    constexpr double kBtnH = 52.0;
    constexpr double kInner = 320.0;
    const QFont messageFont(BoardPaint::segoeFamily(), 15);
    const QFontMetricsF messageFm(messageFont);
    const double messageH = view.message.isEmpty()
                                ? 0.0
                                : messageFm.boundingRect(QRectF(0, 0, kInner, 800), int(Qt::TextWordWrap),
                                                         view.message)
                                          .height()
                                      + 4.0;
    const double cardW = kInner + kPad * 2.0;
    double y = kShadow + kPad;
    if (!view.message.isEmpty()) {
        view.messageLocal = QRectF(kShadow + kPad, y, kInner, messageH);
        y += messageH + 12.0;
    }
    const double buttonW = (kInner - kGap) * 0.5;
    HarperBubbleButton accept;
    accept.id = kHarperAcceptId;
    accept.label = QStringLiteral("Accept");
    accept.local = QRectF(kShadow + kPad, y, buttonW, kBtnH);
    view.buttons.push_back(accept);
    HarperBubbleButton dismiss;
    dismiss.id = kHarperDismissId;
    dismiss.label = QStringLiteral("Dismiss");
    dismiss.local = QRectF(accept.local.right() + kGap, y, buttonW, kBtnH);
    view.buttons.push_back(dismiss);
    y += kBtnH;
    const double cardH = y - kShadow + kPad;
    view.card = QRectF(kShadow, kShadow, cardW, cardH);
    QRectF bounds(0, 0, cardW + kShadow * 2.0, cardH + kShadow * 2.0);
    const QRectF screen = screenAround(anchor.center());
    bounds.moveLeft(anchor.center().x() - bounds.width() * 0.5);
    bounds.moveBottom(anchor.top() - 6.0);
    if (bounds.top() < screen.top() + 8.0) {
        bounds.moveTop(anchor.bottom() + 6.0);
    }
    if (bounds.left() < screen.left() + 8.0) {
        bounds.moveLeft(screen.left() + 8.0);
    }
    if (bounds.right() > screen.right() - 8.0) {
        bounds.moveRight(screen.right() - 8.0);
    }
    if (bounds.bottom() > screen.bottom() - 8.0) {
        bounds.moveBottom(screen.bottom() - 8.0);
    }
    view.shown = true;
    view.bounds = bounds;
    return view;
}

namespace {

HarperLintFilter harperFilter(const AppSettings& settings)
{
    HarperLintFilter filter;
    filter.spelling = settings.harperSpelling;
    filter.grammar = settings.harperGrammar;
    filter.capitalization = settings.harperCapitalization;
    filter.punctuation = settings.harperPunctuation;
    filter.style = settings.harperStyle;
    return filter;
}

int lintAt(const QVector<HarperLint>& visible, int start, int end)
{
    if (start < 0 || end <= start) {
        return -1;
    }
    for (int i = 0; i < visible.size(); ++i) {
        if (harperSpansOverlap(visible.at(i).span.start, visible.at(i).span.end, start, end)) {
            return i;
        }
    }
    return -1;
}

} // namespace

QStringList ComposeUi::harperDictionaryWords() const
{
    QStringList raw = m_settings.harperDictionary;
    raw += m_predictor.userWords();
    for (const SoundboardTopic& topic : m_board.topics()) {
        raw.push_back(topic.name);
        for (const SoundboardButton& button : topic.buttons) {
            raw.push_back(button.label);
        }
    }
    return harperDictionaryLines(raw);
}

ComposeUi::HarperSnap ComposeUi::harperSnap() const
{
    HarperSnap snap;
    if (!m_settings.harperEnabled || capturingPhrase() || m_harperPhrase != m_buffer.text()) {
        return snap;
    }
    snap.visible = visibleHarperLints(m_harperRaw, m_buffer.text(), m_buffer.caret(),
                                      harperFilter(m_settings), harperDictionaryWords());
    snap.focus = lintAt(snap.visible, m_harperFocusStart, m_harperFocusEnd);
    return snap;
}

bool ComposeUi::focusHarperOn(int wordStart, int wordEnd)
{
    const int prevStart = m_harperFocusStart;
    const int prevEnd = m_harperFocusEnd;
    const HarperSnap snap = harperSnap();
    const int index = lintAt(snap.visible, wordStart, wordEnd);
    if (index < 0) {
        m_harperFocusStart = -1;
        m_harperFocusEnd = -1;
        if (prevStart >= 0) {
            hideHarperBubble();
        }
    } else {
        m_harperFocusStart = snap.visible.at(index).span.start;
        m_harperFocusEnd = snap.visible.at(index).span.end;
    }
    return prevStart != m_harperFocusStart || prevEnd != m_harperFocusEnd;
}

void ComposeUi::publishPhraseProof()
{
    PageHostWindow* window = m_pages.window();
    if (window == nullptr) {
        return;
    }
    QString key;
    for (const PageTarget& target : window->targets()) {
        if (target.pageId == kPageId && localIdOf(target) == QLatin1String("phrase")) {
            key = sessionKey(target);
            break;
        }
    }
    if (key.isEmpty()) {
        return;
    }
    QVector<PhraseProofSpan> spans;
    for (const HarperLint& lint : harperSnap().visible) {
        PhraseProofSpan span;
        span.start = lint.span.start;
        span.end = lint.span.end;
        spans.push_back(span);
    }
    window->setPhraseProof(key, std::move(spans));
}

void ComposeUi::noteHarper()
{
    if (!m_harper || !isOpen()) {
        return;
    }
    if (capturingPhrase()) {
        m_harper->cancel();
        m_harperRaw.clear();
        m_harperPhrase.clear();
        m_harperSubmitKey.clear();
        m_harperFocusStart = -1;
        m_harperFocusEnd = -1;
        hideHarperBubble();
        return;
    }
    if (editingFileName()) {
        return;
    }
    if (!m_settings.harperEnabled || m_buffer.text().isEmpty()) {
        m_harper->cancel();
        m_harperRaw.clear();
        m_harperPhrase.clear();
        m_harperSubmitKey.clear();
        m_harperFocusStart = -1;
        m_harperFocusEnd = -1;
        hideHarperBubble();
        return;
    }
    const QString text = m_buffer.text();
    const QString dialect = canonicalHarperDialect(m_settings.harperDialect);
    const QStringList words = harperDictionaryWords();
    const QString key = text + QLatin1Char('\n') + dialect + QLatin1Char('\n') + words.join(QLatin1Char('\n'));
    if (key == m_harperSubmitKey) {
        return;
    }
    if (text != m_harperPhrase) {
        m_harperFocusStart = -1;
        m_harperFocusEnd = -1;
        hideHarperBubble();
    }
    m_harperSubmitKey = key;
    HarperRequest req;
    req.phrase = text;
    req.dialect = dialect;
    req.words = words;
    m_harper->request(req);
}

void ComposeUi::applyHarperResult(const QString& phrase, QVector<HarperLint> lints)
{
    if (capturingPhrase() || editingFileName() || phrase != m_buffer.text()) {
        return;
    }
    m_harperRaw = std::move(lints);
    m_harperPhrase = phrase;
    if (lintAt(harperSnap().visible, m_harperFocusStart, m_harperFocusEnd) < 0) {
        m_harperFocusStart = -1;
        m_harperFocusEnd = -1;
        hideHarperBubble();
    }
    refresh();
}

bool ComposeUi::tryHarperAutoReplace(QStringView chars)
{
    if (m_settings.harperReplacements.isEmpty() || m_buffer.hasSelection()) {
        return false;
    }
    const HarperAutoReplace hit = matchHarperAutoReplace(m_buffer.text(), m_buffer.caret(), chars,
                                                         m_settings.harperReplacements);
    if (!hit.matched) {
        return false;
    }
    m_harperFocusStart = -1;
    m_harperFocusEnd = -1;
    hideHarperBubble();
    m_buffer.replaceRange(hit.start, hit.end, hit.text);
    return true;
}

void ComposeUi::hideHarperBubble()
{
    m_harperLook = {};
    m_bubbleAnchor = {};
    if (m_harperBubble != nullptr) {
        m_harperBubble->setView({});
    }
}

void ComposeUi::destroyHarperBubble()
{
    delete m_harperBubble;
    m_harperBubble = nullptr;
    m_harperLook = {};
}

bool ComposeUi::harperBubbleContains(const QPointF& gaze) const
{
    return m_harperBubble != nullptr && m_harperBubble->containsScreen(gaze);
}

QRectF ComposeUi::harperBubbleCard() const
{
    return m_harperBubble != nullptr ? m_harperBubble->cardScreen() : QRectF();
}

bool ComposeUi::harperCovers(const QRectF& rect) const
{
    const QRectF card = harperBubbleCard();
    return !card.isEmpty() && !rect.isEmpty() && card.intersects(rect);
}

bool ComposeUi::fillHarperChips()
{
    const HarperSnap snap = harperSnap();
    if (snap.focus < 0 || !harperFixAll(m_buffer.text(), snap.visible).available) {
        return false;
    }
    const HarperLint& lint = snap.visible.at(snap.focus);
    for (const HarperChip& chip : harperChipsForLint(lint)) {
        if (chip.label.isEmpty()) {
            continue;
        }
        ShownPrediction shown;
        shown.label = chip.label;
        shown.insertText = chip.replacement;
        shown.start = chip.spanStart;
        shown.end = chip.spanEnd;
        m_shown.push_back(std::move(shown));
    }
    return !m_shown.isEmpty();
}

void ComposeUi::updateHarperBubble(const QPointF& gaze, bool gazeValid, double dt, const QRectF& wordRect)
{
    if (capturingPhrase() || m_caret.host != CaretLook::Host::Phrase) {
        hideHarperBubble();
        return;
    }
    const HarperSnap snap = harperSnap();
    if (snap.focus < 0) {
        hideHarperBubble();
        return;
    }
    if (!wordRect.isEmpty()) {
        m_bubbleAnchor = wordRect;
    }
    if (m_bubbleAnchor.isEmpty()) {
        return;
    }
    const QRectF anchor = m_bubbleAnchor;
    const HarperFixAll fix = harperFixAll(m_buffer.text(), snap.visible);
    if (!fix.available) {
        hideHarperBubble();
        return;
    }
    const QString sentence = fix.phrase;
    const QString message = QStringLiteral("Did you mean\n%1").arg(sentence);
    if (m_harperBubble == nullptr) {
        m_harperBubble = new HarperBubbleOverlay();
    }
    const int hot = gazeValid ? m_harperBubble->buttonAt(gaze) : -1;
    const PhraseLookStep step = stepPhraseLook(m_harperLook, hot, dt, kPhraseWordDwellMs);
    m_harperLook = step.look;
    const double progress = hot >= 0 && !step.look.latched ? step.look.elapsedMs / kPhraseWordDwellMs : 0.0;
    m_harperBubble->setView(layoutHarperBubble(anchor, message, m_settings.resolvedTheme(), hot, progress));
    if (!step.fired) {
        return;
    }
    m_harperFocusStart = -1;
    m_harperFocusEnd = -1;
    if (hot == kHarperDismissId) {
        m_buffer.collapseSelection();
        hideHarperBubble();
        refresh();
        return;
    }
    if (hot == kHarperAcceptId) {
        hideHarperBubble();
        m_buffer.replaceRange(0, m_buffer.text().size(), sentence);
        noteHarper();
        refresh();
    }
}

} // namespace gazer
