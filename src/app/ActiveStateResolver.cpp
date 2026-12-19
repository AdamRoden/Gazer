#include "app/ActiveStateResolver.h"

#include "app/AppSettings.h"
#include "assist/ActionLoopService.h"
#include "assist/GazeMouseFollow.h"
#include "assist/GazeReticle.h"
#include "assist/ComboMouse.h"
#include "assist/LookToMaps.h"
#include "assist/LookToScroll.h"
#include "assist/MouseAssistState.h"
#include "assist/MouseDwellMove.h"
#include "assist/MouseLeftDrag.h"
#include "input/KeyStateManager.h"
#include "ui/MagnifierOverlay.h"
#include "app/ComposeUi.h"
#include "app/SettingsUi.h"
#include "mapping/HeadPoseTypes.h"
#include "assist/SpeechEngine.h"
#include "assist/VoiceCatalog.h"
#include "assist/VoiceStyles.h"
#include "ui/PickStyle.h"
#include "ui/Theme.h"

#include <QUrl>

namespace gazer {

namespace {
bool indexKeyEquals(const QString& key, QLatin1String prefix, int value)
{
    if (!key.startsWith(prefix)) {
        return false;
    }
    bool ok = false;
    return key.mid(prefix.size()).toInt(&ok) == value && ok;
}
} // namespace

bool resolveActiveState(const ActiveStateContext& ctx, const QString& key)
{
    if (key.startsWith(QLatin1Char('!'))) {
        return !resolveActiveState(ctx, key.mid(1).trimmed());
    }
    if (key == QLatin1String("dwellSuspend")) {
        return ctx.dwellSuspended;
    }
    if (key == QLatin1String("headPose.enabled")) {
        return ctx.settings && ctx.settings->headPoseEnabled;
    }
    if (key.startsWith(QLatin1String("headPose.chart.axis."))) {
        const QString id = key.mid(int(QLatin1String("headPose.chart.axis.").size()));
        if (!ctx.settingsUi || !ctx.settings
            || QLatin1String(headPoseAxisId(ctx.settingsUi->headChartAxis())) != id) {
            return false;
        }
        for (const HeadPoseMap& m : ctx.settings->headPoseMaps) {
            if (m.source == ctx.settingsUi->headChartAxis()) {
                return false;
            }
        }
        return true;
    }
    if (key.startsWith(QLatin1String("headPose.chart.map."))) {
        if (!ctx.settingsUi || !ctx.settings) {
            return false;
        }
        const QString id = key.mid(int(QLatin1String("headPose.chart.map.").size()));
        if (!ctx.settingsUi->headChartMapId().isEmpty()) {
            return ctx.settingsUi->headChartMapId() == id;
        }
        for (const HeadPoseMap& m : ctx.settings->headPoseMaps) {
            if (m.source == ctx.settingsUi->headChartAxis()) {
                return m.id == id;
            }
        }
        return false;
    }
    if (key.startsWith(QLatin1String("headPose.map.command."))) {
        if (!ctx.settingsUi) {
            return false;
        }
        const QString enc = key.mid(int(QLatin1String("headPose.map.command.").size()));
        const QString name = QUrl::fromPercentEncoding(enc.toLatin1());
        return ctx.settingsUi->headMapDestId() == QLatin1String("command")
               && ctx.settingsUi->headMapCommand() == name;
    }
    if (key.startsWith(QLatin1String("headPose.map.source."))) {
        return ctx.settingsUi
               && ctx.settingsUi->headMapSourceId()
                      == key.mid(int(QLatin1String("headPose.map.source.").size()));
    }
    if (key.startsWith(QLatin1String("headPose.map.dest."))) {
        return ctx.settingsUi
               && ctx.settingsUi->headMapDestId()
                      == key.mid(int(QLatin1String("headPose.map.dest.").size()));
    }
    if (key == QLatin1String("headPose.map.enabled")) {
        return ctx.settingsUi && ctx.settingsUi->headMapEnabled();
    }
    if (key == QLatin1String("compose.busy")) {
        return ctx.speechEngine && ctx.speechEngine->status().busy;
    }
    if (key == QLatin1String("compose.speaking")) {
        return ctx.speechEngine && ctx.speechEngine->status().speaking;
    }
    if (key == QLatin1String("compose.open")) {
        return ctx.composeUi && ctx.composeUi->isOpen();
    }
    if (key == QLatin1String("compose.assignMode")) {
        return ctx.composeUi && ctx.composeUi->assignMode();
    }
    if (key == QLatin1String("compose.editMode")) {
        return ctx.composeUi && ctx.composeUi->editMode();
    }
    if (key == QLatin1String("compose.styleOn")) {
        return ctx.settings
               && !VoiceStyles::normalizeStyleName(ctx.settings->speechStyle).isEmpty();
    }
    if (key.startsWith(QLatin1String("compose.style."))) {
        if (!ctx.settings) {
            return false;
        }
        const QString live = VoiceStyles::keyOf(ctx.settings->speechStyle);
        if (live.isEmpty()) {
            return false;
        }
        const QString encoded = key.mid(int(QLatin1String("compose.style.").size()));
        const QString decoded = QUrl::fromPercentEncoding(encoded.toUtf8());
        return VoiceStyles::keyOf(decoded) == live;
    }
    if (key == QLatin1String("compose.nameEdit")) {
        return ctx.composeUi && ctx.composeUi->nameEditing();
    }
    if (key == QLatin1String("compose.editIcons")) {
        return ctx.composeUi && ctx.composeUi->nameEditing()
               && ctx.composeUi->editIconPalette();
    }
    if (key.startsWith(QLatin1String("speech.voice."))) {
        const QString id = VoiceCatalog::decodeId(
            key.mid(int(QLatin1String("speech.voice.").size())));
        return ctx.composeUi && ctx.composeUi->currentVoiceId() == id;
    }
    if (key.startsWith(QLatin1String("compose.favStyle."))) {
        if (!ctx.settings) {
            return false;
        }
        const QString name = QUrl::fromPercentEncoding(
            key.mid(int(QLatin1String("compose.favStyle.").size())).toUtf8());
        return VoiceStyles::isFavorite(
            VoiceStyles::Catalog{ctx.settings->voiceStyleNames, ctx.settings->voiceStyleFavorites},
            name);
    }
    if (key.startsWith(QLatin1String("compose.favTag."))) {
        if (!ctx.settings) {
            return false;
        }
        const QString name = AppSettings::normalizeSpeechTag(QUrl::fromPercentEncoding(
            key.mid(int(QLatin1String("compose.favTag.").size())).toUtf8()));
        for (const AppSettings::SavedSpeechTag& tag : ctx.settings->savedSpeechTags) {
            if (AppSettings::normalizeSpeechTag(tag.name).compare(name, Qt::CaseInsensitive) == 0) {
                return tag.favorite;
            }
        }
        return false;
    }
    if (key.startsWith(QLatin1String("speech.fav."))) {
        const QString id =
            VoiceCatalog::decodeId(key.mid(int(QLatin1String("speech.fav.").size())));
        return ctx.settings && ctx.settings->elevenFavoriteVoiceIds.contains(id);
    }
    if (key.startsWith(QLatin1String("soundboard.topic."))) {
        return ctx.composeUi
               && ctx.composeUi->activeTopicId()
                      == key.mid(int(QLatin1String("soundboard.topic.").size()));
    }
    if (ctx.lookToMaps) {
        if (key == QLatin1String("lookToScroll") || key == QLatin1String("toggleLookToScroll")) {
            return ctx.lookToMaps->map(LookToDest::Scroll).isEnabled();
        }
        if (key == QLatin1String("lookToMouse")) {
            return ctx.lookToMaps->map(LookToDest::Mouse).isEnabled();
        }
        if (key == QLatin1String("lookToLeftStick")) {
            return ctx.lookToMaps->map(LookToDest::LeftStick).isEnabled();
        }
        if (key == QLatin1String("lookToRightStick")) {
            return ctx.lookToMaps->map(LookToDest::RightStick).isEnabled();
        }
        if (key == QLatin1String("lookToScroll.suspended")) {
            return ctx.lookToMaps->map(LookToDest::Scroll).isScrollSuspended();
        }
    }
    if (ctx.settings && ctx.settingsUi && ctx.settingsUi->lookToEditorOpen()) {
        const LookToMapSettings& draft = ctx.settings->lookToMap(ctx.settingsUi->lookToEditorDest());
        if (key == QLatin1String("lookTo.map.preview")) {
            return ctx.settingsUi->lookToPreviewOn();
        }
        if (key == QLatin1String("lookTo.map.hub")) {
            return draft.hubEnabled;
        }
        if (key == QLatin1String("lookTo.map.outerDeadzone")) {
            return draft.outerDeadzoneEnabled;
        }
        if (key == QLatin1String("lookTo.map.mode.vertical")) {
            return draft.axisMode == LtsScrollMode::Vertical;
        }
        if (key == QLatin1String("lookTo.map.mode.horizontal")) {
            return draft.axisMode == LtsScrollMode::Horizontal;
        }
        if (key == QLatin1String("lookTo.map.mode.both")) {
            return draft.axisMode == LtsScrollMode::Both;
        }
        if (ctx.settingsUi->lookToPieEditorOpen()) {
            if (key.startsWith(QLatin1String("lookTo.map.pie.count."))) {
                const int n =
                    key.mid(int(QLatin1String("lookTo.map.pie.count.").size())).toInt();
                return draft.pie.count == n;
            }
            if (key.startsWith(QLatin1String("lookTo.map.pie.place."))) {
                const QString id =
                    key.mid(int(QLatin1String("lookTo.map.pie.place.").size()));
                return id == QLatin1String(lookToPiePlaceSpec(ctx.settingsUi->lookToPiePlace()).id);
            }
            if (key.startsWith(QLatin1String("lookTo.map.pie.slot."))) {
                const int slot =
                    key.mid(int(QLatin1String("lookTo.map.pie.slot.").size())).toInt();
                return ctx.settingsUi->lookToPieSlot() == slot;
            }
            if (key.startsWith(QLatin1String("lookTo.map.pie.action."))) {
                const LtsMenuAction a =
                    ltsMenuActionFromId(key.mid(int(QLatin1String("lookTo.map.pie.action.").size())));
                const int slot = ctx.settingsUi->lookToPieSlot();
                return a != LtsMenuAction::None && slot >= 0 && slot < draft.pie.count
                       && draft.pie.buttons[slot] == a;
            }
        }
        for (const LookToPartSpec& spec : kLookToParts) {
            if (key == QLatin1String(spec.borderState)) {
                return draft.chrome(spec.part).border;
            }
            if (key == QLatin1String(spec.fillState)) {
                return draft.chrome(spec.part).fill;
            }
        }
    }
    if (key == QLatin1String("comboMouse")) {
        return ctx.comboMouse && ctx.comboMouse->isEnabled();
    }
    if (key == QLatin1String("comboMouse.drag")) {
        return ctx.comboMouse && ctx.comboMouse->isDragHeld();
    }
    {
        using ArmPurpose = MouseDwellMove::ArmPurpose;
        static const struct {
            const char* id;
            ArmPurpose purpose;
        } kArm[] = {
            {"mouseMoveToGaze", ArmPurpose::CursorMove},
            {"mouseLeftClickAtGaze", ArmPurpose::CursorMoveLeftClick},
            {"mouseRightClickAtGaze", ArmPurpose::CursorMoveRightClick},
            {"mouseMiddleClickAtGaze", ArmPurpose::CursorMoveMiddleClick},
            {"settings.color.pickAtGaze", ArmPurpose::ColorPick},
            {"settings.color.eyedropper", ArmPurpose::ColorSample},
        };
        for (const auto& e : kArm) {
            if (key == QLatin1String(e.id)) {
                return ctx.mouseDwellMove && ctx.mouseDwellMove->isArmed()
                       && ctx.mouseDwellMove->armPurpose() == e.purpose;
            }
        }
    }
    if (key == QLatin1String("mouseLeftDrag") || key == QLatin1String("leftDragFrom")
        || key == QLatin1String("leftDragTo")) {
        if (ctx.mouseLeftDrag && ctx.mouseLeftDrag->isActive()) {
            return true;
        }
        return ctx.mouseDwellMove && ctx.mouseDwellMove->isLeftDragPlace();
    }
    if (key == QLatin1String("mouseMoveToGazeClickLoop")) {
        return ctx.mouseDwellMove && ctx.mouseDwellMove->isClickLoop();
    }
    if (key == QLatin1String("mouseMoveMagPick")) {
        return ctx.settings && ctx.settings->mouseMoveMagPick;
    }
    if (key == QLatin1String("mouseMoveMagPickCenter")) {
        return ctx.settings && ctx.settings->mouseMoveMagPickCenterOnDwell;
    }
    if (key == QLatin1String("mouseMoveMagPickFullScreen")) {
        return ctx.settings && ctx.settings->mouseMoveMagPickFullScreen;
    }
    if (key == QLatin1String("magnifier")) {
        return ctx.magnifier && ctx.magnifier->isEnabledLens();
    }
    if (key == QLatin1String("gazeReticle")) {
        return ctx.gazeReticle && ctx.gazeReticle->isEnabled();
    }
    if (key == QLatin1String("gazeMouseFollow")) {
        return ctx.gazeMouseFollow && ctx.gazeMouseFollow->isEnabled();
    }
    if (ctx.actionLoops && ctx.actionLoops->isActiveState(key)) {
        return true;
    }
    if (key == QLatin1String("mouse.leftHold")) {
        return ctx.mouseAssist && ctx.mouseAssist->isLeftHeld();
    }
    if (key == QLatin1String("mouse.rightHold")) {
        return ctx.mouseAssist && ctx.mouseAssist->isRightHeld();
    }
    if (key == QLatin1String("mouse.middleHold")) {
        return ctx.mouseAssist && ctx.mouseAssist->isMiddleHeld();
    }
    if (key == QLatin1String("mouse.anyHold")) {
        return ctx.mouseAssist && ctx.mouseAssist->anyButtonHeld();
    }
    if (key == QLatin1String("mod.any")) {
        return ctx.keyState && ctx.keyState->anyHeld();
    }
    if (key.startsWith(QLatin1String("mod."))) {
        const QString rest = key.mid(4);
        if (!ctx.keyState) {
            return false;
        }
        if (rest.endsWith(QLatin1String(".locked"))) {
            return ctx.keyState->isLocked(rest.left(rest.size() - 7));
        }
        if (rest.endsWith(QLatin1String(".down"))) {
            return ctx.keyState->state(rest.left(rest.size() - 5)) == KeyHoldState::Down;
        }
        return ctx.keyState->isHeld(rest);
    }
    if (!ctx.settings) {
        return false;
    }
    if (key.startsWith(QLatin1String("settings.speech.output."))) {
        const auto prefix = QLatin1String("settings.speech.output.");
        return ctx.settings->speechOutputId == VoiceCatalog::decodeId(key.mid(prefix.size()));
    }
    const AppSettings& s = *ctx.settings;
    if (key == QLatin1String("settings.defaults.filterMenu")) {
        return ctx.settingsUi && ctx.settingsUi->defaultsFilterOpen();
    }
    if (key.startsWith(QLatin1String("settings.defaults.filter."))) {
        if (!ctx.settingsUi) {
            return false;
        }
        const auto prefix = QLatin1String("settings.defaults.filter.");
        return ctx.settingsUi->defaultsFilter() == key.mid(prefix.size());
    }
    if (key.startsWith(QLatin1String("settings.defaults.pick."))) {
        if (!ctx.settingsUi) {
            return false;
        }
        const auto prefix = QLatin1String("settings.defaults.pick.");
        return ctx.settingsUi->defaultsPicked(key.mid(prefix.size()));
    }
    if (key.startsWith(QLatin1String("settings.defaults.draft."))) {
        if (!ctx.settingsUi) {
            return false;
        }
        const auto prefix = QLatin1String("settings.defaults.draft.");
        return ctx.settingsUi->defaultsDraftActive(key.mid(prefix.size()));
    }
    for (const AppSettings::StyleToggle& t : AppSettings::kStyleToggles) {
        if (key == QLatin1String(t.command)) {
            return s.styleFlag(t);
        }
    }
    static const struct {
        const char* id;
        bool (*test)(const AppSettings&);
    } kSettings[] = {
        {"settings.dwell.slow", [](const AppSettings& s) { return s.dwellPreset() == 0; }},
        {"settings.dwell.normal", [](const AppSettings& s) { return s.dwellPreset() == 1; }},
        {"settings.dwell.fast", [](const AppSettings& s) { return s.dwellPreset() == 2; }},
        {"settings.dwell.custom", [](const AppSettings& s) { return s.dwellPreset() == 3; }},
        {"settings.flash.custom.toggle", [](const AppSettings& s) { return s.flashCustom; }},
        {"settings.hover.custom.toggle", [](const AppSettings& s) { return s.hoverCustom; }},
        {"settings.mousePickStyle.cursor.toggle",
         [](const AppSettings& s) { return PickStyle::has(s.mousePickStyle, PickStyle::Cursor); }},
        {"settings.mousePickStyle.dot.toggle",
         [](const AppSettings& s) { return PickStyle::has(s.mousePickStyle, PickStyle::Dot); }},
        {"settings.mousePickStyle.crosshair.toggle",
         [](const AppSettings& s) { return PickStyle::has(s.mousePickStyle, PickStyle::Crosshair); }},
        {"settings.pickWindow.round", [](const AppSettings& s) { return s.pickWindowRound; }},
        {"settings.pickWindow.square", [](const AppSettings& s) { return !s.pickWindowRound; }},
        {"settings.pickCenter.gaze",
         [](const AppSettings& s) { return s.mouseMoveMagPickCenterOnDwell; }},
        {"settings.pickCenter.screen",
         [](const AppSettings& s) { return !s.mouseMoveMagPickCenterOnDwell; }},
        {"settings.session.layoutAutoClose.toggle",
         [](const AppSettings& s) { return s.layoutAutoClose; }},
        {"settings.session.autoCollapse.toggle",
         [](const AppSettings& s) { return s.autoCollapseMain; }},
        {"settings.session.startDocked.toggle",
         [](const AppSettings& s) { return s.startDocked; }},
        {"settings.session.showSplash.toggle",
         [](const AppSettings& s) { return s.showSplash; }},
        {"settings.speech.predictions.toggle",
         [](const AppSettings& s) { return s.composePredictions; }},
        {"settings.harper.enabled.toggle",
         [](const AppSettings& s) { return s.harperEnabled; }},
        {"settings.harper.spelling.toggle",
         [](const AppSettings& s) { return s.harperSpelling; }},
        {"settings.harper.grammar.toggle",
         [](const AppSettings& s) { return s.harperGrammar; }},
        {"settings.harper.capitalization.toggle",
         [](const AppSettings& s) { return s.harperCapitalization; }},
        {"settings.harper.punctuation.toggle",
         [](const AppSettings& s) { return s.harperPunctuation; }},
        {"settings.harper.style.toggle", [](const AppSettings& s) { return s.harperStyle; }},
        {"settings.harper.dialect.American",
         [](const AppSettings& s) { return s.harperDialect == QLatin1String("American"); }},
        {"settings.harper.dialect.British",
         [](const AppSettings& s) { return s.harperDialect == QLatin1String("British"); }},
        {"settings.harper.dialect.Canadian",
         [](const AppSettings& s) { return s.harperDialect == QLatin1String("Canadian"); }},
        {"settings.harper.dialect.Australian",
         [](const AppSettings& s) { return s.harperDialect == QLatin1String("Australian"); }},
        {"settings.harper.dialect.Indian",
         [](const AppSettings& s) { return s.harperDialect == QLatin1String("Indian"); }},
        {"settings.speech.model.sapi",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("sapi"); }},
        {"settings.speech.model.eleven_v4",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4"); }},
        {"settings.speech.model.eleven_v4_turbo",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4_turbo"); }},
        {"settings.speech.model.eleven_flash_v2_5",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4_turbo"); }},
        {"settings.speech.model.eleven_v3",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4_turbo"); }},
        {"settings.speech.hasKey", [](const AppSettings& s) { return s.elevenApiKeySet; }},
        {"speech.model.sapi",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("sapi"); }},
        {"speech.model.eleven_v4",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4"); }},
        {"speech.model.eleven_v4_turbo",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4_turbo"); }},
        {"speech.model.eleven_flash_v2_5",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4_turbo"); }},
        {"speech.model.eleven_v3",
         [](const AppSettings& s) { return s.speechModel == QLatin1String("eleven_v4_turbo"); }},
        {"speech.hasKey", [](const AppSettings& s) { return s.elevenApiKeySet; }},
        {"settings.mag.follow.slow",
         [](const AppSettings& s) { return int(s.magFollowProfile) == 0; }},
        {"settings.mag.follow.sticky",
         [](const AppSettings& s) { return int(s.magFollowProfile) == 1; }},
        {"settings.mag.follow.smooth",
         [](const AppSettings& s) { return int(s.magFollowProfile) == 2; }},
        {"settings.mag.follow.snappy",
         [](const AppSettings& s) { return int(s.magFollowProfile) == 3; }},
        {"settings.tracker.auto", [](const AppSettings& s) { return s.trackerPref == 0; }},
        {"settings.tracker.mouse", [](const AppSettings& s) { return s.trackerPref == 1; }},
        {"settings.capture.all",
         [](const AppSettings& s) { return s.screenCapture == ScreenCaptureMode::All; }},
        {"settings.capture.pages",
         [](const AppSettings& s) { return s.screenCapture == ScreenCaptureMode::Pages; }},
        {"settings.capture.none",
         [](const AppSettings& s) { return s.screenCapture == ScreenCaptureMode::None; }},
        {"theme.dark", [](const AppSettings& s) { return themeAppearanceIsDark(s.themeAppearance); }},
        {"theme.darkTinted",
         [](const AppSettings& s) { return s.themeAppearance == ThemeAppearance::DarkTinted; }},
        {"theme.lightTinted",
         [](const AppSettings& s) { return s.themeAppearance == ThemeAppearance::LightTinted; }},
        {"theme.light",
         [](const AppSettings& s) { return !themeAppearanceIsDark(s.themeAppearance); }},
        {"theme.tint.none",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::None; }},
        {"theme.tint.primary",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::Primary; }},
        {"theme.tint.complementary",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::Complementary; }},
        {"theme.tint.analogous1",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::Analogous1; }},
        {"theme.tint.analogous2",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::Analogous2; }},
        {"theme.tint.tertiary1",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::Tertiary1; }},
        {"theme.tint.tertiary2",
         [](const AppSettings& s) { return s.themeTintFamily == ThemeTintFamily::Tertiary2; }},
    };
    for (const auto& e : kSettings) {
        if (key == QLatin1String(e.id)) {
            return e.test(s);
        }
    }
    if (key.startsWith(QLatin1String("theme.brightness."))) {
        return indexKeyEquals(key, QLatin1String("theme.brightness."), s.themeBrightness);
    }
    if (key == QLatin1String("settings.theme.assign.primary")) {
        return ctx.settingsUi && ctx.settingsUi->themeAssignPrimary();
    }
    if (key == QLatin1String("settings.theme.assign.secondary")) {
        return ctx.settingsUi && !ctx.settingsUi->themeAssignPrimary();
    }
    return false;
}

} // namespace gazer
