#pragma once
// Synthetic commands to real, hidden windows. No input injection into the desktop.
namespace islands_test {
using namespace desk_test;
HWND start(App& app,Settings03 seed={}) {
    app.platform.quit=[]{};
    app.platform.shiftDown=[]{return false;};
    app.desk.seed(seed);
    CHECK(app.desk.create(app.instance,{0,0,1000,720},&app,openFromDesk,deskClosed,
        [](HWND w){return !IsWindowVisible(GetAncestor(w,GA_ROOT)) && shown(w);}));
    HWND h=app.desk.handle;
    CHECK(h && !IsWindowVisible(h) && app.desk.saved()==seed);
    return h;
}
void finish(App& app) {
    CHECK(app.desk.handle && !IsWindowVisible(app.desk.handle));
    SendMessageW(app.desk.handle,WM_CLOSE,0,0);
    CHECK(!app.desk.handle && !app.book.handle && !app.receipt.handle);
}
void commands() {
    App app(GetModuleHandleW(nullptr)); auto& d=app.desk;
    int writes=0,menus=0,target=0,answer=-1;
    bool accept=true;
    Settings03 persisted{};
    GlyphMode checkedMode{};
    d.port.commit=[&](const Settings03& value){++writes; if (accept) persisted=value; return accept;};
    d.port.menu=[&](int id,GlyphMode before){++menus;target=id;checkedMode=before;return answer;};
    auto h=start(app); const auto receipt=item(h,201),book=item(h,202);
    const auto context=[&](HWND c,int value){
        const int before=menus; answer=value; SetFocus(c);
        SendMessageW(h,WM_CONTEXTMENU,reinterpret_cast<WPARAM>(c),-1);
        CHECK(menus==before+1 && target==GetDlgCtrlID(c));
    };
    SetFocus(book); app.platform.shiftDown=[]{return true;}; keyPress(app,VK_F10);
    CHECK(menus==1 && target==202 && !writes && GetFocus()==book);
    app.platform.shiftDown=[]{return false;};
    context(receipt,-1); CHECK(!writes && !IsWindowEnabled(item(h,204)));
    context(receipt,1); Settings03 expected{}; expected.receiptMode=GlyphMode::original;
    CHECK(writes==1 && persisted==expected && d.saved()==expected && checkedMode==GlyphMode::automatic);
    context(receipt,1); CHECK(writes==1 && checkedMode==GlyphMode::original);
    click(h,203); choose(h,206,0); context(book,2);
    CHECK(checkedMode==GlyphMode::automatic && d.saved()==expected && persisted==expected && writes==1);
    SetFocus(receipt); d.port.ctrlDown=[]{return true;}; keyPress(app,VK_RIGHT);
    CHECK(GetFocus()==receipt && bounds(book).right<=bounds(receipt).left);
    keyPress(app,VK_LEFT); CHECK(GetFocus()==receipt && bounds(receipt).right<=bounds(book).left);
    keyPress(app,VK_RIGHT); d.port.ctrlDown=[]{return false;};
    click(h,207); click(h,208); CHECK(bounds(book).right<=bounds(receipt).left && writes==1);
    accept=false; click(h,209);
    CHECK(writes==2 && shown(item(h,210)) && IsWindowEnabled(item(h,209)));
    CHECK(d.saved()==expected && persisted==expected && bounds(book).right<=bounds(receipt).left);
    accept=true; click(h,209);
    auto applied=expected; applied.bookFirst=true; applied.bookMode=GlyphMode::mono;
    applied.islands=0; applied.captions=true; applied.separate=false;
    CHECK(writes==3 && persisted==applied && d.saved()==applied && !shown(item(h,210)));
    CHECK(item(h,201)==receipt && item(h,202)==book);
    click(h,203); click(h,209); CHECK(writes==3);
    accept=false; click(h,204);
    CHECK(writes==4 && d.saved()==applied && persisted==applied && IsWindowEnabled(item(h,204)));
    CHECK(bounds(book).right<=bounds(receipt).left);
    accept=true; click(h,204);
    CHECK(writes==5 && d.saved()==expected && persisted==expected && !IsWindowEnabled(item(h,204)));
    CHECK(bounds(receipt).bottom<=bounds(book).top);
    click(h,203); SetFocus(receipt); d.port.ctrlDown=[]{return true;}; keyPress(app,VK_DOWN);
    CHECK(bounds(book).bottom<=bounds(receipt).top && GetFocus()==receipt);
    d.port.ctrlDown=[]{return false;}; keyPress(app,VK_ESCAPE);
    CHECK(writes==5 && d.saved()==expected && bounds(receipt).bottom<=bounds(book).top);
    accept=false; context(receipt,0); CHECK(writes==6 && d.saved()==expected && persisted==expected);
    accept=true; context(receipt,0); CHECK(writes==7 && d.saved()==Settings03{} && persisted==Settings03{});
    click(h,203); choose(h,205,1); context(book,1); finish(app); CHECK(writes==7);
    std::puts("PASS islands: per-ID modes, Ctrl+arrows, no-op/cancel/close, failed Apply, immediate mode and Undo retry");
}
void gestures() {
    App app(GetModuleHandleW(nullptr)); int opened=0,writes=0;
    auto& d=app.desk; app.platform.quit=[]{};
    d.port.commit=[&](const Settings03&){++writes;return true;};
    const auto create=[&]{
        CHECK(d.create(app.instance,{0,0,1000,720},&opened,[](void* context,bool book){
            CHECK(!book); ++*static_cast<int*>(context);return true;
        },[](void*,bool){},[](HWND w){return shown(w);}));
        CHECK(d.handle && !IsWindowVisible(d.handle));
        return d.handle;
    };
    auto h=create(); const auto a=item(h,201),b=item(h,202);
    SetFocus(a); MSG space{}; space.hwnd=a;space.message=WM_KEYDOWN;space.wParam=VK_SPACE;space.lParam=1;
    CHECK(routeInput(app,space) && opened==0);
    keyPress(app,VK_TAB);CHECK(GetFocus()==b);space.hwnd=b;space.message=WM_KEYUP;
    CHECK(routeInput(app,space) && opened==0);
    SetFocus(a);keyPress(app,VK_SPACE);CHECK(opened==1);opened=0;
    click(h,203);
    // Ctrl held before Space. Reordering must consume any pending activation.
    d.port.ctrlDown=[]{return true;}; SetFocus(a); space.hwnd=a; space.message=WM_KEYDOWN;
    CHECK(routeInput(app,space)); keyPress(app,VK_DOWN);
    CHECK(GetFocus()==a && bounds(b).bottom<=bounds(a).top);
    space.message=WM_KEYUP; CHECK(routeInput(app,space));
    const bool onlyMoved=opened==0 && !writes && GetFocus()==a;
    keyPress(app,VK_UP); d.port.ctrlDown=[]{return false;};
    click(h,208); space.hwnd=item(h,209); SetFocus(space.hwnd); space.message=WM_KEYDOWN;
    CHECK(routeInput(app,space)); SendMessageW(h,WM_CANCELMODE,0,0);
    space.message=WM_KEYUP; CHECK(routeInput(app,space));
    const bool onlyCancelled=!writes && shown(item(h,209)) && GetFocus()==space.hwnd &&
        SendMessageW(item(h,208),BM_GETCHECK,0,0)==BST_CHECKED && d.saved()==Settings03{};
    std::fprintf(stderr,"Space interrupted: open count %d; cancelled Apply writes %d\n",opened,writes);
    CHECK(onlyMoved && onlyCancelled);
    keyPress(app,VK_ESCAPE);click(h,203);
    const auto box=[&](HWND c){auto r=bounds(c);MapWindowPoints(nullptr,h,reinterpret_cast<POINT*>(&r),2);return r;};
    const auto center=[&](HWND c){const auto r=box(c);return MAKELPARAM((r.left+r.right)/2,(r.top+r.bottom)/2);};
    const auto begin=[&]{SendMessageW(a,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(9,9));CHECK(GetCapture()==h);};
    const auto move=[&](LPARAM pos){SendMessageW(h,WM_MOUSEMOVE,MK_LBUTTON,pos);};
    const auto drop=[&](LPARAM pos){SendMessageW(h,WM_LBUTTONUP,0,pos);CHECK(GetCapture()!=h);};
    begin();move(center(b));keyPress(app,VK_ESCAPE);CHECK(GetCapture()!=h);drop(center(b));
    begin();move(center(b));CHECK(ReleaseCapture());drop(center(b));
    begin();move(center(b));drop(MAKELPARAM(-10,-10));
    CHECK(shown(item(h,209)) && !opened && !writes && bounds(a).bottom<=bounds(b).top);
    begin();move(center(b));drop(center(b));
    CHECK(!opened && !writes && bounds(b).bottom<=bounds(a).top && GetFocus()==a);
    RECT client{}; CHECK(GetClientRect(h,&client));
    const auto dpi=GetDpiForWindow(h); auto px=[&](int dip){return MulDiv(dip,dpi,96);};
    auto plan=deskPlan(client,dpi,2,3);
    auto grip=[&](int x,int y,LPARAM target){
        SendMessageW(h,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(x,y)); CHECK(GetCapture()==h);
        move(target);drop(target);
    };
    grip((plan.islands.left+plan.islands.right)/2,box(a).bottom+px(26),MAKELPARAM(client.right/2,client.bottom-2));
    CHECK(SendMessageW(item(h,206),CB_GETCURSEL,0,0)==3 && box(b).bottom<=box(a).top);
    grip((plan.islands.left+plan.islands.right)/2,box(a).bottom+px(26),MAKELPARAM(client.right/2,1));
    CHECK(SendMessageW(item(h,206),CB_GETCURSEL,0,0)==0 && box(b).right<=box(a).left);
    grip(box(item(h,204)).right+px(26),(plan.system.top+plan.system.bottom)/2,MAKELPARAM(client.right/2,1));
    CHECK(SendMessageW(item(h,205),CB_GETCURSEL,0,0)==0 && !writes && !opened);
    CHECK(box(item(h,204)).bottom<=box(b).top && d.saved()==Settings03{});
    click(h,209); CHECK(writes==1 && d.saved().bookFirst && !d.saved().system && !d.saved().islands);
    click(h,203);begin(); auto r=box(a);drop(MAKELPARAM(r.left+9,r.top+9));CHECK(opened==1);
    keyPress(app,VK_ESCAPE);click(h,204);CHECK(writes==2 && d.saved()==Settings03{});
    finish(app);
    std::puts("PASS pointer messages: cancel, lost capture, outside, swap, both grips, ordinary click, Undo");
    const auto cycle=[&]{
        h=create(); click(h,203); click(h,208); click(h,209);
        CHECK(d.saved().captions); click(h,203);
        SendMessageW(item(h,201),WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(9,9));
        CHECK(GetCapture()==h); finish(app); CHECK(!GetCapture());
        h=create(); CHECK(IsWindowEnabled(item(h,204)) && d.saved().captions);
        click(h,204); CHECK(d.saved()==Settings03{} && opened==1); finish(app);
        GdiFlush(); return GetGuiResources(GetCurrentProcess(),GR_GDIOBJECTS);
    };
    const auto initial=cycle(); DWORD last=initial;
    for (int i=0;i<12;++i) last=cycle();
    std::printf("GDI objects after warm-up: %lu; after 12 cycles: %lu\n",initial,last);
    CHECK(last==initial);
    std::puts("PASS close during capture: release, reopen, retained Undo and GDI balance");
}
} // namespace islands_test
