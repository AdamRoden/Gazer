#include "app/ComposeAutoType.h"

#include "assist/GazerCoreText.h"

#include <cstdint>

namespace gazer {
namespace {

class KnownWordCallback final : public core_ffi::IsKnownWord {
public:
    KnownWordCallback(compose_core::KnownWordFn fn, void* ctx)
        : m_fn(fn)
        , m_ctx(ctx)
    {
    }

    bool is_known_word(rust::Str word) const override
    {
        const char* bytes = word.empty() ? nullptr : word.data();
        return m_fn(m_ctx, bytes, static_cast<qsizetype>(word.size()));
    }

private:
    compose_core::KnownWordFn m_fn = nullptr;
    void* m_ctx = nullptr;
};

AutoTypeEdit fromPhrase(const core_ffi::PhraseEdit& edit)
{
    AutoTypeEdit out;
    out.apply = edit.apply;
    out.start = static_cast<int>(edit.start);
    out.end = static_cast<int>(edit.end);
    out.text = core_text::qFromRust(edit.text);
    out.caret = static_cast<int>(edit.caret);
    out.punctUndo = edit.punct_undo;
    return out;
}

} // namespace

AutoTypeEdit compose_core::planPhraseInsertCore(const QString& text, int caret, QChar ch, KnownWordFn fn, void* ctx)
{
    const QByteArray utf8 = text.toUtf8();
    const KnownWordCallback known(fn, ctx);
    const core_ffi::PhraseEdit edit = core_ffi::plan_phrase_insert(
        core_text::viewUtf8(utf8), caret, static_cast<std::uint32_t>(ch.unicode()), known);
    return fromPhrase(edit);
}

AutoTypeEdit compose_core::planPhraseBackspaceCore(const QString& text, int caret, bool punctUndo, KnownWordFn fn,
                                                   void* ctx)
{
    const QByteArray utf8 = text.toUtf8();
    const KnownWordCallback known(fn, ctx);
    const core_ffi::PhraseEdit edit = core_ffi::plan_phrase_backspace(
        core_text::viewUtf8(utf8), caret, punctUndo, known);
    return fromPhrase(edit);
}

} // namespace gazer
