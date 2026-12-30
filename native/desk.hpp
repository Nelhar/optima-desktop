#pragma once
#include <windows.h>
#include <windowsx.h>
#include <algorithm>
#include <optional>
#include "islands.hpp"
#include "glass.hpp"

namespace optima {
struct DeskPlan { RECT system, islands, work; };

namespace desk_detail {
inline LONG px(int dip, UINT dpi) {
    return MulDiv(dip, static_cast<int>(dpi ? dpi : 96), 96);
}
inline bool vertical(int edge) { return edge == 1 || edge == 3; }
inline LONG width(const RECT& r) { return r.right - r.left; }
inline LONG height(const RECT& r) { return r.bottom - r.top; }
inline RECT band(RECT& rest, int edge, LONG size) {
    RECT part = rest;
    // Leave room for the center even if the caller supplies less than the UI minimum.
    const auto span = vertical(edge) ? static_cast<long long>(rest.right) - rest.left
                                     : static_cast<long long>(rest.bottom) - rest.top;
    size = std::clamp(size, LONG{0}, static_cast<LONG>(span / 2));
    switch (edge) {
    case 0: rest.top = part.bottom = rest.top + size; break;
    case 1: rest.right = part.left = rest.right - size; break;
    case 2: rest.bottom = part.top = rest.bottom - size; break;
    case 3: rest.left = part.right = rest.left + size; break;
    }
    return part;
}
inline RECT cell(const RECT& r, LONG x, LONG y, LONG w, LONG h) {
    x = std::clamp(x, 0L, width(r));
    y = std::clamp(y, 0L, height(r));
    return {r.left + x, r.top + y, r.left + x + std::clamp(w, 0L, width(r) - x),
            r.top + y + std::clamp(h, 0L, height(r) - y)};
}
inline RECT inset(const RECT& r, LONG margin) {
    return cell(r, std::min(margin, width(r) / 2), std::min(margin, height(r) / 2),
                width(r) - 2 * margin, height(r) - 2 * margin);
}
} // namespace desk_detail

inline DeskPlan deskPlan(RECT client, UINT dpi, int systemEdge, int islandEdge) {
    using namespace desk_detail;
    if (systemEdge < 0 || systemEdge > 3) systemEdge = 2;
    if (islandEdge < 0 || islandEdge > 3) islandEdge = 3;
    client.right = std::max(client.left, client.right);
    client.bottom = std::max(client.top, client.bottom);
    const auto system = band(client, systemEdge, px(vertical(systemEdge) ? 92 : 48, dpi));
    const auto islands = band(client, islandEdge, px(vertical(islandEdge) ? 108 : 72, dpi));
    return {system, islands, client};
}

// Like the document windows, Desk and its callback context live on the UI thread
// and must outlive the HWND. The caller owns top-level visibility and activation.
struct Desk {
    HWND handle{};
    DeskPort port;
    Desk() = default;
    Desk(const Desk&) = delete;
    Desk& operator=(const Desk&) = delete;

    bool create(HINSTANCE, RECT work, void* context, bool (*openDoc)(void*, bool),
                void (*closed)(void*,bool), bool (*visible)(HWND));
    bool route(const MSG&, bool backwards);
    void seed(const Settings03& initial) {
        if (!handle && !created_ && initial.system >= 0 && initial.system <= 3 &&
            initial.islands >= 0 && initial.islands <= 3 &&
            validMode(static_cast<int>(initial.receiptMode)) && validMode(static_cast<int>(initial.bookMode)))
            saved_ = initial;
    }
    Settings03 saved() const { return saved_; }
    HWND returnTarget(bool fromBook) const {
        return child(draft_ ? (IsWindowEnabled(child(lastSetting_)) ? lastSetting_ : systemEdge)
                            : (fromBook ? book : receipt));
    }

private:
    enum Id : int { receipt = 201, book, settings, undo, systemEdge, islandEdge,
                    separate, captions, apply, cancel, systemLabel, islandLabel, status,
                    firstCaption, secondCaption, end };
    using Settings = Settings03;
    enum class Drag { none, shortcut, system, islands };
    static constexpr wchar_t className[] = L"OptimaDesktop.Desk";
    static constexpr DWORD style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
    static constexpr Id tabOrder[]{receipt, book, settings, undo, systemEdge, islandEdge,
                                   separate, captions, apply, cancel};
    Settings saved_;
    std::optional<Settings> draft_, previous_;
    DeskPlan plan_{};
    RECT frames_[2]{};
    RECT grips_[2]{}; // system, islands; same rectangles for drawing and hit-testing
    UINT dpi_{96};
    HWND children_[end - receipt]{};
    WNDPROC buttonProcs_[undo - receipt + 1]{};
    HFONT font_{}, captionFont_{};
    HINSTANCE instance_{};
    void* context_{};
    bool (*openDoc_)(void*, bool){};
    void (*closed_)(void*,bool){};
    bool closingWithFocus_{};
    bool (*visible_)(HWND){};
    bool ready_{}, created_{};
    Id lastSetting_{systemEdge};
    bool layoutOk_{true}, frameOk_{true};
    HWND pressed_{};
    void cancelPress() {
        const auto button=pressed_;
        pressed_=nullptr;
        if (button && IsChild(handle,button)) SendMessageW(button,BM_SETSTATE,FALSE,0);
    }
    unsigned activationKeys_{}, openLists_{}, cancelledLists_{};
    bool hot_[undo - receipt + 1]{}, contextKey_{};
    Drag drag_{Drag::none};
    Id source_{receipt};
    POINT origin_{};
    bool moved_{};
    int target_{-1};

