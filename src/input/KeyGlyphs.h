#pragma once

#include "layout/PageTypes.h"

#include <QString>
#include <QVector>

namespace gazer {
namespace KeyGlyphs {

/// US QWERTY overlay: what a send character types with Shift held.
[[nodiscard]] QString shiftedGlyph(const QString& sendKey);

/// Physical key name for KeyboardInjector. extraShift is true for a shifted
/// punctuation glyph when OS Shift is not already down. Letters are VKs.
struct Stroke {
    QString key;
    bool extraShift = false;
};

[[nodiscard]] Stroke strokeForSend(const QString& sendKey, bool osShiftHeld);

/// Rewrite a character-key label when Shift is held. Function keys are unchanged.
[[nodiscard]] QString displayLabel(const QString& label, const QString& sendKey, bool shiftHeld);

/// `shiftSend` while Shift is held; otherwise `sendKey`. Does not apply US QWERTY.
[[nodiscard]] QString overrideSendKey(const QString& sendKey, const QString& shiftSendKey,
                                      bool shiftHeld);

/// Character a captured Send should insert: `shiftSend` if set, else the US
/// QWERTY glyph of `sendKey` while Shift is held.
[[nodiscard]] QString typedGlyph(const QString& sendKey, const QString& shiftSendKey,
                                 bool shiftHeld);

/// Face text for a send key. Empty label and no icon uses `sendKey`. While Shift
/// is held, `shiftSend` is the face when set. An icon with no label stays blank.
[[nodiscard]] QString displayLabel(const QString& label, const QString& icon,
                                   const QString& sendKey, const QString& shiftSendKey,
                                   bool shiftHeld);
/// First tap Send on the cell (skips edges and modifiers).
[[nodiscard]] QString displayLabel(const QString& label, const QString& icon,
                                   const QVector<PageAction>& actions, bool shiftHeld);

} // namespace KeyGlyphs
} // namespace gazer
