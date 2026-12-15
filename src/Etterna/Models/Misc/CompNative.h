#pragma once
// comp: what CompNative.cpp shares with the other comp modules.

#include <string>

class Steps;

namespace CompNative {

// the OD dan-calc judges at (the spec's OD 8)
constexpr double DAN_OD = 8.0;

// loads comp_native.dll on first use; false without it (or another ABI)
auto
DanCalcLoaded() -> bool;

// an export of comp_native.dll, or nullptr
auto
DanProc(const char* name) -> void*;

// the chart as minimal .osu text for dan-calc; frees the note data again
// unless the chart is the one in use
auto
ChartAsOsu(Steps& steps) -> std::string;

} // namespace CompNative
