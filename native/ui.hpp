#pragma once
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#ifndef WINVER
#define WINVER _WIN32_WINNT
#endif
#include "windows.hpp"
#include "desk.hpp"

#include <algorithm>
#include <functional>
#include <limits>
#include <optional>
#include <string>
#include <utility>

namespace {
constexpr wchar_t windowClass[] = L"OptimaDesktop.Demo";
constexpr DWORD windowStyle = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
constexpr wchar_t example[] = L"Видна сумма квитанции\r\n\r\nВиден срок оплаты\r\n\r\nКвитанция помечена как демонстрационная";
constexpr wchar_t offline[] = L"Проверка отключена. Она ищет пустые критерии локально, без агента и сети.";
constexpr wchar_t ready[] = L"Проверка подключена. Разрешение на чтение требуется отдельно для каждого запуска.";

enum Control : int { side = 100, restore, placement, heading, hint, document, version, tool, check, report, deny, allow, withdraw, desktop, count };
enum class Phase { idle, confirmation, pending };
struct App;
struct Window {
    App* app;
    bool isBook;
    HWND handle{};
    HWND lastFocus{};
    HWND controls[count - side]{};
    HFONT body{}, title{}, amount{};
    UINT dpi{96};

    HWND operator[](Control id) const { return controls[id - side]; }
    int px(int value) const { return MulDiv(value, static_cast<int>(dpi), 96); }
};

// Test hosts can exercise the same activation decisions without exposing any top-level window.
struct Platform {
    std::function<bool(HWND)> visible=IsWindowVisible, iconic=IsIconic;
    std::function<HWND()> active=GetActiveWindow;
    std::function<bool()> shiftDown=[]{return GetKeyState(VK_SHIFT)<0;};
    std::function<void(HWND,int)> show=[](HWND,int){};
    std::function<void(HWND)> activate=[](HWND){};
    std::function<bool(HWND)> confirm=[](HWND){return false;};
    std::function<void()> quit=[]{PostQuitMessage(0);};
};
struct App {
    explicit App(HINSTANCE value) : instance(value) {}
    HINSTANCE instance;
    bool (*controlVisible)(HWND) = [](HWND child) { return IsWindowVisible(child) != FALSE; };
    Window receipt{this, false};
    Window book{this, true};
    optima::Desk desk;
    Platform platform;
    Window* deskCaller{};
    optima::WindowPair pair;
    optima::Review review;
    std::optional<optima::Snapshot> snapshot;
    Phase phase{Phase::idle};
    UINT_PTR timer{}, lastTimer{};
    unsigned long long timerVersion{};
    unsigned activationKeys{};
    bool connected{}, bookReady{}, closing{};
};

void add(Window& w, Control id, const wchar_t* type, const wchar_t* text,
         DWORD style = 0, DWORD exStyle = 0) {
    w.controls[id - side] = CreateWindowExW(exStyle, type, text, WS_CHILD | WS_VISIBLE | style,
        0, 0, 0, 0, w.handle, reinterpret_cast<HMENU>(static_cast<INT_PTR>(id)), w.app->instance, nullptr);
}

void button(Window& w, Control id, const wchar_t* text) {
    add(w, id, L"BUTTON", text, WS_TABSTOP | BS_PUSHBUTTON | BS_MULTILINE);
}

bool createControls(Window& w) {
    button(w, side, L"Рядом");
    button(w, restore, L"Вернуть как было");
    button(w, desktop, L"Стол Optima");
    if (!w[desktop]) return false;
    add(w, placement, L"STATIC", L"", SS_NOPREFIX);
    if (w.isBook) {
        add(w, heading, L"STATIC", L"Критерии приёмки", SS_NOPREFIX);
        add(w, hint, L"STATIC", L"Одна строка — один критерий. Ctrl+Z — отменить правку.", SS_NOPREFIX);
        constexpr DWORD editor = WS_TABSTOP | WS_VSCROLL | ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL;
        add(w, document, L"EDIT", example, editor | ES_WANTRETURN, WS_EX_CLIENTEDGE);
        add(w, version, L"STATIC", L"", SS_NOPREFIX);
        button(w, tool, L"Подключить проверку");
        button(w, check, L"Проверить требования");
        add(w, report, L"EDIT", offline, editor | ES_READONLY, WS_EX_CLIENTEDGE);
        button(w, deny, L"Не разрешать");
        button(w, allow, L"Разрешить один раз");
        button(w, withdraw, L"Отозвать доступ");
        for (const auto child : w.controls) if (!child) return false;
        SendMessageW(w[document], EM_SETLIMITTEXT, 16000, 0);
        SendMessageW(w[document], EM_SETMODIFY, FALSE, 0);
        w.lastFocus = w[document];
    } else {
        add(w, heading, L"STATIC", L"К оплате: 5 100 ₽", SS_NOPREFIX);
        add(w, hint, L"STATIC", L"Срок оплаты: до 10 января", SS_NOPREFIX);
        add(w, report, L"STATIC", L"Демонстрационная квитанция. Это пример, не счёт к оплате.", SS_NOPREFIX);
        if (!w[side] || !w[restore] || !w[placement] || !w[heading] || !w[hint] || !w[report]) return false;
        w.lastFocus = w[side];
    }
    return true;
}

void freeFonts(Window& w) {
    for (const auto font : {w.body, w.title, w.amount}) if (font) DeleteObject(reinterpret_cast<HGDIOBJ>(font));
}

void scaleFonts(Window& w) {
    LOGFONTW spec{};
    NONCLIENTMETRICSW metrics{};
    metrics.cbSize = sizeof(metrics);
    if (SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, sizeof(metrics), &metrics, 0, w.dpi)) {
        spec = metrics.lfMessageFont;
    } else {
        lstrcpynW(spec.lfFaceName, L"Segoe UI", LF_FACESIZE);
    }
    spec.lfHeight = -w.px(15);
    const auto body = CreateFontIndirectW(&spec);
    spec.lfWeight = FW_SEMIBOLD;
    spec.lfHeight = -w.px(22);
    const auto title = CreateFontIndirectW(&spec);
    spec.lfHeight = -w.px(34);
    const auto amount = w.isBook ? nullptr : CreateFontIndirectW(&spec);
    for (int id = side; id < count; ++id) {
        if (const auto child = w[static_cast<Control>(id)]) {
            const auto font = id == heading ? (w.isBook ? title : amount) :
                (!w.isBook && id == hint ? title : body);
            const auto param = font ? reinterpret_cast<WPARAM>(font) :
                reinterpret_cast<WPARAM>(GetStockObject(DEFAULT_GUI_FONT));
            SendMessageW(child, WM_SETFONT, param, TRUE);
        }
    }
    freeFonts(w);
    w.body = body;
    w.title = title;
    w.amount = amount;
    if (w.isBook) {
        for (const auto id : {document, report}) {
            SendMessageW(w[id], EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, MAKELPARAM(w.px(6), w.px(6)));
        }
    }
}

