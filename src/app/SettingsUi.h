#pragma once

#include "app/AppSettings.h"
#include "assist/GazeTrack.h"
#include "assist/LookToMap.h"
#include "assist/GazeDwellTracker.h"
#include "core/GazePoint.h"
#include "layout/InvalidGazeGrace.h"
#include "layout/PageTypes.h"

#include <QColor>
#include <QElapsedTimer>
#include <QHash>
#include <QMetaObject>
#include <QPoint>
#include <QSet>
#include <QString>
#include <QVector>
#include <functional>
#include <memory>

namespace gazer {

class AppUpdater;
class CommandRegistry;
class ComposeUi;
class ElevenClient;
class HeadPoseMapper;
class LookToMaps;
class MouseDwellMove;
class PageSession;
class SpeechSecrets;
class HarperInstaller;
class VigemInstaller;

/// Settings boards: live value decoration, numeric editor, color picker, settings commands.
/// Implementations: SettingsUi.cpp (shared), SettingsNumpad, SettingsArrayEditor,
/// SettingsColorPicker, SettingsHexEditor, SettingsSpeechKey, SettingsSpeechOutput,
/// SettingsSliderGaze, SettingsScroll,
/// SettingsCommands, SettingsHeadPose, SettingsLookTo, SettingsLookToPie,
/// SettingsDefaults, SettingsDefaultsEdit.

/// One group card per settings page on the View defaults scroller.
/// Tracks are name, default, current, edit, and select.
/// `editingId` is an on/off row whose current cell is the switch. Save and Cancel
/// replace Edit and Select on that row.
void fillSettingsDefaultsGrid(PageGrid& host, const AppSettings& live, const QString& filter,
                              const QString& query, const QString& editingId = {},
                              bool editingOn = false);

class SettingsUi {
public:
    using ApplyFn = std::function<void(bool persist)>;
    using NotifyFn = std::function<void(const QString&)>;
    using MutateFn = std::function<void(const std::function<void(AppSettings&)>&, const QString&)>;
    using ResetFn = std::function<void()>;

    SettingsUi(AppSettings& settings, CommandRegistry& commands, PageSession& pages,
               SpeechSecrets& secrets, ElevenClient& eleven);
    ~SettingsUi();

    void setApplyFn(ApplyFn fn) { m_apply = std::move(fn); }
    void setNotifyFn(NotifyFn fn) { m_notify = std::move(fn); }
    void setMutateFn(MutateFn fn) { m_mutate = std::move(fn); }
    void setResetFn(ResetFn fn) { m_reset = std::move(fn); }
    void setMouseDwellMove(MouseDwellMove* move) { m_mouseDwell = move; }
    void setHeadPoseMapper(HeadPoseMapper* mapper) { m_headPose = mapper; }
    void setLookToMaps(LookToMaps* maps) { m_lookTo = maps; }
    [[nodiscard]] LookToDest lookToEditorDest() const { return m_lookToDest; }
    [[nodiscard]] bool lookToEditorOpen() const { return m_lookToMap.active; }
    [[nodiscard]] bool lookToPieEditorOpen() const { return m_lookToPie.active; }
    [[nodiscard]] int lookToPieSlot() const { return m_lookToPieSlot; }
    [[nodiscard]] ComboMouseHit::Region lookToPiePlace() const { return m_lookToPiePlace; }
    [[nodiscard]] bool lookToPreviewOn() const { return m_lookToMap.active && m_lookToPreview; }
    [[nodiscard]] bool openLookToEditor(LookToDest dest, QString* error = nullptr);
    [[nodiscard]] HeadPoseAxis headChartAxis() const { return m_headChartAxis; }
    [[nodiscard]] QString headChartMapId() const { return m_headChartMapId; }
    [[nodiscard]] QString headMapSourceId() const;
    [[nodiscard]] QString headMapDestId() const;
    [[nodiscard]] QString headMapCommand() const;
    [[nodiscard]] bool headMapEnabled() const;
    void syncHeadPosePaint();

