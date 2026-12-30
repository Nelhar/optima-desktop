#pragma once
#include <array>
#include <memory>
#include <optional>
#include <string>
#include <utility>

namespace optima {

// One UI thread; the identity of the immutable request, not the title, identifies the job.
class Snapshot {
    friend class Review;
    std::shared_ptr<const std::wstring> text_;
    explicit Snapshot(std::shared_ptr<const std::wstring> text) : text_(std::move(text)) {}
};

class Review {
    unsigned long long revision_ = 1;
    bool asking_ = false;
    std::shared_ptr<const std::wstring> pending_;
public:
    Review() = default;
    Review(const Review&) = delete;
    Review& operator=(const Review&) = delete;
    Review(Review&&) = default;
    Review& operator=(Review&&) = default;
    unsigned long long version() const { return revision_; }
    void revoke() { asking_ = false; pending_.reset(); }
    void edit() { revoke(); ++revision_; }
    bool request() {
        if (asking_ || pending_) return false;
        asking_ = true;
        return true;
    }
    std::optional<Snapshot> allow(std::wstring text) {
        if (!asking_) return std::nullopt;
        asking_ = false;
        pending_ = std::make_shared<const std::wstring>(std::move(text));
        return Snapshot(pending_);
    }
    std::optional<std::wstring> finish(const Snapshot& job) {
        if (!pending_ || job.text_ != pending_) return std::nullopt;
        pending_.reset(); // consume before publishing, even if delivery is repeated
        const auto& text = *job.text_;
        std::size_t start = 0, line = 1;
        for (;;) {
            auto end = text.find(L'\n', start);
            auto nonblank = text.find_first_not_of(L" \t\r\u00a0", start);
            if (nonblank == std::wstring::npos || nonblank >= end)
                return L"Пустой критерий: строка " + std::to_wstring(line);
            if (end == std::wstring::npos || end + 1 == text.size()) break;
            start = end + 1;
            ++line;
        }
        return L"Нет пустых критериев";
    }
};

enum class LayoutResult { ok, unavailable, rolledBack, incomplete };

// A failed placement can still have changed a window. Try to undo both operations.
// Keep the original snapshot until the adapter confirms complete recovery.
template<class State> class LayoutTransaction {
    std::optional<std::array<State,2>> saved_;
public:
    bool active() const { return saved_.has_value(); }
    template<class Place, class Restore>
    LayoutResult begin(State left, State right, Place place, Restore restore) {
        if (active()) return LayoutResult::unavailable;
        saved_ = std::array<State,2>{std::move(left),std::move(right)};
        if (place(0) && place(1)) return LayoutResult::ok;
        return release(restore) == LayoutResult::ok ? LayoutResult::rolledBack : LayoutResult::incomplete;
    }
    template<class Restore> LayoutResult release(Restore restore) {
        if (!active()) return LayoutResult::unavailable;
        const bool right = restore(1, (*saved_)[1]);
        const bool left = restore(0, (*saved_)[0]);
        if (!right || !left) return LayoutResult::incomplete;
        saved_.reset();
        return LayoutResult::ok;
    }
};
} // namespace optima
