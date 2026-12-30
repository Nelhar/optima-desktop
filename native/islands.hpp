#pragma once
#include <functional>

namespace optima {
// Values belong to stable document identities, never to slots, HWNDs or a session.
enum class GlyphMode : int { automatic=0, original=1, mono=2 };
struct Settings03 {
    int system{2}, islands{3};
    bool separate{true}, captions{false};
    bool bookFirst{false};
    GlyphMode receiptMode{}, bookMode{};
    bool operator==(const Settings03&) const = default;
};
struct DeskPort {
    std::function<bool(const Settings03&)> commit=[](const Settings03&){return true;};
    std::function<bool()> ctrlDown=[]{return false;};
    // Optional replacement for the visible menu: stable ID 201/202, checked mode; -1 cancels.
    std::function<int(int,GlyphMode)> menu;
};
} // namespace optima
