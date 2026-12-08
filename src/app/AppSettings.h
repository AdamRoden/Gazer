#pragma once

#include "assist/ComboMouseHit.h"
#include "assist/HarperRules.h"
#include "assist/GazeFollowProfile.h"
#include "assist/LookToMap.h"
#include "assist/LtsIndicator.h"
#include "assist/LtsScrollMode.h"
#include "assist/LtsSpeed.h"
#include "core/HeadPose.h"
#include "layout/ProgressStyle.h"
#include "mapping/HeadPoseTypes.h"
#include "ui/Theme.h"
#include "ui/ThemeScheme.h"
#include "utils/ScreenCaptureMode.h"

#include <QColor>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace gazer {

/// User preferences persisted to JSON under AppData.
/// In-class initializers are the factory. defaults() calls applyTheme().
struct AppSettings {
    // --- Timing ---
    /// Editor and persisted sequences keep at most this many steps.
    static constexpr int kMaxDwellSequenceSteps = 12;
    /// Standard dwell steps (ms). Last step repeats while gaze holds.
    /// Default for settings, navigation, mouse, AHK, and other non-key cells.
    QVector<int> dwellSequence = defaultDwellSequence();
    /// Rapid dwell steps. Default for Send, composer typing, modifiers, and mapping keys.
    QVector<int> rapidDwellSequence = defaultRapidDwellSequence();
    /// Time on-target before dwell progress / sequence begins (ms).
    int scanGraceMs = 100;
    /// How far a likely next character can take the outer edge of a key. 0 is off, 5 is strongest.
    int keyGravitySize = 3;
    /// How much a likely next character shortens rapid dwell, and an unlikely one lengthens it.
    /// 0 is off, 5 is strongest.
    int keyGravityDuration = 3;
    int dwellGraceMs = 200;
    int mouseMoveDwellMs = 800;
    /// Dwell for the first mag-pick step (choose region to magnify).
    int magPickDwellMs = 600;
    /// Last saved Custom timing package (Dwell presets). Scan grace is not part of a pack.
    struct TimingPack {
        QVector<int> sequence;
        QVector<int> rapidSequence;
        int mouseMoveDwellMs = 800;
        int magPickDwellMs = 600;
        int blinkGraceMs = 200;
    };
    TimingPack customTiming = defaultTimingPack();
    /// Cancel armed mouse-move / click-loop if no target is selected within this many ms.
    /// 0 = disabled.
    int mouseMoveSelectTimeoutMs = 1500;
    /// Mouse dwell-move uses static magnify + second dwell to refine point.
    bool mouseMoveMagPick = true;
    /// Place static magnifier centered on the first-dwell point (else screen center).
    bool mouseMoveMagPickCenterOnDwell = true;
    /// Grow the static zoom window to fill the monitor's short axis.
    bool mouseMoveMagPickFullScreen = false;
    /// Inscribe the static zoom window in a circle (else a square).
    bool pickWindowRound = false;
    /// Gaze follow for the live lens, gaze→mouse, and reticle (not mag-pick or dwell-move).
    GazeFollowProfile magFollowProfile = GazeFollowProfile::Sticky;

    // --- Progress visuals (boards + mouse-move) ---
    ProgressStyle progress;
    ProgressStyle mouseProgress;
    QString progressColor = QStringLiteral("#99FF473D");
    QString progressFillColor = QStringLiteral("#99FF473D");
    /// Hover outline while gazing at a cell. Custom off uses progressColor.
    QString hoverColor = QStringLiteral("#99FF473D");
    int hoverBorderWeight = 4;
    bool hoverCustom = false;
    /// PickStyle flags for the move-to marker. Zoom region and final click share this.
    int mousePickStyle = 1; // Cursor
    /// Custom flash color. Off uses the item foreground at flashForegroundOpacity.
    bool flashCustom = false;
    /// Opacity percent (0–100) when flashCustom is off.
    int flashForegroundOpacity = 60;
    QString flashColor = QStringLiteral("#FFFFFF");
    int flashMs = 60;

    // --- Live lens (assistant magnifier; not used by pre-click zoom) ---
    double magZoom = 2.0;
    int magLensSize = 400;
    /// Static pick zoom for pre-click magnify (not the live lens).
    double pickZoom = 4.0;
    int pickWindowPx = 600;

    // --- Look-to maps (scroll, mouse, left stick, right stick) ---
    LookToMapSettings lookToScroll = defaultLookToMapSettings(LookToDest::Scroll);
    LookToMapSettings lookToMouse = defaultLookToMapSettings(LookToDest::Mouse);
    LookToMapSettings lookToLeftStick = defaultLookToMapSettings(LookToDest::LeftStick);
    LookToMapSettings lookToRightStick = defaultLookToMapSettings(LookToDest::RightStick);
    [[nodiscard]] LookToMapSettings& lookToMap(LookToDest dest);
    [[nodiscard]] const LookToMapSettings& lookToMap(LookToDest dest) const;

