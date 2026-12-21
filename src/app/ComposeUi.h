#pragma once

#include "app/AppSettings.h"
#include "app/ComposeFilesDetail.h"
#include "app/ComposeAutoType.h"
#include "assist/ComposeBuffer.h"
#include "assist/HarperLint.h"
#include "assist/GazeTrack.h"
#include "ui/PhraseCaretChoose.h"
#include "assist/SoundboardStore.h"
#include "assist/VoiceCatalog.h"
#include "assist/VoiceStyles.h"
#include "core/GazePoint.h"
#include "predict/WordPredictor.h"
#include "layout/InvalidGazeGrace.h"
#include "layout/PageTypes.h"

#include <QByteArray>
#include <QColor>
#include <QElapsedTimer>
#include <QString>
#include <QStringList>
#include <QStringView>
#include <QVector>
#include <functional>
#include <memory>

namespace gazer {

class ElevenClient;
class HarperClient;
class KeyStateManager;
class PageSession;
class HarperBubbleOverlay;
class PhraseCaretOverlay;
class PhraseStyleChipOverlay;
struct PageTarget;
class TypingContext;
class SpeechHistory;
class SpeechEngine;

struct HarperSentencePiece {
    QString text;
    bool marked = false;
    bool active = false;
};
class SpeechSecrets;
class TtsService;
class IconCatalog;

/// Gaze composer: capture Send/mapping on the compose page, stamp labels,
/// voice and history live boards. Borrowed keyboard and the settings-file
/// strip: `ComposeBorrow.cpp`.
class ComposeUi {
public:
    static constexpr auto kPageId = QLatin1String("compose");
    static constexpr auto kVoicesLiveId = QLatin1String("compose_voices_live");
    static constexpr auto kHistoryLiveId = QLatin1String("compose_history_live");
    static constexpr auto kFilesLiveId = QLatin1String("compose_files_live");
    static constexpr auto kItemEditLiveId = QLatin1String("compose_item_edit_live");
    static constexpr auto kStylesLiveId = QLatin1String("compose_styles_live");
    static constexpr auto kTagsLiveId = QLatin1String("compose_tags_live");
    static constexpr auto kFormLiveId = QLatin1String("compose_form_live");
    static constexpr auto kActionLiveId = QLatin1String("compose_action_live");
    static constexpr auto kFieldLiveId = QLatin1String("compose_field_live");
    static constexpr auto kRailLiveId = QLatin1String("compose_rail_live");

    ComposeUi(PageSession& pages, SpeechEngine& speech, AppSettings& settings,
              SpeechSecrets& secrets, ElevenClient& eleven, TtsService& tts,
              SoundboardStore& board, SpeechHistory& history);
    ~ComposeUi();

    void setApplyFn(std::function<void()> fn) { m_apply = std::move(fn); }
    void setNotifyFn(std::function<void(const QString&)> fn) { m_notify = std::move(fn); }
    /// Color on the item editor opens the settings color picker. Save calls the commit.
    void setColorPickerFns(std::function<bool(const QColor& initial, const QString& title,
                                               std::function<void(const QColor&)> commit,
                                               QString* error)>
                               open,
                           std::function<void()> dismissGuest)
    {
        m_colorPick = std::move(open);
        m_dismissColor = std::move(dismissGuest);
    }
    void setTypingContext(TypingContext* typing);
    void setPhraseKeys(KeyStateManager* keys);
    [[nodiscard]] WordPredictor& predictor() { return m_predictor; }

    [[nodiscard]] bool isOpen() const;
    [[nodiscard]] bool assignMode() const;
    [[nodiscard]] bool editMode() const;
    [[nodiscard]] bool nameEditing() const;
    [[nodiscard]] bool editIconPalette() const { return m_editIcons; }
    [[nodiscard]] QString activeTopicId() const;
    [[nodiscard]] QString currentVoiceId() const;
    /// Consume Send and mapping/modifier Commands while compose (or a compose
    /// live board) is capturing. Composer builtins return false so dispatch runs them.
    [[nodiscard]] bool tryHandle(const PageAction& a, const QString& sourcePageId);

    void decoratePage(PageDocument& doc) const;

    ComposeBuffer& buffer() { return m_buffer; }
    [[nodiscard]] const ComposeBuffer& buffer() const { return m_buffer; }