void layout(Window& w) {
    RECT client{};
    GetClientRect(w.handle, &client);
    const int margin = w.px(16), gap = w.px(8), row = w.px(32);
    const int width = std::max(0, static_cast<int>(client.right) - 2 * margin);
    const int half = std::max(0, (width - gap) / 2);
    const auto move = [&](Control id, int x, int y, int cx, int cy) {
        MoveWindow(w[id], x, y, std::max(0, cx), std::max(0, cy), TRUE);
    };
    const auto full = [&](Control id, int y, int height) { move(id, margin, y, width, height); };
    const auto split = [&](Control left, Control right, int y) {
        move(left, margin, y, half, row);
        move(right, margin + half + gap, y, width - half - gap, row);
    };
    const int unit = std::max(0, width - gap * 2);
    const int primary = unit / 4, back = unit * 41 / 100;
    move(side, margin, margin, primary, row);
    move(restore, margin + primary + gap, margin, back, row);
    move(desktop, margin + primary + back + gap * 2, margin, unit-primary-back, row);
    full(placement, w.px(53), w.px(37));
    if (!w.isBook) {
        full(heading, w.px(98), w.px(48));
        full(hint, w.px(151), w.px(34));
        full(report, w.px(199), w.px(64));
        return;
    }
    const int height = client.bottom;
    const bool compact = height < w.px(460);
    const int headingY = w.px(compact ? 90 : 98);
    full(heading, headingY, w.px(29));
    full(hint, headingY + w.px(30), w.px(37));
    const int bottom = std::max(w.px(310), height - margin);
    const int actionY = bottom - row;
    const int reportBottom = actionY - gap;
    const int reportHeight = compact ? w.px(63) : std::clamp(height / 6, w.px(76), w.px(122));
    const int reportY = reportBottom - reportHeight;
    const int toolY = reportY - row - gap;
    const int versionY = toolY - w.px(27);
    const int editY = headingY + w.px(68);
    full(document, editY, versionY - gap - editY);
    full(version, versionY, w.px(23));
    split(tool, check, toolY);
    full(report, reportY, reportHeight);
    split(deny, allow, actionY);
    move(withdraw, margin, actionY, half, row);
}