    LONG px(int dip) const { return desk_detail::px(dip, dpi_); }
    HWND child(Id id) const { return children_[id - receipt]; }
    const Settings& current() const { return draft_ ? *draft_ : saved_; }
    static bool validMode(int value) { return value >= 0 && value <= 2; }
    static GlyphMode glyph(const Settings& view, Id id) {
        return id == receipt ? view.receiptMode : id == book ? view.bookMode : GlyphMode::automatic;
    }
    static POINT point(LPARAM lp) { return {GET_X_LPARAM(lp), GET_Y_LPARAM(lp)}; }
    static bool isCombo(Id id) { return id == systemEdge || id == islandEdge; }
    static bool isCheck(Id id) { return id == separate || id == captions; }
    bool available(Id id) const {
        const auto w = child(id);
        return w && GetParent(w) == handle && IsWindowEnabled(w) &&
               (GetWindowLongPtrW(w, GWL_STYLE) & WS_VISIBLE) && visible_(w);
    }
    static UINT windowDpi(HWND w) {
        const auto dpi = GetDpiForWindow(w);
        return dpi ? dpi : GetDpiForSystem();
    }
    static RECT outer(RECT work, UINT dpi) {
        using namespace desk_detail;
        RECT frame{0, 0, desk_detail::px(560, dpi), desk_detail::px(410, dpi)};
        AdjustWindowRectExForDpi(&frame, style, FALSE, 0, dpi);
        const auto w = std::min(width(work), width(frame));
        const auto h = std::min(height(work), height(frame));
        const auto x = work.left + (width(work) - w) / 2;
        const auto y = work.top + (height(work) - h) / 2;
        return {x, y, x + w, y + h};
    }
    static LRESULT CALLBACK procedure(HWND, UINT, WPARAM, LPARAM);
    static LRESULT CALLBACK shortcutProcedure(HWND, UINT, WPARAM, LPARAM);
    bool build();
    void scaleFont();
    void layout() { layout(current(), draft_.has_value()); }
    void layout(const Settings&, bool editing);
    void layoutIslands(const Settings&);
    void paint(HDC);
    bool drawButton(const DRAWITEMSTRUCT&);
    void refresh();
    void editorVisibility();
    void syncEditor();
    bool publish(Settings, bool undoing = false);
    bool shortcutKey(HWND, UINT, WPARAM, LPARAM, bool shift = false);
    void contextMenu(HWND, POINT);
    void startDrag(Drag, Id, POINT);
    void moveDrag(POINT);
    void finishDrag(POINT);
    void cancelDrag();
    RECT dockingArea() const;
    int dockingEdge(POINT) const;
    int shortcutAt(POINT) const;
    static RECT grip(const RECT& area, bool upright, LONG after, LONG along, LONG across);
    bool usableGrip(const RECT& r) const { return desk_detail::width(r) >= px(18) && desk_detail::height(r) >= px(18); }
    void command(WPARAM, LPARAM);
    void place(HWND w, const RECT& r) {
        const auto attempt = [&] {
            if (!SetWindowPos(w,nullptr,r.left,r.top,desk_detail::width(r),desk_detail::height(r),
                              SWP_NOZORDER | SWP_NOACTIVATE)) return false;
            RECT actual{};
            if (!GetWindowRect(w,&actual)) return false;
            if (w == handle) return EqualRect(&actual,&r)!=FALSE;
            MapWindowPoints(nullptr,handle,reinterpret_cast<POINT*>(&actual),2);
            // A dropdown chooses its own closed height; the requested height includes its popup.
            if (w==child(systemEdge) || w==child(islandEdge))
                return actual.left==r.left && actual.right==r.right && actual.top==r.top &&
                       actual.bottom>actual.top && actual.bottom<=actual.top+px(30);
            return EqualRect(&actual,&r)!=FALSE && !IsRectEmpty(&actual);
        };
        if (w==handle) frameOk_=attempt() || attempt();
        else if (!attempt() && !attempt()) layoutOk_=false;
    }
};

inline bool Desk::create(HINSTANCE instance, RECT work, void* context, bool (*openDoc)(void*, bool),
                         void (*closed)(void*,bool), bool (*visible)(HWND)) {
    if (handle) return ready_;
    if (IsRectEmpty(&work) || !instance || !openDoc || !closed || !visible) return false;
    static ATOM atom{};
    if (!atom) {
        WNDCLASSW cls{};
        cls.hInstance = instance;
        cls.lpfnWndProc = procedure;
        cls.lpszClassName = className;
        cls.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        atom = RegisterClassW(&cls);
        if (!atom) return false;
    }
    instance_ = instance;
    context_ = context;
    openDoc_ = openDoc;
    closed_ = closed;
    visible_ = visible;
    frameOk_=true;
    draft_.reset();
    const auto initialDpi = GetDpiForSystem();
    const auto r = outer(work, initialDpi);
    const auto w = CreateWindowExW(0, className, L"Стол Optima", style, r.left, r.top,
                                   desk_detail::width(r), desk_detail::height(r),
                                   nullptr, nullptr, instance, this);
    if (!w || handle != w) return false;
    if (dpi_ != initialDpi) { place(w, outer(work, dpi_)); layout(); }
    if (handle != w) return false;
    ready_ = created_ = true;
    return true;
}

inline bool Desk::build() {
    const auto add = [&](Id id, LPCWSTR cls, LPCWSTR text, DWORD flags) {
        return (children_[id - receipt] = CreateWindowExW(0, cls, text, WS_CHILD | flags, 0, 0, 0, 0,
            handle, reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)), instance_, nullptr)) != nullptr;
    };
    constexpr DWORD button = WS_TABSTOP | BS_PUSHBUTTON | BS_MULTILINE | BS_NOTIFY;
    constexpr DWORD drawn = WS_TABSTOP | BS_OWNERDRAW | BS_NOTIFY;
    constexpr DWORD check = WS_TABSTOP | BS_AUTOCHECKBOX | BS_NOTIFY;
    constexpr DWORD combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST;
    constexpr DWORD label = SS_NOPREFIX;
    if (!add(receipt, L"BUTTON", L"Квитанция", drawn | WS_VISIBLE) ||
        !add(book, L"BUTTON", L"Книга", drawn | WS_VISIBLE) ||
        !add(settings, L"BUTTON", L"Панели и острова", drawn | WS_VISIBLE) ||
        !add(undo, L"BUTTON", L"Отменить настройку", drawn | WS_VISIBLE) ||
        !add(systemLabel, L"STATIC", L"Системная полоса", label) ||
        !add(systemEdge, L"COMBOBOX", L"", combo) ||
        !add(islandLabel, L"STATIC", L"Острова", label) ||
        !add(islandEdge, L"COMBOBOX", L"", combo) ||
        !add(separate, L"BUTTON", L"Раздельные острова", check) ||
        !add(captions, L"BUTTON", L"Подписи групп", check) ||
        !add(apply, L"BUTTON", L"Применить", button) ||
        !add(cancel, L"BUTTON", L"Отмена", button) ||
        !add(firstCaption, L"STATIC", L"", label | SS_CENTERIMAGE) ||
        !add(secondCaption, L"STATIC", L"Книги", label | SS_CENTERIMAGE) ||
        !add(status, L"STATIC", L"", label | WS_VISIBLE)) return false;
    for (const auto id : {receipt, book, settings, undo}) {
        const auto previous = SetWindowLongPtrW(child(id), GWLP_WNDPROC, reinterpret_cast<LONG_PTR>(shortcutProcedure));
        if (!previous) return false;
        buttonProcs_[id - receipt] = reinterpret_cast<WNDPROC>(previous);
    }
    constexpr LPCWSTR edges[]{L"Верх", L"Право", L"Низ", L"Лево"};
    for (const auto id : {systemEdge, islandEdge}) {
        for (const auto edge : edges) {
            if (SendMessageW(child(id), CB_ADDSTRING, 0, reinterpret_cast<LPARAM>(edge)) < 0) return false;
        }
    }
    return true;
}