    bool openCompose(QString* error);
    /// Reset assign/edit/name-edit when Speak and its live boards are gone.
    void onSessionChanged();
    bool speakOrStop(QString* error);
    void stopSpeech();
    void clear();
    bool undo();
    bool redo();
    void backspace();
    void deleteWord();
    void selectAll();
    void deselect();
    void cut();
    bool copy();
    void paste();
    void pageChips(int delta);
    void applyStyle(const QString& encoded);
    void clearStyle();
    void pageStyles(int delta);
    void stylesGoto(int offset);
    void tagsGoto(int offset);
    void railGoto(int offset);
    void railPage(int delta);
    void toggleStyleFavorite(const QString& encoded);
    void trashStyle(const QString& encoded);
    void beginStyleName();
    void insertSavedTag(const QString& encoded);
    void toggleTagFavorite(const QString& encoded);
    void trashTag(const QString& encoded);
    void pageTags(int delta);
    void beginTagName();
    void removeVisibleWord(int slot);
    void acceptPrediction(int slot);
    /// Move the phrase caret. ±1 follows Shift like an arrow key.
    void nudgePhraseCaret(int delta);
    void moveEndOfWord(int slot);
    void moveStartOfWord(int slot);
    void selectWord(int slot);
    void refresh();
    void refreshLiveBoards();
    /// Refresh the open Speak board after settings change.
    void syncFromSettings();
    void onCatalogReady(bool ok, const QString& error);

    bool openVoices(QString* error = nullptr);
    void setSpeechModel(const QString& model);
    void selectVoice(const QString& encodedId);
    void toggleFavorite(const QString& encodedId = {});
    void previewCurrent();
    void previewVoice(const QString& encodedId);
    void voicesPage(int delta);
    void voicesGoto(int offset);
    void setGenderFilter(const QString& gender);
    void setLangFilter(const QString& language);
    void toggleLangBrowse();
    void toggleVoiceSearch();
    void nudgeSpeed(int dir);
    void nudgePitch(int dir);
    void nudgeVolume(int dir);

