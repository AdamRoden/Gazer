#pragma once

#include "assist/HarperLint.h"
#include "gazer_core_ffi_cxx/lib.h"

#include <QString>

namespace gazer {

/// Copy one FFI lint. Empty replacements stay empty. Insertion spans stay zero-width.
[[nodiscard]] HarperLint harperLintFromEngine(const QString& phrase,
                                              const gazer::core_ffi::HarperEngineLint& lint);

} // namespace gazer
