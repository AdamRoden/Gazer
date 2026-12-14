#pragma once

#include "assist/SoundboardStore.h"

#include <QJsonObject>

namespace gazer {

/// What a press should do. The host speaks, plays the clip, assigns, or runs the command.
struct ButtonPress {
    bool ok = false;
    QString error;
    QString type;
    QString text;
    QString insertText;
    QString voiceId;
    QString style;
    QString tag;
    QString command;
    bool insert = false;
};

/// Copy an explicit `action` only. A missing key leaves the type empty so a later
/// normalize can infer it after the clip exists.
void readButtonAction(SoundboardButton& button, const QJsonObject& raw);

/// Fill `action` from the button. An empty type is inferred. A set type stays.
void normalizeButton(SoundboardButton& button);

/// Press plan. An empty type is inferred here and is not written back.
[[nodiscard]] ButtonPress planButton(const SoundboardButton& button);

/// Persisted `action` object. Empty when the type has not been set.
[[nodiscard]] QJsonObject buttonActionJson(const SoundboardButton& button);

} // namespace gazer