inline void Desk::scaleFont() {
    LOGFONTW spec{};
    NONCLIENTMETRICSW metrics{};
    metrics.cbSize = sizeof(metrics);
    if (SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, sizeof(metrics), &metrics, 0, dpi_)) {
        spec = metrics.lfMessageFont;
    } else {
        lstrcpynW(spec.lfFaceName, L"Segoe UI", LF_FACESIZE);
    }
    spec.lfHeight = -px(14);
    const auto next = CreateFontIndirectW(&spec);
    const auto selected = next ? reinterpret_cast<WPARAM>(next)
                               : reinterpret_cast<WPARAM>(GetStockObject(DEFAULT_GUI_FONT));
    for (const auto w : children_) if (w) SendMessageW(w, WM_SETFONT, selected, FALSE);
    spec.lfHeight = -px(10);
    const auto nextCaption = CreateFontIndirectW(&spec);
    if (nextCaption) {
        for (const auto id : {firstCaption, secondCaption})
            SendMessageW(child(id), WM_SETFONT, reinterpret_cast<WPARAM>(nextCaption), FALSE);
    }
    if (font_) DeleteObject(reinterpret_cast<HGDIOBJ>(font_));
    if (captionFont_) DeleteObject(reinterpret_cast<HGDIOBJ>(captionFont_));
    font_ = next;
    captionFont_ = nextCaption;
}

inline RECT Desk::grip(const RECT& area, bool upright, LONG after, LONG along, LONG across) {
    using namespace desk_detail;
    const auto cross = upright ? width(area) : height(area);
    const auto center = (cross - std::min(cross, across)) / 2;
    return upright ? cell(area, center, after, across, along) : cell(area, after, center, along, across);
}

inline void Desk::layoutIslands(const Settings& view) {
    using namespace desk_detail;
    const auto area = inset(plan_.islands, px(4));
    const auto upright = vertical(view.islands);
    const auto pad = px(4), gap = px(4), row = px(44);
    const auto heading = view.captions ? px(16) : 0L;
    // Split the remaining pixels instead of rounding two 2-DIP margins up at 125%.
    const auto groupH = row + heading + (upright ? 2 * pad : px(4));
    const auto content = [&](RECT frame) {
        const auto top = (groupH - row - heading) / 2;
        return RECT{frame.left+pad, frame.top+top, frame.right-pad, frame.bottom-(groupH-row-heading-top)};
    };
    const auto groupW = upright ? width(area) : std::min(px(108), (width(area) - gap) / 2);
    const Id order[]{view.bookFirst ? book : receipt, view.bookFirst ? receipt : book};
    RECT buttons[2]{}; // slot order, not document order
    if (view.separate) {
        frames_[0] = cell(area, 0, 0, groupW, groupH);
        frames_[1] = cell(area, upright ? 0 : groupW + gap, upright ? groupH + gap : 0, groupW, groupH);
        for (int i = 0; i != 2; ++i) {
            const auto inner = content(frames_[i]);
            buttons[i] = cell(inner, 0, heading, width(inner), row);
        }
    } else {
        frames_[0] = cell(area, 0, 0, upright ? groupW : 2 * groupW + gap,
                          groupH + (upright ? row + gap : 0));
        frames_[1] = {};
        const auto inner = content(frames_[0]);
        const auto buttonW = upright ? width(inner) : (width(inner) - gap) / 2;
        buttons[0] = cell(inner, 0, heading, buttonW, row);
        buttons[1] = cell(inner, upright ? 0 : buttonW + gap,
                          heading + (upright ? row + gap : 0), buttonW, row);
    }
    for (int i = 0; i != 2; ++i) place(child(order[i]), buttons[i]);
    const auto& last = frames_[view.separate ? 1 : 0];
    grips_[1] = grip(area, upright, (upright ? last.bottom - area.top : last.right - area.left) + px(8),
                     px(36), px(24));
    SetWindowTextW(child(firstCaption), !view.separate ? L"Документы" : view.bookFirst ? L"Книги" : L"Квитанции");
    SetWindowTextW(child(secondCaption), view.bookFirst ? L"Квитанции" : L"Книги");
    for (auto id:{firstCaption,secondCaption}) {
        const bool showLabel=view.captions && (id==firstCaption || view.separate);
        if (showLabel) {
            const auto inner=content(frames_[id-firstCaption]);
            place(child(id),cell(inner,0,0,width(inner),heading));
        }
        ShowWindow(child(id),showLabel ? SW_SHOWNA : SW_HIDE);
    }
}

