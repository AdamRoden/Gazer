#pragma once

#include "rust/cxx.h"

namespace gazer::core_ffi {

/// Proper-name check passed into `plan_phrase_insert` / `plan_phrase_backspace`.
/// The desktop templates subclass this around whatever callable the caller has.
/// The object lives on the caller's stack for the duration of the call.
class IsKnownWord {
public:
    virtual ~IsKnownWord() = default;

    virtual bool is_known_word(::rust::Str word) const = 0;

    IsKnownWord(const IsKnownWord&) = delete;
    IsKnownWord& operator=(const IsKnownWord&) = delete;

protected:
    IsKnownWord() = default;
};

} // namespace gazer::core_ffi
