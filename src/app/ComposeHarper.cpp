#include "app/ComposeUi.h"

#include "assist/GazerCoreText.h"
#include "assist/HarperClient.h"
#include "assist/SoundboardStore.h"
#include "layout/PageHit.h"
#include "layout/PageSession.h"
#include "ui/BoardPaint.h"
#include "ui/OverlaySurface.h"
#include "ui/PhraseLayout.h"
#include "ui/PageHostWindow.h"
#include "ui/PhraseCaretChoose.h"
#include "ui/Theme.h"

#include <algorithm>

#include <QDir>
#include <QFile>
#include <QFont>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QStandardPaths>
#include <QPainter>
#include <QPen>
#include <QScreen>
#include <QTextDocument>

namespace gazer {

constexpr int kHarperFixId = 1000;
constexpr int kHarperCloseId = 1001;
constexpr int kHarperFixAllId = 1002;

struct HarperBubbleButton {
    int id = -1;
    QString label;
    QRectF local;
};

QString harperSentenceHtml(const QVector<HarperSentencePiece>& pieces, const QColor& ink, const QColor& mark)
{
    const QString color = ink.name(QColor::HexRgb);
    QString html = QStringLiteral(
                       "<div style=\"color:%1;\">Did you mean</div>"
                       "<div style=\"color:%1; white-space: pre-wrap;\">")
                       .arg(color);
    const QString bg = QStringLiteral("rgba(%1,%2,%3,0.45)").arg(mark.red()).arg(mark.green()).arg(mark.blue());
    for (const HarperSentencePiece& piece : pieces) {
        QString bit = piece.text.toHtmlEscaped();
        if (piece.marked || piece.active) {
            bit = QStringLiteral("<span style=\"background-color:%1;\">%2</span>").arg(bg, bit);
        }
        if (piece.active) {
            bit = QStringLiteral("<b>%1</b>").arg(bit);
        }
        html += bit;
    }
    html += QStringLiteral("</div>");
    return html;
}

class HarperBubbleOverlay final : public OverlaySurface {
public:
    struct View {
        bool shown = false;
        QRectF bounds;
        QRectF card;
        QVector<HarperBubbleButton> buttons;
        QVector<HarperSentencePiece> pieces;
        QRectF messageLocal;
        QColor mark;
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
        if (!m_view.messageLocal.isEmpty()) {
            QTextDocument doc;
            doc.setDefaultFont(QFont(BoardPaint::segoeFamily(), 15));
            doc.setTextWidth(m_view.messageLocal.width());
            doc.setHtml(harperSentenceHtml(m_view.pieces, text, m_view.mark));
            p.save();
            p.translate(m_view.messageLocal.topLeft());
            doc.drawContents(&p);
            p.restore();
        }
        const QFont buttonFont(BoardPaint::segoeFamily(), 16, QFont::DemiBold);
        for (const HarperBubbleButton& button : m_view.buttons) {
            const bool hot = button.id == m_view.hotId;
            p.setPen(QPen(hot ? arc : border, hot ? 1.6 : 1.0));
            p.setBrush(hot ? hotFill : buttonFill);
            p.drawRoundedRect(button.local, 8, 8);
            if (hot && m_view.progress > 0.001) {
                const double side = qMin(button.local.width(), button.local.height()) - 8.0;
                if (side > 4.0) {
                    const QRectF ring(button.local.center().x() - side * 0.5,
                                      button.local.center().y() - side * 0.5, side, side);
                    p.setPen(QPen(arc, 2.5, Qt::SolidLine, Qt::RoundCap));
                    p.setBrush(Qt::NoBrush);
                    p.drawArc(ring, 90 * 16, int(-m_view.progress * 360.0 * 16.0));
                }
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

HarperBubbleOverlay::View layoutHarperBubble(const QRectF& anchor,
                                            const QVector<HarperSentencePiece>& pieces,
                                            bool showFix, bool showAll, const ThemeColors& theme, int hotId,
                                            double progress)
{
    HarperBubbleOverlay::View view;
    view.hotId = hotId;
    view.progress = progress;
    view.pieces = pieces;
    view.fill = theme.defaultCell();
    view.buttonFill = theme.defaultHover();
    view.buttonHot = theme.defaultActive();
    view.border = theme.border;
    view.text = theme.text;
    view.progressColor = theme.progress.isValid() ? theme.progress : ThemeColors::defaultProgressColor();
    view.mark = view.progressColor;
    constexpr double kShadow = 10.0;
    constexpr double kPad = 16.0;
    constexpr double kGap = 8.0;
    constexpr double kBtnH = 52.0;
    constexpr double kInner = 360.0;
    QTextDocument doc;
    doc.setDefaultFont(QFont(BoardPaint::segoeFamily(), 15));
    doc.setTextWidth(kInner);
    doc.setHtml(harperSentenceHtml(pieces, view.text, view.mark));
    const double messageH = qMax(1.0, doc.size().height());
    const double cardW = kInner + kPad * 2.0;
    double y = kShadow + kPad;
    view.messageLocal = QRectF(kShadow + kPad, y, kInner, messageH);
    y += messageH + 12.0;
    const int textCount = (showFix ? 1 : 0) + (showAll ? 1 : 0);
    const double gaps = kGap * textCount;
    const double textW = textCount > 0 ? (kInner - kBtnH - gaps) / textCount : kInner;
    double x = kShadow + kPad;
    auto addButton = [&](int id, const QString& label, double width) {
        HarperBubbleButton button;
        button.id = id;
        button.label = label;
        button.local = QRectF(x, y, width, kBtnH);
        view.buttons.push_back(button);
        x += width + kGap;
    };
    if (showFix) {
        addButton(kHarperFixId, QStringLiteral("Fix"), textW);
    }
    if (showAll) {
        addButton(kHarperFixAllId, QStringLiteral("Fix all"), textW);
    }
    addButton(kHarperCloseId, QStringLiteral("×"), kBtnH);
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

int latestLintIndex(const QVector<HarperLint>& visible)
{
    int best = -1;
    for (int i = 0; i < visible.size(); ++i) {
        if (best < 0 || visible.at(i).span.end > visible.at(best).span.end) {
            best = i;
        }
    }
    return best;
}

QString harperBubbleKey(const QVector<HarperLint>& visible)
{
    QString key;
    for (const HarperLint& lint : visible) {
        key += QLatin1Char('|');
        key += QString::number(lint.span.start);
        key += QLatin1Char(':');
        key += QString::number(lint.span.end);
        key += QLatin1Char(':');
        key += lint.suggestions.isEmpty() ? QString() : lint.suggestions.front();
    }
    return key;
}

QRectF spanRect(const QVector<PhraseCaretLine>& lines, int start, int end)
{
    QRectF last;
    for (const PhraseCaretLine& line : lines) {
        const int a = qMax(start, line.start);
        const int b = qMin(end, line.end);
        if (a >= b) {
            continue;
        }
        const int n = line.cursorX.size();
        const int i1 = a - line.start;
        const int i2 = b - line.start;
        if (i1 < 0 || i2 < 0 || i1 >= n || i2 >= n) {
            continue;
        }
        const double x1 = line.cursorX.at(i1);
        const double x2 = line.cursorX.at(i2);
        last = QRectF(qMin(x1, x2), line.rect.top(), qMax(1.0, qAbs(x2 - x1)),
                      qMax(1.0, line.rect.height()));
    }
    return last;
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
    return snap;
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
    if (!m_harperPhrase.isEmpty() && m_harperPhrase != m_buffer.text()) {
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
        m_harperCard = {};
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
        m_harperCard = {};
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
    const bool blocked = std::any_of(m_harperRaw.cbegin(), m_harperRaw.cend(), harperBlocksPhraseMemory);
    if (m_settings.harperEnabled && !blocked) {
        rememberPhrase(phrase);
    }
    refresh();
}

namespace {

QString spokenLinesPath()
{
    const QString dir = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    if (dir.isEmpty()) {
        return {};
    }
    QDir().mkpath(dir);
    return QDir(dir).filePath(QStringLiteral("spoken-lines.txt"));
}

} // namespace

void ComposeUi::loadSpokenLines()
{
    static bool loaded = false;
    if (loaded) {
        return;
    }
    loaded = true;
    const QString path = spokenLinesPath();
    if (path.isEmpty()) {
        return;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        return;
    }
    const QByteArray bytes = file.readAll();
    core_ffi::load_user_lines(core_text::viewUtf8(bytes));
}

void ComposeUi::rememberPhrase(const QString& text)
{
    const QString line = text.simplified();
    if (line.isEmpty() || line == m_rememberedPhrase) {
        return;
    }
    m_rememberedPhrase = line;
    const QByteArray utf8 = line.toUtf8();
    core_ffi::note_spoken(core_text::viewUtf8(utf8));
    const QString path = spokenLinesPath();
    if (path.isEmpty()) {
        return;
    }
    QFile file(path);
    if (!file.open(QIODevice::Append | QIODevice::Text)) {
        return;
    }
    file.write(line.toUtf8());
    file.write("\n");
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

QRectF ComposeUi::harperPhraseAnchor() const
{
    for (const PageTarget& target : m_pages.targets()) {
        if (target.pageId == kPageId && localIdOf(target) == QLatin1String("phrase")) {
            const QRectF cell = target.geom.contentOnScreen();
            if (!cell.isEmpty()) {
                return QRectF(cell.center().x(), cell.top(), 1.0, 1.0);
            }
        }
    }
    return {};
}

QRectF ComposeUi::harperSpanAnchor(int start, int end) const
{
    const PageTarget* phrase = nullptr;
    for (const PageTarget& target : m_pages.targets()) {
        if (target.pageId == kPageId && localIdOf(target) == QLatin1String("phrase")) {
            phrase = &target;
            break;
        }
    }
    if (phrase == nullptr) {
        return {};
    }
    const QRectF cell = phrase->geom.contentOnScreen();
    if (cell.isEmpty()) {
        return harperPhraseAnchor();
    }
    const PhraseTextFrame frame = phraseTextFrame(BoardPaint::segoeFamily(), cell, phrase->label, phrase->caption,
                                                   phrase->textStyle, phrase->role, true, false);
    if (!frame.valid) {
        return harperPhraseAnchor();
    }
    QRectF last;
    const QVector<PhraseLineGeom> lines = layoutPhraseLines(frame.textRect, phrase->label, frame.font, frame.flags);
    for (const PhraseLineGeom& line : lines) {
        const int a = qMax(start, line.start);
        const int b = qMin(end, line.end);
        if (a >= b) {
            continue;
        }
        const int n = line.cursorX.size();
        const int i1 = a - line.start;
        const int i2 = b - line.start;
        if (i1 < 0 || i2 < 0 || i1 >= n || i2 >= n) {
            continue;
        }
        const double x1 = line.cursorX.at(i1);
        const double x2 = line.cursorX.at(i2);
        last = QRectF(qMin(x1, x2), line.rect.top(), qMax(1.0, qAbs(x2 - x1)), qMax(1.0, line.rect.height()));
    }
    return last.isEmpty() ? harperPhraseAnchor() : last;
}

void ComposeUi::rebuildHarperBubble()
{
    const HarperSnap snap = harperSnap();
    const int latest = latestLintIndex(snap.visible);
    if (!m_harperPhrase.isEmpty() && m_harperPhrase != m_buffer.text()) {
        return;
    }
    const QString key = harperBubbleKey(snap.visible);
    if (latest < 0 || key == m_harperBubbleClosed) {
        m_harperCard = {};
        hideHarperBubble();
        return;
    }
    const HarperLint& lint = snap.visible.at(latest);
    struct Applied {
        int start = 0;
        int end = 0;
        QString text;
        bool active = false;
    };
    QVector<Applied> edits;
    for (int i = 0; i < snap.visible.size(); ++i) {
        const HarperLint& row = snap.visible.at(i);
        const QVector<HarperEdit> parsed = harperEditsForLint(row);
        if (parsed.isEmpty()) {
            continue;
        }
        const HarperEdit& edit = parsed.front();
        edits.push_back(Applied{edit.start, edit.end, edit.text, i == latest});
    }
    if (edits.isEmpty()) {
        m_harperCard = {};
        hideHarperBubble();
        return;
    }
    std::sort(edits.begin(), edits.end(), [](const Applied& a, const Applied& b) { return a.start > b.start; });
    QString sentence = m_buffer.text();
    struct Mark {
        int start = 0;
        int end = 0;
        bool active = false;
    };
    QVector<Mark> marks;
    int guard = sentence.size();
    int applied = 0;
    Applied activeEdit;
    bool haveActive = false;
    for (const Applied& edit : edits) {
        const int start = qBound(0, edit.start, sentence.size());
        const int end = qBound(start, edit.end, sentence.size());
        if (end > guard) {
            continue;
        }
        sentence.replace(start, end - start, edit.text);
        marks.push_back(Mark{start, start + int(edit.text.size()), edit.active});
        guard = start;
        ++applied;
        if (edit.active) {
            activeEdit = edit;
            haveActive = true;
        }
    }
    if (sentence == m_buffer.text()) {
        m_harperCard = {};
        hideHarperBubble();
        return;
    }
    std::sort(marks.begin(), marks.end(), [](const Mark& a, const Mark& b) { return a.start < b.start; });
    QVector<HarperSentencePiece> pieces;
    int cursor = 0;
    for (const Mark& mark : marks) {
        if (mark.start > cursor) {
            pieces.push_back(HarperSentencePiece{sentence.mid(cursor, mark.start - cursor), false, false});
        }
        if (mark.end > mark.start) {
            pieces.push_back(HarperSentencePiece{sentence.mid(mark.start, mark.end - mark.start), true, mark.active});
        }
        cursor = qMax(cursor, mark.end);
    }
    if (cursor < sentence.size()) {
        pieces.push_back(HarperSentencePiece{sentence.mid(cursor), false, false});
    }
    const bool spanMoved = m_harperCard.spanStart != lint.span.start || m_harperCard.spanEnd != lint.span.end;
    HarperBubbleCard card;
    card.shown = true;
    card.pieces = pieces;
    card.showFix = haveActive;
    card.showAll = applied > 1;
    card.fixStart = activeEdit.start;
    card.fixEnd = activeEdit.end;
    card.fixText = activeEdit.text;
    card.allPhrase = sentence;
    card.spanStart = lint.span.start;
    card.spanEnd = lint.span.end;
    card.key = key;
    m_harperCard = card;
    if (spanMoved) {
        m_bubbleAnchor = {};
    }
}

void ComposeUi::updateHarperBubble(const QPointF& gaze, bool gazeValid, double dt)
{
    if (!isOpen() || capturingPhrase() || !m_harperCard.shown) {
        hideHarperBubble();
        return;
    }
    if (m_harperPhrase == m_buffer.text()) {
        const QRectF anchor = harperSpanAnchor(m_harperCard.spanStart, m_harperCard.spanEnd);
        if (!anchor.isEmpty()) {
            m_bubbleAnchor = anchor;
        }
    }
    if (m_bubbleAnchor.isEmpty()) {
        return;
    }
    if (m_harperBubble == nullptr) {
        m_harperBubble = new HarperBubbleOverlay();
    }
    const int hot = gazeValid ? m_harperBubble->buttonAt(gaze) : -1;
    const PhraseLookStep step = stepPhraseLook(m_harperLook, hot, dt, kPhraseWordDwellMs);
    m_harperLook = step.look;
    const double progress = hot >= 0 && !step.look.latched ? step.look.elapsedMs / kPhraseWordDwellMs : 0.0;
    m_harperBubble->setView(layoutHarperBubble(m_bubbleAnchor, m_harperCard.pieces, m_harperCard.showFix,
                                               m_harperCard.showAll, m_settings.resolvedTheme(), hot, progress));
    if (!step.fired) {
        return;
    }
    if (hot == kHarperCloseId) {
        m_harperBubbleClosed = m_harperCard.key;
        m_harperCard = {};
        hideHarperBubble();
        return;
    }
    if (hot == kHarperFixId && m_harperCard.showFix) {
        const int start = m_harperCard.fixStart;
        const int end = m_harperCard.fixEnd;
        const QString text = m_harperCard.fixText;
        m_harperCard = {};
        hideHarperBubble();
        m_buffer.replaceRange(start, end, text);
        noteHarper();
        refresh();
        return;
    }
    if (hot == kHarperFixAllId && m_harperCard.showAll) {
        const QString sentence = m_harperCard.allPhrase;
        m_harperCard = {};
        hideHarperBubble();
        m_buffer.replaceRange(0, m_buffer.text().size(), sentence);
        noteHarper();
        refresh();
    }
}

} // namespace gazer