    void registerCommands();
    void setUpdater(AppUpdater* updater) { m_updater = updater; }
    void setCompose(ComposeUi* compose);
    [[nodiscard]] QString defaultsFilter() const;
    [[nodiscard]] bool defaultsFilterOpen() const;
    [[nodiscard]] bool defaultsPicked(const QString& id) const;
    /// `rest` is a catalog id, or `id.token` while a choice pad is open.
    [[nodiscard]] bool defaultsDraftActive(const QString& rest) const;
    void decoratePage(PageDocument& doc);
    /// Store the validated key, or surface the HTTP/DPAPI error. Returns true if stored.
    [[nodiscard]] bool onSpeechKeyValidated(bool ok, const QString& error);
    /// Head-pose curve gaze-scrub while that editor is open, and settings-page scroll.
    void onGaze(const GazePoint& point);
    /// Drop a head-pose editor when that settings page is no longer showing.
    void onSessionChanged();
    void onColorAimMoved(const QPoint& pos);
    /// Cursor arrival from mouse dwell. A link-page click records the landing; otherwise this samples color.
    void onDwellMoveMoved(const QPoint& pos);
    /// Mouse-dwell arm changes. Disarm ends an eyedropper and, on the link page, a gaze click.
    void onDwellMoveArmed(bool armed);
    void cancelEyedropper();
    [[nodiscard]] QString colorPickerKey() const { return m_colorPickerKey; }
    /// The settings color picker, seeded with `initial`, without writing a setting.
    /// Save calls `commit` with the chosen color. None calls it with an invalid color.
    /// Cancel discards it.
    [[nodiscard]] bool openColorFor(const QColor& initial, const QString& title,
                                    std::function<void(const QColor&)> commit,
                                    QString* error = nullptr);
    /// Close the picker only when `openColorFor` opened it.
    void closeGuestColorPicker();

    [[nodiscard]] bool isNumpadActive() const { return m_numpad.active; }

    static constexpr const char* kColorKeys[] = {
        "progressColor",      "progressFillColor",   "hoverColor",          "flashColor",
        "comboInnerColor",    "comboOuterColor",     "customPrimaryColor",  "customSecondaryColor"};

    [[nodiscard]] bool themeAssignPrimary() const { return m_themeAssignPrimary; }

    struct EditorSwatch {
        QColor key;
        QColor save;
        QColor cancel;
        QColor nudge;
        QColor warn;
        QColor add;
        QColor value;
        QColor edit;
    };

private:
    [[nodiscard]] EditorSwatch editorSwatch() const;
    [[nodiscard]] bool openNumericEditor(const QString& settingKey, QString* error = nullptr);
    void refreshNumpadDisplay();
    [[nodiscard]] PageDocument buildNumpadDocument() const;
    void numpadAppend(const QString& ch);
    void numpadBackspace();
    void numpadClear();
    void numpadReset();
    void numpadMinus();
    void numpadCopy();
    void numpadPaste();
    [[nodiscard]] bool numpadSave(QString* error = nullptr);
    [[nodiscard]] bool numpadCancel(QString* error = nullptr);
    void resetNumpad();
    [[nodiscard]] bool presentNumpad(QString* error);

    [[nodiscard]] bool openArrayEditor(const QString& settingKey, QString* error = nullptr);
    void refreshArrayEditor();
    [[nodiscard]] PageDocument buildArrayDocument() const;
    void arrayNudge(int index, int dir);
    void arrayNudgeAll(int dir);
    void arrayRemove(int index);
    void arrayAdd();
    void arrayReset();
    [[nodiscard]] bool arraySave(QString* error = nullptr);
    [[nodiscard]] bool arrayCancel(QString* error = nullptr);
    [[nodiscard]] bool arrayEditIndex(int index, QString* error = nullptr);

    [[nodiscard]] bool openColorPicker(const QString& colorKey, QString* error = nullptr);
    void refreshColorPicker();
    [[nodiscard]] PageDocument buildGenericColorDocument() const;
    void closeColorPicker();
    [[nodiscard]] bool isInlineThemeEditor() const;
    bool ensureInlineThemeEditor();
    void stopInlineThemeEditor();
    void persistThemeDraft(bool persist);
    void colorNudge(const QString& channel, int dir);
    void colorNudgeField(int ds, int dv);
    void colorSetChannel(const QString& channel, int value);
    void loadColorDraft(const QColor& c);
    void applyHsv(int h, int s, int v, int alpha);
    void colorApplyPalette(int index);
    [[nodiscard]] bool beginColorPick();
    [[nodiscard]] bool beginEyedropper();
    void restoreEyedropHost();
    void sampleScreenColor(const QPoint& pos);
    void applyPickAt(const QPoint& pos);
    void releaseColorSlider();
    [[nodiscard]] int colorShownValue(const QString& channel) const;
    bool applyColorShownValue(const QString& channel, int value);
    void themeSetAssignPrimary(bool primary);
    void themePickShade(int family, int index);
    [[nodiscard]] QColor liveThemeSource() const;
    [[nodiscard]] QString activeThemeColorKey() const;
    [[nodiscard]] QColor colorForThemeKey(const QString& key) const;
    void loadActiveThemeColor();
    void storeDraftPending();
    void refreshHexEditor();
    [[nodiscard]] bool colorSave(QString* error = nullptr);
    [[nodiscard]] bool colorNone(QString* error = nullptr);
    [[nodiscard]] bool colorEditChannel(const QString& channel, QString* error = nullptr);
    [[nodiscard]] bool openHexEditor(QString* error = nullptr);
    [[nodiscard]] PageDocument buildHexDocument() const;
    void hexAppend(QChar ch);
    void hexBackspace();
    void hexCopy();
    void hexPaste();
    [[nodiscard]] bool hexSave(QString* error = nullptr);
    [[nodiscard]] bool hexCancel(QString* error = nullptr);