    bool pin(QString* error = nullptr);
    void cancelAssign();
    bool editPins();
    bool saveNameEdit(QString* error = nullptr);
    void cancelNameEdit();
    bool deleteNameEdit(QString* error = nullptr);
    /// Settings color picker for the background. The color stays until Save.
    void showEditColors();
    /// Settings color picker for the border. A custom border is also the label color.
    void showEditBorder();
    /// Searchable Material Symbols board, the same size as the color picker.
    /// The footer is Clear, the current icon, Save, and Cancel. Save applies
    /// the icon. Cancel discards it. Tiles move one row at a time.
    void showEditIcons();
    /// Dwell on Search. Shows the Speak keyboard until Enter or Esc.
    void focusIconSearch();
    bool pickIcon(int index, QString* error = nullptr);
    void saveIconPick();
    void cancelIconPick();
    /// Move the icon tiles by `rows` (one row is eight tiles).
    void scrollIconRows(int rows);
    /// Jump to tile row `row`. The scrollbar offset is a row, not an icon.
    void iconsGoto(int row);
    /// Export browser. Same board as import, with the file-name editor.
    bool exportBoard(QString* error = nullptr);
    /// Phrase editor. Converts the assigned clip to an MP3 in the history save dialog.
    bool exportPhraseAudio(QString* error = nullptr);
    /// Topic editor. Same export browser as the action menu, with only that topic.
    bool exportTopic(QString* error = nullptr);
    /// Import/merge browser.
    bool importChoose(QString* error = nullptr);
    /// Import/merge browser. The actions grid has no separate File Explorer button.
    bool openFiles(QString* error = nullptr);
    /// Settings import or export on the same file browser and Speak keyboard.
    bool openSettingsFiles(bool exportMode, QString* error = nullptr);
    /// Borrow the Speak keyboard (letters, shift, symbols) for another field.
    bool beginGuestKeyboard(QString* error = nullptr);
    void endGuestKeyboard();
    /// `insert` receives one character or a space. `command` is backspace, space, enter, or escape.
    void setGuestText(std::function<void(const QString&)> insert,
                      std::function<void(const QString&)> command);
    void setSettingsFileHandlers(std::function<bool(const QString& path, QString* error)> importFn,
                                 std::function<bool(const QString& path, QString* error)> exportFn);
    bool pickImportFile(int index, QString* error = nullptr);
    void pageImportFiles(int delta);
    /// Move the file list by `rows`. A list row is one file. A tile row is eight.
    void scrollFileRows(int rows);
    /// Move the export file-name caret. ±1 follows Shift like the phrase.
    void nudgeFileCaret(int delta);
    /// List shows the detail columns. Tiles shows a grid of icons.
    void setFileTiles(bool tiles);
    bool browserUp(QString* error = nullptr);
    bool browserPrev(QString* error = nullptr);
    bool browserForward(QString* error = nullptr);
    bool browserGoto(int index, QString* error = nullptr);
    /// Open a Places entry. Empty path is This PC.
    bool browserPlace(int index, QString* error = nullptr);
    bool browserSave(QString* error = nullptr);
    void browserBack();
    /// Yes on the File Explorer confirm row. Reads or writes only here.
    bool confirmFileYes(QString* error = nullptr);
    void confirmFileNo();
    void filesGoto(int offset);
    bool importMerge(QString* error = nullptr);
    bool importReplace(QString* error = nullptr);
    bool openPinEdit(const QString& buttonId, QString* error = nullptr);
    /// Phrase editor. Opens the file browser so a saved audio file can be assigned on Save.
    /// A phrase that already has audio starts in that file's folder.
    bool browsePhraseAudio(QString* error = nullptr);
    /// Assign button on that browser. Asks Yes before remembering the file.
    bool usePhraseAudio(QString* error = nullptr);
    /// Drop the phrase's saved audio. The board changes when the phrase is saved.
    bool clearPhraseAudio(QString* error = nullptr);
    bool openTopicEdit(const QString& topicId, QString* error = nullptr);
    bool playSoundboard(const QString& buttonId, QString* error = nullptr);
    /// Insert the button's phrase at the composer caret. Does not play it.
    bool insertSoundboard(const QString& buttonId, QString* error = nullptr);
    bool assignSoundboard(const QString& cellOrButtonId, QString* error = nullptr);
    /// Edit mode: create a button on that cell and open the phrase editor.
    bool openNewButtonEditor(int row, int col, QString* error = nullptr);
    bool setTopic(const QString& topicId, QString* error = nullptr);
    bool newTopic(QString* error = nullptr);
    bool loadStarters(QString* error = nullptr);

