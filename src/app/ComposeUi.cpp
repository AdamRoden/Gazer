#include "app/ComposeUi.h"

#include "app/ComposeAutoType.h"
#include "assist/HarperClient.h"

#include "app/AppSettings.h"
#include "app/ComposeUiInternal.h"
#include "app/IconCatalog.h"
#include "app/SettingsPageBuild.h"
#include "assist/ElevenClient.h"
#include "assist/GazerCoreText.h"
#include "assist/ElevenRequest.h"
#include "assist/SpeechEngine.h"
#include "assist/SoundboardStore.h"
#include "assist/SpeechHistory.h"
#include "assist/SpeechSecrets.h"
#include "assist/TtsService.h"
#include "assist/VoiceStyles.h"
#include "input/KeyStateManager.h"
#include "layout/PageSession.h"
#include "layout/PageTypes.h"
#include "predict/TypingContext.h"
#include "ui/BoardPaint.h"
#include "ui/Theme.h"
#include "utils/Log.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QDir>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QObject>
#include <QStringView>
#include <QTimer>
#include <QtGlobal>
#include <QVector>
#include <algorithm>
#include <cmath>
#include <cstdint>

namespace gazer {
namespace {

rust::String rustString(const QString& text)
{
    const QByteArray bytes = text.toUtf8();
    return rust::String(bytes.constData(), static_cast<std::size_t>(bytes.size()));
}

} // namespace

ComposeUi::ComposeUi(PageSession& pages, SpeechEngine& speech, AppSettings& settings,
                     SpeechSecrets& secrets, ElevenClient& eleven, TtsService& tts,
                     SoundboardStore& board, SpeechHistory& history)
    : m_pages(pages)
    , m_speech(speech)
    , m_settings(settings)
    , m_secrets(secrets)
    , m_eleven(eleven)
    , m_tts(tts)
    , m_board(board)
    , m_history(history)
    , m_iconCatalog(std::make_unique<IconCatalog>())
    , m_harper(std::make_unique<HarperClient>())
{
    QObject::connect(m_harper.get(), &HarperClient::ready, &m_pages, [this]() {
        applyHarperResult(m_harper->resultPhrase(), m_harper->resultLints());
    });
    QObject::connect(m_harper.get(), &HarperClient::spelled, &m_pages,
                     [this](const QString& word, const QStringList& suggestions) {
                         appendSpellingSuggestions(word, suggestions);
                     });
    QObject::connect(m_iconCatalog.get(), &IconCatalog::catalogChanged, m_iconCatalog.get(),
                     [this]() { onIconCatalogChanged(); });
    QObject::connect(m_iconCatalog.get(), &IconCatalog::iconsReady, m_iconCatalog.get(),
                     [this]() { onIconSvgsReady(); });
    loadPredictor();
}

ComposeUi::~ComposeUi()
{
    destroyPhraseChooser();
}

void ComposeUi::setTypingContext(TypingContext* typing)
{
    m_typing = typing;
    if (m_typing && !capturingPhrase()) {
        m_typing->syncPhrase(m_buffer.text(), m_buffer.caret());
    }
}

bool ComposeUi::isCapturing(const QString& sourcePageId) const
{
    return sourcePageId == kPageId || sourcePageId == kVoicesLiveId
           || sourcePageId == kHistoryLiveId || sourcePageId == kFilesLiveId
           || sourcePageId == kItemEditLiveId || sourcePageId == kStylesLiveId
           || sourcePageId == kTagsLiveId || sourcePageId == kFormLiveId
           || sourcePageId == kFieldLiveId || sourcePageId == kRailLiveId
           || sourcePageId == kActionLiveId;
}

bool ComposeUi::isOpen() const
{
    return m_pages.hasPage(QString(kPageId));
}

bool ComposeUi::assignMode() const
{
    return m_interaction == Interaction::Assign;
}

bool ComposeUi::editMode() const
{
    return m_interaction == Interaction::Edit || m_interaction == Interaction::NameEdit;
}

bool ComposeUi::nameEditing() const
{
    return m_interaction == Interaction::NameEdit;
}

bool ComposeUi::capturingPhrase() const
{
    return nameEditing() || borrowingPhrase();
}

bool ComposeUi::hasLive(QLatin1String id) const
{
    return m_pages.hasPage(QString(id));
}

bool ComposeUi::isAllowThroughCommand(const QString& name)
{
    return name.startsWith(QLatin1String("compose."))
           || name.startsWith(QLatin1String("speech."))
           || name.startsWith(QLatin1String("soundboard."))
           || name.startsWith(QLatin1String("history."))
           || name.startsWith(QLatin1String("settings.speech."))
           || name == QLatin1String("volume.dec")
           || name == QLatin1String("volume.inc")
           || name == QLatin1String("toggleDwellSuspend")
           || name == QLatin1String("suspendDwell")
           || name == QLatin1String("resumeDwell")
           || name == QLatin1String("leftShift")
           || name == QLatin1String("rightShift");
}

namespace {

bool isSpaceCommand(const QString& command)
{
    return command.trimmed().compare(QLatin1String("space"), Qt::CaseInsensitive) == 0;
}

} // namespace

bool ComposeUi::tryHandle(const PageAction& a, const QString& sourcePageId)
{
    if (!isCapturing(sourcePageId)) {
        return false;
    }
    const bool typing = a.type == PageActionType::Send
                        || (a.type == PageActionType::Command && isSpaceCommand(a.command));
    if (a.type == PageActionType::Send) {
        handleSend(a);
    } else if (a.type == PageActionType::Command) {
        if (captureLetsCommandThrough(a.command)) {
            return false;
        }
        handleCapturedCommand(a.command);
    } else {
        return false;
    }
    if (typing) {
        releaseOneShotModifiers();
    }
    return true;
}

void ComposeUi::apply()
{
    if (m_apply) {
        m_apply();
    }
    refreshLiveBoards();
}

void ComposeUi::notify(const QString& msg)
{
    if (m_notify && !msg.isEmpty()) {
        m_notify(msg);
    }
}

void ComposeUi::refresh()
{
    syncClosedOverlays();
    updatePredictions();
    m_pages.refreshDecorated();
    m_pages.refreshActive();
    rebuildFiles();
    publishPhraseProof();
    rebuildHarperBubble();
    updateHarperBubble({}, false, 0.0);
    if (m_typing && !capturingPhrase() && !editingFileName()) {
        m_typing->syncPhrase(m_buffer.text(), m_buffer.caret());
    }
}

void ComposeUi::refreshLiveBoards()
{
    rebuildVoices();
    rebuildHistory();
    rebuildItemEdit();
    rebuildStyles();
    rebuildTags();
    rebuildForm();
    rebuildRailAdd();
    refresh();
}

void ComposeUi::syncFromSettings()
{
    allowDictionaryWords();
    noteHarper();
    if (isOpen()) {
        refresh();
    }
}

void ComposeUi::insertText(QStringView chars)
{
    if (chars.isEmpty()) {
        return;
    }
    if (textFieldOpen()) {
        m_fieldBuffer.insert(chars);
        commitEdit();
        return;
    }
    if (nameEditing() && !borrowingPhrase()) {
        return;
    }
    if (!capturingPhrase() && tryHarperAutoReplace(chars)) {
        commitEdit();
        return;
    }
    if (m_settings.composePredictions && !capturingPhrase() && chars == QLatin1String(" ")) {
        const WordPredictor::Query q = WordPredictor::fromPhrase(m_buffer.text(), m_buffer.caret());
        if (!q.typed.isEmpty() && m_predictor.isLexiconWord(q.typed)) {
            if (m_typing) {
                m_typing->noteAcceptedWord(q.sentenceWords, q.typed);
            } else {
                m_predictor.observe(q.sentenceWords, q.typed);
            }
        }
    }
    QStringView text = chars;
    QString capped;
    if (borrowingPhrase()) {
        const int room = VoiceStyles::kNameMax - m_buffer.text().size();
        if (room <= 0) {
            return;
        }
        if (text.size() > room) {
            capped = text.left(room).toString();
            text = capped;
        }
    }
    if (livePhraseTyping() && !m_buffer.hasSelection() && text.size() == 1) {
        const AutoTypeEdit planned = planPhraseInsert(
            m_buffer.text(), m_buffer.caret(), text.at(0),
            [this](QStringView word) { return m_predictor.isProperName(word.toString()); });
        if (planned.apply) {
            applyAutoType(planned);
            commitEdit();
            return;
        }
    }
    m_buffer.insert(text);
    commitEdit();
}

bool ComposeUi::livePhraseTyping() const
{
    return !capturingPhrase() && !textFieldOpen() && !editingFileName();
}

void ComposeUi::applyAutoType(const AutoTypeEdit& edit)
{
    m_buffer.replaceRange(edit.start, edit.end, edit.text);
    m_buffer.setCaret(edit.caret);
    m_buffer.setPunctUndo(edit.punctUndo);
}

void ComposeUi::syncPunctUndo()
{
    if (!m_buffer.punctUndo() || !livePhraseTyping() || !isOpen()) {
        return;
    }
    const QString text = m_buffer.text();
    const int caret = m_buffer.caret();
    const bool onMark = caret >= 2 && caret <= text.size() && text.at(caret - 1).isSpace()
                        && autoTypeStuckPunct(text.at(caret - 2))
                        && (caret < 3 || autoTypeWordChar(text.at(caret - 3)));
    if (!onMark) {
        m_buffer.setPunctUndo(false);
    }
}

bool ComposeUi::shiftHeld() const
{
    return m_keys && m_keys->isHeld(QStringLiteral("shift"));
}

void ComposeUi::releaseOneShotModifiers()
{
    if (!m_keys) {
        return;
    }
    (void)m_keys->releaseOneShot();
}

void ComposeUi::handleSend(const PageAction& a)
{
    if (handleFileSend(a)) {
        return;
    }
    if (handleSearchSend(a)) {
        return;
    }
    if (handleIconQuerySend(a)) {
        return;
    }
    if (handleGuestSend(a)) {
        return;
    }
    const QString top = m_pages.topPageId();
    if (top != kPageId && !capturingPhrase()) {
        return;
    }
    const QString key = compose_detail::queryInsertion(a, nullptr, shiftHeld());
    if (!key.isEmpty()) {
        insertText(key);
    }
}

void ComposeUi::handleCapturedCommand(const QString& command)
{
    const QString c = command.trimmed();
    const QString top = m_pages.topPageId();
    if (c == QLatin1String("escape")) {
        const auto st = m_speech.status();
        if (st.busy || st.speaking) {
            stopSpeech();
            return;
        }
        if (borrowingPhrase()) {
            cancelBorrowedPhrase();
            return;
        }
        if (handleIconKeyboardEscape()) {
            return;
        }
        if (top == kItemEditLiveId) {
            cancelIconPick();
            return;
        }
        if (editingFileName()) {
            (void)handleFileEscape();
            return;
        }
        if (fieldEditing()) {
            cancelFormEditor();
            return;
        }
        if (top == kActionLiveId) {
            closeFormActionList();
            return;
        }
        if (nameEditing()) {
            cancelNameEdit();
            return;
        }
        if ((assignMode() || editMode()) && top == kPageId) {
            cancelAssign();
            return;
        }
        if (handleSearchEscape()) {
            return;
        }
        if (handleFileEscape()) {
            return;
        }
        if (guestCapture()) {
            if (m_guestCommand) {
                m_guestCommand(QStringLiteral("escape"));
            } else {
                endGuestKeyboard();
            }
            return;
        }
        m_pages.closePage(QString(kPageId));
        return;
    }
    if (handleFileCommand(c)) {
        return;
    }
    if (handleSearchCommand(c)) {
        return;
    }
    if (handleIconQueryCommand(c)) {
        return;
    }
    if (handleGuestCommand(c)) {
        return;
    }
    if (capturingPhrase()) {
        if (c == QLatin1String("backspace") || c == QLatin1String("compose.backspace")) {
            backspace();
            return;
        }
        if (handlePhraseCaretKey(c)) {
            return;
        }
        if (c == QLatin1String("space")) {
            insertText(QStringLiteral(" "));
            return;
        }
        if (c == QLatin1String("enter")) {
            QString err;
            if (exportDialogOpen()) {
                (void)consumeFileSpeak(&err);
            } else if (borrowingPhrase()) {
                saveBorrowedPhrase(&err);
            } else if (fieldEditing()) {
                saveFormEditor();
            } else {
                saveNameEdit(&err);
            }
        }
        return;
    }
    if (top != kPageId) {
        return;
    }
    if (c == QLatin1String("backspace") || c == QLatin1String("compose.backspace")) {
        backspace();
        return;
    }
    if (handlePhraseCaretKey(c)) {
        return;
    }
    if (c == QLatin1String("space")) {
        insertText(QStringLiteral(" "));
        return;
    }
    if (c == QLatin1String("enter")) {
        QString err;
        speakOrStop(&err);
    }
}

void ComposeUi::abandonClosedSession()
{
    if (borrowingPhrase()) {
        endBorrowedPhrase();
        m_nameEdit = NameEditKind::None;
        m_editId.clear();
    } else if (nameEditing()) {
        endNameEdit(true);
    } else {
        m_nameEdit = NameEditKind::None;
        m_editId.clear();
        m_nameEditBackup.clear();
    }
    m_interaction = Interaction::Use;
    endIconPick();
    m_editColor.clear();
    m_editBorder.clear();
    m_editIcon.clear();
    if (m_dismissColor) {
        m_dismissColor();
    }
    m_stylePage = 0;
    m_tagPage = 0;
    m_showFavorites = false;
    m_boardActions = false;
    m_formPick = FormPick::None;
    m_historySearch = false;
    m_historyQuery.clear();
    m_historyClearArm = false;
    m_styleSearch = false;
    m_styleQuery.clear();
    m_tagSearch = false;
    m_tagQuery.clear();
    m_railSearch = false;
    m_railQuery.clear();
    m_railPage = 0;
    m_formField = FormField::Name;
    m_formName.clear();
    m_formPhrase.clear();
    m_formPhraseTouched = false;
    m_formAudioPath.clear();
    m_formAudioName.clear();
    m_formAudioClear = false;
    closeFieldEditor();
    clearVoiceQuery();
    stopListScroll();
    m_guestKeys = false;
    m_editKeyFace.clear();
    m_borrowedCompose = false;
    if (!hasLive(kFilesLiveId)) {
        m_fileJob = FileJob::Speak;
        m_historyClipPath.clear();
        m_historyClipName.clear();
        m_topicExportId.clear();
        m_topicExportName.clear();
    }
    m_composeAuthored = {};
}

void ComposeUi::onSessionChanged()
{
    if (isOpen()) {
        const QString face = editKeyFace();
        if (face != m_editKeyFace) {
            m_editKeyFace = face;
            m_pages.refreshDecorated();
        }
    }
    if (isOpen() || hasLive(kItemEditLiveId)) {
        return;
    }
    abandonClosedSession();
}

bool ComposeUi::openCompose(QString* error)
{
    const bool wasOpen = isOpen();
    if (!wasOpen) {
        abandonClosedSession();
    }
    if (!m_pages.openPage(QString(kPageId), error)) {
        return false;
    }
    rebuildBoard();
    syncPunctUndo();
    return true;
}

bool ComposeUi::speakOrStop(QString* error)
{
    if (borrowingPhrase()) {
        return saveBorrowedPhrase(error);
    }
    if (fieldEditing()) {
        saveFormEditor();
        return true;
    }
    if (exportDialogOpen()) {
        return consumeFileSpeak(error);
    }
    if (nameEditing()) {
        return saveNameEdit(error);
    }
    if (consumeFileSpeak(error)) {
        return true;
    }
    const auto st = m_speech.status();
    if (st.busy || st.speaking) {
        stopSpeech();
        return true;
    }
    const QString text = m_buffer.text().trimmed();
    if (text.isEmpty()) {
        return true;
    }
    m_speech.speak(text, SpeakKind::Composed, true);
    return true;
}

void ComposeUi::stopSpeech()
{
    m_speech.stop();
    refresh();
}

void ComposeUi::clear()
{
    if (blockItemKeys()) {
        return;
    }
    editTarget().clear();
    commitEdit();
}

bool ComposeUi::undo()
{
    if (blockItemKeys()) {
        return false;
    }
    const bool ok = editTarget().undo();
    commitEdit();
    return ok;
}

bool ComposeUi::redo()
{
    if (blockItemKeys()) {
        return false;
    }
    const bool ok = editTarget().redo();
    commitEdit();
    return ok;
}

void ComposeUi::backspace()
{
    if (blockItemKeys()) {
        return;
    }
    if (livePhraseTyping() && !m_buffer.hasSelection()) {
        const AutoTypeEdit planned = planPhraseBackspace(
            m_buffer.text(), m_buffer.caret(), m_buffer.punctUndo(),
            [this](QStringView word) { return m_predictor.isProperName(word.toString()); });
        if (planned.apply) {
            applyAutoType(planned);
            commitEdit();
            return;
        }
    }
    editTarget().backspace();
    commitEdit();
}

void ComposeUi::deleteWord()
{
    if (blockItemKeys()) {
        return;
    }
    editTarget().deleteWord();
    commitEdit();
}

void ComposeUi::removeVisibleWord(int slot)
{
    m_buffer.removeVisibleWord(slot);
    commitEdit();
}

void ComposeUi::moveEndOfWord(int slot)
{
    m_buffer.moveCaretToVisibleWordEdge(slot, false);
    refresh();
}

void ComposeUi::moveStartOfWord(int slot)
{
    m_buffer.moveCaretToVisibleWordEdge(slot, true);
    refresh();
}

void ComposeUi::selectWord(int slot)
{
    m_buffer.selectVisibleWord(slot);
    refresh();
}

void ComposeUi::selectAll()
{
    if (blockItemKeys()) {
        return;
    }
    editTarget().selectAll();
    if (textFieldOpen()) {
        rebuildFieldEditor();
        return;
    }
    refresh();
}

void ComposeUi::deselect()
{
    if (blockItemKeys()) {
        return;
    }
    editTarget().collapseSelection();
    if (textFieldOpen()) {
        rebuildFieldEditor();
        return;
    }
    refresh();
}

bool ComposeUi::copy()
{
    if (blockItemKeys()) {
        return false;
    }
    QClipboard* clip = QGuiApplication::clipboard();
    if (!clip) {
        return false;
    }
    const ComposeBuffer& buf = editTarget();
    clip->setText(buf.hasSelection() ? buf.selectedText() : buf.text());
    return true;
}

void ComposeUi::cut()
{
    if (blockItemKeys()) {
        return;
    }
    ComposeBuffer& buf = editTarget();
    if (!buf.hasSelection()) {
        return;
    }
    if (QClipboard* clip = QGuiApplication::clipboard()) {
        clip->setText(buf.selectedText());
    }
    buf.backspace();
    commitEdit();
}

void ComposeUi::paste()
{
    if (blockItemKeys()) {
        return;
    }
    QClipboard* clip = QGuiApplication::clipboard();
    if (!clip) {
        return;
    }
    const QString text = clip->text();
    if (text.isEmpty()) {
        return;
    }
    if (editingFileName()) {
        insertFileName(text);
        return;
    }
    editTarget().insert(text);
    commitEdit();
}

void ComposeUi::pageChips(int delta)
{
    if (capturingPhrase()) {
        return;
    }
    m_buffer.pageChips(delta);
    refresh();
}

void ComposeUi::setSpeechModel(const QString& model)
{
    m_settings.speechModel = ElevenRequest::normalizeModelId(model);
    m_voicePage = 0;
    apply();
}

void ComposeUi::nudgeSpeed(int dir)
{
    if (!m_settings.nudge(QStringLiteral("speechSpeed"), dir)) {
        return;
    }
    apply();
}

void ComposeUi::nudgePitch(int dir)
{
    if (!m_settings.nudge(QStringLiteral("speechPitch"), dir)) {
        return;
    }
    apply();
}

void ComposeUi::nudgeVolume(int dir)
{
    if (!m_settings.nudge(QStringLiteral("speechVolume"), dir)) {
        return;
    }
    apply();
}

QString ComposeUi::ellipsis(const QString& text, int maxChars)
{
    if (text.size() <= maxChars) {
        return text;
    }
    return text.left(qMax(0, maxChars - 1)) + QChar(0x2026);
}

void ComposeUi::decoratePage(PageDocument& doc) const
{
    if (doc.id != kPageId) {
        return;
    }
    if (!m_composeAuthored.isValid()) {
        m_composeAuthored = doc;
    }
    applyGuestChrome(doc);
    if (!doc.findCell(QStringLiteral("topic_0"))) {
        fillSoundboard(doc);
    }
    stampEditKeys(doc);
    const auto st = m_speech.status();
    const bool stop = st.busy || st.speaking;
    const bool naming = capturingPhrase();

    auto paint = [&](PageGrid& g, auto& self) -> void {
        for (PageCell& c : g.cells) {
            if (c.id == QLatin1String("phrase")) {
                c.selectionStart = -1;
                c.selectionEnd = -1;
                if (borrowingPhrase()) {
                    presentNamingPhrase(c);
                } else if (nameEditing()) {
                    c.label = m_buffer.text();
                    c.caretIndex = -1;
                    c.caretLine = -1;
                    c.role = QStringLiteral("display");
                    c.caption.clear();
                } else {
                    c.label = m_buffer.text();
                    c.caretIndex = qBound(0, m_buffer.caret(), c.label.size());
                    if (m_buffer.hasSelection()) {
                        c.selectionStart = m_buffer.selectionStart();
                        c.selectionEnd = m_buffer.selectionEnd();
                    }
                    c.caretLine = phraseCaretLine(c.label, c.caretIndex);
                    c.role = QStringLiteral("display");
                    if (editMode()) {
                        c.caption = QStringLiteral("Dwell a phrase to edit, or an empty cell to add");
                    } else if (assignMode()) {
                        c.caption = QStringLiteral("Dwell a cell to save");
                    } else if (!m_boardNote.isEmpty()) {
                        c.caption = m_boardNote;
                    } else if (m_speech.elevenLatched()) {
                        c.caption = QStringLiteral("Using SAPI (network)");
                    } else {
                        c.caption.clear();
                    }
                }
            } else if (c.id == QLatin1String("speak") && !naming) {
                c.label.clear();
                c.icon = stop ? QStringLiteral("Sleep") : QStringLiteral("Speak");
            }
        }
        for (PageGrid& sub : g.subGrids) {
            self(sub, self);
        }
    };
    for (PageGrid& g : doc.grids) {
        paint(g, paint);
    }
    layoutPredictRow(doc);
    layoutPhraseBox(doc);
}

namespace {

QString displayWord(const QString& word, const QString& typed, bool capFirst)
{
    if (word == QLatin1String("i")) {
        return QStringLiteral("I");
    }
    bool anyLetter = false;
    bool allCaps = true;
    for (const QChar c : typed) {
        if (!c.isLetter()) {
            continue;
        }
        anyLetter = true;
        if (c.isLower()) {
            allCaps = false;
        }
    }
    if (anyLetter && allCaps && typed.size() > 1) {
        return word.toUpper();
    }
    if (capFirst && !word.isEmpty()) {
        QString s = word;
        s[0] = s[0].toUpper();
        return s;
    }
    return word;
}

} // namespace

void ComposeUi::loadPredictor()
{
    const QString path = QDir(QCoreApplication::applicationDirPath())
                             .filePath(QStringLiteral("resources/predict/model.bin"));
    QString err;
    if (!m_predictor.loadFile(path, &err) && !m_predictWarned) {
        m_predictWarned = true;
        GAZER_WARN << "Word predictions unavailable:" << err;
    }
    allowLexiconWords();
    allowDictionaryWords();
    loadSpokenLines();
}

void ComposeUi::allowLexiconWords()
{
    const QStringList lexicon = m_predictor.lexiconWords();
    if (lexicon.isEmpty()) {
        return;
    }
    rust::Vec<rust::String> words;
    words.reserve(static_cast<std::size_t>(lexicon.size()));
    for (const QString& word : lexicon) {
        words.push_back(rustString(word));
    }
    core_ffi::allow_words(std::move(words));
}

void ComposeUi::allowDictionaryWords()
{
    if (m_settings.harperDictionary.isEmpty()) {
        return;
    }
    rust::Vec<rust::String> words;
    words.reserve(static_cast<std::size_t>(m_settings.harperDictionary.size()));
    for (const QString& word : m_settings.harperDictionary) {
        words.push_back(rustString(word));
    }
    core_ffi::allow_words(std::move(words));
}

void ComposeUi::updatePredictions()
{
    m_shown.clear();
    if (capturingPhrase() || !m_settings.composePredictions) {
        return;
    }
    appendWordPredictions();
}

ComposeUi::ShownPrediction ComposeUi::predictionChip(const QString& word) const
{
    const QString text = m_buffer.text();
    const int caret = m_buffer.hasSelection() ? m_buffer.selectionEnd() : m_buffer.caret();
    const WordPredictor::Query q = WordPredictor::fromPhrase(text, caret);
    ShownPrediction shown;
    int start = caret;
    int end = caret;
    bool trailing = true;
    QString raw;
    if (!q.typed.isEmpty()) {
        start = q.activeStart;
        end = q.activeEnd;
        trailing = end >= text.size();
        raw = text.mid(start, end - start);
    }
    shown.label = displayWord(word, raw, false);
    shown.start = start;
    shown.end = end;
    QString piece = shown.label;
    if (trailing) {
        piece.append(QLatin1Char(' '));
    }
    if (start > 0 && start <= text.size() && !text[start - 1].isSpace() && !piece.isEmpty()
        && !piece.front().isSpace()) {
        piece.prepend(QLatin1Char(' '));
    }
    shown.insertText = piece;
    shown.learnWord = word;
    shown.learnLeft = q.sentenceWords;
    return shown;
}

void ComposeUi::appendWordPredictions()
{
    const QString text = m_buffer.text();
    const int caret = m_buffer.hasSelection() ? m_buffer.selectionEnd() : m_buffer.caret();
    const QByteArray utf8 = text.toUtf8();
    const QString prefix =
        core_text::qFromRust(core_ffi::open_prefix(core_text::viewUtf8(utf8), static_cast<int32_t>(caret)));
    rust::Vec<rust::String> hits = core_ffi::predict_words(
        core_text::viewUtf8(utf8), static_cast<int32_t>(caret), WordPredictor::kMaxSuggestions);
    const auto rankedWords = [&](rust::Vec<rust::String>& into) {
        if (!m_predictor.isLoaded()) {
            return;
        }
        const WordPredictor::Query query = WordPredictor::fromPhrase(text, caret);
        const QVector<WordPredictor::Hit> ranked =
            m_predictor.suggest(query, WordPredictor::kMaxSuggestions);
        for (const WordPredictor::Hit& hit : ranked) {
            if (hit.replacesPrevious || hit.word.isEmpty()) {
                continue;
            }
            const QByteArray bytes = hit.word.toUtf8();
            if (!core_ffi::is_allowed_word(core_text::viewUtf8(bytes))) {
                continue;
            }
            into.push_back(rustString(hit.word));
        }
    };
    if (prefix.isEmpty()) {
        m_spellWord.clear();
        m_spellHits.clear();
        if (hits.empty()) {
            rankedWords(hits);
        }
    } else if (hits.size() < static_cast<std::size_t>(WordPredictor::kMaxSuggestions)) {
        rust::Vec<rust::String> extra;
        rankedWords(extra);
        if (hits.size() >= 5) {
            m_spellWord.clear();
            m_spellHits.clear();
        } else if (prefix != m_spellWord) {
            m_spellWord = prefix;
            m_spellHits.clear();
            m_harper->spell(prefix);
        }
        if (!m_spellHits.isEmpty() && prefix == m_spellWord) {
            for (const QString& word : m_spellHits) {
                extra.push_back(rustString(word));
            }
        }
        if (!extra.empty()) {
            const QByteArray prefixUtf8 = prefix.toUtf8();
            hits = core_ffi::merge_extra(std::move(hits), std::move(extra),
                                          core_text::viewUtf8(prefixUtf8),
                                          WordPredictor::kMaxSuggestions);
        }
    }
    for (const rust::String& hit : hits) {
        m_shown.push_back(predictionChip(core_text::qFromRust(hit)));
    }
}

void ComposeUi::appendSpellingSuggestions(const QString& word, const QStringList& suggestions)
{
    if (word != m_spellWord || capturingPhrase() || !m_settings.composePredictions) {
        return;
    }
    m_spellHits = suggestions;
    refresh();
}

void ComposeUi::acceptPrediction(int slot)
{
    if (capturingPhrase() || slot < 0 || slot >= m_shown.size()) {
        return;
    }
    const ShownPrediction shown = m_shown[slot];
    dismissPhraseChooser();
    m_buffer.replaceRange(shown.start, shown.end, shown.insertText);
    commitEdit();
}

void ComposeUi::presentNamingPhrase(PageCell& cell) const
{
    const int cap = borrowingPhrase() ? VoiceStyles::kNameMax : 24;
    const QString raw = m_buffer.text().trimmed();
    cell.label = ellipsis(raw, cap);
    const int visLen = qMin(raw.size(), cap);
    cell.caretIndex = qBound(0, qBound(0, m_buffer.caret(), visLen), cell.label.size());
    cell.caretLine = phraseCaretLine(cell.label, cell.caretIndex);
    cell.selectionStart = -1;
    cell.selectionEnd = -1;
    cell.caption = m_borrowed == BorrowedPhrase::Tag
                       ? QStringLiteral("Type a tag, then Save")
                   : m_borrowed == BorrowedPhrase::Style
                       ? QStringLiteral("Type a style name, then Save")
                       : QStringLiteral("Type a name, then Save");
    cell.textStyle = QStringLiteral("title");
    cell.role = QStringLiteral("display");
}

void ComposeUi::stampComposerChrome(PageDocument&) const {}

bool ComposeUi::presentLive(const QString& id, PageDocument doc, QString* error, bool restack)
{
    doc.id = id;
    return m_pages.attachDocument(std::move(doc), error, false, restack);
}

bool ComposeUi::elevenMode() const
{
    return ElevenRequest::isElevenModel(ElevenRequest::normalizeModelId(m_settings.speechModel));
}

QString ComposeUi::currentVoiceId() const
{
    return elevenMode() ? m_settings.elevenVoiceId.trimmed() : m_settings.sapiVoiceToken.trimmed();
}

void ComposeUi::syncClosedOverlays()
{
    if (m_listScroll == ListScroll::History && !hasLive(kHistoryLiveId)) {
        stopListScroll();
    } else if (m_listScroll == ListScroll::Voices && !hasLive(kVoicesLiveId)) {
        stopListScroll();
        clearVoiceQuery();
    } else if (m_listScroll == ListScroll::Files && !hasLive(kFilesLiveId)) {
        stopListScroll();
    } else if (m_listScroll == ListScroll::Icons && !hasLive(kItemEditLiveId)) {
        stopListScroll();
    }
    if (!hasLive(kVoicesLiveId)) {
        clearVoiceQuery();
    }
    if (!hasLive(kHistoryLiveId)) {
        m_historySearch = false;
        m_historyQuery.clear();
        m_historyClearArm = false;
    }
    if (!hasLive(kStylesLiveId)) {
        m_styleSearch = false;
        m_styleQuery.clear();
    }
    if (!hasLive(kTagsLiveId)) {
        m_tagSearch = false;
        m_tagQuery.clear();
    }
    if (!hasLive(kRailLiveId)) {
        m_railSearch = false;
        m_railQuery.clear();
    }
    if (m_listScroll == ListScroll::Styles && !hasLive(kStylesLiveId)) {
        stopListScroll();
    } else if (m_listScroll == ListScroll::Tags && !hasLive(kTagsLiveId)) {
        stopListScroll();
    } else if (m_listScroll == ListScroll::Rail && !hasLive(kRailLiveId)) {
        stopListScroll();
    }
    if (m_fieldEditor != FieldEditor::None && !hasLive(kFieldLiveId)) {
        m_fieldEditor = FieldEditor::None;
        m_fieldBuffer.clear();
    }
    if (!hasLive(kItemEditLiveId) && (m_editIcons || m_iconKeyboard)) {
        const bool keys = m_iconKeyboard;
        endIconPick();
        if (keys && m_iconCatalog) {
            // Unstamp Esc after this refresh returns. Rebuilding here re-enters refresh.
            QTimer::singleShot(0, m_iconCatalog.get(), [this]() {
                if (isOpen()) {
                    rebuildBoard();
                }
            });
        }
    }
}

} // namespace gazer