void refreshPair(App& app, const wchar_t* notice = nullptr) {
    const bool active = app.pair.active();
    const bool both = app.receipt.handle && app.book.handle;
    const auto text = notice ? notice : active ? L"Окна временно расположены рядом." :
        both ? L"Окна открыты отдельно." : L"Второе окно закрыто.";
    for (auto* w : {&app.receipt, &app.book}) {
        if (!w->handle) continue;
        const auto focus = GetFocus();
        EnableWindow((*w)[restore], active);
        EnableWindow((*w)[side], !active && both);
        if (focus == (*w)[side] && (active || !both)) {
            SetFocus(active ? (*w)[restore] : w->isBook ? (*w)[document] : w->handle);
        } else if (focus == (*w)[restore] && !active) {
            SetFocus(both ? (*w)[side] : w->isBook ? (*w)[document] : w->handle);
        }
        SetWindowTextW((*w)[placement], text);
    }
}

const wchar_t* layoutNotice(optima::LayoutResult result, bool attaching) {
    switch (result) {
    case optima::LayoutResult::ok: return nullptr;
    case optima::LayoutResult::unavailable:
        return attaching ? L"Проверьте, что оба окна доступны и на экране достаточно места." : L"Сейчас прежнее расположение нельзя вернуть.";
    case optima::LayoutResult::rolledBack:
        return attaching ? L"Рядом не удалось. Положение окон восстановлено."
                         : L"Возврат не удался. Попытка отменена.";
    case optima::LayoutResult::incomplete:
        return L"Восстановление неполное. Нажмите «Вернуть как было» ещё раз.";
    }
    return nullptr;
}

std::wstring versionOf(const App& app) { return std::to_wstring(app.review.version()); }

void refreshReview(App& app, const std::wstring& status) {
    auto& w = app.book;
    const auto focus = GetFocus();
    const bool confirming = app.phase == Phase::confirmation;
    const bool pending = app.phase == Phase::pending;
    const auto label = L"Версия " + versionOf(app) + L" · Правки только в памяти";
    SetWindowTextW(w[version], label.c_str());
    SetWindowTextW(w[tool], app.connected ? L"Снять проверку" : L"Подключить проверку");
    const bool canCheck = app.connected && app.phase == Phase::idle;
    EnableWindow(w[check], canCheck);
    if ((!confirming && (focus == w[deny] || focus == w[allow])) ||
        (!pending && focus == w[withdraw]) || (!canCheck && focus == w[check])) {
        SetFocus(canCheck ? w[check] : w[report]);
    }
    SetWindowTextW(w[report], status.c_str());
    ShowWindow(w[deny], confirming ? SW_SHOWNA : SW_HIDE);
    ShowWindow(w[allow], confirming ? SW_SHOWNA : SW_HIDE);
    ShowWindow(w[withdraw], pending ? SW_SHOWNA : SW_HIDE);
}

void clearRun(App& app) {
    if (app.timer) KillTimer(app.book.handle, std::exchange(app.timer, 0));
    app.snapshot.reset();
    app.phase = Phase::idle;
}

void cancelReview(App& app, const wchar_t* status) {
    app.review.revoke();
    clearRun(app);
    refreshReview(app, status);
}

void edited(App& app) {
    const bool interrupted = app.phase != Phase::idle;
    app.review.edit();
    clearRun(app);
    refreshReview(app, !app.connected ? offline : interrupted
        ? L"Книга изменена. Старый запрос отменён. Для новой версии запросите проверку снова."
        : L"Книга изменена. Проверку текущей версии можно запросить заново.");
}