    bool openHistory(QString* error = nullptr);
    /// Clear the query on the open tag, style, voice, or history sheet.
    void clearSearch();
    /// Close the other Speak list sheets before opening `keep`.
    void closeComposeSheets(QLatin1String keep);
    bool clearHistory(QString* error = nullptr);
    bool openStyles(QString* error = nullptr);
    bool openTags(QString* error = nullptr);
    void toggleRail();
    void toggleBoardActions();
    bool openRailAdd(QString* error = nullptr);
    void addRailFavorite(const QString& spec);
    void removeRailFavorite(int index);
    /// Open the one-row editor for the name or the phrase.
    void focusFormField(const QString& which);
    void saveFormEditor();
    void cancelFormEditor();
    void clearFormEditor();
    void nudgeFormIndex(int delta);
    void nudgeFormCols(int delta);
    void nudgeFormRows(int delta);
    void nudgeFormCommand(int delta);
    void openFormActionList();
    void pickFormAction(const QString& type);
    void closeFormActionList();
    void beginFormPick(const QString& which);
    void clearFormPick(const QString& which);
    void finishFormPick();
    bool playHistory(const QString& id, QString* error = nullptr);
    bool restoreHistory(const QString& id, QString* error = nullptr);
    bool deleteHistory(const QString& id, QString* error = nullptr);
    /// Open the file browser so this history clip can be saved as an MP3.
    bool saveHistory(const QString& id, QString* error = nullptr);
    void historyPage(int delta);
    void historyGoto(int offset);
    void onHistoryReady(const QString& phrase, const QString& backend, const QString& modelId,
                        const QString& voiceId, const QString& clipPath);
    /// Drag a list scrollbar after the lock-on ring. The export file name uses the phrase caret look.
    void onGaze(const GazePoint& point);
    /// True while a phrase or file-name word, or Copy, should not activate the cell underneath.
    [[nodiscard]] bool claimsCaretGaze(const GazePoint& point) const;

private:
    [[nodiscard]] bool isCapturing(const QString& sourcePageId) const;
    /// Phrase buffer holds a topic, pin, style, or tag name.
    [[nodiscard]] bool capturingPhrase() const;
    [[nodiscard]] bool borrowingPhrase() const;
    /// Put the phrase back. Does not change the keyboard layer.
    void endBorrowedPhrase();
    /// Put the phrase back and refresh the style or tag sheet.
    void cancelBorrowedPhrase();
    bool saveBorrowedPhrase(QString* error);
    [[nodiscard]] bool handleSearchSend(const PageAction& action);
    [[nodiscard]] bool handleSearchCommand(const QString& command);
    [[nodiscard]] bool handleIconQuerySend(const PageAction& action);
    [[nodiscard]] bool handleIconQueryCommand(const QString& command);
    [[nodiscard]] bool handleSearchEscape();
    void clearVoiceQuery();
    enum class SearchSheet { None, Voice, History, Style, Tag, Rail };
    [[nodiscard]] SearchSheet activeSearchSheet() const;
    [[nodiscard]] QString* searchQuery(SearchSheet sheet);
    void onSearchEdited(SearchSheet sheet);
    void handleSend(const PageAction& a);
    void handleCapturedCommand(const QString& command);
    [[nodiscard]] bool shiftHeld() const;
    /// Drop one-shot Down modifiers after a captured Send or space. LockedDown stays.
    void releaseOneShotModifiers();
    void insertText(QStringView chars);
    void apply();
    void notify(const QString& msg);
    static QString ellipsis(const QString& text, int maxChars);
    static bool isAllowThroughCommand(const QString& name);
    /// Captured commands that still reach the dispatcher.
    [[nodiscard]] bool captureLetsCommandThrough(const QString& command) const;
    enum class Interaction { Use, Assign, Edit, NameEdit };
    enum class NameEditKind { None, Topic, Pin };

    void rebuildBoard();
    /// Label, source, and clip or utterance copied from the composer. Empty when the phrase is empty.
    SoundboardButton phraseSeed();
    [[nodiscard]] PageDim speakBoardWidth() const;
    void fillSoundboard(PageDocument& doc) const;
    /// Keyboard Edit toggles topic and soundboard edit on the Speak page.
    void stampEditKeys(PageDocument& doc) const;
    [[nodiscard]] QString editKeyFace() const;
    void fillTopicsMode(PageDocument& doc) const;