inline void Desk::layout(const Settings& view, bool editing) {
    using namespace desk_detail;
    RECT client{};
    if (!GetClientRect(handle, &client)) { layoutOk_=false; return; }
    layoutOk_=frameOk_;
    plan_ = deskPlan(client, dpi_, view.system, view.islands);
    const bool upright = vertical(view.system);
    const auto strip = inset(plan_.system, px(8));
    SetWindowTextW(child(settings), upright ? L"Панели" : L"Панели и острова");
    SetWindowTextW(child(undo), upright ? L"Отменить\nнастройку" : L"Отменить настройку");
    const auto gap = px(6);
    const auto buttonW = upright ? width(strip) : std::min(px(148), (width(strip) - gap) / 2);
    const auto buttonH = px(upright ? 42 : 32);
    place(child(settings), cell(strip, 0, 0, buttonW, buttonH));
    place(child(undo), cell(strip, upright ? 0 : buttonW + gap, upright ? buttonH + gap : 0,
                           buttonW, buttonH));
    const LONG after = upright ? 2 * buttonH + gap : 2 * buttonW + gap;
    grips_[0] = grip(strip, upright, after + px(8), px(36), px(24));
    layoutIslands(view);

    const auto area = inset(plan_.work, px(8));
    const auto w = width(area), h = height(area);
    const auto col = std::max(0L, (w - gap) / 2);
    const auto right = col + gap;
    SetWindowTextW(child(systemLabel), col >= px(124) ? L"Системная полоса" : L"Полоса");
    place(child(systemLabel), cell(area, 0, 0, col, px(21)));
    place(child(islandLabel), cell(area, right, 0, col, px(21)));
    // The combo's WS_CHILD bounds are the closed field; its native popup uses the extra height.
    place(child(systemEdge), cell(area, 0, px(21), col, px(120)));
    place(child(islandEdge), cell(area, right, px(21), col, px(120)));
    place(child(separate), cell(area, 0, px(51), w, px(24)));
    place(child(captions), cell(area, 0, px(77), w, px(24)));
    place(child(apply), cell(area, 0, px(105), col, px(30)));
    place(child(cancel), cell(area, right, px(105), col, px(30)));
    const auto statusY = editing ? std::min(px(140), h) : 0L;
    place(child(status), cell(area, 0, statusY, w, px(60)));
    EnableWindow(child(apply),layoutOk_);
    SetWindowTextW(child(status), !layoutOk_ ? L"Не удалось разместить панели. Измените размер окна."
                                   : editing ? L"Предпросмотр — не применён" : L"");
    refresh();
}

inline void Desk::refresh() {
    if (!handle) return;
    InvalidateRect(handle, nullptr, FALSE);
    for (const auto id : {receipt, book, settings, undo, firstCaption, secondCaption, status})
        if (const auto w = child(id)) InvalidateRect(w, nullptr, FALSE);
}

inline void Desk::paint(HDC dc) {
    using namespace desk_detail;
    RECT client{};
    if (!dc || !GetClientRect(handle, &client)) return;
    const bool hc = glass::highContrast();
    glass::background(dc, client, plan_.system, plan_.islands, frames_, IsRectEmpty(&frames_[1]) ? 1 : 2, dpi_, hc);
    if (!draft_) return;
    FillRect(dc, &plan_.work, GetSysColorBrush(COLOR_WINDOW));
    const auto brush = reinterpret_cast<HBRUSH>(GetStockObject(DC_BRUSH));
    const auto oldColor = SetDCBrushColor(dc, glass::ink(hc));
    for (int i = 0; i != 2; ++i) {
        const auto& r = grips_[i];
        if (!usableGrip(r)) continue;
        const auto upright = vertical(i == 0 ? draft_->system : draft_->islands);
        const LONG x = r.left + width(r) / 2, y = r.top + height(r) / 2;
        FrameRect(dc, &r, brush);
        for (int row = 0; row != 2; ++row) for (int col = 0; col != 3; ++col) {
            const auto along = px(5 * col - 6), across = px(5 * row - 4);
            const auto dx = x + (upright ? across : along), dy = y + (upright ? along : across);
            const RECT dot{dx, dy, dx + px(2), dy + px(2)};
            FillRect(dc, &dot, brush);
        }
    }
    if ((drag_ == Drag::system || drag_ == Drag::islands) && target_ >= 0) {
        auto edge = dockingArea();
        const auto marker = band(edge, target_, px(3));
        FillRect(dc, &marker, brush);
    }
    SetDCBrushColor(dc, oldColor);
}

inline bool Desk::drawButton(const DRAWITEMSTRUCT& item) {
    if (item.CtlType != ODT_BUTTON || item.CtlID < static_cast<UINT>(receipt) ||
        item.CtlID > static_cast<UINT>(undo)) return false;
    const auto id = static_cast<Id>(item.CtlID);
    if (item.hwndItem != child(id)) return false;
    wchar_t text[64]{};
    GetWindowTextW(item.hwndItem, text, 64);
    const auto font = reinterpret_cast<HFONT>(SendMessageW(item.hwndItem, WM_GETFONT, 0, 0));
    UINT state = item.itemState;
    const bool dragging = drag_ == Drag::shortcut && id <= book;
    if (dragging && id == source_ && !moved_ && target_ == id) state |= ODS_SELECTED;
    const bool hot = dragging ? target_ == id : hot_[id - receipt];
    glass::button(item.hDC, item.rcItem, dpi_, id, glyph(current(), id), text, font, state, hot, glass::highContrast());
    return true;
}

inline void Desk::editorVisibility() {
    layout();
    syncEditor();
}

inline void Desk::syncEditor() {
    cancelPress();
    cancelDrag();
    const bool editing = draft_.has_value();
    openLists_ = cancelledLists_ = 0;
    EnableWindow(child(settings), !editing);
    EnableWindow(child(undo), !editing && previous_.has_value());
    const auto& view = current();
    SendMessageW(child(systemEdge), CB_SETCURSEL, view.system, 0);
    SendMessageW(child(islandEdge), CB_SETCURSEL, view.islands, 0);
    SendMessageW(child(separate), BM_SETCHECK, view.separate ? BST_CHECKED : BST_UNCHECKED, 0);
    SendMessageW(child(captions), BM_SETCHECK, view.captions ? BST_CHECKED : BST_UNCHECKED, 0);
    for (const auto id : {systemLabel, systemEdge, islandLabel, islandEdge, separate, captions, apply, cancel}) {
        ShowWindow(child(id), editing ? SW_SHOWNA : SW_HIDE);
    }
    refresh();
}

inline bool Desk::publish(Settings candidate, bool undoing) {
    const bool changed = candidate != saved_;
    // Test the final HWND geometry before publishing; saved_ and the undo slot
    // remain untouched while the port decides whether the snapshot is accepted.
    layout(candidate, false);
    if (!layoutOk_ || (changed && (!port.commit || !port.commit(candidate)))) {
        layout();
        return false;
    }
    if (changed) {
        if (undoing) previous_.reset();
        else previous_ = saved_;
        saved_ = candidate;
    }
    draft_.reset();
    syncEditor();
    return true;
}