std::optional<std::wstring> readDocument(HWND editor) {
    SetLastError(ERROR_SUCCESS);
    const int length = GetWindowTextLengthW(editor);
    if (length == 0 && GetLastError() != ERROR_SUCCESS) return std::nullopt;
    std::wstring text(static_cast<std::size_t>(length) + 1, L'\0');
    SetLastError(ERROR_SUCCESS);
    const int copied = GetWindowTextW(editor, text.data(), length + 1);
    if (copied == 0 && (length != 0 || GetLastError() != ERROR_SUCCESS)) return std::nullopt;
    text.resize(static_cast<std::size_t>(copied));
    return text;
}

void permit(App& app) {
    if (app.phase != Phase::confirmation || !app.connected) return;
    auto text = readDocument(app.book[document]); // The only read of the live document.
    if (!text) {
        cancelReview(app, L"Не удалось прочитать редактор. Снимок не создан; запросите проверку заново.");
        return;
    }
    auto granted = app.review.allow(std::move(*text));
    if (!granted) {
        cancelReview(app, L"Снимок не создан. Запросите проверку текущей версии заново.");
        return;
    }
    if (app.lastTimer != (std::numeric_limits<UINT_PTR>::max)()) {
        const auto id = ++app.lastTimer; // A cancelled timer message must never match another run.
        if (SetTimer(app.book.handle, id, 1600, nullptr)) app.timer = id;
    }
    if (!app.timer) {
        cancelReview(app, L"Не удалось отложить проверку. Разрешение отозвано; можно повторить.");
        return;
    }
    app.snapshot.emplace(std::move(*granted));
    app.timerVersion = app.review.version();
    app.phase = Phase::pending;
    refreshReview(app, L"Снимок версии " + versionOf(app) + L" разрешён один раз. До ответа доступ можно отозвать.");
}

void finishReview(App& app, UINT_PTR id) {
    if (app.closing || app.phase != Phase::pending || id == 0 || id != app.timer || !app.snapshot) return;
    if (app.timerVersion != app.review.version()) {
        cancelReview(app, L"Снимок устарел. Запросите проверку текущей версии заново.");
        return;
    }
    KillTimer(app.book.handle, std::exchange(app.timer, 0));
    const auto result = app.review.finish(*app.snapshot);
    clearRun(app);
    if (!result) {
        cancelReview(app, L"Ответ не принят. Запросите проверку текущей версии заново.");
        return;
    }
    std::wstring display = L"Результат снимка версии " + versionOf(app) + L" · Разовый доступ завершён.\r\n";
    for (std::size_t i = 0; i < result->size(); ++i) {
        if ((*result)[i] == L'\n' && (i == 0 || (*result)[i - 1] != L'\r')) display += L'\r';
        display += (*result)[i];
    }
    refreshReview(app, display);
}

HWND createWindow(Window& w, const RECT& work);

void quitIfEmpty(void* context) {
    auto& app = *static_cast<App*>(context);
    if (!app.book.handle && !app.receipt.handle && !app.desk.handle) app.platform.quit();
}

bool bring(App& app, HWND root, HWND focus) {
    if (!root || !focus || !IsWindow(root) || !IsChild(root,focus) || !IsWindowEnabled(focus)) return false;
    auto& os=app.platform;
    if (os.iconic(root)) os.show(root,SW_RESTORE);
    else if (!os.visible(root)) os.show(root,SW_SHOWNORMAL);
    if (!os.visible(root) || os.iconic(root)) return false;
    if (os.active()!=root) os.activate(root);
    if (os.active()!=root) return false;
    SetFocus(focus);
    return GetFocus()==focus;
}

HWND workTarget(Window& w) {
    if (w.lastFocus && w.lastFocus!=w[desktop] && w.lastFocus!=w[allow] &&
        IsChild(w.handle,w.lastFocus) && IsWindowEnabled(w.lastFocus) && w.app->controlVisible(w.lastFocus))
        return w.lastFocus;
    if (w.isBook) return w[document];
    return w.app->pair.active() ? w[restore] : IsWindowEnabled(w[side]) ? w[side] : w[desktop];
}

void deskClosed(void* context,bool hadFocus) {
    auto& app=*static_cast<App*>(context);
    auto* caller=std::exchange(app.deskCaller,nullptr);
    if (hadFocus && caller && caller->handle && !app.closing && app.platform.visible(caller->handle) &&
        !app.platform.iconic(caller->handle)) bring(app,caller->handle,workTarget(*caller));
    quitIfEmpty(context);
}

