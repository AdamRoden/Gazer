#pragma once

#include "assist/GazerCoreText.h"
#include "assist/HarperRules.h"

namespace gazer::harper_core {

[[nodiscard]] inline rust::String rustString(const QString& text)
{
    const QByteArray utf8 = text.toUtf8();
    return rust::String(utf8.constData(), static_cast<std::size_t>(utf8.size()));
}

[[nodiscard]] inline rust::Vec<rust::String> rustStrings(const QStringList& words)
{
    rust::Vec<rust::String> out;
    out.reserve(static_cast<std::size_t>(words.size()));
    for (const QString& word : words) {
        out.push_back(rustString(word));
    }
    return out;
}

[[nodiscard]] inline QStringList qStrings(const rust::Vec<rust::String>& rows)
{
    QStringList out;
    out.reserve(static_cast<qsizetype>(rows.size()));
    for (const rust::String& row : rows) {
        out.push_back(core_text::qFromRust(row));
    }
    return out;
}

[[nodiscard]] inline rust::Vec<core_ffi::HarperReplacement> rustReplacements(
    const QVector<HarperReplacement>& rules)
{
    rust::Vec<core_ffi::HarperReplacement> out;
    out.reserve(static_cast<std::size_t>(rules.size()));
    for (const HarperReplacement& rule : rules) {
        core_ffi::HarperReplacement row;
        row.from = rustString(rule.from);
        row.to = rustString(rule.to);
        out.push_back(std::move(row));
    }
    return out;
}

[[nodiscard]] inline QVector<HarperReplacement> qReplacements(
    const rust::Vec<core_ffi::HarperReplacement>& rules)
{
    QVector<HarperReplacement> out;
    out.reserve(static_cast<qsizetype>(rules.size()));
    for (const core_ffi::HarperReplacement& rule : rules) {
        out.push_back(HarperReplacement{core_text::qFromRust(rule.from), core_text::qFromRust(rule.to)});
    }
    return out;
}

} // namespace gazer::harper_core