inline int Desk::shortcutAt(POINT p) const {
    RECT client{};
    if (!GetClientRect(handle, &client) || !PtInRect(&client, p)) return -1;
    for (const auto id : {receipt, book}) {
        // Check the actual window, not a requested rectangle that placement may have refused.
        RECT r{};
        if (!available(id) || !GetWindowRect(child(id), &r)) continue;
        MapWindowPoints(nullptr, handle, reinterpret_cast<POINT*>(&r), 2);
        if (PtInRect(&r, p)) return id;
    }
    return -1;
}

inline RECT Desk::dockingArea() const {
    RECT area{};
    GetClientRect(handle, &area);
    if (drag_ == Drag::islands && draft_) {
        switch (draft_->system) {
        case 0: area.top = plan_.system.bottom; break;
        case 1: area.right = plan_.system.left; break;
        case 2: area.bottom = plan_.system.top; break;
        case 3: area.left = plan_.system.right; break;
        }
    }
    return area;
}

inline int Desk::dockingEdge(POINT p) const {
    RECT client{};
    if (!GetClientRect(handle, &client) || !PtInRect(&client, p)) return -1;
    const auto area = dockingArea();
    if (!PtInRect(&area,p)) return -1;
    const LONG distances[]{p.y - area.top, area.right - 1 - p.x, area.bottom - 1 - p.y, p.x - area.left};
    LONG nearest = px(40);
    int result = -1;
    for (int i = 0; i != 4; ++i) {
        if (distances[i] < nearest) { nearest = distances[i]; result = i; }
    }
    return result;
}

inline void Desk::startDrag(Drag kind, Id id, POINT p) {
    if (!draft_ || drag_ != Drag::none || openLists_) return;
    cancelPress();
    if (kind == Drag::shortcut) SetFocus(child(id));
    SetCapture(handle);
    if (GetCapture() != handle) return;
    drag_ = kind;
    source_ = id;
    origin_ = p;
    moved_ = false;
    target_ = kind == Drag::shortcut ? id : -1;
    if (kind == Drag::shortcut) InvalidateRect(child(id), nullptr, FALSE);
}

inline void Desk::moveDrag(POINT p) {
    if (drag_ == Drag::none) return;
    const LONG threshold = px(4);
    const auto dx = p.x - origin_.x, dy = p.y - origin_.y;
    const bool crossed = !moved_ && (dx >= threshold || dx <= -threshold || dy >= threshold || dy <= -threshold);
    moved_ = moved_ || crossed;
    const auto next = drag_ == Drag::shortcut ? shortcutAt(p) : moved_ ? dockingEdge(p) : -1;
    if (next != target_ || crossed) {
        target_ = next;
        if (drag_ == Drag::shortcut) {
            for (const auto id : {receipt, book}) InvalidateRect(child(id), nullptr, FALSE);
        } else {
            InvalidateRect(handle, nullptr, FALSE);
        }
    }
}

inline void Desk::cancelDrag() {
    if (drag_ == Drag::none) return;
    for (const auto id : {receipt, book}) hot_[id - receipt] = false;
    drag_ = Drag::none;
    moved_ = false;
    target_ = -1;
    if (GetCapture() == handle) ReleaseCapture();
    refresh();
}

inline void Desk::finishDrag(POINT p) {
    if (drag_ == Drag::none) return;
    if (GetCapture() != handle) { cancelDrag(); return; }
    moveDrag(p);
    const auto kind = drag_;
    const auto id = source_;
    const auto target = target_;
    const bool moved = moved_;
    cancelDrag();
    if (!draft_ || target < 0) return;
    if (kind == Drag::shortcut) {
        if (moved && target != id) {
            draft_->bookFirst = !draft_->bookFirst;
            layout();
        } else if (!moved && target == id) {
            SendMessageW(handle, WM_COMMAND, MAKEWPARAM(id, BN_CLICKED), reinterpret_cast<LPARAM>(child(id)));
        }
    } else if (moved) {
        auto& edge = kind == Drag::system ? draft_->system : draft_->islands;
        if (edge != target) {
            edge = target;
            SendMessageW(child(kind == Drag::system ? systemEdge : islandEdge), CB_SETCURSEL, edge, 0);
            layout();
        }
    }
}

inline void Desk::contextMenu(HWND source, POINT screen) {
    if (!ready_ || drag_ != Drag::none) return;
    const auto owner = handle;
    if (source == owner) {
        if (screen.x == -1 && screen.y == -1) source = GetFocus();
        else {
            auto local = screen;
            ScreenToClient(owner, &local);
            const auto hit = shortcutAt(local);
            if (hit < 0) return;
            source = child(static_cast<Id>(hit));
        }
    }
    if (source != child(receipt) && source != child(book)) return;
    const auto id = source == child(book) ? book : receipt;
    if (!available(id)) return;
    if (screen.x == -1 && screen.y == -1) {
        RECT r{};
        if (!GetWindowRect(source, &r)) return;
        screen = {r.left, r.bottom};
        SendMessageW(owner, WM_CHANGEUISTATE, MAKEWPARAM(UIS_CLEAR, UISF_HIDEFOCUS), 0);
    }
    SetFocus(source);
    const auto mode = glyph(current(), id);
    int choice = -1;
    if (port.menu) choice = port.menu(id, mode);
    else if (const auto menu = CreatePopupMenu()) {
        if (AppendMenuW(menu, MF_STRING, 2, L"Оригинальный цвет") &&
            AppendMenuW(menu, MF_STRING, 3, L"Всегда моно") &&
            AppendMenuW(menu, MF_STRING, 1, L"Как у всех")) {
            const UINT pos = mode == GlyphMode::automatic ? 2u : mode == GlyphMode::original ? 0u : 1u;
            CheckMenuRadioItem(menu, 0, 2, pos, MF_BYPOSITION);
            choice = static_cast<int>(TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                                                        screen.x, screen.y, owner, nullptr)) - 1;
        }
        DestroyMenu(menu);
    }
    if (handle != owner || child(id) != source || !validMode(choice) || choice == static_cast<int>(mode)) return;
    auto candidate = current();
    (id == receipt ? candidate.receiptMode : candidate.bookMode) = static_cast<GlyphMode>(choice);
    if (draft_) {
        draft_ = candidate;
        InvalidateRect(source, nullptr, FALSE);
    } else if (!publish(candidate)) {
        SetWindowTextW(child(status), L"Не удалось изменить вид. Повторите выбор.");
    }
}

