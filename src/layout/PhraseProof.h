#pragma once

namespace gazer {

/// Underline on a phrase. Character indexes, same as a Harper span.
struct PhraseProofSpan {
    int start = 0;
    int end = 0;

    [[nodiscard]] bool operator==(const PhraseProofSpan& o) const
    {
        return start == o.start && end == o.end;
    }
};

} // namespace gazer
