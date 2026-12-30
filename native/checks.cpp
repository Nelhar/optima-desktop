#include "ui.hpp"
#include <cstdio>
#include <cstdlib>

using namespace optima;
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr,"FAIL %d: %s\n",__LINE__,#x); std::exit(1); } } while(false)

static void permissions() {
    Review book, neighbor;
    CHECK(!book.allow(L"без запроса"));
    CHECK(book.request());
    book.revoke();
    CHECK(!book.allow(L"отказ"));
    CHECK(book.request());
    book.edit();
    CHECK(!book.allow(L"версия изменилась"));
    CHECK(book.request() && !book.request());
    auto old = book.allow(L"первый");
    CHECK(old && !book.allow(L"повтор") && !book.request());
    CHECK(neighbor.request());
    auto other = neighbor.allow(L"первая\r\n \t\r\nтретья");
    CHECK(other && !neighbor.finish(*old));
    book.revoke();
    CHECK(!book.finish(*old));
    auto issue = neighbor.finish(*other);
    CHECK(issue && issue->find(L"2") != std::wstring::npos && !neighbor.finish(*other));
    CHECK(book.request());
    auto job = book.allow(L"устарело");
    const auto revision = book.version();
    book.edit();
    CHECK(job && book.version() == revision + 1 && !book.finish(*job));
    CHECK(book.request());
    auto fresh = book.allow(L"готово");
    CHECK(fresh && !book.finish(*job) && !book.finish(*old));
    auto ok = book.finish(*fresh);
    CHECK(ok && ok->find(L"Нет пустых") != std::wstring::npos && !book.finish(*fresh));
    Review reopened;
    CHECK(reopened.request());
    auto next = reopened.allow(L"");
    CHECK(next && !reopened.finish(*other));
    auto blank=reopened.finish(*next);
    CHECK(blank && blank->find(L"1") != std::wstring::npos);
    std::puts("PASS one-shot consent, decline, edit, revoke, stale/duplicate/cross-window replies, blank rows");
}

static void rollback() {
    LayoutTransaction<int> tx;
    int positions[2]{3,8};
    auto place = [&](int i){positions[i]=20+i;return i==0;}; // second fails after side effect
    auto restore = [&](int i, int old){positions[i]=old;return true;};
    CHECK(tx.begin(3,8,place,restore)==LayoutResult::rolledBack);
    CHECK(!tx.active() && positions[0]==3 && positions[1]==8);
    auto failFirst = [&](int i, int old){return i!=0 && restore(i,old);};
    CHECK(tx.begin(3,8,place,failFirst)==LayoutResult::incomplete);
    CHECK(tx.active() && positions[0]==20 && positions[1]==8);
    CHECK(tx.begin(20,8,place,restore)==LayoutResult::unavailable);
    CHECK(tx.release(restore)==LayoutResult::ok && positions[0]==3 && !tx.active());
    CHECK(tx.release(restore)==LayoutResult::unavailable);
    std::puts("PASS second placement failure, partial rollback, retry without snapshot overwrite");
}