inline bool Desk::shortcutKey(HWND focus, UINT message, WPARAM key, LPARAM flags, bool shift) {
    const bool down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
    const bool up = message == WM_KEYUP || message == WM_SYSKEYUP;
    if (!ready_ || (!down && !up)) return false;
    // Cancel Space before shortcuts can consume an arrow or open a menu.
    if (down && key != VK_SPACE) cancelPress();
    const bool repeat = (flags & 0x40000000L) != 0;
    if (key == VK_ESCAPE && drag_ != Drag::none && down) {
        cancelDrag();
        activationKeys_ |= 4u;
        return true;
    }
    if (drag_ != Drag::none && (key == VK_RETURN || key == VK_SPACE)) return true;
    if (key == VK_F10 && up && contextKey_) { contextKey_ = false; return true; }
    if (focus != child(receipt) && focus != child(book)) return false;
    const auto id = focus == child(book) ? book : receipt;
    if (key == VK_F10 && down && (contextKey_ || shift || GetKeyState(VK_SHIFT) < 0)) {
        contextKey_ = true;
        if (!repeat) SendMessageW(focus, WM_CONTEXTMENU, reinterpret_cast<WPARAM>(focus), -1);
        return true;
    }
    if (!draft_ || message != WM_KEYDOWN || drag_ != Drag::none || !available(id)) return false;
    const bool upright = desk_detail::vertical(draft_->islands);
    const bool earlier = key == (upright ? VK_UP : VK_LEFT);
    const bool later = key == (upright ? VK_DOWN : VK_RIGHT);
    if ((!earlier && !later) || !port.ctrlDown || !port.ctrlDown()) return false;
    const bool first = (id == book) == draft_->bookFirst;
    if (!repeat && ((first && later) || (!first && earlier))) {
        draft_->bookFirst = !draft_->bookFirst;
        SendMessageW(handle, WM_CHANGEUISTATE, MAKEWPARAM(UIS_CLEAR, UISF_HIDEFOCUS), 0);
        layout();
    }
    return true;
}

inline void Desk::command(WPARAM wp, LPARAM lp) {
    const int value = LOWORD(wp);
    if (!ready_ || value < receipt || value > cancel) return;
    const auto id = static_cast<Id>(value);
    const auto from = reinterpret_cast<HWND>(lp);
    if (!from || from != child(id) || !available(id)) return;
    const auto code = HIWORD(wp);
    if (from==pressed_ && code==BN_KILLFOCUS) cancelPress();
    if (draft_ && id>=systemEdge && code==(isCombo(id) ? CBN_SETFOCUS : BN_SETFOCUS)) {
        lastSetting_=id;
        return;
    }
    if (isCombo(id)) {
        if (!draft_) return;
        const unsigned mask = id == systemEdge ? 1u : 2u;
        auto& edge = id == systemEdge ? draft_->system : draft_->islands;
        if (code == CBN_DROPDOWN) {
            openLists_ |= mask;
            cancelledLists_ &= ~mask;
        } else if (code == CBN_SELENDCANCEL && (openLists_ & mask)) {
            cancelledLists_ |= mask;
        } else if (code == CBN_CLOSEUP) {
            openLists_ &= ~mask;
            if (cancelledLists_ & mask) {
                cancelledLists_ &= ~mask;
                SendMessageW(from, CB_SETCURSEL, edge, 0);
                return;
            }
        }
        // While a native list is open, let it track its choice without moving
        // the field underneath it. The preview follows the accepted selection.
        if ((code != CBN_SELCHANGE && code != CBN_CLOSEUP) ||
            (code == CBN_SELCHANGE && ((openLists_ & mask) || SendMessageW(from, CB_GETDROPPEDSTATE, 0, 0)))) return;
        const auto selection = SendMessageW(from, CB_GETCURSEL, 0, 0);
        if (selection < 0 || selection > 3) return;
        if (edge != selection) {
            edge = static_cast<int>(selection);
            layout();
        }
        return;
    }
    if (code != BN_CLICKED) return;
    switch (id) {
    case receipt:
    case book: {
        if (drag_ != Drag::none) break;
        const auto owner = handle;
        const bool ok = openDoc_(context_, id == book);
        if (handle == owner && layoutOk_) {
            SetWindowTextW(child(status), ok ? (draft_ ? L"Предпросмотр — не применён" : L"") : id == book ? L"Не удалось открыть книгу."
                                                               : L"Не удалось открыть квитанцию.");
        }
        break;
    }
    case settings:
        if (!draft_) {
            draft_ = saved_;
            lastSetting_=systemEdge;
            editorVisibility();
            SetFocus(child(systemEdge));
        }
        break;
    case undo:
        if (!draft_ && previous_) {
            const bool hadFocus = GetFocus() == child(undo);
            if (!publish(*previous_, true)) {
                SetWindowTextW(child(status),L"Не удалось отменить настройку. Повторите отмену.");
                break;
            }
            if (hadFocus) SetFocus(child(settings));
        }
        break;
    case separate:
    case captions:
        if (draft_) {
            auto& field = id == separate ? draft_->separate : draft_->captions;
            field = SendMessageW(from, BM_GETCHECK, 0, 0) == BST_CHECKED;
            layout();
        }
        break;
    case apply:
    case cancel:
        if (draft_) {
            if (id==cancel) {
                draft_.reset();
                editorVisibility();
            } else if (!publish(*draft_)) {
                SetWindowTextW(child(status),L"Не удалось применить. Повторите или отмените.");
                SetFocus(child(cancel));
                break;
            }
            SetFocus(child(settings));
        }
        break;
    default: break;
    }
}