    void decorateHeadPosePage(PageDocument& doc);
    void fillHeadPoseColumn(PageGrid& host);
    void fillHeadPoseAxisList(PageGrid& host);
    void fillHeadPoseEditorColumn(PageGrid& host);
    void fillHeadPoseOutputList(PageGrid& host);
    void fillHeadPoseCommandColumn(PageGrid& host);
    HeadPoseMap* mapForChartAxis();
    const HeadPoseMap* mapForChartAxis() const;
    void setHeadChartAxis(HeadPoseAxis axis);
    [[nodiscard]] bool selectHeadChartMap(const QString& mapId);
    void registerHeadPoseCommands();
    [[nodiscard]] bool headPoseRecenter(QString* error);
    [[nodiscard]] bool headPoseAddMap(QString* error);
    [[nodiscard]] bool headPoseAddAxis(HeadPoseAxis axis, QString* error);
    [[nodiscard]] bool headPoseDuplicate(const QString& mapId, QString* error);
    [[nodiscard]] bool openHeadPoseEditor(const QString& mapId, QString* error = nullptr);
    void closeHeadPoseEditor();
    void discardHeadPoseEditor();
    void refreshHeadPoseEditor();
    HeadPoseMap* headPoseDraft();
    const HeadPoseMap* headPoseDraft() const;
    void commitHeadPoseDraft(const HeadPoseMap& m, bool persist = true);
    [[nodiscard]] bool adjustHeadPosePoint(int index, const QString& op, QString* error);
    [[nodiscard]] bool addHeadPosePoint();
    [[nodiscard]] bool invertHeadPoseMap();
    [[nodiscard]] bool openHeadPoseCommandList(QString* error = nullptr);
    void refreshHeadPoseCommandList();
    [[nodiscard]] bool headPoseEditorOpen() const { return !m_headMapId.isEmpty(); }
    void beginCurveScrub();
    void endCurveScrub();
    void feedCurveGaze(const GazePoint& point);
    QStringList headPoseCommandCatalog() const;

    void registerLookToCommands();
    void registerLookToPieCommands();
    void refreshLookToEditor();
    [[nodiscard]] PageDocument buildLookToEditor() const;
    void closeLookToEditor();
    [[nodiscard]] bool openLookToPieEditor(QString* error = nullptr);
    void refreshLookToPieEditor();
    [[nodiscard]] PageDocument buildLookToPieEditor() const;
    void closeLookToPieEditor();
    void lookToSetPieCount(int count);
    void lookToSetPiePlace(ComboMouseHit::Region place);
    void lookToSelectPieSlot(int slot);
    void feedLookToPieGaze(const GazePoint& point);
    void pushLookToPieHover();
    void lookToAssignPieAction(LtsMenuAction action);
    void lookToMovePieSlot(int dir);
    void lookToResetPieLayout();
    LookToMapSettings* lookToDraft();
    const LookToMapSettings* lookToDraft() const;
    void commitLookToDraft(const LookToMapSettings& c, bool persist = true);
    void lookToNudge(LookToRing ring, int dir);
    void lookToNudgeSpeed(int dir);
    void lookToNudgeAccel(int dir);
    void lookToNudgeCenterDwell(int dir);
    [[nodiscard]] bool lookToEditField(const QString& field, QString* error = nullptr);
    void applyLookToNumpad(double v);
    void syncLookToPreview();

