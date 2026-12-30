#pragma once
#include <algorithm>
#include <cmath>
#include <vector>
#include <io.h>
#include <fcntl.h>
namespace raster_test {
using namespace desk_test;
// No capture of the desktop. Only our own controls paint into this memory DC.
struct Surface {
    HDC dc=CreateCompatibleDC(nullptr);
    HBITMAP image{}; HGDIOBJ old{}; DWORD* pixels{};
    int width,height;
    Surface(int w,int h):width(w),height(h) {
        CHECK(dc && w>0 && h>0);
        BITMAPINFO info{}; auto& b=info.bmiHeader;
        b.biSize=sizeof(b); b.biWidth=w; b.biHeight=-h; b.biPlanes=1; b.biBitCount=32; b.biCompression=BI_RGB;
        void* data{}; image=CreateDIBSection(dc,&info,DIB_RGB_COLORS,&data,nullptr,0);
        CHECK(image && data); pixels=static_cast<DWORD*>(data); old=SelectObject(dc,image); CHECK(old);
    }
    Surface(const Surface&)=delete;
    ~Surface(){SelectObject(dc,old);DeleteObject(image);DeleteDC(dc);}
    std::vector<DWORD> rgb() const {
        CHECK(GdiFlush()); std::vector<DWORD> out(pixels,pixels+width*height);
        for (auto& pixel:out) pixel&=0xffffff;
        return out;
    }
};
void owner(HWND h,HWND child,HDC dc,UINT state) {
    DRAWITEMSTRUCT draw{}; draw.CtlType=ODT_BUTTON; draw.CtlID=GetDlgCtrlID(child);
    draw.hwndItem=child; draw.hDC=dc; draw.itemAction=ODA_DRAWENTIRE; draw.itemState=state;
    CHECK(GetClientRect(child,&draw.rcItem));
    CHECK(SendMessageW(h,WM_DRAWITEM,draw.CtlID,reinterpret_cast<LPARAM>(&draw)));
}
double luminance(DWORD rgb) {
    auto linear=[](DWORD byte){double v=(byte&255)/255.;return v<=0.04045?v/12.92:std::pow((v+.055)/1.055,2.4);};
    return .2126*linear(rgb>>16)+.7152*linear(rgb>>8)+.0722*linear(rgb);
}
// Match the unlabelled silhouette inside the actual labelled button. Text and
// focus pixels cannot stand in for the glyph. Check for separate text ink too.
void labelled(const std::vector<DWORD>& actual,int w,int h,UINT dpi,int id) {
    const int side=MulDiv(24,dpi,96), n=MulDiv(44,dpi,96), margin=(n-side)/2;
    Surface ref(n,n);glass::button(ref.dc,{0,0,n,n},dpi,id,GlyphMode::mono,L"",nullptr,0,false,false);
    const auto mask=ref.rgb(); constexpr DWORD ink=0xf4f8fa;
    int total=0;
    for (auto v:actual) if (luminance(v)>.56) ++total;
    const auto area=std::count(mask.begin(),mask.end(),ink);CHECK(area>20 && total>area+10);
    for (int y=1;y+side<h;++y) for (int x=1;x+side<w;++x) {
        bool matches=true;
        for (int j=0;j<side && matches;++j) for (int i=0;i<side;++i) {
            if ((actual[(y+j)*w+x+i]==ink)!=(mask[(margin+j)*n+margin+i]==ink)) {matches=false;break;}
        }
        if (matches) return;
    }
    std::fprintf(stderr,"missing labelled glyph %d at %u DPI\n",id,dpi);CHECK(false);
}
void matrix(HWND h,UINT dpi) {
    const int minimum=MulDiv(44,dpi,96);
    for (int id:{201,202}) {
        auto c=item(h,id); RECT r{}; CHECK(GetClientRect(c,&r));
        CHECK(r.right>=minimum && r.bottom>=minimum);
        Surface s(r.right,r.bottom); owner(h,c,s.dc,0); auto plain=s.rgb();
        owner(h,c,s.dc,ODS_FOCUS); auto focused=s.rgb();
        CHECK(plain!=focused);
        if (!glass::highContrast()) {
            CHECK(std::count(focused.begin(),focused.end(),0x8ce5d2u)>=minimum);
            CHECK(std::count(plain.begin(),plain.end(),0xf4f8fau)>20);
            labelled(plain,r.right,r.bottom,dpi,id);
        }
    }
}
void glyphs() {
    for (UINT dpi:{96u,120u,144u,192u}) {
        int side=MulDiv(44,dpi,96); Surface s(side,side);
        auto paint=[&](int id,GlyphMode mode,UINT state=0,bool hot=false,bool hc=false){
            // No label: a missing glyph cannot pass on the strength of the button text.
            CHECK(PatBlt(s.dc,0,0,side,side,BLACKNESS));
            glass::button(s.dc,{0,0,side,side},dpi,id,mode,L"",nullptr,state,hot,hc);
            return s.rgb();
        };
        std::vector<DWORD> receipt;
        for (int id:{201,202}) {
            const auto mono=paint(id,GlyphMode::mono);
            CHECK(std::count(mono.begin(),mono.end(),0xf4f8fau)>20);
            CHECK(mono==paint(id,GlyphMode::automatic));
            CHECK(mono!=paint(id,GlyphMode::original));
            CHECK(mono!=paint(id,GlyphMode::mono,0,true));
            const auto pressed=paint(id,GlyphMode::mono,ODS_SELECTED);
            CHECK(mono!=pressed && pressed!=paint(id,GlyphMode::mono,ODS_DISABLED));
            CHECK(paint(id,GlyphMode::mono,0,false,true)==paint(id,GlyphMode::original,0,false,true));
            int l=side,t=side,r=-1,b=-1;
            for (int y=0;y<side;++y) for (int x=0;x<side;++x) if (mono[y*side+x]==0xf4f8fau) {
                l=std::min(l,x); r=std::max(r,x); t=std::min(t,y); b=std::max(b,y);
            }
            CHECK(l>0 && t>0 && r<side-1 && b<side-1 && r-l>=MulDiv(10,dpi,96) && b-t>=MulDiv(10,dpi,96));
            if (id==201) receipt=mono;
            else {
                int different=0;
                for (size_t i=0;i<mono.size();++i) different+=(mono[i]==0xf4f8fau)!=(receipt[i]==0xf4f8fau);
                CHECK(different>20);
            }
            // Independent landmarks: portrait paper crosses the centre; an open
            // book is wider than tall, with a clear gutter between two pages.
            const int mid=side/2;
            const auto inkAt=[&](int x){return mono[(mid+MulDiv(1,dpi,96))*side+x]==0xf4f8fau;};
            const bool receiptShape=(b-t)>(r-l) && inkAt(mid);
            const bool bookShape=(r-l)>(b-t) && !inkAt(mid) &&
                inkAt(mid-MulDiv(6,dpi,96)) && inkAt(mid+MulDiv(6,dpi,96));
            CHECK(id==201 ? receiptShape : bookShape);
        }
    }
    const double ratio=(luminance(0xf4f8fa)+.05)/(luminance(0x365468)+.05);
    CHECK(ratio>=4.5);
    std::printf("PASS GDI: separate unlabelled glyphs, modes, states, HC, palette text/pressed %.2f:1\n",ratio);
}
void mapping() {
    App app(GetModuleHandleW(nullptr)); auto h=islands_test::start(app);
    app.desk.port.menu=[](int id,GlyphMode){return id==201?1:2;};
    auto change=[&](int id){auto c=item(h,id);SendMessageW(c,WM_CONTEXTMENU,reinterpret_cast<WPARAM>(c),-1);};
    auto compare=[&](int id,GlyphMode mode){
        auto c=item(h,id); RECT r{}; CHECK(GetClientRect(c,&r)); Surface s(r.right,r.bottom);
        owner(h,c,s.dc,0);auto mapped=s.rgb(); auto font=reinterpret_cast<HFONT>(SendMessageW(c,WM_GETFONT,0,0));
        const wchar_t* name=id==201?L"Квитанция":L"Книга";
        CHECK(readDocument(c)==name);
        glass::button(s.dc,r,GetDpiForWindow(h),id,mode,name,font,0,false,glass::highContrast());
        auto expectedPixels=s.rgb(); CHECK(mapped==expectedPixels);
    };
    change(201);change(202);compare(201,GlyphMode::original);compare(202,GlyphMode::mono);
    click(h,203);app.desk.port.ctrlDown=[]{return true;};SetFocus(item(h,201));keyPress(app,VK_DOWN);
    CHECK(bounds(item(h,202)).bottom<=bounds(item(h,201)).top);
    compare(201,GlyphMode::original);compare(202,GlyphMode::mono);
    islands_test::finish(app); std::puts("PASS per-document paint before and after swap");
}
void warnings() {
    App app(GetModuleHandleW(nullptr)); auto h=islands_test::start(app);
    auto& port=app.desk.port;
    port.commit=[](const Settings03&){return false;};
    port.menu=[](int,GlyphMode){return 1;};
    auto a=item(h,201);SendMessageW(a,WM_RBUTTONUP,0,MAKELPARAM(8,8));
    auto label=item(h,213);CHECK(readDocument(label)->find(L"Не удалось")!=std::wstring::npos);
    RECT r{};CHECK(GetClientRect(label,&r)); Surface s(r.right,r.bottom);
    CHECK(SendMessageW(h,WM_CTLCOLORSTATIC,reinterpret_cast<WPARAM>(s.dc),reinterpret_cast<LPARAM>(label)));
    const auto rgb=[](COLORREF c){return RGB(GetBValue(c),GetGValue(c),GetRValue(c));};
    const double bg=luminance(rgb(GetPixel(s.dc,1,1))),fg=luminance(rgb(GetTextColor(s.dc)));
    const auto contrast=(std::max(bg,fg)+.05)/(std::min(bg,fg)+.05);
    std::fprintf(stderr,"Status contrast %.2f:1\n",contrast);CHECK(contrast>=4.5);
    islands_test::finish(app);std::puts("PASS GDI: commit failure status contrast");
}
void frame(bool editing) {
    App app(GetModuleHandleW(nullptr)); HWND h=islands_test::start(app);
    const int width=editing?400:900,height=editing?320:560;
    RECT client{}; CHECK(GetClientRect(h,&client)); auto box=bounds(h);
    SendMessageW(h,WM_DPICHANGED,MAKELONG(96,96),reinterpret_cast<LPARAM>(&box));
    CHECK(SetWindowPos(h,nullptr,0,0,width+box.right-box.left-client.right,height+box.bottom-box.top-client.bottom,
                       SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOSENDCHANGING));
    CHECK(GetClientRect(h,&client) && client.right==width && client.bottom==height);
    if (editing) {click(h,203); choose(h,206,2); click(h,208);}
    SetFocus(item(h,201)); assertLayout(h,2,editing?2:3,editing,96);
    Surface s(width,height);
    SendMessageW(h,WM_PRINTCLIENT,reinterpret_cast<WPARAM>(s.dc),PRF_CLIENT|PRF_ERASEBKGND);
    for (HWND c=GetWindow(h,GW_CHILD); c; c=GetWindow(c,GW_HWNDNEXT)) {
        if (!shown(c)) continue;
        RECT r=bounds(c); MapWindowPoints(nullptr,h,reinterpret_cast<POINT*>(&r),2);
        int saved=SaveDC(s.dc); CHECK(saved);
        SetViewportOrgEx(s.dc,r.left,r.top,nullptr);
        IntersectClipRect(s.dc,0,0,r.right-r.left,r.bottom-r.top);
        int id=GetDlgCtrlID(c);
        if (id>=201 && id<=204 && (GetWindowLongPtrW(c,GWL_STYLE)&BS_TYPEMASK)==BS_OWNERDRAW)
            owner(h,c,s.dc,(GetFocus()==c?ODS_FOCUS:0)|(IsWindowEnabled(c)?0:ODS_DISABLED));
        else SendMessageW(c,WM_PRINT,reinterpret_cast<WPARAM>(s.dc),PRF_CLIENT|PRF_ERASEBKGND|PRF_NONCLIENT|PRF_CHILDREN);
        CHECK(RestoreDC(s.dc,saved));
    }
    auto image=s.rgb(); islands_test::finish(app);
    CHECK(_setmode(_fileno(stdout),_O_BINARY)!=-1);
    CHECK(std::fwrite(image.data(),sizeof(DWORD),image.size(),stdout)==image.size());
}
} // namespace raster_test