inline bool Desk::route(const MSG& msg, bool backwards) {
    if (!ready_ || !msg.hwnd || GetAncestor(msg.hwnd, GA_ROOT) != handle) return false;
    const auto focus = msg.hwnd == handle ? GetFocus() : msg.hwnd;
    if (shortcutKey(focus, msg.message, msg.wParam, msg.lParam, msg.wParam == VK_F10 && backwards)) return true;
    const bool down = msg.message == WM_KEYDOWN, up = msg.message == WM_KEYUP;
    if (!down && !up) return false;
    const auto key = msg.wParam;
    const bool repeat = (msg.lParam & 0x40000000L) != 0;
    const auto focusCue = [&] { SendMessageW(handle, WM_CHANGEUISTATE, MAKEWPARAM(UIS_CLEAR, UISF_HIDEFOCUS), 0); };
    if (key == VK_TAB && down) {
        constexpr int count = sizeof(tabOrder) / sizeof(*tabOrder);
        const auto tab = [&](int i) { return current().bookFirst && i < 2 ? tabOrder[1 - i] : tabOrder[i]; };
        int position = backwards ? 0 : count - 1;
        for (int i = 0; i < count; ++i) if (child(tab(i)) == focus) position = i;
        for (int i = 0; i < count; ++i) {
            position = (position + (backwards ? count - 1 : 1)) % count;
            if (available(tab(position))) {
                focusCue();
                SetFocus(child(tab(position)));
                break;
            }
        }
        return true;
    }
    const unsigned bit = key == VK_RETURN ? 1u : key == VK_SPACE ? 2u : key == VK_ESCAPE ? 4u : 0u;
    if (!bit) return false;
    if (up) {
        const bool consumed = (activationKeys_ & bit) != 0;
        activationKeys_ &= ~bit;
        if (key==VK_SPACE && pressed_) {
            const auto button=pressed_;
            cancelPress();
            if (consumed && focus==button && GetFocus()==button && available(static_cast<Id>(GetDlgCtrlID(button))))
                SendMessageW(focus,BM_CLICK,0,0);
        }
        return consumed;
    }
    if (!repeat) activationKeys_ &= ~bit;
    if (activationKeys_ & bit) return true;
    if (key == VK_ESCAPE) {
        if (!draft_) return false;
        activationKeys_ |= bit;
        if (repeat) return true;
        for (const auto id : {systemEdge, islandEdge}) {
            const auto combo = child(id);
            if (available(id) && SendMessageW(combo, CB_GETDROPPEDSTATE, 0, 0)) {
                SendMessageW(combo, WM_KEYDOWN, VK_ESCAPE, msg.lParam);
                if (SendMessageW(combo, CB_GETDROPPEDSTATE, 0, 0)) SendMessageW(combo, CB_SHOWDROPDOWN, FALSE, 0);
                return true;
            }
        }
        focusCue();
        SendMessageW(handle, WM_COMMAND, MAKEWPARAM(cancel, BN_CLICKED), reinterpret_cast<LPARAM>(child(cancel)));
        return true;
    }
    for (const auto id : tabOrder) {
        if (isCombo(id) || focus != child(id)) continue;
        activationKeys_ |= bit;
        if (!repeat && available(id)) {
            focusCue();
            if (key==VK_SPACE) {
                pressed_=focus;
                SendMessageW(focus,BM_SETSTATE,TRUE,0);
                return true;
            }
            if (isCheck(id)) {
                const bool checked = SendMessageW(focus, BM_GETCHECK, 0, 0) == BST_CHECKED;
                SendMessageW(focus, BM_SETCHECK, checked ? BST_UNCHECKED : BST_CHECKED, 0);
            }
            SendMessageW(handle, WM_COMMAND, MAKEWPARAM(id, BN_CLICKED), reinterpret_cast<LPARAM>(focus));
        }
        return true;
    }
    return false;
}

inline LRESULT CALLBACK Desk::shortcutProcedure(HWND hwnd, UINT message, WPARAM wp, LPARAM lp) {
    const auto desk = GetParent(hwnd);
    auto* self = reinterpret_cast<Desk*>(GetWindowLongPtrW(desk, GWLP_USERDATA));
    const auto value = GetDlgCtrlID(hwnd);
    if (!self || value < receipt || value > undo) return DefWindowProcW(hwnd, message, wp, lp);
    const auto id = static_cast<Id>(value);
    const auto previous = self->buttonProcs_[id - receipt];
    if (!previous) return DefWindowProcW(hwnd, message, wp, lp);
    const auto local = [&] {
        auto p = point(lp);
        MapWindowPoints(hwnd, desk, &p, 1);
        return p;
    };
    switch (message) {
    case WM_MOUSEMOVE: {
        if (self->drag_ != Drag::none) { self->moveDrag(local()); return 0; }
        RECT r{};
        const bool hot = IsWindowEnabled(hwnd) && GetClientRect(hwnd, &r) && PtInRect(&r, point(lp));
        if (hot != self->hot_[id - receipt]) {
            if (hot) {
                TRACKMOUSEEVENT track{sizeof(TRACKMOUSEEVENT), TME_LEAVE, hwnd, 0};
                TrackMouseEvent(&track);
            }
            self->hot_[id - receipt] = hot;
            InvalidateRect(hwnd, nullptr, FALSE);
        }
        break;
    }
    case WM_MOUSELEAVE:
        self->hot_[id - receipt] = false;
        InvalidateRect(hwnd, nullptr, FALSE);
        break;
    case WM_ENABLE:
        if (!wp) self->hot_[id - receipt] = false;
        [[fallthrough]];
    case WM_SETFOCUS:
    case WM_KILLFOCUS:
        InvalidateRect(hwnd, nullptr, FALSE);
        break;
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK:
        if (id <= book && self->draft_ && self->available(id)) {
            self->startDrag(Drag::shortcut, id, local());
            return 0; // the native button never receives a down for a captured gesture
        }
        break;
    case WM_LBUTTONUP:
        if (self->drag_ != Drag::none) { self->finishDrag(local()); return 0; }
        break;
    case WM_RBUTTONUP:
        if (id <= book) {
            auto p = point(lp);
            ClientToScreen(hwnd, &p);
            SendMessageW(hwnd, WM_CONTEXTMENU, reinterpret_cast<WPARAM>(hwnd), MAKELPARAM(p.x, p.y));
            return 0;
        }
        break;
    case WM_CONTEXTMENU:
        if (id <= book) { self->contextMenu(hwnd, point(lp)); return 0; }
        break;
    case WM_CANCELMODE:
        self->cancelPress();
        self->cancelDrag();
        break;
    case WM_KEYDOWN: case WM_KEYUP: case WM_SYSKEYDOWN: case WM_SYSKEYUP:
        if (self->shortcutKey(hwnd, message, wp, lp)) return 0;
        break;
    }
    return CallWindowProcW(previous, hwnd, message, wp, lp);
}