    void decorateSpeechOutput(PageDocument& doc);
    void stampSettingsScroll(PageDocument& doc);
    void feedSettingsScroll(const GazePoint& point);
    void stopSettingsScroll();
    [[nodiscard]] bool settingsScrollBy(int dir);
    void fillSpeechOutputList(PageGrid& host);
    void decorateDefaults(PageDocument& doc);
    void clearDefaultsDraft();
    void closeDefaultsEditor();
    /// Search keyboard closed, or the choice pad left the session. Does not close a page.
    void noteDefaultsSession();
    [[nodiscard]] bool presentDefaultsPopup(QString* error);
    [[nodiscard]] PageDocument buildDefaultsChoiceDocument() const;
    [[nodiscard]] bool editDefaultSetting(const QString& id);
    [[nodiscard]] bool applyDefaultsChoice(const QString& id, const QString& token);
    [[nodiscard]] bool commitDefaultsDraft();
    /// Closes the defaults editor, then writes. Callers that must stay open on failure
    /// do not use this.
    void writeDefault(const std::function<void(AppSettings&)>& fn, const QString& status);
    [[nodiscard]] bool hostSettingsFragment(const QString& fragment);
    void decorateUpdate(PageDocument& doc);
    void stampSetupUpdate(PageDocument& doc);
    void fillDefaultsList(PageGrid& host);
    void registerDefaultsCommands();
    void registerUpdateCommands();
    void refreshDefaultsList();
    void openDefaultsSearch();
    void onGuestInsert(const QString& text);
    void onGuestCommand(const QString& command);
    void toggleDefaultsFilterMenu();
    void setDefaultsFilter(const QString& page);
    void defaultsSelectVisible();
    void defaultsDeselectAll();
    void defaultsResetSelected();
    void importSettings();
    void exportSettings();
    [[nodiscard]] bool importSettingsFile(const QString& path, QString* error);
    [[nodiscard]] bool exportSettingsFile(const QString& path, QString* error);
    [[nodiscard]] bool selectSpeechOutput(const QString& encoded, QString* error);

    [[nodiscard]] bool linkSpeechKey(QString* error = nullptr);
    /// Drop the in-flight Create-key attempt: flags, generation, gaze click, and the handoff listener.
    void endLinkAttempt();
    void stopKeyHandoff();
    void closeSettingsForLink();
    void returnToSpeakSettings();
    void startLinkBrowser();
    void refreshLinkPage();
    [[nodiscard]] PageDocument buildLinkDocument() const;
    void cancelLinkPage();
    void noteLinkClickArmed();
    void finishLinkClick();
    void scheduleLinkVerify();
    void pollLinkClipboard(int gen, int attempt);
    void finishLinkVerified();
    void abandonLinkPageIfClosed();
    [[nodiscard]] bool openSpeechKeyBoard(QString* error = nullptr);
    void refreshSpeechKeyBoard();
    [[nodiscard]] PageDocument buildSpeechKeyDocument() const;
    void speechKeyPaste();
    void speechKeyClear();
    [[nodiscard]] bool speechKeySave(QString* error = nullptr);
    void speechKeyCancel();
    [[nodiscard]] bool clearSpeechKey(QString* error = nullptr);

    void registerHarperCommands();
    void decorateLanguage(PageDocument& doc);
    void fillHarperReplaceList(PageGrid& host);
    void fillHarperDictList(PageGrid& host);
    void setHarperDialect(const QString& name);
    void beginHarperReplace();
    void beginHarperWord();
    void refreshHarperKeys();
    [[nodiscard]] PageDocument buildHarperKeysDocument() const;
    void harperType(const QString& text);
    void harperBackspace();
    void harperToggleShift();
    [[nodiscard]] bool harperSave();
    void harperCancel();
    [[nodiscard]] bool removeHarperReplace(int index);
    [[nodiscard]] bool removeHarperWord(int index);

    void applyPreviewColor();

    struct LiveBoard {
        bool active = false;
        QString pageId;
        void reset()
        {
            active = false;
            pageId.clear();
        }
    };

    [[nodiscard]] bool presentLive(LiveBoard& board, const QString& id, PageDocument doc,
                                   QString* error);
    void closeLive(LiveBoard& board);

    void notifyStatus(const QString& msg);
    void apply(bool persist);
    void bindEditorKeyboard();
    void unbindEditorKeyboard();
    void handleEditorKey(int key, const QString& text);

