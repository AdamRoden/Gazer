#include "app/AppSettings.h"

#include "assist/HarperCore.h"
#include "assist/GazeFollowProfile.h"
#include "assist/LookToMap.h"
#include "assist/LtsIndicator.h"
#include "assist/LtsScrollMode.h"
#include "mapping/HeadPoseCurve.h"
#include "assist/VoiceStyles.h"
#include "ui/Theme.h"
#include "utils/Log.h"

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonParseError>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QtGlobal>

namespace gazer {

namespace {

[[nodiscard]] ScreenCaptureMode screenCaptureModeFromInt(int v)
{
    if (v == int(ScreenCaptureMode::All)) {
        return ScreenCaptureMode::All;
    }
    if (v == int(ScreenCaptureMode::None)) {
        return ScreenCaptureMode::None;
    }
    return ScreenCaptureMode::Pages;
}

/// Factory curves from before the four-point deadzone (no center handle). Rewritten on load only.
[[nodiscard]] bool writeAllBytes(const QString& path, const QByteArray& bytes, QString* error)
{
    QFile out(path);
    if (!out.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        if (error) {
            *error = out.errorString();
        }
        return false;
    }
    if (out.write(bytes) != bytes.size()) {
        if (error) {
            *error = QStringLiteral("Short write");
        }
        return false;
    }
    return true;
}

[[nodiscard]] bool readAllBytes(const QString& path, QByteArray* bytes, QString* error)
{
    QFile in(path);
    if (!in.open(QIODevice::ReadOnly)) {
        if (error) {
            *error = in.errorString();
        }
        return false;
    }
    *bytes = in.readAll();
    return true;
}

[[nodiscard]] bool parseSettingsObject(const QByteArray& bytes, QJsonObject* object, QString* error)
{
    QJsonParseError pe;
    const QJsonDocument doc = QJsonDocument::fromJson(bytes, &pe);
    if (pe.error != QJsonParseError::NoError || !doc.isObject()) {
        if (error) {
            *error = pe.error != QJsonParseError::NoError
                         ? pe.errorString()
                         : QStringLiteral("Settings JSON root must be an object");
        }
        return false;
    }
    if (object) {
        *object = doc.object();
    }
    return true;
}

[[nodiscard]] QString versionedBackupPath(const QString& path, int schema)
{
    const QFileInfo fi(path);
    return fi.dir().filePath(
        QStringLiteral("%1.v%2.json.bak").arg(fi.completeBaseName()).arg(schema));
}

[[nodiscard]] QString badSettingsPath(const QString& path)
{
    const QFileInfo fi(path);
    const QString stamp =
        QDateTime::currentDateTimeUtc().toString(QStringLiteral("yyyyMMdd-HHmmss-zzz"));
    return fi.dir().filePath(
        QStringLiteral("%1.bad-%2.json").arg(fi.completeBaseName(), stamp));
}

[[nodiscard]] QString legacyNestedSettingsPath(const QString& path)
{
    const QFileInfo fi(path);
    return QDir(fi.dir().filePath(QStringLiteral("Gazer"))).filePath(fi.fileName());
}

/// Old `keyGravity` 0–100. 55 → 3, 80 → 4, 100 → 5.
[[nodiscard]] int keyGravityLevelFromLegacy(int strength)
{
    if (strength <= 0) {
        return 0;
    }
    if (strength >= 100) {
        return 5;
    }
    return (strength + 10) / 20;
}

[[nodiscard]] bool legacyHeadPoseFactoryCurve(const QVector<HeadPoseCurvePoint>& pts)
{
    const QVector<HeadPoseCurvePoint> old3 = {{-25.0, -600.0}, {0.0, 0.0}, {25.0, 600.0}};
    const QVector<HeadPoseCurvePoint> old5 = {
        {-25.0, -600.0}, {-5.0, 0.0}, {0.0, 0.0}, {5.0, 0.0}, {25.0, 600.0}};
    return pts == old3 || pts == old5;
}

/// Speak keys share one reader with gazer-desktop. Qt still writes the file.
void applySpeakKeys(AppSettings& settings, const QJsonObject& object)
{
    core_ffi::SpeakSettings current;
    current.compose_predictions = settings.composePredictions;
    current.harper_enabled = settings.harperEnabled;
    current.harper_dialect = harper_core::rustString(settings.harperDialect);
    current.harper_spelling = settings.harperSpelling;
    current.harper_grammar = settings.harperGrammar;
    current.harper_capitalization = settings.harperCapitalization;
    current.harper_punctuation = settings.harperPunctuation;
    current.harper_style = settings.harperStyle;
    current.harper_dictionary = harper_core::rustStrings(settings.harperDictionary);
    current.harper_replacements = harper_core::rustReplacements(settings.harperReplacements);
    const QByteArray bytes = QJsonDocument(object).toJson(QJsonDocument::Compact);
    const core_ffi::SpeakSettings applied =
        core_ffi::apply_speak_settings(std::move(current), core_text::viewUtf8(bytes));
    settings.composePredictions = applied.compose_predictions;
    settings.harperEnabled = applied.harper_enabled;
    settings.harperDialect = core_text::qFromRust(applied.harper_dialect);
    settings.harperSpelling = applied.harper_spelling;
    settings.harperGrammar = applied.harper_grammar;
    settings.harperCapitalization = applied.harper_capitalization;
    settings.harperPunctuation = applied.harper_punctuation;
    settings.harperStyle = applied.harper_style;
    settings.harperDictionary = harper_core::qStrings(applied.harper_dictionary);
    settings.harperReplacements = harper_core::qReplacements(applied.harper_replacements);
}

} // namespace

QString AppSettings::defaultFilePath()
{
    const QString dir = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
    QDir().mkpath(dir);
    return QDir(dir).filePath(QStringLiteral("settings.json"));
}

QColor AppSettings::parseColor(const QString& hex, const QColor& fallback)
{
    return ThemeColors::parseColor(hex, fallback);
}

QString AppSettings::colorToHex(const QColor& c)
{
    return ThemeColors::colorToHex(c);
}

QString AppSettings::dwellSequenceString() const
{
    QStringList parts;
    for (int ms : dwellSequence) {
        parts << QString::number(ms);
    }
    return parts.join(QLatin1Char(','));
}

QString AppSettings::rapidDwellSequenceString() const
{
    QStringList parts;
    for (int ms : rapidDwellSequence) {
        parts << QString::number(ms);
    }
    return parts.join(QLatin1Char(','));
}

QVector<int> AppSettings::parseDwellSequence(const QString& text, QString* error)
{
    QVector<int> out;
    const QString cleaned = text.trimmed();
    if (cleaned.isEmpty()) {
        if (error) {
            *error = QStringLiteral("Enter at least one dwell time in ms");
        }
        return {};
    }
    const QRegularExpression sep(QStringLiteral("[,;\\s]+"));
    for (const QString& part : cleaned.split(sep, Qt::SkipEmptyParts)) {
        bool ok = false;
        const int v = part.toInt(&ok);
        if (!ok || v < 0 || v > 10000) {
            if (error) {
                *error = QStringLiteral("Each step must be an integer 0–10000 ms");
            }
            return {};
        }
        out.push_back(v);
    }
    if (out.isEmpty() && error) {
        *error = QStringLiteral("Enter at least one dwell time in ms");
    }
    return out;
}

bool AppSettings::loadFromFile(const QString& path, QString* error)
{
    QFile f(path);
    if (!f.exists()) {
        if (error) {
            *error = QStringLiteral("Settings file not found");
        }
        return false;
    }
    if (!f.open(QIODevice::ReadOnly)) {
        if (error) {
            *error = QStringLiteral("Cannot open settings: %1").arg(f.errorString());
        }
        return false;
    }
    const QJsonDocument doc = QJsonDocument::fromJson(f.readAll());
    if (!doc.isObject()) {
        if (error) {
            *error = QStringLiteral("Settings JSON root must be an object");
        }
        return false;
    }
    if (!applyJsonObject(doc.object())) {
        if (error) {
            *error = QStringLiteral("Settings could not be applied");
        }
        return false;
    }
    GAZER_INFO << "Loaded settings from" << path;
    return true;
}

bool AppSettings::applyJsonObject(const QJsonObject& o)
{
    auto loadSeq = [](const QJsonValue& v) {
        QVector<int> out;
        if (v.isArray()) {
            for (const QJsonValue& n : v.toArray()) {
                if (!n.isDouble() && !n.isString()) {
                    continue;
                }
                const int ms = n.toInt(-1);
                if (ms >= 0 && ms <= 10000) {
                    out.push_back(ms);
                }
            }
        } else if (v.isString()) {
            out = parseDwellSequence(v.toString());
        } else if (v.isDouble()) {
            const int ms = v.toInt(-1);
            if (ms >= 0 && ms <= 10000) {
                out = {ms};
            }
        }
        if (out.size() > AppSettings::kMaxDwellSequenceSteps) {
            out.resize(AppSettings::kMaxDwellSequenceSteps);
        }
        return out;
    };

    if (o.contains(QStringLiteral("dwellSequence"))) {
        dwellSequence = loadSeq(o.value(QStringLiteral("dwellSequence")));
    }

    if (o.contains(QStringLiteral("rapidDwellSequence"))) {
        rapidDwellSequence = loadSeq(o.value(QStringLiteral("rapidDwellSequence")));
    }

    scanGraceMs = o.value(QStringLiteral("scanGraceMs")).toInt(scanGraceMs);
    const bool hasKeySize = o.contains(QStringLiteral("keyGravitySize"));
    const bool hasKeyDuration = o.contains(QStringLiteral("keyGravityDuration"));
    if (hasKeySize) {
        keyGravitySize = o.value(QStringLiteral("keyGravitySize")).toInt(keyGravitySize);
    }
    if (hasKeyDuration) {
        keyGravityDuration = o.value(QStringLiteral("keyGravityDuration")).toInt(keyGravityDuration);
    }
    if ((!hasKeySize || !hasKeyDuration) && o.contains(QStringLiteral("keyGravity"))) {
        const QJsonValue legacy = o.value(QStringLiteral("keyGravity"));
        if (legacy.isDouble()) {
            const int level = keyGravityLevelFromLegacy(legacy.toInt());
            if (!hasKeySize) {
                keyGravitySize = level;
            }
            if (!hasKeyDuration) {
                keyGravityDuration = level;
            }
        }
    }
    dwellGraceMs = o.value(QStringLiteral("dwellGraceMs")).toInt(dwellGraceMs);
    mouseMoveDwellMs = o.value(QStringLiteral("mouseMoveDwellMs")).toInt(mouseMoveDwellMs);
    magPickDwellMs = o.value(QStringLiteral("magPickDwellMs")).toInt(magPickDwellMs);
    if (o.contains(QStringLiteral("customDwellSequence"))) {
        customTiming.sequence = loadSeq(o.value(QStringLiteral("customDwellSequence")));
    }
    if (o.contains(QStringLiteral("customRapidDwellSequence"))) {
        customTiming.rapidSequence = loadSeq(o.value(QStringLiteral("customRapidDwellSequence")));
    }
    customTiming.blinkGraceMs =
        o.value(QStringLiteral("customDwellGraceMs")).toInt(customTiming.blinkGraceMs);
    customTiming.mouseMoveDwellMs =
        o.value(QStringLiteral("customMouseMoveDwellMs")).toInt(customTiming.mouseMoveDwellMs);
    customTiming.magPickDwellMs =
        o.value(QStringLiteral("customMagPickDwellMs")).toInt(customTiming.magPickDwellMs);
    mouseMoveSelectTimeoutMs =
        o.value(QStringLiteral("mouseMoveSelectTimeoutMs")).toInt(mouseMoveSelectTimeoutMs);
    mouseMoveMagPick = o.value(QStringLiteral("mouseMoveMagPick")).toBool(mouseMoveMagPick);
    mouseMoveMagPickCenterOnDwell =
        o.value(QStringLiteral("mouseMoveMagPickCenterOnDwell")).toBool(mouseMoveMagPickCenterOnDwell);
    mouseMoveMagPickFullScreen =
        o.value(QStringLiteral("mouseMoveMagPickFullScreen")).toBool(mouseMoveMagPickFullScreen);
    mousePickStyle = o.value(QStringLiteral("mousePickStyle")).toInt(mousePickStyle);
    magZoom = o.value(QStringLiteral("magZoom")).toDouble(magZoom);
    magLensSize = o.value(QStringLiteral("magLensSize")).toInt(magLensSize);
    pickZoom = o.value(QStringLiteral("pickZoom")).toDouble(pickZoom);
    pickWindowPx = o.value(QStringLiteral("pickWindowPx")).toInt(pickWindowPx);
    pickWindowRound = o.value(QStringLiteral("pickWindowRound")).toBool(pickWindowRound);
    magFollowProfile = gazeFollowProfileFromInt(
        o.value(QStringLiteral("magFollowProfile")).toInt(int(magFollowProfile)));
    auto readLookToMap = [](const QJsonObject& mo, LookToDest dest) {
        LookToMapSettings c = defaultLookToMapSettings(dest);
        c.hubPx = mo.value(QStringLiteral("hubPx")).toInt(c.hubPx);
        c.deadzonePx = mo.value(QStringLiteral("deadzonePx")).toInt(c.deadzonePx);
        c.maxPx = mo.value(QStringLiteral("maxPx"))
                      .toInt(mo.value(QStringLiteral("rampEndPx")).toInt(c.maxPx));
        c.outerDeadzonePx = mo.value(QStringLiteral("outerDeadzonePx")).toInt(c.outerDeadzonePx);
        c.outerDeadzoneEnabled =
            mo.value(QStringLiteral("outerDeadzoneEnabled")).toBool(c.outerDeadzoneEnabled);
        c.hubEnabled = mo.value(QStringLiteral("hubEnabled")).toBool(c.hubEnabled);
        c.maxSpeed = mo.value(QStringLiteral("maxSpeed")).toDouble(c.maxSpeed);
        c.accelPerSec = mo.value(QStringLiteral("accelPerSec")).toDouble(c.accelPerSec);
        c.centerDwellMs = mo.value(QStringLiteral("centerDwellMs")).toInt(c.centerDwellMs);
        c.axisMode =
            ltsScrollModeFromInt(mo.value(QStringLiteral("axisMode")).toInt(int(c.axisMode)));
        if (mo.value(QStringLiteral("pieButtons")).isArray()) {
            const QJsonArray pie = mo.value(QStringLiteral("pieButtons")).toArray();
            c.pie.count = pie.size();
            for (int i = 0; i < kLookToPieMaxButtons; ++i) {
                if (i < pie.size()) {
                    c.pie.buttons[i] = ltsMenuActionFromId(pie.at(i).toString());
                }
            }
        }
        bool perPart = false;
        for (const LookToPartSpec& spec : kLookToParts) {
            if (mo.contains(QLatin1String(spec.borderJson))
                || mo.contains(QLatin1String(spec.fillJson))) {
                perPart = true;
                break;
            }
        }
        if (perPart) {
            for (const LookToPartSpec& spec : kLookToParts) {
                LookToPartChrome& ch = c.chrome(spec.part);
                ch.border = mo.value(QLatin1String(spec.borderJson)).toBool(ch.border);
                ch.fill = mo.value(QLatin1String(spec.fillJson)).toBool(ch.fill);
            }
        } else if (mo.contains(QStringLiteral("showPause")) || mo.contains(QStringLiteral("showFill"))
                   || mo.contains(QStringLiteral("showBorder"))) {
            applyLookToPartStyle(
                c, mo.value(QStringLiteral("showPause")).toBool(true),
                mo.value(QStringLiteral("showInnerDeadzone")).toBool(true),
                mo.value(QStringLiteral("showMax")).toBool(true),
                mo.value(QStringLiteral("showOuterDeadzone")).toBool(true),
                mo.value(QStringLiteral("showBorder")).toBool(true),
                mo.value(QStringLiteral("showFill")).toBool(true));
        } else if (mo.contains(QStringLiteral("indicatorStyle"))) {
            applyLegacyLookToIndicator(
                c, ltsIndicatorFromInt(mo.value(QStringLiteral("indicatorStyle")).toInt(0)));
        }
        clampLookToMapSettings(dest, c);
        return c;
    };
    if (o.value(QStringLiteral("lookToMaps")).isObject()) {
        const QJsonObject maps = o.value(QStringLiteral("lookToMaps")).toObject();
        if (maps.value(QStringLiteral("scroll")).isObject()) {
            lookToScroll = readLookToMap(maps.value(QStringLiteral("scroll")).toObject(),
                                         LookToDest::Scroll);
        }
        if (maps.value(QStringLiteral("mouse")).isObject()) {
            lookToMouse =
                readLookToMap(maps.value(QStringLiteral("mouse")).toObject(), LookToDest::Mouse);
        }
        if (maps.value(QStringLiteral("leftStick")).isObject()) {
            lookToLeftStick = readLookToMap(maps.value(QStringLiteral("leftStick")).toObject(),
                                            LookToDest::LeftStick);
        }
        if (maps.value(QStringLiteral("rightStick")).isObject()) {
            lookToRightStick = readLookToMap(maps.value(QStringLiteral("rightStick")).toObject(),
                                             LookToDest::RightStick);
        }
    } else if (o.contains(QStringLiteral("ltsDeadzonePx"))
               || o.contains(QStringLiteral("ltsFalloffPx"))) {
        lookToScroll = lookToMapFromLegacyLts(
            o.value(QStringLiteral("ltsDeadzonePx")).toInt(80),
            o.value(QStringLiteral("ltsFalloffPx")).toInt(300),
            o.value(QStringLiteral("ltsMaxNotchesPerSec")).toDouble(kLtsSpeedDefault),
            o.value(QStringLiteral("ltsAccelPerSec")).toDouble(kLtsAccelDefault),
            o.value(QStringLiteral("ltsCenterDwellMs")).toInt(700),
            ltsIndicatorFromInt(o.value(QStringLiteral("ltsIndicatorStyle")).toInt(0)),
            ltsScrollModeFromInt(o.value(QStringLiteral("ltsScrollMode")).toInt(2)));
        lookToMouse = defaultLookToMapSettings(LookToDest::Mouse);
        lookToLeftStick = defaultLookToMapSettings(LookToDest::LeftStick);
        lookToRightStick = defaultLookToMapSettings(LookToDest::RightStick);
    }
    comboInnerRadiusPx = o.value(QStringLiteral("comboInnerRadiusPx")).toInt(comboInnerRadiusPx);
    comboSharedRadiusPx = o.value(QStringLiteral("comboSharedRadiusPx")).toInt(comboSharedRadiusPx);
    comboOuterRadiusPx = o.value(QStringLiteral("comboOuterRadiusPx")).toInt(comboOuterRadiusPx);
    comboInnerColor = o.value(QStringLiteral("comboInnerColor")).toString(comboInnerColor);
    comboOuterColor = o.value(QStringLiteral("comboOuterColor")).toString(comboOuterColor);
    autoCollapseMain = o.value(QStringLiteral("autoCollapseMain")).toBool(autoCollapseMain);
    startDocked = o.value(QStringLiteral("startDocked")).toBool(startDocked);
    showSplash = o.value(QStringLiteral("showSplash")).toBool(showSplash);
    applySpeakKeys(*this, o);
    layoutAutoClose = o.value(QStringLiteral("layoutAutoClose")).toBool(layoutAutoClose);
    layoutAutoCloseIdleMs =
        o.value(QStringLiteral("layoutAutoCloseIdleMs")).toInt(layoutAutoCloseIdleMs);
    layoutAutoCloseFadeMs =
        o.value(QStringLiteral("layoutAutoCloseFadeMs")).toInt(layoutAutoCloseFadeMs);
    trackerPref = o.value(QStringLiteral("trackerPref")).toInt(trackerPref);
    screenCapture = screenCaptureModeFromInt(
        o.value(QStringLiteral("screenCapture")).toInt(int(screenCapture)));
    headPoseEnabled = o.value(QStringLiteral("headPoseEnabled")).toBool(headPoseEnabled);
    headPoseOriginSet = o.value(QStringLiteral("headPoseOriginSet")).toBool(false);
    if (o.value(QStringLiteral("headPoseOrigin")).isObject()) {
        const QJsonObject ho = o.value(QStringLiteral("headPoseOrigin")).toObject();
        headPoseOrigin.yaw = ho.value(QStringLiteral("yaw")).toDouble();
        headPoseOrigin.pitch = ho.value(QStringLiteral("pitch")).toDouble();
        headPoseOrigin.roll = ho.value(QStringLiteral("roll")).toDouble();
        headPoseOrigin.x = ho.value(QStringLiteral("x")).toDouble();
        headPoseOrigin.y = ho.value(QStringLiteral("y")).toDouble();
        headPoseOrigin.z = ho.value(QStringLiteral("z")).toDouble();
        headPoseOrigin.yawValid = true;
        headPoseOrigin.pitchValid = true;
        headPoseOrigin.rollValid = true;
        headPoseOrigin.rotationValid = true;
        headPoseOrigin.positionValid = true;
        headPoseOriginSet = true;
    }
    headPoseMaps.clear();
    if (o.value(QStringLiteral("headPoseMaps")).isArray()) {
        for (const QJsonValue& v : o.value(QStringLiteral("headPoseMaps")).toArray()) {
            if (!v.isObject()) {
                continue;
            }
            const QJsonObject mo = v.toObject();
            HeadPoseMap m;
            m.id = mo.value(QStringLiteral("id")).toString();
            m.enabled = mo.value(QStringLiteral("enabled")).toBool(true);
            bool ok = false;
            m.source = headPoseAxisFromId(mo.value(QStringLiteral("source")).toString(), &ok);
            if (!ok) {
                m.source = HeadPoseAxis::Yaw;
            }
            m.dest = headPoseDestFromId(mo.value(QStringLiteral("dest")).toString(), &ok);
            if (!ok) {
                continue;
            }
            m.command = mo.value(QStringLiteral("command")).toString();
            m.commandAt = mo.value(QStringLiteral("commandAt")).toDouble(15.0);
            m.hysteresis = mo.value(QStringLiteral("hysteresis")).toDouble(2.0);
            if (mo.value(QStringLiteral("points")).isArray()) {
                for (const QJsonValue& pv : mo.value(QStringLiteral("points")).toArray()) {
                    if (!pv.isArray()) {
                        continue;
                    }
                    const QJsonArray pa = pv.toArray();
                    if (pa.size() < 2) {
                        continue;
                    }
                    HeadPoseCurvePoint pt;
                    pt.in = pa.at(0).toDouble();
                    pt.out = pa.at(1).toDouble();
                    m.points.push_back(pt);
                }
            }
            if (m.points.size() < 2 || legacyHeadPoseFactoryCurve(m.points)) {
                m.points = defaultHeadPoseMap().points;
            }
            if (!m.id.isEmpty()) {
                headPoseMaps.push_back(m);
            }
        }
    }
    speechModel = o.value(QStringLiteral("speechModel")).toString(speechModel);
    elevenVoiceId = o.value(QStringLiteral("elevenVoiceId")).toString(elevenVoiceId);
    sapiVoiceToken = o.value(QStringLiteral("sapiVoiceToken")).toString(sapiVoiceToken);
    speechSpeed = o.value(QStringLiteral("speechSpeed")).toDouble(speechSpeed);
    speechPitch = o.value(QStringLiteral("speechPitch")).toDouble(speechPitch);
    speechVolume = o.value(QStringLiteral("speechVolume")).toDouble(speechVolume);
    boardFileTheme = o.value(QStringLiteral("boardFileTheme")).toString();
    boardFileAccent = o.value(QStringLiteral("boardFileAccent")).toString();
    boardFileAccentSet = o.value(QStringLiteral("boardFileAccentSet")).toBool(false);
    boardFileFontSize = o.value(QStringLiteral("boardFileFontSize")).toInt(0);
    speechOutputId = o.value(QStringLiteral("speechOutputId")).toString(speechOutputId);
    speechOutputName = o.value(QStringLiteral("speechOutputName")).toString(speechOutputName);
    speechLangFilter = o.value(QStringLiteral("speechLangFilter")).toString(speechLangFilter);
    elevenApiKeySet = false;
    auto readStringList = [](const QJsonObject& obj, const QString& key, const QStringList& fallback) {
        if (!obj.contains(key) || !obj.value(key).isArray()) {
            return fallback;
        }
        QStringList out;
        for (const QJsonValue& v : obj.value(key).toArray()) {
            const QString s = v.toString().trimmed();
            if (!s.isEmpty()) {
                out.push_back(s);
            }
        }
        return out;
    };
    elevenFavoriteVoiceIds =
        readStringList(o, QStringLiteral("elevenFavoriteVoiceIds"), {});
    savedSpeechTags.clear();
    if (o.value(QStringLiteral("savedSpeechTags")).isArray()) {
        for (const QJsonValue& v : o.value(QStringLiteral("savedSpeechTags")).toArray()) {
            SavedSpeechTag tag;
            if (v.isString()) {
                tag.name = v.toString();
            } else if (v.isObject()) {
                const QJsonObject to = v.toObject();
                tag.name = to.value(QStringLiteral("name")).toString();
                tag.color = to.value(QStringLiteral("color")).toString();
                tag.icon = to.value(QStringLiteral("icon")).toString();
                tag.favorite = to.value(QStringLiteral("favorite")).toBool(false);
            }
            if (!tag.name.trimmed().isEmpty()) {
                savedSpeechTags.push_back(tag);
            }
        }
    } else {
        savedSpeechTags = defaultSavedSpeechTags();
    }
    savedSpeechVoices.clear();
    if (o.value(QStringLiteral("savedSpeechVoices")).isArray()) {
        for (const QJsonValue& v : o.value(QStringLiteral("savedSpeechVoices")).toArray()) {
            if (!v.isObject()) {
                continue;
            }
            const QJsonObject vo = v.toObject();
            SavedSpeechVoice item;
            item.id = vo.value(QStringLiteral("id")).toString();
            item.name = vo.value(QStringLiteral("name")).toString();
            item.model = vo.value(QStringLiteral("model")).toString();
            item.voiceId = vo.value(QStringLiteral("voiceId")).toString();
            item.speed = vo.value(QStringLiteral("speed")).toDouble(1.0);
            item.volume = vo.value(QStringLiteral("volume")).toDouble(1.0);
            item.color = vo.value(QStringLiteral("color")).toString();
            item.icon = vo.value(QStringLiteral("icon")).toString();
            savedSpeechVoices.push_back(item);
        }
    }
    speechStyle = o.value(QStringLiteral("speechStyle")).toString();
    voiceStyleNames.clear();
    voiceStyleFavorites.clear();
    voiceStylesSet = false;
    if (o.contains(QStringLiteral("voiceStyles"))
        && o.value(QStringLiteral("voiceStyles")).isObject()) {
        const VoiceStyles::Catalog cat =
            VoiceStyles::parseCatalog(o.value(QStringLiteral("voiceStyles")));
        voiceStyleNames = cat.styles;
        voiceStyleFavorites = cat.favorites;
        voiceStylesSet = true;
    }
    railFavorites.clear();
    railFavoritesSet = false;
    if (o.contains(QStringLiteral("railFavorites"))
        && o.value(QStringLiteral("railFavorites")).isArray()) {
        for (const QJsonValue& v : o.value(QStringLiteral("railFavorites")).toArray()) {
            if (!v.isObject()) {
                continue;
            }
            const QJsonObject item = v.toObject();
            RailFavorite fav;
            fav.kind = item.value(QStringLiteral("kind")).toString().trimmed();
            fav.ref = item.value(QStringLiteral("ref")).toString().trimmed();
            if (fav.kind.isEmpty() || fav.ref.isEmpty()) {
                continue;
            }
            railFavorites.push_back(fav);
        }
        railFavoritesSet = true;
    }
    if (o.contains(QStringLiteral("themeAppearance"))) {
        themeAppearance = themeAppearanceFromString(
            o.value(QStringLiteral("themeAppearance")).toString());
    }
    themeSaturation = o.value(QStringLiteral("themeSaturation")).toInt(themeSaturation);
    customPrimaryColor = o.value(QStringLiteral("customPrimaryColor")).toString(customPrimaryColor);
    customSourceColor = o.value(QStringLiteral("customSourceColor")).toString(customSourceColor);
    customSecondaryColor =
        o.value(QStringLiteral("customSecondaryColor")).toString(customSecondaryColor);
    customTextColor = o.value(QStringLiteral("customTextColor")).toString(customTextColor);
    customDangerColor = o.value(QStringLiteral("customDangerColor")).toString(customDangerColor);
    themeBrightness = o.value(QStringLiteral("themeBrightness")).toInt(themeBrightness);
    if (o.contains(QStringLiteral("themeTintFamily"))) {
        themeTintFamily = themeTintFamilyFromString(
            o.value(QStringLiteral("themeTintFamily")).toString());
    }
    for (const StyleToggle& t : kStyleToggles) {
        styleFlag(t) = o.value(QLatin1String(t.jsonKey)).toBool(styleFlag(t));
    }
    progressColor = o.value(QStringLiteral("progressColor")).toString(progressColor);
    progressFillColor = o.value(QStringLiteral("progressFillColor")).toString(progressFillColor);
    if (o.contains(QStringLiteral("hoverColor"))) {
        hoverColor = o.value(QStringLiteral("hoverColor")).toString(hoverColor);
    } else if (o.contains(QStringLiteral("progressBorderColor"))) {
        hoverColor = o.value(QStringLiteral("progressBorderColor")).toString(hoverColor);
    }
    hoverBorderWeight = o.value(QStringLiteral("hoverBorderWeight")).toInt(hoverBorderWeight);
    if (o.contains(QStringLiteral("hoverCustom"))) {
        hoverCustom = o.value(QStringLiteral("hoverCustom")).toBool(hoverCustom);
    } else if (o.contains(QStringLiteral("hoverUseProgressColor"))) {
        hoverCustom = !o.value(QStringLiteral("hoverUseProgressColor")).toBool(true);
    }
    if (o.contains(QStringLiteral("flashCustom"))) {
        flashCustom = o.value(QStringLiteral("flashCustom")).toBool(flashCustom);
    } else if (o.contains(QStringLiteral("flashUseForeground"))) {
        flashCustom = !o.value(QStringLiteral("flashUseForeground")).toBool(true);
    }
    flashForegroundOpacity =
        o.value(QStringLiteral("flashForegroundOpacity")).toInt(flashForegroundOpacity);
    flashColor = o.value(QStringLiteral("flashColor")).toString(flashColor);
    flashMs = o.value(QStringLiteral("flashMs")).toInt(flashMs);

    applyTheme();
    clamp();
    return true;
}

QJsonObject AppSettings::toJsonObject() const
{
    AppSettings copy = *this;
    copy.clamp();
    copy.applyTheme();

    QJsonObject o;
    o.insert(QStringLiteral("schemaVersion"), kSettingsSchemaVersion);
    QJsonArray seq;
    for (int ms : copy.dwellSequence) {
        seq.append(ms);
    }
    o.insert(QStringLiteral("dwellSequence"), seq);
    QJsonArray rapidSeq;
    for (int ms : copy.rapidDwellSequence) {
        rapidSeq.append(ms);
    }
    o.insert(QStringLiteral("rapidDwellSequence"), rapidSeq);
    o.insert(QStringLiteral("scanGraceMs"), copy.scanGraceMs);
    o.insert(QStringLiteral("keyGravitySize"), copy.keyGravitySize);
    o.insert(QStringLiteral("keyGravityDuration"), copy.keyGravityDuration);
    o.insert(QStringLiteral("dwellGraceMs"), copy.dwellGraceMs);
    o.insert(QStringLiteral("mouseMoveDwellMs"), copy.mouseMoveDwellMs);
    o.insert(QStringLiteral("magPickDwellMs"), copy.magPickDwellMs);
    QJsonArray customSeq;
    for (int ms : copy.customTiming.sequence) {
        customSeq.append(ms);
    }
    o.insert(QStringLiteral("customDwellSequence"), customSeq);
    QJsonArray customRapidSeq;
    for (int ms : copy.customTiming.rapidSequence) {
        customRapidSeq.append(ms);
    }
    o.insert(QStringLiteral("customRapidDwellSequence"), customRapidSeq);
    o.insert(QStringLiteral("customDwellGraceMs"), copy.customTiming.blinkGraceMs);
    o.insert(QStringLiteral("customMouseMoveDwellMs"), copy.customTiming.mouseMoveDwellMs);
    o.insert(QStringLiteral("customMagPickDwellMs"), copy.customTiming.magPickDwellMs);
    o.insert(QStringLiteral("mouseMoveSelectTimeoutMs"), copy.mouseMoveSelectTimeoutMs);
    o.insert(QStringLiteral("mouseMoveMagPick"), copy.mouseMoveMagPick);
    o.insert(QStringLiteral("mouseMoveMagPickCenterOnDwell"), copy.mouseMoveMagPickCenterOnDwell);
    o.insert(QStringLiteral("mouseMoveMagPickFullScreen"), copy.mouseMoveMagPickFullScreen);
    o.insert(QStringLiteral("mousePickStyle"), copy.mousePickStyle);
    o.insert(QStringLiteral("magZoom"), copy.magZoom);
    o.insert(QStringLiteral("magLensSize"), copy.magLensSize);
    o.insert(QStringLiteral("pickZoom"), copy.pickZoom);
    o.insert(QStringLiteral("pickWindowPx"), copy.pickWindowPx);
    o.insert(QStringLiteral("pickWindowRound"), copy.pickWindowRound);
    o.insert(QStringLiteral("magFollowProfile"), int(copy.magFollowProfile));
    auto writeLookToMap = [](const LookToMapSettings& c) {
        QJsonObject mo;
        mo.insert(QStringLiteral("hubPx"), c.hubPx);
        mo.insert(QStringLiteral("deadzonePx"), c.deadzonePx);
        mo.insert(QStringLiteral("maxPx"), c.maxPx);
        mo.insert(QStringLiteral("outerDeadzonePx"), c.outerDeadzonePx);
        mo.insert(QStringLiteral("outerDeadzoneEnabled"), c.outerDeadzoneEnabled);
        mo.insert(QStringLiteral("hubEnabled"), c.hubEnabled);
        mo.insert(QStringLiteral("maxSpeed"), c.maxSpeed);
        mo.insert(QStringLiteral("accelPerSec"), c.accelPerSec);
        mo.insert(QStringLiteral("centerDwellMs"), c.centerDwellMs);
        mo.insert(QStringLiteral("axisMode"), int(c.axisMode));
        QJsonArray pie;
        for (int i = 0; i < c.pie.count; ++i) {
            pie.append(QLatin1String(ltsMenuActionId(c.pie.buttons[i])));
        }
        mo.insert(QStringLiteral("pieButtons"), pie);
        for (const LookToPartSpec& spec : kLookToParts) {
            const LookToPartChrome& ch = c.chrome(spec.part);
            mo.insert(QLatin1String(spec.borderJson), ch.border);
            mo.insert(QLatin1String(spec.fillJson), ch.fill);
        }
        return mo;
    };
    QJsonObject lookToMaps;
    lookToMaps.insert(QStringLiteral("scroll"), writeLookToMap(copy.lookToScroll));
    lookToMaps.insert(QStringLiteral("mouse"), writeLookToMap(copy.lookToMouse));
    lookToMaps.insert(QStringLiteral("leftStick"), writeLookToMap(copy.lookToLeftStick));
    lookToMaps.insert(QStringLiteral("rightStick"), writeLookToMap(copy.lookToRightStick));
    o.insert(QStringLiteral("lookToMaps"), lookToMaps);
    o.insert(QStringLiteral("comboInnerRadiusPx"), copy.comboInnerRadiusPx);
    o.insert(QStringLiteral("comboSharedRadiusPx"), copy.comboSharedRadiusPx);
    o.insert(QStringLiteral("comboOuterRadiusPx"), copy.comboOuterRadiusPx);
    o.insert(QStringLiteral("comboInnerColor"), copy.comboInnerColor);
    o.insert(QStringLiteral("comboOuterColor"), copy.comboOuterColor);
    o.insert(QStringLiteral("autoCollapseMain"), copy.autoCollapseMain);
    o.insert(QStringLiteral("startDocked"), copy.startDocked);
    o.insert(QStringLiteral("showSplash"), copy.showSplash);
    o.insert(QStringLiteral("composePredictions"), copy.composePredictions);
    o.insert(QStringLiteral("harperEnabled"), copy.harperEnabled);
    o.insert(QStringLiteral("harperDialect"), copy.harperDialect);
    o.insert(QStringLiteral("harperSpelling"), copy.harperSpelling);
    o.insert(QStringLiteral("harperGrammar"), copy.harperGrammar);
    o.insert(QStringLiteral("harperCapitalization"), copy.harperCapitalization);
    o.insert(QStringLiteral("harperPunctuation"), copy.harperPunctuation);
    o.insert(QStringLiteral("harperStyle"), copy.harperStyle);
    {
        QJsonArray words;
        for (const QString& word : copy.harperDictionary) {
            words.append(word);
        }
        o.insert(QStringLiteral("harperDictionary"), words);
        QJsonArray rules;
        for (const HarperReplacement& rule : copy.harperReplacements) {
            QJsonObject one;
            one.insert(QStringLiteral("from"), rule.from);
            one.insert(QStringLiteral("to"), rule.to);
            rules.append(one);
        }
        o.insert(QStringLiteral("harperReplacements"), rules);
    }
    o.insert(QStringLiteral("layoutAutoClose"), copy.layoutAutoClose);
    o.insert(QStringLiteral("layoutAutoCloseIdleMs"), copy.layoutAutoCloseIdleMs);
    o.insert(QStringLiteral("layoutAutoCloseFadeMs"), copy.layoutAutoCloseFadeMs);
    o.insert(QStringLiteral("trackerPref"), copy.trackerPref);
    o.insert(QStringLiteral("screenCapture"), int(copy.screenCapture));
    o.insert(QStringLiteral("headPoseEnabled"), copy.headPoseEnabled);
    o.insert(QStringLiteral("headPoseOriginSet"), copy.headPoseOriginSet);
    if (copy.headPoseOriginSet) {
        QJsonObject ho;
        ho.insert(QStringLiteral("yaw"), copy.headPoseOrigin.yaw);
        ho.insert(QStringLiteral("pitch"), copy.headPoseOrigin.pitch);
        ho.insert(QStringLiteral("roll"), copy.headPoseOrigin.roll);
        ho.insert(QStringLiteral("x"), copy.headPoseOrigin.x);
        ho.insert(QStringLiteral("y"), copy.headPoseOrigin.y);
        ho.insert(QStringLiteral("z"), copy.headPoseOrigin.z);
        o.insert(QStringLiteral("headPoseOrigin"), ho);
    }
    {
        QJsonArray maps;
        for (const HeadPoseMap& m : copy.headPoseMaps) {
            QJsonObject mo;
            mo.insert(QStringLiteral("id"), m.id);
            mo.insert(QStringLiteral("enabled"), m.enabled);
            mo.insert(QStringLiteral("source"), QLatin1String(headPoseAxisId(m.source)));
            mo.insert(QStringLiteral("dest"), QLatin1String(headPoseDestId(m.dest)));
            mo.insert(QStringLiteral("command"), m.command);
            mo.insert(QStringLiteral("commandAt"), m.commandAt);
            mo.insert(QStringLiteral("hysteresis"), m.hysteresis);
            QJsonArray pts;
            for (const HeadPoseCurvePoint& p : m.points) {
                QJsonArray pair;
                pair.append(p.in);
                pair.append(p.out);
                pts.append(pair);
            }
            mo.insert(QStringLiteral("points"), pts);
            maps.append(mo);
        }
        o.insert(QStringLiteral("headPoseMaps"), maps);
    }
    o.insert(QStringLiteral("speechModel"), copy.speechModel);
    o.insert(QStringLiteral("elevenVoiceId"), copy.elevenVoiceId);
    o.insert(QStringLiteral("sapiVoiceToken"), copy.sapiVoiceToken);
    o.insert(QStringLiteral("speechSpeed"), copy.speechSpeed);
    o.insert(QStringLiteral("speechPitch"), copy.speechPitch);
    o.insert(QStringLiteral("speechVolume"), copy.speechVolume);
    if (!copy.boardFileTheme.isEmpty()) {
        o.insert(QStringLiteral("boardFileTheme"), copy.boardFileTheme);
    }
    if (copy.boardFileAccentSet) {
        o.insert(QStringLiteral("boardFileAccent"), copy.boardFileAccent);
        o.insert(QStringLiteral("boardFileAccentSet"), true);
    }
    if (copy.boardFileFontSize > 0) {
        o.insert(QStringLiteral("boardFileFontSize"), copy.boardFileFontSize);
    }
    o.insert(QStringLiteral("speechOutputId"), copy.speechOutputId);
    o.insert(QStringLiteral("speechOutputName"), copy.speechOutputName);
    o.insert(QStringLiteral("speechLangFilter"), copy.speechLangFilter);
    auto writeStringList = [](const QStringList& v) {
        QJsonArray a;
        for (const QString& s : v) {
            a.append(s);
        }
        return a;
    };
    o.insert(QStringLiteral("elevenFavoriteVoiceIds"), writeStringList(copy.elevenFavoriteVoiceIds));
    {
        QJsonArray tags;
        for (const SavedSpeechTag& t : copy.savedSpeechTags) {
            QJsonObject to;
            to.insert(QStringLiteral("name"), t.name);
            to.insert(QStringLiteral("color"), t.color);
            to.insert(QStringLiteral("icon"), t.icon);
            if (t.favorite) {
                to.insert(QStringLiteral("favorite"), true);
            }
            tags.append(to);
        }
        o.insert(QStringLiteral("savedSpeechTags"), tags);
    }
    {
        QJsonArray voices;
        for (const SavedSpeechVoice& v : copy.savedSpeechVoices) {
            QJsonObject vo;
            vo.insert(QStringLiteral("id"), v.id);
            vo.insert(QStringLiteral("name"), v.name);
            vo.insert(QStringLiteral("model"), v.model);
            vo.insert(QStringLiteral("voiceId"), v.voiceId);
            vo.insert(QStringLiteral("speed"), v.speed);
            vo.insert(QStringLiteral("volume"), v.volume);
            vo.insert(QStringLiteral("color"), v.color);
            vo.insert(QStringLiteral("icon"), v.icon);
            voices.append(vo);
        }
        o.insert(QStringLiteral("savedSpeechVoices"), voices);
    }
    o.insert(QStringLiteral("speechStyle"), copy.speechStyle);
    if (copy.voiceStylesSet) {
        VoiceStyles::Catalog cat;
        cat.styles = copy.voiceStyleNames;
        cat.favorites = copy.voiceStyleFavorites;
        o.insert(QStringLiteral("voiceStyles"), VoiceStyles::serialize(cat));
    }
    if (copy.railFavoritesSet) {
        QJsonArray favs;
        for (const RailFavorite& fav : copy.railFavorites) {
            QJsonObject item;
            item.insert(QStringLiteral("kind"), fav.kind);
            item.insert(QStringLiteral("ref"), fav.ref);
            favs.append(item);
        }
        o.insert(QStringLiteral("railFavorites"), favs);
    }
    o.insert(QStringLiteral("themeAppearance"), themeAppearanceToString(copy.themeAppearance));
    o.insert(QStringLiteral("themeSaturation"), copy.themeSaturation);
    o.insert(QStringLiteral("customSourceColor"), copy.customSourceColor);
    o.insert(QStringLiteral("customPrimaryColor"), copy.customPrimaryColor);
    o.insert(QStringLiteral("customSecondaryColor"), copy.customSecondaryColor);
    o.insert(QStringLiteral("customTextColor"), copy.customTextColor);
    o.insert(QStringLiteral("customDangerColor"), copy.customDangerColor);
    o.insert(QStringLiteral("themeBrightness"), copy.themeBrightness);
    o.insert(QStringLiteral("themeTintFamily"), themeTintFamilyToString(copy.themeTintFamily));
    for (const StyleToggle& t : kStyleToggles) {
        o.insert(QLatin1String(t.jsonKey), copy.styleFlag(t));
    }
    o.insert(QStringLiteral("progressColor"), copy.progressColor);
    o.insert(QStringLiteral("progressFillColor"), copy.progressFillColor);
    o.insert(QStringLiteral("hoverColor"), copy.hoverColor);
    o.insert(QStringLiteral("hoverBorderWeight"), copy.hoverBorderWeight);
    o.insert(QStringLiteral("hoverCustom"), copy.hoverCustom);
    o.insert(QStringLiteral("flashCustom"), copy.flashCustom);
    o.insert(QStringLiteral("flashForegroundOpacity"), copy.flashForegroundOpacity);
    o.insert(QStringLiteral("flashColor"), copy.flashColor);
    o.insert(QStringLiteral("flashMs"), copy.flashMs);
    return o;
}

bool AppSettings::saveToFile(const QString& path, QString* error) const
{
    const QJsonObject o = toJsonObject();
    QFile f(path);
    if (!f.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        if (error) {
            *error = QStringLiteral("Cannot write settings: %1").arg(f.errorString());
        }
        return false;
    }
    f.write(QJsonDocument(o).toJson(QJsonDocument::Indented));
    GAZER_INFO << "Saved settings to" << path;
    return true;
}

namespace {

void copySettingKey(const QJsonObject& from, QJsonObject& to, const QString& key)
{
    const int dot = key.indexOf(QLatin1Char('.'));
    if (dot < 0) {
        if (from.contains(key)) {
            to.insert(key, from.value(key));
        } else {
            to.remove(key);
        }
        return;
    }
    const QString parentKey = key.left(dot);
    const QString child = key.mid(dot + 1);
    const QJsonObject parentFrom = from.value(parentKey).toObject();
    QJsonObject parentTo = to.value(parentKey).toObject();
    if (parentFrom.contains(child)) {
        parentTo.insert(child, parentFrom.value(child));
    } else {
        parentTo.remove(child);
    }
    if (parentTo.isEmpty() && !from.contains(parentKey)) {
        to.remove(parentKey);
    } else {
        to.insert(parentKey, parentTo);
    }
}

} // namespace

bool AppSettings::resetKeysToDefaults(const QStringList& keys)
{
    if (keys.isEmpty()) {
        return false;
    }
    const QJsonObject factory = AppSettings::defaults().toJsonObject();
    QJsonObject mine = toJsonObject();
    bool copied = false;
    for (const QString& key : keys) {
        if (key.isEmpty() || key.count(QLatin1Char('.')) > 1) {
            continue;
        }
        copySettingKey(factory, mine, key);
        copied = true;
    }
    if (!copied) {
        return false;
    }
    AppSettings next = AppSettings::defaults();
    if (!next.applyJsonObject(mine)) {
        return false;
    }
    *this = next;
    return true;
}

QString AppSettings::backupFilePath(const QString& path)
{
    return path + QStringLiteral(".bak");
}

bool AppSettings::backupExistingFile(const QString& path, QString* error)
{
    if (!QFile::exists(path)) {
        if (error) {
            *error = QStringLiteral("Settings file not found");
        }
        return false;
    }
    QByteArray bytes;
    if (!readAllBytes(path, &bytes, error)) {
        return false;
    }
    return writeAllBytes(backupFilePath(path), bytes, error);
}

bool AppSettings::restoreFromBackup(const QString& path, QString* error)
{
    const QString bak = backupFilePath(path);
    QByteArray bytes;
    if (!readAllBytes(bak, &bytes, error)) {
        return false;
    }
    if (!parseSettingsObject(bytes, nullptr, error)) {
        return false;
    }
    return writeAllBytes(path, bytes, error);
}

AppSettings::SettingsLoadReport AppSettings::loadManaged(const QString& path)
{
    SettingsLoadReport report;
    if (!QFile::exists(path)) {
        const QString legacy = legacyNestedSettingsPath(path);
        QByteArray legacyBytes;
        if (QFile::exists(legacy) && readAllBytes(legacy, &legacyBytes, nullptr)
            && writeAllBytes(path, legacyBytes, nullptr)) {
            report.message = QStringLiteral("Copied legacy settings from %1").arg(legacy);
        } else {
            report.status = SettingsLoadReport::Status::Missing;
            return report;
        }
    }

    {
        QByteArray bytes;
        QString readErr;
        if (!readAllBytes(path, &bytes, &readErr)) {
            report.status = SettingsLoadReport::Status::Missing;
            report.message = readErr;
            return report;
        }

        QJsonObject object;
        QString parseErr;
        if (!parseSettingsObject(bytes, &object, &parseErr)) {
            const QString badPath = badSettingsPath(path);
            QString badErr;
            if (!writeAllBytes(badPath, bytes, &badErr)) {
                *this = AppSettings::defaults();
                report.status = SettingsLoadReport::Status::FactoryFallback;
                report.message = QStringLiteral(
                                     "Settings file is unreadable and could not be backed up (%1). "
                                     "Using factory defaults in memory; left %2 in place.")
                                     .arg(badErr, path);
                return report;
            }
            if (restoreFromBackup(path, nullptr)) {
                const QString recovered = QStringLiteral(
                    "Restored settings from %1. Unreadable copy kept at %2.")
                                              .arg(backupFilePath(path), badPath);
                report = loadManaged(path);
                // loadManaged on the restored file must not loop back into this
                // branch. A second call sees a valid object. Re-label the outcome.
                if (report.status == SettingsLoadReport::Status::Loaded
                    || report.status == SettingsLoadReport::Status::Migrated
                    || report.status == SettingsLoadReport::Status::KeptNewer) {
                    report.status = SettingsLoadReport::Status::RecoveredFromBackup;
                    report.backupPath = backupFilePath(path);
                    report.message = recovered;
                }
                return report;
            }
            *this = AppSettings::defaults();
            QString saveErr;
            if (!saveToFile(path, &saveErr)) {
                report.status = SettingsLoadReport::Status::FactoryFallback;
                report.backupPath = badPath;
                report.message = QStringLiteral(
                                     "Settings file was unreadable. Copy kept at %1. "
                                     "Factory defaults could not be written (%2).")
                                     .arg(badPath, saveErr);
                return report;
            }
            report.status = SettingsLoadReport::Status::FactoryFallback;
            report.backupPath = badPath;
            report.schemaVersion = kSettingsSchemaVersion;
            report.message = QStringLiteral(
                                 "Settings file was unreadable. Copy kept at %1. "
                                 "Using factory defaults.")
                                 .arg(badPath);
            return report;
        }

        int schema = 0;
        if (object.contains(QStringLiteral("schemaVersion"))) {
            schema = object.value(QStringLiteral("schemaVersion")).toInt(0);
        }
        report.schemaVersion = schema;

        if (schema > kSettingsSchemaVersion) {
            QString loadErr;
            if (!loadFromFile(path, &loadErr)) {
                *this = AppSettings::defaults();
                report.status = SettingsLoadReport::Status::FactoryFallback;
                report.message = loadErr;
                return report;
            }
            report.status = SettingsLoadReport::Status::KeptNewer;
            report.message = QStringLiteral(
                                 "Settings schema %1 is newer than this build (%2). "
                                 "Loaded what this build understands and left the file unchanged.")
                                 .arg(schema)
                                 .arg(kSettingsSchemaVersion);
            return report;
        }

        if (schema < kSettingsSchemaVersion) {
            QString backupErr;
            if (!writeAllBytes(backupFilePath(path), bytes, &backupErr)) {
                QString loadErr;
                if (!loadFromFile(path, &loadErr)) {
                    *this = AppSettings::defaults();
                    report.status = SettingsLoadReport::Status::FactoryFallback;
                    report.message = loadErr;
                    return report;
                }
                report.status = SettingsLoadReport::Status::Loaded;
                report.message = QStringLiteral(
                                     "Settings were read but not upgraded on disk because a backup "
                                     "could not be written (%1).")
                                     .arg(backupErr);
                return report;
            }
            const QString versioned = versionedBackupPath(path, schema);
            if (!QFile::exists(versioned)) {
                QString ignored;
                (void)writeAllBytes(versioned, bytes, &ignored);
            }
            QString loadErr;
            if (!loadFromFile(path, &loadErr)) {
                *this = AppSettings::defaults();
                report.status = SettingsLoadReport::Status::FactoryFallback;
                report.backupPath = backupFilePath(path);
                report.message = loadErr;
                return report;
            }
            QString saveErr;
            if (!saveToFile(path, &saveErr)) {
                report.status = SettingsLoadReport::Status::Migrated;
                report.backupPath = backupFilePath(path);
                report.message = QStringLiteral(
                                     "Settings were upgraded in memory from schema %1 but could not "
                                     "be saved (%2). Backup: %3")
                                     .arg(schema)
                                     .arg(saveErr, backupFilePath(path));
                return report;
            }
            report.status = SettingsLoadReport::Status::Migrated;
            report.backupPath = backupFilePath(path);
            const QString migrated = QStringLiteral(
                                         "Upgraded settings from schema %1 to %2. Backup: %3")
                                         .arg(schema)
                                         .arg(kSettingsSchemaVersion)
                                         .arg(backupFilePath(path));
            report.message = report.message.isEmpty() ? migrated
                                                      : report.message + QStringLiteral(" ") + migrated;
            return report;
        }

        QString loadErr;
        if (!loadFromFile(path, &loadErr)) {
            *this = AppSettings::defaults();
            report.status = SettingsLoadReport::Status::FactoryFallback;
            report.message = loadErr;
            return report;
        }
        if (!report.message.isEmpty()) {
            // Legacy nested file was copied onto a current-schema file.
            QString backupErr;
            (void)writeAllBytes(backupFilePath(path), bytes, &backupErr);
            report.status = SettingsLoadReport::Status::Migrated;
            report.backupPath = backupFilePath(path);
            return report;
        }
        report.status = SettingsLoadReport::Status::Loaded;
        report.message = QStringLiteral("Loaded settings");
        return report;
    }
}

} // namespace gazer
