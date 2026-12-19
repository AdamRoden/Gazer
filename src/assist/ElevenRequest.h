#pragma once

#include <QByteArray>
#include <QString>
#include <QStringList>
#include <QStringView>

namespace gazer {
namespace ElevenRequest {

inline constexpr double kDesiredSpeedMin = 0.25;
inline constexpr double kDesiredSpeedMax = 4.0;
inline constexpr int kSpeakTimeoutMs = 25000;
inline constexpr int kVoicesTimeoutMs = 15000;

inline constexpr QStringView kModelSapi = u"sapi";
inline constexpr QStringView kModelV4 = u"eleven_v4";
inline constexpr QStringView kModelTurbo = u"eleven_v4_turbo";
inline constexpr QStringView kVoicesUrl = u"https://api.elevenlabs.io/v2/voices";

struct Prepared {
    QString modelId; // sapi, eleven_v4, or eleven_v4_turbo
    QString text;    // audio tags kept for Eleven v4 and v4 Turbo
    double localSpeed = 1.0;
    /// Clamped 0.5–2. Pitch 0 and non-finite values become 1. Ignored for SAPI.
    double localPitch = 1.0;
    bool pitchApplies = false;
};

/// Canonical model id. `eleven_v4` and `eleven_v4_turbo` stay themselves.
/// Older Eleven ids (v3, Flash, Multilingual v2, Turbo v2 and v2.5) → v4 Turbo.
/// Unknown (including browser_tts / piper_tts) → sapi.
[[nodiscard]] QString normalizeModelId(QStringView id);
[[nodiscard]] bool isElevenModel(QStringView id);

/// True if text contains Eleven-style [tag] directives.
[[nodiscard]] bool phraseHasInlineTags(QStringView text);
/// Replace [bracket] segments with a space, collapse whitespace, trim.
[[nodiscard]] QString stripInlineTags(QStringView text);
[[nodiscard]] bool hasNonTagSpeechContent(QStringView text);

/// Standing voice tag: trim, drop one wrapping [pair], drop leftover brackets.
/// Empty means no standing tag. "none" is kept here; style names reject it.
[[nodiscard]] QString normalizeStandingTag(QStringView raw);
/// Put `[tag]` at the start of text sent to ElevenLabs. Leave the phrase
/// alone when it already starts with that tag (ignoring leading space).
[[nodiscard]] QString applyStandingTag(QStringView phrase, QStringView tag);

/// One request per breath when a standing style or an inline `[tag]` is present.
/// Untagged text stays one string. The standing style and any tags at the start
/// of the line are repeated on every breath. A tag written later stays on that
/// breath. Decimals, clock times, domains, and commas inside brackets stay whole.
[[nodiscard]] QStringList taggedSends(QStringView phrase, QStringView tag);

/// ElevenLabs key handoff. The approval page copies an `sk_` key. The code is
/// not exchanged. `challenge` and `state` are base64url.
[[nodiscard]] QString keyHandoffUrl(QStringView challenge, QStringView state);
[[nodiscard]] QString keyQuickstartUrl();

/// Build speak pieces. Eleven v4 and v4 Turbo keep audio tags and a local pitch.
/// SAPI strips tags and ignores pitch. Desired speed is clamped to 0.25–4
/// (0 becomes 0.25). Pitch 0 means unset and becomes 1, then clamps to 0.5–2.
[[nodiscard]] Prepared prepareSpeakRequest(QStringView phrase, QStringView selectedModel,
                                           double speed, double pitch = 1.0);

/// Text-to-dialogue WebSocket. Eleven v4 and v4 Turbo both stream on this route.
/// `modelId` is placed in the query as given. The caller passes a canonical id.
[[nodiscard]] QString dialogueStreamUrl(QStringView modelId);
[[nodiscard]] QByteArray registerVoicesMessage(QStringView voiceId);
[[nodiscard]] QByteArray speakInputsMessage(QStringView text, QStringView voiceId);
[[nodiscard]] QByteArray closeSocketMessage();
[[nodiscard]] QByteArray keepAliveMessage();

} // namespace ElevenRequest
} // namespace gazer
