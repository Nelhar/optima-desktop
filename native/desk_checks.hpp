#pragma once
// Included by the test host only, after the common Win32 fixtures.
namespace desk_test {
bool inside(const RECT& outer, const RECT& r) {
    return !IsRectEmpty(&r) && r.top>=outer.top && r.left>=outer.left &&
        r.bottom<=outer.bottom && r.right<=outer.right;
}
bool clear(const RECT& a,const RECT& b) { RECT out{}; return !IntersectRect(&out,&a,&b); }
bool onEdge(const RECT& area,const RECT& r,int edge) {
    switch (edge) {
        case 0: return r.top==area.top && r.bottom<=area.bottom;
        case 1: return r.right==area.right && r.left>=area.left;
        case 2: return r.bottom==area.bottom && r.top>=area.top;
        case 3: return r.left==area.left && r.right<=area.right;
    }
    return false;
}
void geometry() {
    int tested=0;
    for (UINT dpi:{96u,120u,144u,192u}) {
        const auto scale=[&](int dip){return MulDiv(dip,static_cast<int>(dpi),96);};
        for (auto scene:{RECT{0,0,400,320}, RECT{0,0,1366,768}, RECT{-1250,73,-410,635}}) {
            RECT r{scale(scene.left),scale(scene.top),scale(scene.right),scale(scene.bottom)};
            for (int sys=0;sys!=4;++sys) for (int dock=0;dock!=4;++dock) {
                const auto p=optima::deskPlan(r,dpi,sys,dock);
                CHECK(inside(r,p.system) && inside(r,p.islands) && inside(r,p.work));
                CHECK(clear(p.system,p.islands) && clear(p.work,p.islands) && clear(p.work,p.system));
                CHECK(onEdge(r,p.system,sys));
                CHECK((dock%2 ? p.islands.right-p.islands.left : p.islands.bottom-p.islands.top)==scale(dock%2?108:72));
                RECT remainder=r;
                switch (sys) {
                    case 0: remainder.top=p.system.bottom; break;
                    case 1: remainder.right=p.system.left; break;
                    case 2: remainder.bottom=p.system.top; break;
                    case 3: remainder.left=p.system.right; break;
                }
                CHECK(inside(remainder,p.islands) && onEdge(remainder,p.islands,dock));
                CHECK(inside(remainder,p.work));
                CHECK(p.work.right-p.work.left>=scale(140) && p.work.bottom-p.work.top>=scale(140));
                ++tested;
            }
        }
    }
    CHECK(tested==192);
    std::printf("PASS desk plan: %d layouts, four DPIs, minimum/wide/offset\n",tested);
}
HWND item(HWND h,int id) {
    HWND c=GetDlgItem(h,id); CHECK(c && GetParent(c)==h); return c;
}
bool shown(HWND c) { return (GetWindowLongPtrW(c,GWL_STYLE)&WS_VISIBLE)!=0; }
void click(HWND h,int id) {
    auto c=item(h,id); CHECK(IsWindowEnabled(c) && shown(c));
    SetFocus(c); CHECK(GetFocus()==c); SendMessageW(c,BM_CLICK,0,0);
}
void choose(HWND h,int id,int edge) {
    HWND c=item(h,id); CHECK(IsWindowEnabled(c) && shown(c));
    CHECK(SendMessageW(c,CB_GETCOUNT,0,0)==4);
    CHECK(SendMessageW(c,CB_SETCURSEL,edge,0)==edge);
    SendMessageW(h,WM_COMMAND,MAKEWPARAM(id,CBN_SELCHANGE),reinterpret_cast<LPARAM>(c));
}
void keyPress(App& app,WPARAM key) {
    MSG m{}; m.hwnd=GetFocus(); m.message=WM_KEYDOWN; m.wParam=key; m.lParam=1;
    CHECK(routeInput(app,m));
    m.hwnd=GetFocus(); m.message=WM_KEYUP; routeInput(app,m);
}
void assertLayout(HWND h,int sys,int dock,bool editing,UINT dpi=0,int pendingSystem=-1) {
    RECT client{}; CHECK(GetClientRect(h,&client));
    auto p=optima::deskPlan(client,dpi?dpi:GetDpiForWindow(h),sys,dock);
    RECT seen[15]{};
    const bool captions=SendMessageW(item(h,208),BM_GETCHECK,0,0)==BST_CHECKED;
    const bool split=SendMessageW(item(h,207),BM_GETCHECK,0,0)==BST_CHECKED;
    for (int id=201;id<=215;++id) {
        auto c=item(h,id);
        if (id>=214) {
            const bool expected=captions && (id==214 || split);
            CHECK(shown(c)==expected);
            if (!expected) continue;
            CHECK(readDocument(c)==(split ? (id==214 ? L"Квитанции" : L"Книги") : L"Документы"));
        }
        if (id==213 && editing) CHECK(readDocument(c)==L"Предпросмотр — не применён");
        if (id==204) CHECK(readDocument(c)->find(L"настройку")!=std::wstring::npos);
        if (id>=205 && id<=212 && !editing) { CHECK(!shown(c)); continue; }
        CHECK(shown(c) && (id==213 || GetWindowTextLengthW(c)>0));
        if (id==205 || id==206) {
            constexpr const wchar_t* names[]{L"Верх",L"Право",L"Низ",L"Лево"};
            const int expected=id==205?(pendingSystem>=0?pendingSystem:sys):dock;
            CHECK(!!SendMessageW(c,CB_GETDROPPEDSTATE,0,0)==(id==205 && pendingSystem>=0));
            const int selected=static_cast<int>(SendMessageW(c,CB_GETCURSEL,0,0));
            if (selected!=expected || readDocument(c)!=names[expected])
                std::fprintf(stderr,"list %d expected=%d selected=%d popup=%d text-length=%d\n",id,expected,selected,!!SendMessageW(c,CB_GETDROPPEDSTATE,0,0),GetWindowTextLengthW(c));
            CHECK(selected==expected && readDocument(c)==names[expected]);
        }
        auto r=bounds(c); MapWindowPoints(nullptr,h,reinterpret_cast<POINT*>(&r),2);
        const RECT& region=(id<=202 || id>=214)?p.islands:(id<=204?p.system:p.work);
        if (!inside(region,r)) std::fprintf(stderr,"desk sys=%d dock=%d id=%d rect=%ld,%ld..%ld,%ld\n",sys,dock,id,r.left,r.top,r.right,r.bottom);
        CHECK(inside(region,r));
        if (id<=202) {
            const int minSize=MulDiv(44,dpi?dpi:GetDpiForWindow(h),96);
            CHECK(r.right-r.left>=minSize && r.bottom-r.top>=minSize);
        }
        if (id>=211 && GetWindowTextLengthW(c)) {
            auto text=readDocument(c); CHECK(text);
            HDC dc=CreateCompatibleDC(nullptr); CHECK(dc);
            auto font=SelectObject(dc,reinterpret_cast<HGDIOBJ>(SendMessageW(c,WM_GETFONT,0,0)));
            RECT needed{0,0,r.right-r.left,0};
            CHECK(DrawTextW(dc,text->c_str(),-1,&needed,DT_CALCRECT|DT_NOPREFIX|(id==213?DT_WORDBREAK:DT_SINGLELINE)));
            SelectObject(dc,font); DeleteDC(dc);
            if (needed.right>r.right-r.left || needed.bottom>r.bottom-r.top)
                std::fprintf(stderr,"id=%d dpi=%u text=%ld,%ld box=%ld,%ld\n",id,dpi,needed.right,needed.bottom,r.right-r.left,r.bottom-r.top);
            CHECK(needed.right<=r.right-r.left && needed.bottom<=r.bottom-r.top);
        }
        for (int j=201;j<id;++j) CHECK(clear(seen[j-201],r));
        seen[id-201]=r;
    }
}
WNDPROC normalButton{};
int refuseCount{};
LRESULT CALLBACK defectiveButton(HWND w,UINT msg,WPARAM wp,LPARAM lp) {
    if (msg==WM_WINDOWPOSCHANGING && refuseCount) {
        auto* p=reinterpret_cast<WINDOWPOS*>(lp);
        if (!(p->flags&SWP_NOSIZE)) { --p->cx; --refuseCount; }
    }
    return CallWindowProcW(normalButton,w,msg,wp,lp);
}
// Keep the native field and closed-list arrow handling, simulate just the popup.
WNDPROC comboProc{};
bool dropped{};
LRESULT CALLBACK withoutPopup(HWND w,UINT msg,WPARAM wp,LPARAM lp) {
    if (msg==CB_GETDROPPEDSTATE) return dropped;
    if (msg==WM_KEYDOWN && dropped && wp==VK_ESCAPE) {
        dropped=false;
        for (auto code:{CBN_SELENDCANCEL,CBN_CLOSEUP})
            SendMessageW(GetParent(w),WM_COMMAND,MAKEWPARAM(GetDlgCtrlID(w),code),reinterpret_cast<LPARAM>(w));
        return 0;
    }
    return CallWindowProcW(comboProc,w,msg,wp,lp);
}
void keyboard(App& app) {
    auto h=app.desk.handle;
    CHECK(GetFocus()==item(h,203)); keyPress(app,VK_RETURN);
    auto combo=item(h,205); CHECK(GetFocus()==combo);
    app.platform.shiftDown=[]{return false;};
    for (int id:{206,207,208,209,210,201,202,205}) {
        keyPress(app,VK_TAB); CHECK(GetFocus()==item(h,id));
    }
    app.platform.shiftDown=[]{return true;};
    for (int id:{202,201,210,209,208,207,206,205}) {
        keyPress(app,VK_TAB); CHECK(GetFocus()==item(h,id));
    }
    app.platform.shiftDown=[]{return false;};
    MSG arrow{}; arrow.hwnd=combo; arrow.message=WM_KEYDOWN; arrow.wParam=VK_UP; arrow.lParam=1;
    CHECK(!routeInput(app,arrow)); DispatchMessageW(&arrow);
    CHECK(SendMessageW(combo,CB_GETCURSEL,0,0)==1); assertLayout(h,1,3,true);
    comboProc=reinterpret_cast<WNDPROC>(SetWindowLongPtrW(combo,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(withoutPopup)));
    CHECK(comboProc); dropped=true;
    SendMessageW(h,WM_COMMAND,MAKEWPARAM(205,CBN_DROPDOWN),reinterpret_cast<LPARAM>(combo));
    DispatchMessageW(&arrow); CHECK(SendMessageW(combo,CB_GETCURSEL,0,0)==0);
    assertLayout(h,1,3,true,0,0); keyPress(app,VK_ESCAPE);
    CHECK(!dropped && GetFocus()==combo && SendMessageW(combo,CB_GETCURSEL,0,0)==1);
    CHECK(SetWindowLongPtrW(combo,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(comboProc)));
    assertLayout(h,1,3,true); keyPress(app,VK_ESCAPE); assertLayout(h,2,3,false);
    CHECK(GetFocus()==item(h,203));
    std::puts("PASS keyboard: both traversal directions, native arrow, simulated popup cancel, draft cancel");
}
void panelControls(App& app) {
    const HWND h=app.desk.handle;
    CHECK(h && !IsWindowVisible(h)); assertLayout(h,2,3,false);
    CHECK(!IsWindowEnabled(item(h,204)));
    int layouts=0;
    auto initial=bounds(h); RECT base{}; CHECK(GetClientRect(h,&base));
    const LONG borderX=initial.right-initial.left-base.right,borderY=initial.bottom-initial.top-base.bottom;
    for (UINT dpi:{96u,120u,144u,192u}) for (int width:{400,1366,840}) {
        // Inject layout DPI only. The physical non-client frame still belongs to this host.
        const LONG x=width==840?-1250:0, y=width==840?73:0;
        const LONG cx=MulDiv(width,dpi,96),cy=MulDiv(width==400?320:(width==840?562:768),dpi,96);
        RECT frame{x,y,x+cx+borderX,y+cy+borderY};
        RECT minimum{0,0,MulDiv(400,dpi,96),MulDiv(320,dpi,96)};
        CHECK(AdjustWindowRectExForDpi(&minimum,WS_OVERLAPPEDWINDOW,FALSE,0,dpi));
        RECT suggested{x,y,x+std::max(cx+borderX,minimum.right-minimum.left),
                           y+std::max(cy+borderY,minimum.bottom-minimum.top)};
        // Use a legal outer suggestion first. The exact client stress case below may exceed host tracking limits.
        suggested.right=std::min(suggested.right,x+GetSystemMetrics(SM_CXMAXTRACK));
        suggested.bottom=std::min(suggested.bottom,y+GetSystemMetrics(SM_CYMAXTRACK));
        SendMessageW(h,WM_DPICHANGED,MAKELONG(dpi,dpi),reinterpret_cast<LPARAM>(&suggested));
        auto accepted=bounds(h);
        if (!EqualRect(&suggested,&accepted)) std::fprintf(stderr,"DPI %u expected %ld,%ld..%ld,%ld got %ld,%ld..%ld,%ld\n",dpi,x,y,suggested.right,suggested.bottom,accepted.left,accepted.top,accepted.right,accepted.bottom);
        CHECK(EqualRect(&suggested,&accepted));
        MINMAXINFO limits{};
        SendMessageW(h,WM_GETMINMAXINFO,0,reinterpret_cast<LPARAM>(&limits));
        CHECK(limits.ptMinTrackSize.x==minimum.right-minimum.left && limits.ptMinTrackSize.y==minimum.bottom-minimum.top);
        // The real nonclient margins don't change with an injected message. Test the
        // intended exact client below the synthetic outer track limit without resizing the OS.
        CHECK(SetWindowPos(h,nullptr,x,y,cx+borderX,cy+borderY,SWP_NOACTIVATE|SWP_NOZORDER|SWP_NOSENDCHANGING));
        RECT client{}; auto actual=bounds(h);
        CHECK(GetClientRect(h,&client));
        if (!EqualRect(&frame,&actual) || client.right!=cx || client.bottom!=cy)
            std::fprintf(stderr,"dpi=%u frame=%ld,%ld..%ld,%ld actual=%ld,%ld..%ld,%ld client=%ld,%ld expected=%ld,%ld\n",dpi,x,y,frame.right,frame.bottom,actual.left,actual.top,actual.right,actual.bottom,client.right,client.bottom,cx,cy);
        CHECK(EqualRect(&frame,&actual) && client.right==cx && client.bottom==cy);
        click(h,203);
        for (int i=0;i<4;++i) for (int j=0;j<4;++j) {
            choose(h,205,i); choose(h,206,j); assertLayout(h,i,j,true,dpi);
            raster_test::matrix(h,dpi);
            click(h,208); assertLayout(h,i,j,true,dpi);
            click(h,207); assertLayout(h,i,j,true,dpi); click(h,208); click(h,207);
            ++layouts;
        }
        click(h,210); assertLayout(h,2,3,false,dpi); CHECK(GetFocus()==item(h,203));
    }
    CHECK(layouts==192 && !IsWindowVisible(h));
    auto dpi=GetDpiForWindow(h);
    normalButton=reinterpret_cast<WNDPROC>(SetWindowLongPtrW(h,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(defectiveButton)));
    CHECK(normalButton); refuseCount=1;
    SendMessageW(h,WM_DPICHANGED,MAKELONG(dpi,dpi),reinterpret_cast<LPARAM>(&initial));
    auto corrected=bounds(h); CHECK(!refuseCount && EqualRect(&corrected,&initial));
    RECT wider=initial; wider.right+=70; refuseCount=10;
    SendMessageW(h,WM_DPICHANGED,MAKELONG(dpi,dpi),reinterpret_cast<LPARAM>(&wider));
    auto denied=bounds(h); CHECK(!EqualRect(&denied,&wider));
    CHECK(readDocument(item(h,213))->find(L"Не удалось")!=std::wstring::npos);
    CHECK(SetWindowLongPtrW(h,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(normalButton)));
    click(h,203); CHECK(!IsWindowEnabled(item(h,209))); keyPress(app,VK_ESCAPE);
    SendMessageW(h,WM_DPICHANGED,MAKELONG(GetDpiForWindow(h),GetDpiForWindow(h)),reinterpret_cast<LPARAM>(&initial));
    keyboard(app);
    keyPress(app,VK_RETURN); CHECK(shown(item(h,209)));
    CHECK(SendMessageW(item(h,207),BM_GETCHECK,0,0)==BST_CHECKED);
    CHECK(SendMessageW(item(h,208),BM_GETCHECK,0,0)==BST_UNCHECKED);
    choose(h,205,0); SetFocus(item(h,209));
    MSG space{}; space.hwnd=GetFocus(); space.message=WM_KEYDOWN; space.wParam=VK_SPACE; space.lParam=1;
    CHECK(routeInput(app,space) && shown(item(h,209)));
    keyPress(app,VK_ESCAPE); space.message=WM_KEYUP; space.hwnd=GetFocus(); routeInput(app,space);
    CHECK(!IsWindowEnabled(item(h,204))); assertLayout(h,2,3,false);
    click(h,203);
    HWND button=item(h,201);
    normalButton=reinterpret_cast<WNDPROC>(SetWindowLongPtrW(button,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(defectiveButton)));
    CHECK(normalButton);
    refuseCount=1; choose(h,206,0); CHECK(!refuseCount && IsWindowEnabled(item(h,209)));
    auto expected=bounds(button); choose(h,206,3); choose(h,206,0); auto exact=bounds(button);
    CHECK(EqualRect(&expected,&exact));
    refuseCount=10; choose(h,206,1); CHECK(!IsWindowEnabled(item(h,209)));
    CHECK(readDocument(item(h,213))->find(L"Не удалось")!=std::wstring::npos);
    CHECK(SetWindowLongPtrW(button,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(normalButton)));
    click(h,210); assertLayout(h,2,3,false); click(h,203);
    choose(h,205,0); choose(h,206,0); click(h,207); click(h,208);
    SetFocus(item(h,209)); keyPress(app,VK_SPACE);
    CHECK(GetFocus()==item(h,203) && IsWindowEnabled(item(h,204)));
    assertLayout(h,0,0,false);
    click(h,203); CHECK(SendMessageW(item(h,207),BM_GETCHECK,0,0)==BST_UNCHECKED);
    CHECK(SendMessageW(item(h,208),BM_GETCHECK,0,0)==BST_CHECKED);
    choose(h,206,1); keyPress(app,VK_ESCAPE);
    CHECK(GetFocus()==item(h,203)); assertLayout(h,0,0,false);
    click(h,203); click(h,209); // no-op must not mask the real application
    CHECK(IsWindowEnabled(item(h,204)));
    click(h,203); choose(h,206,1);
    normalButton=reinterpret_cast<WNDPROC>(SetWindowLongPtrW(button,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(defectiveButton)));
    CHECK(normalButton); refuseCount=12; click(h,209);
    CHECK(shown(item(h,210)) && GetFocus()==item(h,210) && !IsWindowEnabled(item(h,209)));
    CHECK(SetWindowLongPtrW(button,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(normalButton)));
    keyPress(app,VK_ESCAPE); assertLayout(h,0,0,false); CHECK(IsWindowEnabled(item(h,204)));
    normalButton=reinterpret_cast<WNDPROC>(SetWindowLongPtrW(button,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(defectiveButton)));
    CHECK(normalButton); refuseCount=12; click(h,204);
    CHECK(IsWindowEnabled(item(h,204)) && shown(item(h,214)));
    auto warning=readDocument(item(h,213)); CHECK(warning && warning->find(L"Не удалось")!=std::wstring::npos);
    click(h,202); CHECK(GetFocus()==app.book[document] && readDocument(item(h,213))==warning);
    CHECK(SetWindowLongPtrW(button,GWLP_WNDPROC,reinterpret_cast<LONG_PTR>(normalButton)));
    clickButton(app.book,desktop); CHECK(app.desk.handle==h);
    click(h,204); assertLayout(h,2,3,false); CHECK(!IsWindowEnabled(item(h,204)));
    std::printf("PASS desk controls: %d live layouts, preview, grouping, labels, cancel, Esc, apply and Undo\n",layouts);
}
bool takeQuit() { MSG m{}; return PeekMessageW(&m,nullptr,WM_QUIT,WM_QUIT,PM_REMOVE) && m.message==WM_QUIT; }
void journey() {
    CHECK(takeQuit()); // last close of the 01 UI fixture
    App app(GetModuleHandleW(nullptr));
    HWND active{},minimized{},visibleDesk{};
    bool refuse=false,discard=false;
    int restores=0,shows=0,exits=0,prompts=0;
    app.platform.visible=[&](HWND w){return w!=app.desk.handle || w==visibleDesk;};
    app.platform.iconic=[&](HWND w){return w==minimized;};
    app.platform.show=[&](HWND w,int mode){
        CHECK(!IsWindowVisible(w));
        if (mode==SW_RESTORE) { CHECK(w==minimized); ++restores; minimized=nullptr; }
        else { CHECK(w==app.desk.handle && mode==SW_SHOWNORMAL); ++shows; visibleDesk=w; }
    };
    app.platform.active=[&]{return active;};
    app.platform.activate=[&](HWND w){if (!refuse) active=w;};
    app.platform.confirm=[&](HWND w){CHECK(w==app.book.handle); ++prompts; return discard;};
    app.platform.quit=[&]{++exits;};
    app.controlVisible=[](HWND child){return !IsWindowVisible(GetAncestor(child,GA_ROOT)) && shown(child);};
    WNDCLASSW cls{}; cls.hInstance=app.instance; cls.lpfnWndProc=procedure; cls.lpszClassName=windowClass;
    CHECK(RegisterClassW(&cls)); RECT work{0,0,1180,720}; auto& b=app.book; auto& r=app.receipt;
    CHECK(createWindow(r,work) && createWindow(b,work)); refreshPair(app);
    CHECK(!app.desk.handle && !app.snapshot && !app.connected);
    CHECK(readDocument(r[heading])==L"К оплате: 5 100 ₽" && readDocument(r[hint])==L"Срок оплаты: до 10 января");
    HWND editor=b[document],original=b.handle; auto before=readDocument(editor); CHECK(before);
    SendMessageW(editor,EM_SETSEL,1,4); SendMessageW(editor,EM_REPLACESEL,TRUE,reinterpret_cast<LPARAM>(L"draft"));
    SendMessageW(editor,EM_SETSEL,2,6); auto draft=readDocument(editor); CHECK(draft && draft!=before);
    clickButton(b,desktop); HWND h=app.desk.handle;
    CHECK(h && GetFocus()==item(h,202)); clickButton(r,desktop);
    CHECK(app.desk.handle==h && GetFocus()==item(h,201) && shows==1 && active==h);
    refuse=true; click(h,202);
    CHECK(active==h && GetFocus()==item(h,202) && b.handle==original);
    CHECK(readDocument(item(h,213))==L"Не удалось открыть книгу.");
    refuse=false; minimized=original; click(h,202);
    CHECK(restores==1 && GetFocus()==editor && active==original);
    clickButton(b,desktop); CHECK(shows==1 && active==h);
    panelControls(app);
    click(h,203); keyPress(app,VK_TAB); CHECK(GetFocus()==item(h,206));
    choose(h,206,1); clickButton(b,desktop); CHECK(GetFocus()==item(h,206));
    assertLayout(h,2,1,true); keyPress(app,VK_ESCAPE);
    click(h,202); CHECK(b.handle==original && b[document]==editor && GetFocus()==editor);
    CHECK(readDocument(editor)==draft && SendMessageW(editor,EM_GETSEL,0,0)==MAKELONG(2,6));
    clickButton(b,side); CHECK(app.pair.active()); clickButton(b,desktop);
    click(h,203); choose(h,205,1); click(h,209); click(h,203); choose(h,205,3);
    SendMessageW(h,WM_CLOSE,0,0); CHECK(!app.desk.handle && !takeQuit() && app.pair.active());
    CHECK(exits==0 && active==original && GetFocus()==editor);
    visibleDesk=nullptr;
    clickButton(r,restore); CHECK(!app.pair.active() && GetFocus()==editor && readDocument(editor)==draft);
    CHECK(SendMessageW(editor,EM_UNDO,0,0) && readDocument(editor)==before);
    clickButton(b,desktop); h=app.desk.handle; assertLayout(h,1,3,false);
    click(h,204); assertLayout(h,2,3,false);
    click(h,201); CHECK(GetFocus()==r[side]);
    SendMessageW(h,WM_CLOSE,0,0); CHECK(!app.desk.handle && active==r.handle && GetFocus()==r[side]);
    visibleDesk=nullptr; clickButton(r,desktop); h=app.desk.handle;
    click(h,201); CHECK(GetFocus()==r[side]); clickButton(r,desktop);
    SetFocus(item(h,202)); keyPress(app,VK_RETURN); CHECK(GetFocus()==editor);
    clickButton(b,tool); clickButton(b,check); clickButton(b,allow);
    const auto old=app.timer; CHECK(old && app.snapshot);
    SendMessageW(editor,EM_SETMODIFY,TRUE,0);
    SendMessageW(b.handle,WM_CLOSE,0,0);
    CHECK(prompts==1 && b.handle==original && app.timer==old && app.snapshot && !app.closing);
    discard=true;
    SendMessageW(b.handle,WM_CLOSE,0,0); CHECK(!app.snapshot && !app.timer && !b.handle);
    CHECK(prompts==2);
    SendMessageW(r.handle,WM_CLOSE,0,0); CHECK(!r.handle && app.desk.handle==h && !takeQuit());
    CHECK(exits==0);
    click(h,202); CHECK(b.handle && GetFocus()==b[document] && readDocument(b[document])==before);
    CHECK(!app.connected && !app.timer && !app.snapshot && app.review.version()==1);
    clickButton(b,tool); clickButton(b,check); clickButton(b,allow);
    CHECK(app.timer && app.timer!=old); SendMessageW(b.handle,WM_TIMER,old,0);
    CHECK(app.snapshot && app.phase==Phase::pending); clickButton(b,withdraw);
    click(h,201); CHECK(r.handle && IsWindowEnabled(r[side]) && !IsWindowVisible(r.handle));
    CHECK(!IsWindowVisible(h) && !IsWindowVisible(b.handle));
    SendMessageW(b.handle,WM_CLOSE,0,0); SendMessageW(r.handle,WM_CLOSE,0,0); CHECK(!takeQuit());
    CHECK(exits==0); SendMessageW(h,WM_CLOSE,0,0); CHECK(!app.desk.handle && exits==1 && !takeQuit());
    CHECK(UnregisterClassW(windowClass,cls.hInstance));
    std::puts("PASS desk journey: single instance, live EDIT, pair, Undo, reopen, late reply, last close");
    std::puts("PASS simulated presentation: show, failed activation, restore, dirty cancel/confirm, exact exit count");
}
} // namespace desk_test

namespace islands_test {
void entry() {
    App app(GetModuleHandleW(nullptr));
    auto& d=app.desk;
    CHECK(d.create(app.instance,{0,0,1000,720},&app,openFromDesk,deskClosed,
                   [](HWND w){return !IsWindowVisible(GetAncestor(w,GA_ROOT)) && desk_test::shown(w);}));
    auto h=d.handle; CHECK(h && !IsWindowVisible(h));
    for (int id:{201,202}) {
        HWND c=desk_test::item(h,id);
        CHECK((GetWindowLongPtrW(c,GWL_STYLE)&BS_TYPEMASK)==BS_OWNERDRAW);
        auto r=bounds(c); CHECK(r.bottom-r.top>=MulDiv(44,GetDpiForWindow(h),96));
    }
    SendMessageW(h,WM_CLOSE,0,0); CHECK(!d.handle);
    std::puts("PASS islands entry: real owner-drawn document buttons, minimum target");
}
}