    void ensureBrowserEntries() const;
    [[nodiscard]] bool editingFileName() const;
    /// History MP3 or one-topic export is the top page. Enter must not save the item.
    [[nodiscard]] bool exportDialogOpen() const;
    /// Phrase buffer, or the file name while the file browser is the top page.
    [[nodiscard]] ComposeBuffer& editTarget();
    void insertFileName(QStringView chars);
    /// Send, mapping keys, and Escape while the file name is being edited.
    [[nodiscard]] bool handleFileSend(const PageAction& action);
    [[nodiscard]] bool handleFileCommand(const QString& command);
    [[nodiscard]] bool handleFileEscape();
    [[nodiscard]] bool consumeFileSpeak(QString* error);
    void rebuildFiles();
    void navigateBrowser(const QString& dir);
    PageDocument buildFilesDocument() const;
    enum class FileConfirm { None, Import, Merge, Export };
    enum class FileMode { Import, Export };
    using FileJob = files_detail::BrowserJob;
    bool openFileMode(FileMode mode, QString* error, FileJob job = FileJob::Speak);
    [[nodiscard]] bool guestCapture() const;
    [[nodiscard]] bool keyboardBorrowed() const;
    /// Settings import/export is showing the Speak file browser.
    [[nodiscard]] bool settingsFileKeyboard() const;
    [[nodiscard]] bool handleGuestSend(const PageAction& action);
    [[nodiscard]] bool handleGuestCommand(const QString& command);
    void applyGuestChrome(PageDocument& doc) const;
    void releaseBorrowedKeyboard();
    bool noteFileFailure(const QString& msg, QString* error);
    /// Folder plus the typed export name. Empty after `noteFileFailure`.
    [[nodiscard]] files_detail::BrowserFace browserFace() const;
    [[nodiscard]] QString exportDestination(QString* error);
    bool writeSettingsExport(QString* error);
    bool importSettingsSelection(QString* error);
    bool armFileConfirm(FileConfirm kind, QString* error);
    bool requestFileImport(bool replace, QString* error);
    bool writeExport(QString* error);
    bool writeHistoryClip(QString* error);
    bool writeWorkspaceFile(const QString& path, QString* error);
    bool loadPendingFile(const QString& path, QString* error);
    bool readSelectedWorkspace(QString* error);
    void restoreFileLayers();
    [[nodiscard]] QString selectedJsonPath() const;
    [[nodiscard]] QString selectedAudioPath() const;
    [[nodiscard]] QString selectedTypedFile(const QString& suffix) const;
    [[nodiscard]] QString selectedBrowserFile() const;
    bool rememberPhraseAudio(QString* error);
    [[nodiscard]] QString phraseAudioSource() const;
    [[nodiscard]] QString phraseAudioLeaf() const;
    [[nodiscard]] QString fileConfirmQuestion() const;
    /// `keep` survives closing File Explorer. Edits drop either kind.
    void setBoardNote(const QString& text, bool keep = false);
    void dismissBoardNote();
    void commitEdit();
    PageDocument buildStylesDocument();
    PageDocument buildTagsDocument();
    PageDocument buildFormDocument() const;
    PageDocument buildActionListDocument() const;
    void showEditColor(bool border);
    PageDocument buildRailAddDocument();
    void rebuildStyles();
    void rebuildTags();
    void rebuildForm();
    void rebuildRailAdd();
    void fillRail(PageDocument& doc) const;
    bool applyFormDrafts(QString* error = nullptr);
    [[nodiscard]] QString formNameText() const;
    [[nodiscard]] QString formPhraseText() const;
    [[nodiscard]] QString formCommandLabel() const;
    [[nodiscard]] int formItemCount() const;
    [[nodiscard]] int formLiveIndex() const;
    /// Columns or rows already occupied on the topic being edited.
    [[nodiscard]] int formOccupiedSpan(bool rows) const;
    [[nodiscard]] bool fieldEditing() const;
    [[nodiscard]] bool textFieldOpen() const;
    /// Name edit is up and the keyboard is not typing into a field popup.
    [[nodiscard]] bool blockItemKeys() const;
    void closeFieldEditor();
    void rebuildFieldEditor();
    bool nudgeFieldCaret(const QString& command);
    PageDocument buildFieldDocument() const;
    [[nodiscard]] QVector<AppSettings::RailFavorite> railItems() const;
    void storeRail(const QVector<AppSettings::RailFavorite>& items);
    void stampComposerChrome(PageDocument& doc) const;
    void presentNamingPhrase(PageCell& cell) const;
    void showComposeLayer(int layer);
    bool saveStyleName(QString* error = nullptr);
    void cancelStyleName();
    bool saveTagName(QString* error = nullptr);
    void cancelTagName();
    void exitVoiceSearch();
    void storeStyleCatalog(const VoiceStyles::Catalog& catalog);
    [[nodiscard]] VoiceStyles::Catalog styleCatalog() const;
    bool importPending(bool replace, QString* error);
    void applyImportedSpeech(const SoundboardStore::WorkspaceImportedSettings& imported);
    void updatePredictions();
    void appendWordPredictions();
    void layoutPredictRow(PageDocument& doc) const;
    void layoutPhraseBox(PageDocument& doc) const;
    void loadPredictor();
    void allowLexiconWords();
    void allowDictionaryWords();
    void loadSpokenLines();
    void rememberPhrase(const QString& text);
    void closeItemEdit();
    /// Drop the icon board, the draft, the query, and the search keyboard.
    void endIconPick();
    void clearIconSession();
    void closeIconKeyboard();
    [[nodiscard]] bool handleIconKeyboardEscape();
    void onIconCatalogChanged();
    void onIconSvgsReady();
    [[nodiscard]] QStringList iconHits() const;
    void prefetchVisibleIcons();
    void prefetchBoardIcons();
    void prefetchIcons(const QStringList& names);
    bool beginNameEdit(NameEditKind kind, const QString& target, const QString& initial);
    void endNameEdit(bool restorePhrase);
    void finishItemEditor(bool restorePhrase);
    void abandonClosedSession();
    void syncClosedOverlays();
    void loadEditAppearance();
    void persistEditAppearance();
    bool presentItemEdit(QString* error = nullptr);
    void rebuildItemEdit();
    [[nodiscard]] bool hasLive(QLatin1String id) const;
    [[nodiscard]] bool nameEditCanDelete() const;
    PageDocument buildItemEditDocument() const;

