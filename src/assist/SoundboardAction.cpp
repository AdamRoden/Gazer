#include "assist/SoundboardAction.h"

#include "assist/GazerCoreText.h"

#include <QJsonDocument>
#include <QJsonObject>

namespace gazer {
namespace {

QJsonObject rustButton(const SoundboardButton& button, bool includeAction)
{
    QJsonObject o;
    o.insert(QStringLiteral("label"), button.label);
    o.insert(QStringLiteral("sourceText"), button.sourceText);
    o.insert(QStringLiteral("utteranceText"), button.utteranceText);
    o.insert(QStringLiteral("clipId"), button.clipId);
    if (includeAction && !button.actionType.isEmpty()) {
        o.insert(QStringLiteral("action"), buttonActionJson(button));
    }
    return o;
}

QString rustCall(const QJsonObject& button, bool plan)
{
    const QByteArray raw = QJsonDocument(button).toJson(QJsonDocument::Compact);
    const rust::String out = plan ? core_ffi::plan_button_json(core_text::viewUtf8(raw))
                                  : core_ffi::normalize_button_json(core_text::viewUtf8(raw));
    return core_text::qFromRust(out);
}

void clearAction(SoundboardButton& button)
{
    button.actionType.clear();
    button.actionVoiceId.clear();
    button.actionStyle.clear();
    button.actionTag.clear();
    button.actionCommand.clear();
}

void applyAction(SoundboardButton& button, const QJsonObject& action)
{
    button.actionType = action.value(QStringLiteral("type")).toString();
    button.actionVoiceId.clear();
    button.actionStyle.clear();
    button.actionTag.clear();
    button.actionCommand.clear();
    if (button.actionType == QLatin1String("assign")) {
        button.actionVoiceId = action.value(QStringLiteral("voiceId")).toString();
        button.actionStyle = action.value(QStringLiteral("style")).toString();
        button.actionTag = action.value(QStringLiteral("tag")).toString();
    } else if (button.actionType == QLatin1String("command")) {
        button.actionCommand = action.value(QStringLiteral("command")).toString();
    }
}

} // namespace

void readButtonAction(SoundboardButton& button, const QJsonObject& raw)
{
    clearAction(button);
    if (!raw.contains(QLatin1String("action"))) {
        return;
    }
    const QJsonValue value = raw.value(QStringLiteral("action"));
    if (value.isString()) {
        button.actionType = value.toString().trimmed();
        return;
    }
    if (value.isObject()) {
        applyAction(button, value.toObject());
    }
}

void normalizeButton(SoundboardButton& button)
{
    const QString text = rustCall(rustButton(button, !button.actionType.isEmpty()), false);
    const QJsonDocument doc = QJsonDocument::fromJson(text.toUtf8());
    if (!doc.isObject()) {
        if (button.actionType.isEmpty()) {
            button.actionType = QStringLiteral("speak");
        }
        return;
    }
    const QJsonObject obj = doc.object();
    const QJsonValue action = obj.value(QStringLiteral("action"));
    if (!action.isObject()) {
        if (button.actionType.isEmpty()) {
            button.actionType = QStringLiteral("speak");
        }
        return;
    }
    applyAction(button, action.toObject());
}

ButtonPress planButton(const SoundboardButton& button)
{
    ButtonPress press;
    const QString planned = rustCall(rustButton(button, !button.actionType.isEmpty()), true);
    const QJsonDocument doc = QJsonDocument::fromJson(planned.toUtf8());
    if (!doc.isObject()) {
        press.error = QStringLiteral("Invalid button");
        return press;
    }
    const QJsonObject obj = doc.object();
    press.ok = obj.value(QStringLiteral("ok")).toBool(false);
    press.error = obj.value(QStringLiteral("error")).toString();
    press.type = obj.value(QStringLiteral("type")).toString();
    press.text = obj.value(QStringLiteral("text")).toString();
    press.insertText = obj.value(QStringLiteral("insertText")).toString();
    press.voiceId = obj.value(QStringLiteral("voiceId")).toString();
    press.style = obj.value(QStringLiteral("style")).toString();
    press.tag = obj.value(QStringLiteral("tag")).toString();
    press.command = obj.value(QStringLiteral("command")).toString();
    press.insert = obj.value(QStringLiteral("insert")).toBool(false);
    return press;
}

QJsonObject buttonActionJson(const SoundboardButton& button)
{
    QJsonObject action;
    if (button.actionType.isEmpty()) {
        return action;
    }
    action.insert(QStringLiteral("type"), button.actionType);
    if (button.actionType == QLatin1String("assign")) {
        if (!button.actionVoiceId.isEmpty()) {
            action.insert(QStringLiteral("voiceId"), button.actionVoiceId);
        }
        if (!button.actionStyle.isEmpty()) {
            action.insert(QStringLiteral("style"), button.actionStyle);
        }
        if (!button.actionTag.isEmpty()) {
            action.insert(QStringLiteral("tag"), button.actionTag);
        }
    } else if (button.actionType == QLatin1String("command") && !button.actionCommand.isEmpty()) {
        action.insert(QStringLiteral("command"), button.actionCommand);
    }
    return action;
}

} // namespace gazer