    // --- ComboMouse (inner drift annulus + outer command annulus) ---
    /// Inner radius of the drift ring (px). Hole / deadzone.
    int comboInnerRadiusPx = ComboMouseHit::kDefaultInnerRadiusPx;
    /// Shared radius where the drift ring meets the command pie (px).
    int comboSharedRadiusPx = ComboMouseHit::kDefaultSharedRadiusPx;
    /// Outer radius of the command pie (px).
    int comboOuterRadiusPx = ComboMouseHit::kDefaultOuterRadiusPx;
    /// Drift-ring fill (#AARRGGBB).
    QString comboInnerColor = ComboMouseHit::kDefaultInnerFill.name(QColor::HexArgb).toUpper();
    /// Command-slice fill (#AARRGGBB).
    QString comboOuterColor = ComboMouseHit::kDefaultOuterFill.name(QColor::HexArgb).toUpper();

    // --- Session ---
    bool autoCollapseMain = true;
    bool startDocked = false;
    /// Full-screen dock tour when Gazer starts.
    bool showSplash = true;
    /// Boards that will idle-close: no dwell for idleMs → those boards at 50% for fadeMs
    /// → 500ms dismiss shrink → close. Other open pages stay opaque.
    /// Master shells exempt unless the layout opts in.
    bool layoutAutoClose = true;
    int layoutAutoCloseIdleMs = 10000;
    int layoutAutoCloseFadeMs = 3000;
    int trackerPref = 0;
    /// Pages hides assist overlays and leaves boards visible.
    ScreenCaptureMode screenCapture = ScreenCaptureMode::Pages;

    // --- Head pose analog maps ---
    bool headPoseEnabled = false;
    bool headPoseOriginSet = false;
    HeadPose headPoseOrigin;
    QVector<HeadPoseMap> headPoseMaps;
    static constexpr int kMaxHeadPoseMaps = gazer::kMaxHeadPoseMaps;
    [[nodiscard]] static HeadPoseMap makeDefaultHeadPoseMap();

    // --- Speech ---
    QString speechModel = QStringLiteral("sapi");
    QString elevenVoiceId;
    QString sapiVoiceToken;
    double speechSpeed = 1.0;
    double speechPitch = 1.0;
    /// Playback gain for composer clips (1–5×). SAPI cannot go above 100%.
    double speechVolume = 1.0;
    /// Last board-file appearance. Empty theme means use the live theme.
    /// Font size 0 means the file did not set one. Saved so an export writes
    /// the values back. Existing tag favorites are not rewritten.
    QString boardFileTheme;
    QString boardFileAccent;
    bool boardFileAccentSet = false;
    int boardFileFontSize = 0;
    /// Empty uses the Windows default playback device. Otherwise an
    /// `AudioOutput::deviceKey` for a connected endpoint.
    QString speechOutputId;
    /// Last chosen device label, kept so the list can show it after unplug.
    QString speechOutputName;
    /// Word suggestions above the Speak phrase.
    bool composePredictions = true;

    /// Harper grammar checker. The program is downloaded, not bundled.
    bool harperEnabled = true;
    QString harperDialect = QStringLiteral("American");
    bool harperSpelling = true;
    bool harperGrammar = true;
    bool harperCapitalization = true;
    bool harperPunctuation = true;
    /// Style lints stay off until the user asks for them.
    bool harperStyle = false;
    QStringList harperDictionary;
    QVector<HarperReplacement> harperReplacements;
    QString speechLangFilter;
    QStringList elevenFavoriteVoiceIds;
    /// Runtime mirror of SpeechSecrets::hasKey(); not persisted.
    bool elevenApiKeySet = false;
    struct SavedSpeechTag {
        QString name;
        QString color;
        QString icon;
        bool favorite = false;
        [[nodiscard]] bool operator==(const SavedSpeechTag& o) const
        {
            return name == o.name && color == o.color && icon == o.icon && favorite == o.favorite;
        }
    };
    QVector<SavedSpeechTag> savedSpeechTags = defaultSavedSpeechTags();
    /// Older builds saved voice + speed presets here (max 8). The Speak board
    /// no longer edits them; the JSON stays so existing settings still load.
    struct SavedSpeechVoice {
        QString id;
        QString name;
        QString model;
        QString voiceId;
        double speed = 1.0;
        double volume = 1.0;
        QString color;
        QString icon;
    };
    static constexpr int kMaxSavedSpeechVoices = 8;
    QVector<SavedSpeechVoice> savedSpeechVoices;
    /// Standing ElevenLabs style. Empty means none. Not written into history.
    QString speechStyle;
    /// Voice style catalog. `voiceStylesSet` is false when settings have no
    /// `voiceStyles` key, and the board then uses the built-in catalog.
    /// An empty `styles` array is a real catalog and sets the flag.
    QStringList voiceStyleNames;
    QStringList voiceStyleFavorites;
    bool voiceStylesSet = false;
    /// Speak sidebar favorites. `kind` is `action`, `style`, or `tag`.
    /// `ref` is a command, a style name, or a saved tag name.
    /// `railFavoritesSet` is false until the user edits the list. An empty
    /// array is a real list and sets the flag.
    struct RailFavorite {
        QString kind;
        QString ref;
        [[nodiscard]] bool operator==(const RailFavorite& o) const
        {
            return kind == o.kind && ref == o.ref;
        }
    };
    QVector<RailFavorite> railFavorites;
    bool railFavoritesSet = false;