bool openFromDesk(void* context, bool isBook) {
    auto& app = *static_cast<App*>(context);
    if (app.closing || !app.desk.handle) return false;
    auto& w = isBook ? app.book : app.receipt;
    // These are synchronous, role-based shortcuts; never cache a document HWND in the desk.
    if (!w.handle) {
        MONITORINFO m{}; m.cbSize=sizeof(m);
        if (!GetMonitorInfoW(MonitorFromWindow(app.desk.handle,MONITOR_DEFAULTTONEAREST),&m)) return false;
        w = Window{&app,isBook};
        if (isBook) {
            app.connected=false;
            app.review=optima::Review{};
            // Deliberately keep lastTimer across document lifetimes.
        }
        if (!createWindow(w,m.rcWork)) return false;
        refreshPair(app);
    }
    return bring(app,w.handle,workTarget(w));
}

bool openDesk(Window& w) {
    auto& app = *w.app;
    if (!app.desk.handle) {
        MONITORINFO m{}; m.cbSize=sizeof(m);
        if (!GetMonitorInfoW(MonitorFromWindow(w.handle,MONITOR_DEFAULTTONEAREST),&m) ||
            !app.desk.create(app.instance,m.rcWork,&app,openFromDesk,deskClosed,app.controlVisible)) return false;
    }
    if (!bring(app,app.desk.handle,app.desk.returnTarget(w.isBook))) return false;
    app.deskCaller=&w;
    return true;
}

SIZE documentMinimum(bool book,UINT dpi) {
    RECT min{0,0,MulDiv(book ? 390 : 330,dpi,96),MulDiv(book ? 460 : 275,dpi,96)};
    AdjustWindowRectExForDpi(&min,windowStyle,FALSE,0,dpi);
    return {min.right-min.left,min.bottom-min.top};
}

void invoke(Window& w, Control id) {
    auto& app = *w.app;
    if (app.closing) return;
    switch (id) {
    case desktop:
        if (!openDesk(w)) SetWindowTextW(w[placement],L"Не удалось активировать стол Optima.");
        break;
    case side: {
        const auto other = w.isBook ? app.receipt.handle : app.book.handle;
        if (other && !app.pair.active()) {
            // Capture the live editor, not the command button disabled by refreshPair.
            if (w.isBook) SetFocus(w[document]);
            const auto result = app.pair.attach(w.handle, other, documentMinimum(!w.isBook,GetDpiForWindow(w.handle)));
            refreshPair(app, layoutNotice(result, true));
        }
        break;
    }
    case restore:
        if (app.pair.active()) {
            const bool fromReceipt = app.pair.origin() == app.receipt.handle;
            const auto result = app.pair.release();
            refreshPair(app, layoutNotice(result, false));
            // The receipt's return target becomes enabled only after refreshPair.
            if (fromReceipt && result == optima::LayoutResult::ok) SetFocus(app.receipt[side]);
        }
        break;
    case tool:
        if (app.connected) {
            app.connected = false;
            cancelReview(app, L"Проверка снята, доступ отозван. Книга не изменена.");
        } else {
            app.connected = true;
            refreshReview(app, ready);
        }
        break;
    case check:
        if (app.connected && app.phase == Phase::idle) {
            if (app.review.request()) {
                app.phase = Phase::confirmation;
                refreshReview(app, L"Разрешить только снимок текущей версии " + versionOf(app) +
                    L"? Текст будет прочитан только после отдельного согласия.");
                SetFocus(w[deny]);
            } else {
                refreshReview(app, L"Запрос не принят. Попробуйте снова.");
            }
        }
        break;
    case deny:
        if (app.phase == Phase::confirmation) cancelReview(app, L"Разрешение не выдано. Текст не прочитан.");
        break;
    case allow: permit(app); break;
    case withdraw:
        if (app.phase == Phase::pending) cancelReview(app, L"Доступ отозван. Ответ этого запуска не будет показан.");
        break;
    default: break;
    }
}