static RECT bounds(HWND w) { RECT r{}; CHECK(GetWindowRect(w,&r)); return r; }
static void ownWindows() {
    auto make = [](int offset) {
        return CreateWindowExW(WS_EX_TOOLWINDOW,L"STATIC",L"Test only",WS_OVERLAPPEDWINDOW,
            offset,offset,320,240,nullptr,nullptr,GetModuleHandleW(nullptr),nullptr);
    };
    HWND a=make(8), b=make(32), third=make(64);
    CHECK(a && b && third && !IsWindowVisible(a) && !IsWindowVisible(b));
    HWND edit=CreateWindowExW(0,L"EDIT",L"draft",WS_CHILD|WS_VISIBLE|ES_AUTOHSCROLL,
        0,0,180,28,a,nullptr,GetModuleHandleW(nullptr),nullptr);
    CHECK(edit);
    SetFocus(edit);
    CHECK(GetFocus()==edit);
    SendMessageW(edit,EM_SETSEL,1,4);
    auto originalA=bounds(a), originalB=bounds(b), originalThird=bounds(third);
    WindowPair pair;
    CHECK(pair.attach(a,a)==LayoutResult::unavailable);
    CHECK(pair.attach(a,edit)==LayoutResult::unavailable);
    CHECK(pair.attach(a,b)==LayoutResult::ok && pair.active());
    CHECK(pair.attach(a,third)==LayoutResult::unavailable);
    auto left=bounds(a),right=bounds(b);
    CHECK(left.right<=right.left && left.top==right.top && left.bottom==right.bottom);
    CHECK(GetFocus()==edit && SendMessageW(edit,EM_GETSEL,0,0)==MAKELONG(1,4));
    SendMessageW(edit,EM_REPLACESEL,TRUE,reinterpret_cast<LPARAM>(L"NEW"));
    SendMessageW(edit,EM_SETSEL,1,3);
    SetFocus(b); CHECK(GetFocus()==b);
    CHECK(pair.release(third)==LayoutResult::unavailable && pair.active());
    CHECK(pair.release()==LayoutResult::ok && !pair.active());
    auto afterA=bounds(a), afterB=bounds(b), afterThird=bounds(third);
    CHECK(EqualRect(&afterA,&originalA) && EqualRect(&afterB,&originalB) && EqualRect(&afterThird,&originalThird));
    wchar_t text[32]{};
    GetWindowTextW(edit,text,32);
    CHECK(std::wstring(text)==L"dNEWt" && GetFocus()==edit && SendMessageW(edit,EM_GETSEL,0,0)==MAKELONG(1,3));
    CHECK(SendMessageW(edit,EM_UNDO,0,0));
    GetWindowTextW(edit,text,32); CHECK(std::wstring(text)==L"draft");
    CHECK(pair.attach(a,b)==LayoutResult::ok);
    CHECK(pair.release(b)==LayoutResult::ok && DestroyWindow(b));
    afterA=bounds(a); CHECK(EqualRect(&afterA,&originalA) && !IsWindow(b) && IsWindow(edit));
    CHECK(!IsWindowVisible(a) && !IsWindowVisible(third));
    CHECK(DestroyWindow(a) && DestroyWindow(third));
    std::puts("PASS hidden Win32 HWND: arrangement, exact restore, EDIT text/selection/focus/undo, close, third window");
}
static LRESULT CALLBACK refuseOnce(HWND w,UINT message,WPARAM wp,LPARAM lp) {
    if (message==WM_GETMINMAXINFO && GetWindowLongPtrW(w,GWLP_USERDATA)==2) {
        reinterpret_cast<MINMAXINFO*>(lp)->ptMinTrackSize={30000,30000};
        return 0;
    }
    if (message==WM_WINDOWPOSCHANGING && GetWindowLongPtrW(w,GWLP_USERDATA)==1) {
        auto* p=reinterpret_cast<WINDOWPOS*>(lp);
        if (!(p->flags&SWP_NOSIZE)) {
            --p->cx; // OS reports success, but the client accepts a different rectangle
            SetWindowLongPtrW(w,GWLP_USERDATA,0);
        }
    }
    return DefWindowProcW(w,message,wp,lp);
}
static void rejectedSize() {
    WNDCLASSW cls{}; cls.hInstance=GetModuleHandleW(nullptr);cls.lpfnWndProc=refuseOnce;
    cls.lpszClassName=L"Optima.Test.RefuseOnce"; CHECK(RegisterClassW(&cls));
    auto make=[&](int n){return CreateWindowExW(WS_EX_TOOLWINDOW,cls.lpszClassName,L"",
        WS_OVERLAPPEDWINDOW,n,n,300,220,nullptr,nullptr,cls.hInstance,nullptr);};
    HWND a=make(5),b=make(15); CHECK(a&&b);
    auto savedA=bounds(a),savedB=bounds(b); WindowPair pair;
    for (auto oversized:{a,b}) {
        SetWindowLongPtrW(oversized,GWLP_USERDATA,2);
        CHECK(pair.attach(a,b)==LayoutResult::unavailable && !pair.active());
        auto x=bounds(a),y=bounds(b);
        CHECK(EqualRect(&savedA,&x) && EqualRect(&savedB,&y));
        SetWindowLongPtrW(oversized,GWLP_USERDATA,0);
    }
    SetWindowLongPtrW(b,GWLP_USERDATA,1);
    CHECK(pair.attach(a,b)==LayoutResult::rolledBack && !pair.active());
    auto actualA=bounds(a),actualB=bounds(b);
    CHECK(EqualRect(&savedA,&actualA) && EqualRect(&savedB,&actualB));
    CHECK(pair.attach(a,b)==LayoutResult::ok);
    SetWindowLongPtrW(a,GWLP_USERDATA,1);
    CHECK(pair.release()==LayoutResult::incomplete && pair.active());
    CHECK(pair.release()==LayoutResult::ok && !pair.active());
    actualA=bounds(a); actualB=bounds(b);
    CHECK(EqualRect(&savedA,&actualA) && EqualRect(&savedB,&actualB));
    CHECK(pair.attach(a,b)==LayoutResult::ok);
    SetWindowLongPtrW(a,GWLP_USERDATA,1);
    CHECK(pair.release(b)==LayoutResult::incomplete && pair.active());
    // Closing was cancelled. A normal retry must restore both live windows.
    CHECK(pair.release()==LayoutResult::ok && !pair.active());
    actualA=bounds(a); actualB=bounds(b);
    CHECK(EqualRect(&savedA,&actualA) && EqualRect(&savedB,&actualB));
    CHECK(DestroyWindow(a)&&DestroyWindow(b)&&UnregisterClassW(cls.lpszClassName,cls.hInstance));
    std::puts("PASS Win32 refused geometry: measured mismatch, rollback and recovery");
}
static void clickButton(Window& w, Control id) {
    CHECK(IsWindowEnabled(w[id]) && (GetWindowLongPtrW(w[id],GWL_STYLE)&WS_VISIBLE));
    SetFocus(w[id]); CHECK(GetFocus()==w[id]);
    SendMessageW(w[id],BM_CLICK,0,0);
}
static void hiddenUi() {
    App app(GetModuleHandleW(nullptr));
    // Both roots stay hidden. Check the actual control's own visibility bit instead.
    app.controlVisible=[](HWND child) {
        return !IsWindowVisible(GetAncestor(child,GA_ROOT)) && (GetWindowLongPtrW(child,GWL_STYLE)&WS_VISIBLE);
    };
    WNDCLASSW cls{}; cls.hInstance=app.instance; cls.lpfnWndProc=procedure;
    cls.lpszClassName=windowClass; CHECK(RegisterClassW(&cls));
    RECT work{0,0,1180,720}; auto& book=app.book;
    CHECK(createWindow(app.receipt,work) && createWindow(book,work));
    refreshPair(app);
    CHECK(!IsWindowVisible(book.handle) && !IsWindowVisible(app.receipt.handle));
    SetFocus(book[document]); SendMessageW(book[document],EM_SETSEL,1,5);
    clickButton(book,side);
    CHECK(app.pair.active());
    clickButton(app.receipt,restore);
    CHECK(!app.pair.active() && GetFocus()==book[document]);
    CHECK(SendMessageW(book[document],EM_GETSEL,0,0)==MAKELONG(1,5));
    const UINT orderFlags=SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|SWP_NOOWNERZORDER;
    CHECK(SetWindowPos(book.handle,app.receipt.handle,0,0,0,0,orderFlags));
    clickButton(app.receipt,side); CHECK(app.pair.active());
    CHECK(SetWindowPos(app.receipt.handle,book.handle,0,0,0,0,orderFlags));
    CHECK(GetWindow(app.receipt.handle,GW_HWNDPREV)==book.handle);
    clickButton(book,restore);
    CHECK(!app.pair.active() && GetFocus()==app.receipt[side]);
    CHECK(GetWindow(book.handle,GW_HWNDPREV)==app.receipt.handle);
    clickButton(book,tool);
    MSG key{}; key.message=WM_KEYDOWN; key.wParam=VK_RETURN; key.hwnd=book[check];
    SetFocus(key.hwnd); CHECK(routeInput(app,key) && GetFocus()==book[deny]);
    key.hwnd=book[allow]; key.lParam=0x40000000L; SetFocus(key.hwnd);
    CHECK(routeInput(app,key));
    CHECK(!app.snapshot && !app.timer && app.phase==Phase::confirmation);
    key.message=WM_KEYUP; CHECK(routeInput(app,key));
    key.message=WM_KEYDOWN; key.lParam=1;
    CHECK(routeInput(app,key) && app.snapshot && app.timer);
    key.message=WM_KEYUP; key.hwnd=GetFocus(); CHECK(routeInput(app,key));
    auto old=app.timer; MSG press{}; press.hwnd=book[withdraw]; press.message=WM_LBUTTONDOWN;
    CHECK(routeInput(app,press)); CHECK(!app.snapshot && !app.timer);
    clickButton(book,check); clickButton(book,allow);
    CHECK(app.timer && app.timer!=old);
    SendMessageW(book.handle,WM_TIMER,old,0);
    CHECK(app.phase==Phase::pending && app.snapshot);
    old=app.timer; auto before=app.review.version();
    SendMessageW(book[document],EM_REPLACESEL,TRUE,reinterpret_cast<LPARAM>(L"test"));
    CHECK(app.review.version()>before && !app.snapshot && !app.timer);
    SendMessageW(book.handle,WM_TIMER,old,0);
    auto status=readDocument(book[report]);
    CHECK(app.phase==Phase::idle && status && status->find(L"Результат")==std::wstring::npos);
    clickButton(book,check); clickButton(book,allow); CHECK(app.timer);
    SendMessageW(book.handle,WM_TIMER,app.timer,0);
    auto answer=readDocument(book[report]);
    CHECK(!app.snapshot && !app.timer && answer && answer->find(L"строка 2")!=std::wstring::npos);
    CHECK(!IsWindowVisible(book.handle) && !IsWindowVisible(app.receipt.handle));
    auto saved=bounds(book.handle);
    clickButton(book,side); CHECK(app.pair.active());
    SendMessageW(app.receipt.handle,WM_CLOSE,0,0);
    auto returned=bounds(book.handle);
    CHECK(!app.receipt.handle && !app.pair.active() && EqualRect(&returned,&saved));
    CHECK(!IsWindowEnabled(book[side]) && GetFocus()==book[document]);
    CHECK(SendMessageW(book[document],EM_CANUNDO,0,0));
    // Discard synthetic edits explicitly; never open a modal dialog in this host.
    SendMessageW(book[document],EM_SETMODIFY,FALSE,0);
    CHECK(!SendMessageW(book[document],EM_GETMODIFY,0,0));
    clickButton(book,check); clickButton(book,allow); CHECK(app.snapshot && app.timer);
    SendMessageW(book.handle,WM_CLOSE,0,0);
    CHECK(!book.handle && !app.snapshot && !app.timer && !app.bookReady);
    CHECK(UnregisterClassW(windowClass,cls.hInstance));
    std::puts("PASS hidden UI: BM_CLICK, both origins, relative order/focus, timers, revoke, edit, WM_CLOSE");
}
static void deskEntry() {
    App app(GetModuleHandleW(nullptr));
    WNDCLASSW cls{}; cls.hInstance=app.instance; cls.lpfnWndProc=procedure;
    cls.lpszClassName=windowClass; CHECK(RegisterClassW(&cls));
    RECT work{0,0,1180,720};
    CHECK(createWindow(app.receipt,work) && createWindow(app.book,work));
    refreshPair(app);
    for (auto* w:{&app.receipt,&app.book}) {
        CHECK(IsWindowEnabled((*w)[side]) && !IsWindowVisible(w->handle));
        HWND entry=GetDlgItem(w->handle,113);
        CHECK(entry && IsWindowEnabled(entry) && readDocument(entry)==L"Стол Optima");
        auto a=bounds(entry),b=bounds((*w)[side]),c=bounds((*w)[restore]); RECT overlap{};
        CHECK(!IsRectEmpty(&a) && !IntersectRect(&overlap,&a,&b) && !IntersectRect(&overlap,&a,&c));
    }
    CHECK(DestroyWindow(app.book.handle) && DestroyWindow(app.receipt.handle));
    CHECK(UnregisterClassW(windowClass,cls.hInstance));
    std::puts("PASS desk entry: receipt + book, separate button bounds");
}
#include <cstring>
namespace raster_test { void matrix(HWND,UINT); }
#include "desk_checks.hpp"
#include "island_checks.hpp"
#include "profile_checks.hpp"
#include "raster_checks.hpp"
int main(int argc,char** argv) {
    if (argc==2) {
        const auto flag=[&](const char* name){return std::strcmp(argv[1],name)==0;};
        if (flag("--profile-write")) profile_test::write();
        else if (flag("--profile-denied")) profile_test::denied();
        else if (flag("--profile-hardlink")) profile_test::blocked(true);
        else if (flag("--profile-busy")) profile_test::blocked(false);
        else if (flag("--gestures")) islands_test::gestures();
        else if (flag("--mapping")) raster_test::mapping();
        else if (flag("--profile-read")) profile_test::read(false);
        else if (flag("--profile-apply-alt")) profile_test::alternate(false);
        else if (flag("--profile-read-alt")) profile_test::alternate(true);
        else if (flag("--profile-invalid")) profile_test::read(true);
        else if (flag("--frame-wide") || flag("--frame-min")) raster_test::frame(flag("--frame-min"));
        else return 2;
        return 0;
    }
    if (argc!=1) return 2;
    permissions(); rollback(); ownWindows(); rejectedSize(); hiddenUi(); deskEntry();
    desk_test::geometry(); desk_test::journey(); islands_test::entry();
    islands_test::commands(); islands_test::gestures(); raster_test::glyphs(); raster_test::mapping(); raster_test::warnings(); return 0;
}