    [[nodiscard]] bool elevenMode() const;
    [[nodiscard]] QVector<VoiceCatalog::Voice> currentVoices() const;
    [[nodiscard]] QVector<VoiceCatalog::Voice> filteredVoices() const;
    PageDocument buildVoicesDocument();
    bool presentLive(const QString& id, PageDocument doc, QString* error, bool restack = true);
    void rebuildVoices();
    void requestCatalogIfNeeded();

    PageDocument buildHistoryDocument();
    void rebuildHistory();
    struct CaretLook {
        enum class Host { None, Phrase, File };
        Host host = Host::None;
        QVector<PhraseWordSpan> words;
        QVector<PhraseCaretLine> lines;
        PhraseCaretButton button;
        bool shown = false;
        bool gazeLive = false;
        PhraseWordLook wordLook;
        PhraseLook buttonLook;
        int copiedStart = -1;
        int copiedEnd = -1;
        int ackGen = 0;
        QElapsedTimer ack;
    };
    void feedListScrollGaze(const GazePoint& point);
    void feedCaret(const GazePoint& point);
    void feedStyleChip(const GazePoint& point);
    void stopListScroll();
    void dismissPhraseChooser();
    void hideCaretCopy();
    void destroyPhraseChooser();
    void showCaretCopy(const QRectF& anchor);
    void updateCaretChooser(const QPointF& gaze, bool gazeValid);
    void destroyStyleChip();
    void refreshStyleChip(bool hot);
    [[nodiscard]] QString styleChipLabel() const;
    void publishCaretGrow(const PageTarget* target, int start, int end, double scale);
    void publishCaret(int caretBefore, int selStartBefore, int selEndBefore);
    void applyCaretChoice(PhraseCaretChoice choice);
    void selectCaretWord(int index);
    void useCaretHost(CaretLook::Host host);
    void idleCaret(const PageTarget* target);
    void runCaret(const GazePoint& point, const QRectF& anchor);
    [[nodiscard]] ComposeBuffer& caretBuffer();
    [[nodiscard]] const ComposeBuffer& caretBuffer() const;
    [[nodiscard]] const PageTarget* caretTarget();
    [[nodiscard]] int caretBoldWord() const;
    [[nodiscard]] bool caretShift() const;
    [[nodiscard]] int phraseCaretLine(const QString& label, int caret) const;
    void syncCaretTyping();
    void nudgeActiveCaret(int delta);
    [[nodiscard]] bool handlePhraseCaretKey(const QString& command);
    void finishCaretKey();
    [[nodiscard]] bool exportCaretEngaged() const;
    [[nodiscard]] double caretLookDt(const GazePoint& point);

    PageSession& m_pages;
    SpeechEngine& m_speech;
    AppSettings& m_settings;
    SpeechSecrets& m_secrets;
    ElevenClient& m_eleven;
    TtsService& m_tts;
    SoundboardStore& m_board;
    SpeechHistory& m_history;
    ComposeBuffer m_buffer;
    std::function<void()> m_apply;
    std::function<void(const QString&)> m_notify;
    std::function<bool(const QColor&, const QString&, std::function<void(const QColor&)>, QString*)>
        m_colorPick;
    std::function<void()> m_dismissColor;