void closeWindow(Window& w) {
    auto& app = *w.app;
    if (app.closing) return;
    app.closing = true;
    if (w.isBook && SendMessageW(w[document], EM_GETMODIFY, 0, 0) &&
        !app.platform.confirm(w.handle)) {
        app.closing = false;
        return;
    }
    const wchar_t* notice = nullptr;
    if (app.pair.active()) {
        const auto result = app.pair.release(w.handle);
        notice = layoutNotice(result, false);
        if (app.pair.active()) {
            refreshPair(app, notice);
            app.closing = false;
            return;
        }
    }
    if (w.isBook) {
        app.bookReady = false;
        app.review.revoke();
        clearRun(app);
    }
    DestroyWindow(w.handle);
    app.closing = false;
    refreshPair(app, notice);
    quitIfEmpty(&app);
}

LRESULT CALLBACK procedure(HWND hwnd, UINT message, WPARAM wp, LPARAM lp) {
    if (message == WM_NCCREATE) {
        const auto data = reinterpret_cast<const CREATESTRUCTW*>(lp);
        auto* w = static_cast<Window*>(data->lpCreateParams);
        w->handle = hwnd;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(w));
    }
    auto* w = reinterpret_cast<Window*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    if (!w) return DefWindowProcW(hwnd, message, wp, lp);
    auto& app = *w->app;
    switch (message) {
    case WM_CREATE:
        if (!createControls(*w)) return -1;
        w->dpi = GetDpiForWindow(hwnd);
        scaleFonts(*w);
        layout(*w);
        if (w->isBook) {
            refreshReview(app, offline);
            app.bookReady = true;
        }
        return 0;
    case WM_SIZE:
        if (wp != SIZE_MINIMIZED && (*w)[report]) layout(*w);
        return 0;
    case WM_DPICHANGED: {
        w->dpi = HIWORD(wp);
        scaleFonts(*w);
        const auto& rect = *reinterpret_cast<const RECT*>(lp);
        SetWindowPos(hwnd, nullptr, rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE);
        if ((*w)[report]) layout(*w);
        return 0;
    }
    case WM_GETMINMAXINFO: {
        const auto min = documentMinimum(w->isBook,GetDpiForWindow(hwnd));
        auto& info = *reinterpret_cast<MINMAXINFO*>(lp);
        info.ptMinTrackSize={min.cx,min.cy};
        return 0;
    }
    case WM_ACTIVATE:
        if (LOWORD(wp) == WA_INACTIVE && IsChild(hwnd, GetFocus())) w->lastFocus = GetFocus();
        break;
    case WM_SETFOCUS:
        if (w->lastFocus && IsWindowVisible(w->lastFocus) && IsWindowEnabled(w->lastFocus)) {
            SetFocus(w->lastFocus);
        } else if (w->isBook && (*w)[document]) {
            SetFocus((*w)[document]);
        } else if ((*w)[restore] && IsWindowEnabled((*w)[restore])) {
            SetFocus((*w)[restore]);
        } else if ((*w)[side] && IsWindowEnabled((*w)[side])) {
            SetFocus((*w)[side]);
        }
        return 0;
    case WM_COMMAND: {
        const int id = LOWORD(wp);
        const auto from = reinterpret_cast<HWND>(lp);
        if (id >= side && id < count && from && from == (*w)[static_cast<Control>(id)]) {
            if (w->isBook && id == document && HIWORD(wp) == EN_CHANGE && app.bookReady) edited(app);
            if (HIWORD(wp) == BN_CLICKED && IsWindowEnabled(from) && app.controlVisible(from)) {
                invoke(*w, static_cast<Control>(id));
            }
        }
        return 0;
    }
    case WM_TIMER:
        if (w->isBook) finishReview(app, wp);
        return 0;
    case WM_CTLCOLORSTATIC:
        SetTextColor(reinterpret_cast<HDC>(wp), GetSysColor(COLOR_WINDOWTEXT));
        SetBkColor(reinterpret_cast<HDC>(wp), GetSysColor(COLOR_WINDOW));
        return reinterpret_cast<LRESULT>(GetSysColorBrush(COLOR_WINDOW));
    case WM_CLOSE: closeWindow(*w); return 0;
    case WM_NCDESTROY:
        if (app.deskCaller==w) app.deskCaller=nullptr;
        freeFonts(*w);
        w->handle = nullptr;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        break;
    }
    return DefWindowProcW(hwnd, message, wp, lp);
}