inline LRESULT CALLBACK Desk::procedure(HWND hwnd, UINT message, WPARAM wp, LPARAM lp) {
    if (message == WM_NCCREATE) {
        const auto* data = reinterpret_cast<const CREATESTRUCTW*>(lp);
        auto* self = static_cast<Desk*>(data->lpCreateParams);
        if (!self || self->handle) return FALSE;
        SetLastError(ERROR_SUCCESS);
        if (!SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(self)) && GetLastError()) return FALSE;
        self->handle = hwnd;
    }
    auto* self = reinterpret_cast<Desk*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    if (message == WM_GETMINMAXINFO) {
        const auto dpi = self && self->ready_ ? self->dpi_ : windowDpi(hwnd);
        RECT min{0, 0, desk_detail::px(400, dpi), desk_detail::px(320, dpi)};
        AdjustWindowRectExForDpi(&min, style, FALSE, 0, dpi);
        auto* info = reinterpret_cast<MINMAXINFO*>(lp);
        info->ptMinTrackSize.x = desk_detail::width(min);
        info->ptMinTrackSize.y = desk_detail::height(min);
        return 0;
    }
    if (!self) return DefWindowProcW(hwnd, message, wp, lp);
    switch (message) {
    case WM_CREATE:
        if (!self->build()) return -1;
        self->dpi_ = windowDpi(hwnd);
        self->scaleFont();
        self->editorVisibility();
        return 0;
    case WM_SIZE:
        self->cancelDrag();
        if (wp != SIZE_MINIMIZED && self->child(status)) {
            self->frameOk_=true; // explicit resize; place() verifies the final DPI frame after nested WM_SIZE
            self->layout();
        }
        return 0;
    case WM_DPICHANGED:
        self->cancelDrag();
        self->dpi_ = HIWORD(wp) ? HIWORD(wp) : windowDpi(hwnd);
        if (self->child(status)) self->scaleFont();
        if (lp) self->place(hwnd, *reinterpret_cast<const RECT*>(lp));
        if (self->child(status)) self->layout();
        return 0;
    case WM_ACTIVATE:
        if (LOWORD(wp)==WA_INACTIVE) {
            self->cancelPress();
            self->cancelDrag();
            self->contextKey_ = false;
        }
        break;
    case WM_SETFOCUS:
        if (self->ready_) {
            const auto target=self->returnTarget(false);
            if (self->visible_(target)) SetFocus(target);
        }
        return 0;
    case WM_COMMAND: self->command(wp, lp); return 0;
    case WM_CONTEXTMENU:
        self->contextMenu(reinterpret_cast<HWND>(wp), point(lp));
        return 0;
    case WM_KEYDOWN: case WM_KEYUP: case WM_SYSKEYDOWN: case WM_SYSKEYUP:
        if (self->shortcutKey(GetFocus(), message, wp, lp)) return 0;
        break;
    case WM_LBUTTONDOWN:
        if (self->draft_) {
            const auto p = point(lp);
            for (int i = 0; i != 2; ++i) {
                const auto& r = self->grips_[i];
                if (self->usableGrip(r) && PtInRect(&r, p))
                    self->startDrag(i == 0 ? Drag::system : Drag::islands, settings, p);
            }
        }
        return 0;
    case WM_MOUSEMOVE: self->moveDrag(point(lp)); return 0;
    case WM_LBUTTONUP: self->finishDrag(point(lp)); return 0;
    case WM_CAPTURECHANGED: self->cancelDrag(); return 0;
    case WM_CANCELMODE:
        self->cancelPress();
        self->cancelDrag();
        break;
    case WM_DRAWITEM:
        if (lp && self->drawButton(*reinterpret_cast<const DRAWITEMSTRUCT*>(lp))) return TRUE;
        break;
    case WM_CTLCOLORSTATIC: {
        const auto w = reinterpret_cast<HWND>(lp);
        if (w == self->child(firstCaption) || w == self->child(secondCaption) ||
            (w == self->child(status) && !self->draft_)) {
            const auto dc = reinterpret_cast<HDC>(wp);
            POINT offset{};
            RECT r{};
            MapWindowPoints(w, hwnd, &offset, 1);
            if (GetClientRect(w, &r)) {
                const int saved = SaveDC(dc);
                if (saved) {
                    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
                    OffsetViewportOrgEx(dc, -offset.x, -offset.y, nullptr);
                    self->paint(dc);
                    RestoreDC(dc, saved);
                }
            }
            const bool hc = glass::highContrast();
            SetTextColor(dc, w == self->child(status) && !hc ? RGB(0x10,0x1b,0x28) : glass::ink(hc));
            SetBkMode(dc, TRANSPARENT);
            return reinterpret_cast<LRESULT>(GetStockObject(NULL_BRUSH));
        }
        break;
    }
    case WM_SYSCOLORCHANGE: case WM_SETTINGCHANGE: case WM_THEMECHANGED:
        self->refresh();
        break;
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps{};
        self->paint(BeginPaint(hwnd, &ps));
        EndPaint(hwnd, &ps);
        return 0;
    }
    case WM_PRINTCLIENT: self->paint(reinterpret_cast<HDC>(wp)); return 0;
    case WM_CLOSE:
        self->cancelDrag();
        self->closingWithFocus_=GetFocus()==hwnd || IsChild(hwnd,GetFocus());
        if (!DestroyWindow(hwnd)) self->closingWithFocus_=false;
        return 0;
    case WM_NCDESTROY: {
        const auto notify = self->ready_ ? self->closed_ : nullptr;
        auto* const context = self->context_;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        self->handle = nullptr;
        self->ready_ = false;
        self->pressed_=nullptr;
        self->drag_ = Drag::none;
        self->contextKey_ = false;
        self->moved_ = false;
        self->target_ = -1;
        self->draft_.reset();
        self->activationKeys_ = 0;
        self->openLists_ = self->cancelledLists_ = 0;
        for (auto& child : self->children_) child = nullptr;
        for (auto& proc : self->buttonProcs_) proc = nullptr;
        for (auto& hot : self->hot_) hot = false;
        if (self->font_) DeleteObject(reinterpret_cast<HGDIOBJ>(self->font_));
        if (self->captionFont_) DeleteObject(reinterpret_cast<HGDIOBJ>(self->captionFont_));
        self->font_ = nullptr;
        self->captionFont_ = nullptr;
        self->plan_ = {};
        self->frames_[0] = self->frames_[1] = RECT{};
        const auto result = DefWindowProcW(hwnd, message, wp, lp);
        const bool returnFocus=self->closingWithFocus_;
        self->closingWithFocus_=false;
        if (notify) notify(context,returnFocus);
        return result;
    }
    }
    return DefWindowProcW(hwnd, message, wp, lp);
}
} // namespace optima