    bool m_voicesLoading = false;
    QString m_genderFilter;
    int m_voicePage = 0;
    Interaction m_interaction = Interaction::Use;
    NameEditKind m_nameEdit = NameEditKind::None;
    QString m_editId;
    QString m_nameEditBackup;
    /// Icon list is open. The phrase keeps `m_editIcon` until Save.
    bool m_editIcons = false;
    QString m_editColor;
    QString m_editBorder;
    QString m_editIcon;
    QString m_iconDraft;
    /// First visible tile row. Cell 0 of that row is `m_iconRow * 8`.
    int m_iconRow = 0;
    QString m_iconQuery;
    /// Search owns the Speak keyboard. Esc and Ctrl replace Edit and Actions.
    bool m_iconKeyboard = false;
    std::unique_ptr<IconCatalog> m_iconCatalog;
    QByteArray m_pendingImport;
    QString m_pendingImportName;
    QString m_pendingImportPath;
    /// Empty directory means the drive list. File Explorer reads and writes this folder.
    QString m_browserDir;
    QString m_boardNote;
    /// Result notes stay on the phrase after File Explorer closes.
    bool m_boardNoteKeep = false;
    mutable QStringList m_browserEntries;
    mutable bool m_browserFresh = false;
    /// First visible File Explorer item.
    int m_fileOffset = 0;
    /// Tile grid instead of the detail columns. List is the default.
    bool m_fileTiles = false;
    FileConfirm m_fileConfirm = FileConfirm::None;
    FileMode m_fileMode = FileMode::Import;
    FileJob m_fileJob = FileJob::Speak;
    /// History row being saved. Cleared when the file browser closes.
    QString m_historyClipPath;
    QString m_historyClipName;
    /// Topic editor export. Cleared when that browser closes.
    QString m_topicExportId;
    QString m_topicExportName;
    /// Settings search owns inserts. The Speak phrase is left alone.
    bool m_guestKeys = false;
    /// Last keyboard Edit face. A session change restamps when this flips.
    QString m_editKeyFace;
    /// Compose was opened only to lend its keyboard. Close it when the loan ends.
    bool m_borrowedCompose = false;
    std::function<void(const QString&)> m_guestInsert;
    std::function<void(const QString&)> m_guestCommand;
    std::function<bool(const QString& path, QString* error)> m_settingsImport;
    std::function<bool(const QString& path, QString* error)> m_settingsExport;
    /// Speak layers under File Explorer. Restored when it closes.
    QVector<int> m_fileRestoreLayers;
    QStringList m_fileBack;
    QStringList m_fileForward;
    /// Export name. The Speak keyboard types into this while the file browser is on top.
    ComposeBuffer m_fileName;
    int m_historyPage = 0;
    /// Phrase buffer is borrowed for a style or tag name. The two never overlap.
    enum class BorrowedPhrase { None, Style, Tag };
    BorrowedPhrase m_borrowed = BorrowedPhrase::None;
    int m_borrowCaret = 0;
    int m_tagPage = 0;
    int m_stylePage = 0;
    enum class FormField { Name, Phrase };
    enum class FieldEditor { None, Name, Phrase };
    /// Sidebar lists favorites instead of topics. Not saved. The board no longer reads this.
    bool m_showFavorites = false;
    /// Actions grid replaces the topic buttons. Not saved.
    bool m_boardActions = false;
    /// Voice-list name query. Typed on the Speak keyboard, not into the phrase.
    bool m_voiceSearch = false;
    bool m_historySearch = false;
    QString m_historyQuery;
    bool m_historyClearArm = false;
    bool m_styleSearch = false;
    QString m_styleQuery;
    bool m_tagSearch = false;
    QString m_tagQuery;
    bool m_railSearch = false;
    QString m_railQuery;
    int m_railPage = 0;
    FormField m_formField = FormField::Name;
    FieldEditor m_fieldEditor = FieldEditor::None;
    /// Text in the field popup. The composer phrase stays in `m_buffer`.
    ComposeBuffer m_fieldBuffer;
    QString m_formName;
    QString m_formPhrase;
    bool m_formPhraseTouched = false;
    /// Phrase-editor action. `speak`, `playSound`, `assign`, or `command`.
    QString m_formAction;
    /// An empty cell created this button. Cancel deletes it. Save keeps it.
    bool m_pendingNewPin = false;
    QString m_formVoiceId;
    QString m_formStyle;
    QString m_formTag;
    QString m_formCommand;
    enum class FormPick { None, Voice, Style, Tag };
    FormPick m_formPick = FormPick::None;
    /// Audio chosen in the phrase editor. Copied onto the phrase when Save succeeds.
    QString m_formAudioPath;
    QString m_formAudioName;
    /// Save removes the phrase clip. A new file clears this.
    bool m_formAudioClear = false;
    int m_formIndex = 0;
    int m_formCols = 4;
    int m_formRows = 3;
    bool m_langBrowse = false;
    QString m_voiceQuery;
    /// Styles shown on one editor page: 2 rows × 3 columns.
    static constexpr int kStyleEditorPage = 6;
    enum class ListScroll { None, History, Voices, Files, Icons, Styles, Tags, Rail };
    ListScroll m_listScroll = ListScroll::None;
    mutable PageDocument m_composeAuthored;
    struct ShownPrediction {
        QString label;
        QString insertText;
        int start = 0;
        int end = 0;
        QString learnWord;
        QStringList learnLeft;