    [[nodiscard]] static QVector<SavedSpeechTag> defaultSavedSpeechTags()
    {
        QVector<SavedSpeechTag> out;
        for (const QString& n : {QStringLiteral("laugh"), QStringLiteral("cry"),
                                 QStringLiteral("burp"), QStringLiteral("loud"),
                                 QStringLiteral("soft"), QStringLiteral("sing"),
                                 QStringLiteral("english accent"), QStringLiteral("irish accent"),
                                 QStringLiteral("pirate accent")}) {
            SavedSpeechTag t;
            t.name = n;
            t.favorite = true;
            out.push_back(t);
        }
        return out;
    }

    // --- Theme (appearance × brightness × tint family × accent × progress) ---
    ThemeAppearance themeAppearance = ThemeAppearance::Dark;
    int themeSaturation = kThemeSaturationDefault;
    ThemeTintFamily themeTintFamily = ThemeTintFamily::None;
    /// Accent / progress seeds (`customPrimaryColor` / `customSecondaryColor`).
    /// `customSourceColor` is loaded/saved for old JSON; Fluent ignores it.
    QString customSourceColor = QStringLiteral("#1E97F3");
    QString customPrimaryColor = QStringLiteral("#1E97F3");
    QString customSecondaryColor = QStringLiteral("#99FF473D");
    QString customTextColor = QStringLiteral("#FFFFFF");
    QString customDangerColor = QStringLiteral("#FC1C1C");
    int themeBrightness = kThemeBrightnessDefault;

    void setThemeAppearance(ThemeAppearance appearance);
    void setThemeDark(bool dark);
    void setThemeTintFamily(ThemeTintFamily family);
    void setThemeBrightness(int brightness);
    void setThemeSaturation(int saturation);
    [[nodiscard]] QColor surfaceTintColor() const;
    /// Rebuild derived progress colors from the live spec.
    void applyTheme();
    [[nodiscard]] ThemeSeeds themeSeeds() const;
    [[nodiscard]] ThemePalette resolvedPalette() const;
    [[nodiscard]] ThemeColors resolvedTheme() const;
    [[nodiscard]] QColor resolvedHoverBorder() const;
    [[nodiscard]] static QString themeRoleForColorKey(const QString& key);

    [[nodiscard]] static QVector<int> defaultDwellSequence()
    {
        return {800, 700, 600, 500, 400, 200};
    }
    [[nodiscard]] static QVector<int> defaultRapidDwellSequence()
    {
        return {400, 600, 400, 300, 200, 100};
    }
    [[nodiscard]] static TimingPack defaultTimingPack()
    {
        return {defaultDwellSequence(), defaultRapidDwellSequence(), 800, 600, 200};
    }
    /// In-class factory plus Fluent neutrals and applyTheme(). JSON overlays this.
    [[nodiscard]] static AppSettings defaults();
    [[nodiscard]] static QString defaultFilePath();
    [[nodiscard]] static QString normalizeSpeechTag(QString raw);