bool routeInput(App& app, const MSG& msg) {
    const auto root = GetAncestor(msg.hwnd, GA_ROOT);
    if (root && root == app.desk.handle) {
        const unsigned bit=msg.wParam==VK_RETURN ? 1u : msg.wParam==VK_SPACE ? 2u : 0u;
        if (msg.message==WM_KEYUP) app.activationKeys &= ~bit;
        if (bit && msg.message==WM_KEYDOWN && (msg.lParam&0x40000000L) && (app.activationKeys&bit)) return true;
        const bool modified=msg.message==WM_KEYDOWN && (msg.wParam==VK_TAB || msg.wParam==VK_F10);
        const bool consumed=app.desk.route(msg,modified && app.platform.shiftDown());
        if (consumed && msg.message==WM_KEYDOWN) app.activationKeys |= bit;
        return consumed;
    }
    Window* w = root && root == app.book.handle ? &app.book :
        root && root == app.receipt.handle ? &app.receipt : nullptr;
    if (!w) return false;
    const auto key = msg.wParam;
    if (msg.message == WM_KEYDOWN && key == VK_TAB) {
        SendMessageW(root, WM_CHANGEUISTATE, MAKEWPARAM(UIS_CLEAR, UISF_HIDEFOCUS), 0);
        const auto current = IsChild(root, msg.hwnd) ? msg.hwnd : nullptr;
        if (const auto next = GetNextDlgTabItem(root, current, GetKeyState(VK_SHIFT) < 0)) SetFocus(next);
        return true;
    }
    if (msg.message == WM_KEYDOWN && key == VK_ESCAPE && w->isBook && app.phase == Phase::confirmation) {
        invoke(*w, deny);
        return true;
    }
    if ((msg.message == WM_LBUTTONDOWN || msg.message == WM_LBUTTONDBLCLK) && w->isBook && app.phase == Phase::pending) {
        // Do not wait for the up/click: the timer can fire while held.
        if (msg.hwnd == (*w)[withdraw]) { invoke(*w, withdraw); return true; }
        if (msg.hwnd == (*w)[tool]) { invoke(*w, tool); return true; }
    }
    if ((msg.message != WM_KEYDOWN && msg.message != WM_KEYUP) || (key != VK_RETURN && key != VK_SPACE)) return false;
    const unsigned bit = key == VK_RETURN ? 1u : 2u;
    if (msg.message == WM_KEYUP) {
        const bool consumed = (app.activationKeys & bit) != 0;
        app.activationKeys &= ~bit;
        return consumed;
    }
    const bool repeat = (msg.lParam & 0x40000000L) != 0;
    if (!repeat) app.activationKeys &= ~bit;
    if ((app.activationKeys & bit) != 0) return true;
    for (const auto id : {side, restore, desktop, tool, check, deny, allow, withdraw}) {
        if (msg.hwnd == (*w)[id] && IsWindowEnabled(msg.hwnd) && app.controlVisible(msg.hwnd)) {
            if (!repeat) {
                app.activationKeys |= bit;
                SendMessageW(root, WM_CHANGEUISTATE, MAKEWPARAM(UIS_CLEAR, UISF_HIDEFOCUS), 0);
                invoke(*w, id);
            }
            return true;
        }
    }
    return false;
}

HWND createWindow(Window& w, const RECT& work) {
    const auto dpi = GetDpiForSystem();
    const auto scale = [dpi](int value) { return MulDiv(value, static_cast<int>(dpi), 96); };
    RECT bounds{0, 0, scale(w.isBook ? 570 : 430), scale(w.isBook ? 555 : 320)};
    AdjustWindowRectExForDpi(&bounds, windowStyle, FALSE, 0, dpi);
    const LONG width = std::min(work.right - work.left, bounds.right - bounds.left);
    const LONG height = std::min(work.bottom - work.top, bounds.bottom - bounds.top);
    const LONG x = w.isBook ? std::max(work.left, work.right - width - scale(24)) :
        std::min(work.left + scale(24), work.right - width);
    const LONG y = std::min(work.top + scale(w.isBook ? 56 : 32), work.bottom - height);
    return CreateWindowExW(0, windowClass, w.isBook ? L"Требования — демо-книга · Optima Desktop" :
        L"Квитанция — пример · Optima Desktop", windowStyle, x, y, width, height,
        nullptr, nullptr, w.app->instance, &w);
}
} // namespace