        [[nodiscard]] bool operator==(const ShownPrediction& o) const
        {
            return label == o.label && insertText == o.insertText && start == o.start && end == o.end
                   && learnWord == o.learnWord && learnLeft == o.learnLeft;
        }
    };
    QVector<ShownPrediction> m_shown;
    /// Open word whose Harper spelling reply may still be appended, and that reply.
    QString m_spellWord;
    QStringList m_spellHits;
    void appendSpellingSuggestions(const QString& word, const QStringList& suggestions);
    [[nodiscard]] ShownPrediction predictionChip(const QString& word) const;
    void noteHarper();
    void rebuildHarperBubble();
    void updateHarperBubble(const QPointF& gaze, bool gazeValid, double dt);
    [[nodiscard]] QRectF harperPhraseAnchor() const;
    [[nodiscard]] QRectF harperSpanAnchor(int start, int end) const;
    void hideHarperBubble();
    void destroyHarperBubble();
    [[nodiscard]] bool harperBubbleContains(const QPointF& gaze) const;
    [[nodiscard]] QRectF harperBubbleCard() const;
    [[nodiscard]] bool harperCovers(const QRectF& rect) const;
    void publishPhraseProof();
    [[nodiscard]] bool tryHarperAutoReplace(QStringView chars);
    [[nodiscard]] bool livePhraseTyping() const;
    void applyAutoType(const AutoTypeEdit& edit);
    void syncPunctUndo();
    void applyHarperResult(const QString& phrase, QVector<HarperLint> lints);
    struct HarperSnap {
        QVector<HarperLint> visible;
    };
    [[nodiscard]] HarperSnap harperSnap() const;
    struct HarperBubbleCard {
        bool shown = false;
        QVector<HarperSentencePiece> pieces;
        bool showFix = false;
        bool showAll = false;
        int fixStart = 0;
        int fixEnd = 0;
        QString fixText;
        QString allPhrase;
        int spanStart = -1;
        int spanEnd = -1;
        QString key;
    };
    [[nodiscard]] QStringList harperDictionaryWords() const;
    std::unique_ptr<HarperClient> m_harper;
    QVector<HarperLint> m_harperRaw;
    QString m_harperPhrase;
    /// Last line taught to the phrase bank, so a clean check does not count it twice.
    QString m_rememberedPhrase;
    QString m_harperSubmitKey;
    HarperBubbleCard m_harperCard;
    HarperBubbleOverlay* m_harperBubble = nullptr;
    QRectF m_bubbleAnchor;
    /// Phrase and lint signature hidden by the close button until the underlines change.
    QString m_harperBubbleClosed;
    PhraseLook m_harperLook;
    WordPredictor m_predictor;
    TypingContext* m_typing = nullptr;
    bool m_predictWarned = false;
    InvalidGazeGrace m_listScrollGrace;
    QElapsedTimer m_listScrollClock;
    GazeTrack::Lock m_listScrollLock;
    GazeTrack::Drag m_listScrollDrag;
    KeyStateManager* m_keys = nullptr;
    CaretLook m_caret;
    qint64 m_caretLookMs = -1;
    QElapsedTimer m_caretClock;
    PhraseCaretOverlay* m_caretUi = nullptr;
    PhraseStyleChip m_styleChip;
    PhraseLook m_styleChipLook;
    qint64 m_styleChipLookMs = -1;
    QElapsedTimer m_styleChipClock;
    bool m_styleChipShown = false;
    QString m_styleChipKey;
    QString m_styleChipLabel;
    PhraseStyleChipOverlay* m_styleChipUi = nullptr;
};

} // namespace gazer