    AppSettings& m_settings;
    CommandRegistry& m_commands;
    PageSession& m_pages;
    SpeechSecrets& m_secrets;
    ElevenClient& m_eleven;
    std::unique_ptr<VigemInstaller> m_vigem;
    std::unique_ptr<HarperInstaller> m_harperInstall;
    enum class HarperEntry { None, Short, Expansion, Word };
    HarperEntry m_harperEntry = HarperEntry::None;
    QString m_harperDraft;
    QString m_harperShort;
    bool m_harperShift = false;
    LiveBoard m_harperKeys;
    ApplyFn m_apply;
    NotifyFn m_notify;
    MutateFn m_mutate;
    ResetFn m_reset;
    MouseDwellMove* m_mouseDwell = nullptr;
    HeadPoseMapper* m_headPose = nullptr;
    LookToMaps* m_lookTo = nullptr;
    HeadPoseAxis m_headChartAxis = HeadPoseAxis::Yaw;
    LiveBoard m_lookToMap;
    LiveBoard m_lookToPie;
    LookToDest m_lookToDest = LookToDest::Scroll;
    LookToRing m_lookToRing = LookToRing::Deadzone;
    bool m_lookToPreview = false;
    int m_lookToPieSlot = -1;
    ComboMouseHit::Region m_lookToPiePlace = ComboMouseHit::Region::Full;
    int m_lookToPieHover = -1;
    double m_lookToPieHoverProg = 0.0;
    qint64 m_lookToPieHoverMs = -1;
    InvalidGazeGrace m_lookToPieGazeGrace;
    QString m_lookToNumpadField;

    enum class HeadPoseColumn { Axes, Edit, Outputs, Commands };
    HeadPoseColumn m_headColumn = HeadPoseColumn::Axes;
    QString m_headMapId;
    QString m_headChartMapId;
    int m_headPointIndex = 0;
    bool m_headPoseSeen = false;
    bool m_headPointEditOut = false;
    int m_headCmdPage = 0;
    bool m_curveScrub = false;
    GazeDwellTracker m_curveDwell;
    InvalidGazeGrace m_curveLeaveGrace;
    qint64 m_curveScrubLastMs = -1;

    LiveBoard m_numpad;
    QString m_numpadKey;
    QString m_numpadTitle;
    QString m_numpadHint;
    QString m_numpadResetSeed;
    QString m_numpadBuffer;
    enum class NumpadReturn { Catalog, Array, Color, HeadPose, LookTo };
    NumpadReturn m_numpadReturn = NumpadReturn::Catalog;
    QString m_numpadColorChannel;
    int m_numpadArrayIndex = -1;

    LiveBoard m_array;
    QString m_arrayKey;
    QVector<int> m_arrayDraft;

    LiveBoard m_color;
    bool m_themeAssignPrimary = true;
    QString m_colorPickerKey;
    /// Set while the picker was opened for a caller other than a settings key.
    std::function<void(const QColor&)> m_colorCommit;
    QString m_colorGuestTitle;
    QHash<QString, QColor> m_colorPending;
    QColor m_colorDraft;
    int m_colorA = 255;
    GazeTrack::Drag m_colorSliderDrag;
    GazeTrack::Lock m_colorSliderLock;
    bool m_eyedropActive = false;
    bool m_eyedropHostHidden = false;

    bool m_hexActive = false;
    QString m_hexBuffer;
    LiveBoard m_key;
    bool m_keyChecking = false;
    /// Set while a Link-page clipboard check is in flight (paste board may be closed).
    bool m_keyLink = false;
    QString m_keyBuffer;
    /// Authorize page: Cancel, or a left click at gaze, then a clipboard check.
    LiveBoard m_keyLinkPage;
    bool m_keyClickArmed = false;
    bool m_keyClickLanded = false;
    int m_linkVerifyGen = 0;
    /// `m_linkVerifyGen` captured when the link page called `validateApiKey`.
    int m_linkCheckGen = -1;
    QString m_keyLinkStatus;
    /// Localhost key-handoff listener. Owning it cancels the previous timeout.
    QObject* m_handoff = nullptr;
    QMetaObject::Connection m_editorKeyConn;
    std::unique_ptr<QObject> m_audioWatch;

    QHash<QString, int> m_settingsScroll;
    QString m_defaultsFilter = QStringLiteral("All");
    QString m_defaultsQuery;
    QSet<QString> m_defaultsPicked;
    bool m_filterOpen = false;
    /// Catalog id whose on/off switch or choice pad is open.
    QString m_defaultsChoiceId;
    enum class DefaultsDraftKind { None, Bool, Token, Mask };
    DefaultsDraftKind m_defaultsDraftKind = DefaultsDraftKind::None;
    bool m_defaultsDraftOn = false;
    QString m_defaultsDraftToken;
    int m_defaultsDraftMask = 0;
    LiveBoard m_defaultsPopup;
    bool m_defaultsSearchOpen = false;
    ComposeUi* m_compose = nullptr;
    AppUpdater* m_updater = nullptr;
    GazeTrack::Drag m_settingsScrollDrag;
    GazeTrack::Lock m_settingsScrollLock;
    InvalidGazeGrace m_settingsScrollGrace;
    QElapsedTimer m_settingsScrollClock;
};

} // namespace gazer