    /// JSON keys: `progressRadial` / `mouseProgressPie` / …
    struct StyleToggle {
        const char* jsonKey;
        const char* command;
        const char* label;
        ProgressStyle AppSettings::* group;
        bool ProgressStyle::* flag;
    };
    static constexpr StyleToggle kStyleToggles[] = {
        {"progressRadial", "settings.progress.radial.toggle", "Radial", &AppSettings::progress,
         &ProgressStyle::radial},
        {"progressPie", "settings.progress.pie.toggle", "Pie", &AppSettings::progress,
         &ProgressStyle::pie},
        {"progressFill", "settings.progress.fill.toggle", "Fill", &AppSettings::progress,
         &ProgressStyle::fillBackground},
        {"mouseProgressRadial", "settings.mouseProgress.radial.toggle", "Mouse radial",
         &AppSettings::mouseProgress, &ProgressStyle::radial},
        {"mouseProgressPie", "settings.mouseProgress.pie.toggle", "Mouse pie",
         &AppSettings::mouseProgress, &ProgressStyle::pie},
        {"mouseProgressFill", "settings.mouseProgress.fill.toggle", "Mouse fill",
         &AppSettings::mouseProgress, &ProgressStyle::fillBackground},
    };
    [[nodiscard]] bool& styleFlag(const StyleToggle& t) { return (this->*t.group).*t.flag; }
    [[nodiscard]] const bool& styleFlag(const StyleToggle& t) const
    {
        return (this->*t.group).*t.flag;
    }
    [[nodiscard]] static const StyleToggle* findStyleToggle(const QString& jsonKey);

    /// Written by saveToFile. Older files migrate up to this.
    static constexpr int kSettingsSchemaVersion = 2;

    struct SettingsLoadReport {
        enum class Status {
            Missing,
            Loaded,
            Migrated,
            RecoveredFromBackup,
            FactoryFallback,
            KeptNewer
        };
        Status status = Status::Missing;
        int schemaVersion = 0;
        QString backupPath;
        QString message;
    };

    /// Load, migrate, or recover. Does not delete a file it could not back up.
    [[nodiscard]] SettingsLoadReport loadManaged(const QString& path);
    [[nodiscard]] bool loadFromFile(const QString& path, QString* error = nullptr);
    [[nodiscard]] bool saveToFile(const QString& path, QString* error = nullptr) const;
    /// Full snapshot. Omitted optional objects (voice styles, rail favorites,
    /// head-pose origin) stay omitted when those flags are unset.
    [[nodiscard]] QJsonObject toJsonObject() const;
    /// Overlay `object` onto this value. Absent keys that the loader treats as
    /// empty (speech style, tags, voices, maps) clear the live field. Start
    /// from `defaults()` when a missing key should become the factory value.
    [[nodiscard]] bool applyJsonObject(const QJsonObject& object);
    /// Copy `keys` from `defaults()` onto this value. A key may be top-level
    /// (`dwellGraceMs`) or one object child (`lookToMaps.scroll`).
    [[nodiscard]] bool resetKeysToDefaults(const QStringList& keys);
    /// Copy the live file to `settings.json.bak` (immediate rollback copy).
    [[nodiscard]] static bool backupExistingFile(const QString& path, QString* error = nullptr);
    /// Replace the live file with its `.bak` when that backup is a JSON object.
    [[nodiscard]] static bool restoreFromBackup(const QString& path, QString* error = nullptr);
    [[nodiscard]] static QString backupFilePath(const QString& path);

    void setDwellPreset(int preset);
    /// 0 Slow, 1 Normal, 2 Fast, 3 Custom (current timings match none of the packages).
    [[nodiscard]] int dwellPreset() const;
    void saveDwellCustom();
    void applyDwellCustom();
    void setMagFollowProfile(int profile);
    void setLtsIndicatorStyle(int style);
    void clamp();
    /// Nudge a numeric field by one step. Returns false if key is not numeric.
    bool nudge(const QString& key, int dir);

    [[nodiscard]] QString displayValue(const QString& key) const;
    [[nodiscard]] static QString settingTitle(const QString& key);
    [[nodiscard]] static QString settingDescription(const QString& key);
    [[nodiscard]] static bool isSequenceKey(const QString& key);
    [[nodiscard]] static bool isRapidSequenceKey(const QString& key);
    [[nodiscard]] static bool isNumericKey(const QString& key);
    [[nodiscard]] static QStringList numericKeys();
    [[nodiscard]] static bool isColorKey(const QString& key);
    [[nodiscard]] bool applyNumericBuffer(const QString& key, const QString& buffer,
                                          QString* error = nullptr);
    [[nodiscard]] QString numericBufferSeed(const QString& key) const;
    [[nodiscard]] bool setColorKey(const QString& key, const QColor& c,
                                   bool rebuildPalette = true);
    [[nodiscard]] QColor colorKey(const QString& key) const;

    [[nodiscard]] QString dwellSequenceString() const;
    [[nodiscard]] QString rapidDwellSequenceString() const;
    [[nodiscard]] static QVector<int> parseDwellSequence(const QString& text, QString* error = nullptr);
    [[nodiscard]] static QColor parseColor(const QString& hex, const QColor& fallback = Qt::cyan);
    [[nodiscard]] static QString colorToHex(const QColor& c);
};

} // namespace gazer
