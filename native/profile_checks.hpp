#pragma once
#include "test_profile.hpp"
#include <vector>
namespace profile_test {
using namespace desk_test;
constexpr Settings03 specimen{1,0,false,true,true,GlyphMode::original,GlyphMode::mono};
// Called only after the profile has locked and validated the unique test directory.
std::vector<unsigned char> bytes() {
    HANDLE f=CreateFileW(L"islands.bin",GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    CHECK(f!=INVALID_HANDLE_VALUE);
    BY_HANDLE_FILE_INFORMATION info{}; CHECK(GetFileInformationByHandle(f,&info));
    CHECK(!(info.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT) && info.nNumberOfLinks==1);
    CHECK(!info.nFileSizeHigh && info.nFileSizeLow>0 && info.nFileSizeLow<4096);
    std::vector<unsigned char> data(info.nFileSizeLow); DWORD count{};
    CHECK(ReadFile(f,data.data(),info.nFileSizeLow,&count,nullptr) && count==info.nFileSizeLow);
    CHECK(CloseHandle(f)); return data;
}
void denied() {
    TestProfile p; CHECK(!p.open()); CHECK(!p.commit(specimen));
    std::puts("PASS no live builder handle or wrong directory: no profile access");
}
void blocked(bool linked) {
    TestProfile p; CHECK(p.open()); Settings03 got{};
    if (linked) CHECK(!p.load(got) && got==Settings03{});
    else CHECK(p.load(got) && got==specimen);
    CHECK(!p.commit(Settings03{}));
    std::puts(linked ? "PASS hard-linked file: denied read and replacement" :
                      "PASS occupied temporary: denied replacement");
}
void write() {
    using Fault=TestProfile::Fault;
    TestProfile p; CHECK(p.open()); TestProfile second; CHECK(!second.open());
    Settings03 got=specimen; CHECK(p.load(got) && got==Settings03{});
    CHECK(GetFileAttributesW(L"islands.bin")==INVALID_FILE_ATTRIBUTES && GetLastError()==ERROR_FILE_NOT_FOUND);
    CHECK(p.commit(specimen)); const auto original=bytes();
    HANDLE lock=CreateFileW(L"islands.bin",GENERIC_READ,FILE_SHARE_READ,nullptr,OPEN_EXISTING,FILE_FLAG_OPEN_REPARSE_POINT,nullptr);
    CHECK(lock!=INVALID_HANDLE_VALUE);
    { App app(GetModuleHandleW(nullptr)); app.desk.port.commit=[&](const Settings03& s){return p.commit(s);};
      auto h=islands_test::start(app,specimen);click(h,203);choose(h,205,2);click(h,209);
      CHECK(shown(item(h,210)) && app.desk.saved()==specimen && bytes()==original);
      CHECK(CloseHandle(lock));click(h,209);CHECK(app.desk.saved().system==2 && !shown(item(h,210)));
      click(h,204);CHECK(bytes()==original);islands_test::finish(app); }
    Settings03 invalid=specimen; invalid.islands=4; CHECK(!p.commit(invalid));
    invalid=specimen; invalid.bookMode=static_cast<GlyphMode>(-1); CHECK(!p.commit(invalid));
    CHECK(bytes()==original);
    for (auto fault:{Fault::shortWrite,Fault::flush,Fault::replace}) {
        App app(GetModuleHandleW(nullptr)); int writes=0; auto inject=fault;
        app.desk.port.commit=[&](const Settings03& s){++writes;return p.commit(s,inject);};
        auto h=islands_test::start(app,specimen);
        CHECK(!IsWindowEnabled(item(h,204)));
        click(h,203); choose(h,205,3); keyPress(app,VK_ESCAPE); click(h,203); click(h,209);
        CHECK(!writes && bytes()==original);
        click(h,203); choose(h,205,2); click(h,209);
        CHECK(writes==1 && shown(item(h,210)) && app.desk.saved()==specimen && bytes()==original);
        CHECK(p.load(got) && got==specimen);
        inject=Fault::none; click(h,209); auto altered=specimen; altered.system=2;
        CHECK(writes==2 && !shown(item(h,210)) && p.load(got) && got==altered);
        const auto changed=bytes(); CHECK(changed!=original);
        inject=fault; click(h,204);
        CHECK(writes==3 && IsWindowEnabled(item(h,204)) && app.desk.saved()==altered && bytes()==changed);
        inject=Fault::none; click(h,204);
        CHECK(writes==4 && !IsWindowEnabled(item(h,204)) && p.load(got) && got==specimen && bytes()==original);
        click(h,203); choose(h,206,1); islands_test::finish(app); CHECK(writes==4 && bytes()==original);
    }
    std::puts("PASS isolated profile: exclusive writer, validation, short write/flush/replace failures, byte-exact retry and Undo");
}
// Exercise the opposite of every saved field through the desk, then restore
// in a fresh process. Only this test process is connected to file storage.
void alternate(bool restart) {
    constexpr Settings03 alt{3,1,true,false,false,GlyphMode::mono,GlyphMode::original};
    TestProfile p; CHECK(p.open()); Settings03 got{}; CHECK(p.load(got));
    CHECK(got==(restart ? alt : specimen));
    App app(GetModuleHandleW(nullptr)); int writes=0;
    auto& d=app.desk;
    d.port.commit=[&](const Settings03& s){++writes;return p.commit(s);};
    d.port.menu=[](int id,GlyphMode){return id==201?2:1;};
    auto h=islands_test::start(app,got);
    if (!restart) {
        click(h,203); choose(h,205,3); choose(h,206,1); click(h,207); click(h,208);
        d.port.ctrlDown=[]{return true;}; SetFocus(item(h,201)); keyPress(app,VK_UP);
        for (int id:{201,202}) SendMessageW(h,WM_CONTEXTMENU,reinterpret_cast<WPARAM>(item(h,id)),-1);
        CHECK(!writes); click(h,209); CHECK(writes==1 && d.saved()==alt);
    } else {
        CHECK(!writes && !IsWindowEnabled(item(h,204)) && !app.connected && !app.snapshot);
        click(h,203); assertLayout(h,3,1,true);
        CHECK(SendMessageW(item(h,207),BM_GETCHECK,0,0)==BST_CHECKED);
        CHECK(SendMessageW(item(h,208),BM_GETCHECK,0,0)==BST_UNCHECKED);
        CHECK(bounds(item(h,201)).bottom<=bounds(item(h,202)).top);
        keyPress(app,VK_ESCAPE); CHECK(!writes);
    }
    islands_test::finish(app);
    std::puts(restart ? "PASS alternative restored: all fields" : "PASS alternative Apply: all fields");
}
void read(bool damaged) {
    TestProfile p; CHECK(p.open()); Settings03 got=damaged?specimen:Settings03{};
    const auto before=bytes(); CHECK(p.load(got)==!damaged);
    CHECK(got==(damaged?Settings03{}:specimen));
    App app(GetModuleHandleW(nullptr)); int writes=0;
    app.desk.port.commit=[&](const Settings03& s){++writes;return p.commit(s);};
    const auto h=islands_test::start(app,got);
    CHECK(!app.connected && !app.snapshot && !app.timer && !IsWindowEnabled(item(h,204)));
    assertLayout(h,got.system,got.islands,false);
    if (!damaged) CHECK(bounds(item(h,202)).right<=bounds(item(h,201)).left);
    CHECK(!writes);
    if (damaged) {
        click(h,203); choose(h,205,0); click(h,209);
        CHECK(writes==1 && bytes()==before && shown(item(h,210)) && app.desk.saved()==Settings03{});
        CHECK(GetFileAttributesW(L"islands.bin.tmp")==INVALID_FILE_ATTRIBUTES && GetLastError()==ERROR_FILE_NOT_FOUND);
    }
    islands_test::finish(app); CHECK(bytes()==before);
    std::puts(damaged?"PASS invalid profile: defaults, no writes":"PASS new process: restored islands, no inherited consent or Undo");
}
} // namespace profile_test
