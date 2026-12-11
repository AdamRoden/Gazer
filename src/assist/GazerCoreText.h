#pragma once

#include "gazer_core_ffi_cxx/lib.h"

#include <QByteArray>
#include <QString>

#include <cstddef>

namespace gazer::core_text {

[[nodiscard]] inline rust::Str viewUtf8(const QByteArray& utf8)
{
    return rust::Str(utf8.constData(), static_cast<std::size_t>(utf8.size()));
}

[[nodiscard]] inline QString qFromRust(const char* data, std::size_t size)
{
    if (data == nullptr || size == 0) {
        return {};
    }
    return QString::fromUtf8(data, static_cast<qsizetype>(size));
}

[[nodiscard]] inline QString qFromRust(const rust::String& text)
{
    return qFromRust(text.data(), text.size());
}

} // namespace gazer::core_text
