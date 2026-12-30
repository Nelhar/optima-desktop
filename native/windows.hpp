#pragma once
#include <windows.h>
#include "core.hpp"

namespace optima {
class WindowPair {
    struct State {
        RECT frame{};
        WINDOWPLACEMENT placement{};
        bool visible{}, minimized{}, maximized{};
    };
    LayoutTransaction<State> transaction_;
    HWND handles_[2]{};
    HWND focus_{};
    bool changing_{};

    static bool ours(HWND w) {
        return w && GetWindowThreadProcessId(w,nullptr)==GetCurrentThreadId() &&
               GetAncestor(w,GA_ROOT)==w && !(GetWindowLongPtrW(w,GWL_STYLE)&WS_CHILD);
    }
    static bool snapshot(HWND w, State& s) {
        s.visible = IsWindowVisible(w);
        s.minimized = IsIconic(w);
        s.maximized = IsZoomed(w);
        s.placement.length = sizeof(WINDOWPLACEMENT);
        return GetWindowRect(w,&s.frame) && GetWindowPlacement(w,&s.placement);
    }
    static bool move(HWND w, const RECT& r) {
        RECT actual{};
        return SetWindowPos(w,nullptr,r.left,r.top,r.right-r.left,r.bottom-r.top,
                            SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOOWNERZORDER) &&
               GetWindowRect(w,&actual) && EqualRect(&actual,&r);
    }
    bool restore(int i, const State& s) {
        HWND w=handles_[i];
        if (!ours(w)) return false;
        if (!s.visible) return !IsWindowVisible(w) && move(w,s.frame);
        auto placement=s.placement;
        if (s.minimized) placement.showCmd=SW_SHOWMINNOACTIVE;
        else if (!s.maximized) placement.showCmd=SW_SHOWNOACTIVATE;
        if (!SetWindowPlacement(w,&placement)) return false;
        State check{};
        return snapshot(w,check) && check.visible && check.minimized==s.minimized &&
               check.maximized==s.maximized && EqualRect(&check.placement.rcNormalPosition,&s.placement.rcNormalPosition) &&
               (s.minimized || s.maximized || EqualRect(&check.frame,&s.frame));
    }
    void returnFocus() const {
        if (ours(handles_[0]) && focus_ && (focus_==handles_[0] || IsChild(handles_[0],focus_)) &&
            !IsIconic(handles_[0]) && IsWindowEnabled(focus_) && GetFocus()!=focus_)
            SetFocus(focus_);
    }
public:
    WindowPair()=default;
    WindowPair(const WindowPair&)=delete;
    WindowPair& operator=(const WindowPair&)=delete;
    bool active() const { return transaction_.active(); }
    HWND origin() const { return active() ? handles_[0] : nullptr; }
    LayoutResult attach(HWND source, HWND other, SIZE otherAtDestination={}) {
        if (changing_ || active() || source==other || !ours(source) || !ours(other))
            return LayoutResult::unavailable;
        State states[2];
        if (!snapshot(source,states[0]) || !snapshot(other,states[1]) || states[0].minimized ||
            states[0].visible!=states[1].visible) return LayoutResult::unavailable;
        MONITORINFO m{}; m.cbSize=sizeof(m);
        if (!GetMonitorInfoW(MonitorFromWindow(source,MONITOR_DEFAULTTONEAREST),&m))
            return LayoutResult::unavailable;
        const auto area=m.rcWork;
        const LONG width=area.right-area.left;
        if (width<640 || area.bottom-area.top<240) return LayoutResult::unavailable;
        RECT target[2]{area,area};
        target[0].right=area.left+width/2-3;
        target[1].left=target[0].right+6;
        // Check both before showing or moving either window. The neighbour may
        // be crossing to a monitor whose DPI differs from its current one.
        for (int i=0;i<2;++i) {
            MINMAXINFO limits{};
            SendMessageW(i ? other : source,WM_GETMINMAXINFO,0,reinterpret_cast<LPARAM>(&limits));
            const auto need=i && otherAtDestination.cx>0 ? POINT{otherAtDestination.cx,otherAtDestination.cy}
                                                        : limits.ptMinTrackSize;
            if (target[i].right-target[i].left<need.x || target[i].bottom-target[i].top<need.y)
                return LayoutResult::unavailable;
        }
        handles_[0]=source; handles_[1]=other; focus_=GetFocus();
        changing_=true;
        auto result=transaction_.begin(states[0],states[1],[&](int i){
            auto w=handles_[i];
            if (states[i].visible && (states[i].maximized || states[i].minimized))
                ShowWindow(w,SW_SHOWNOACTIVATE);
            return !IsIconic(w) && !IsZoomed(w) && move(w,target[i]);
        },[&](int i,const State& s){return restore(i,s);});
        returnFocus(); changing_=false;
        return result;
    }
    LayoutResult release(HWND closing=nullptr) {
        if (changing_ || !active() || (closing && closing!=handles_[0] && closing!=handles_[1]))
            return LayoutResult::unavailable;
        changing_=true;
        // A failed release cancels the close. Both handles must survive for retry.
        bool neighborRestored=false;
        auto result=transaction_.release([&](int i,const State& s){
            if (handles_[i]==closing) return true;
            if (i==1) return neighborRestored=restore(i,s);
            if (!restore(i,s)) return false;
            // The command starts in the front window. Restore only the pair's
            // relative order; never walk the desktop or make a window topmost.
            return closing || !neighborRestored || SetWindowPos(handles_[1],handles_[0],0,0,0,0,
                SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|SWP_NOOWNERZORDER);
        });
        if (handles_[0]!=closing) returnFocus();
        changing_=false;
        return result;
    }
};
} // namespace optima
