#include "ui.hpp"

int WINAPI wWinMain(HINSTANCE instance, HINSTANCE, PWSTR, int show) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    WNDCLASSEXW cls{};
    cls.cbSize = sizeof(cls);
    cls.lpfnWndProc = procedure;
    cls.hInstance = instance;
    cls.hIcon = LoadIconW(nullptr, IDI_APPLICATION);
    cls.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    cls.hbrBackground = reinterpret_cast<HBRUSH>(COLOR_WINDOW + 1);
    cls.lpszClassName = windowClass;
    if (!RegisterClassExW(&cls)) return 1;

    App app(instance);
    app.desk.port.ctrlDown=[]{return GetKeyState(VK_CONTROL)<0;};
    app.platform.show=ShowWindow;
    app.platform.activate=SetActiveWindow;
    app.platform.confirm=[](HWND owner){
        return MessageBoxW(owner,L"Правки существуют только в памяти. Закрыть книгу и потерять правки?",
            L"Несохранённые правки",MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING)==IDYES;
    };
    RECT work{};
    if (!SystemParametersInfoW(SPI_GETWORKAREA, 0, &work, 0)) return 1;
    if (!createWindow(app.receipt, work) || !createWindow(app.book, work)) {
        if (app.receipt.handle) DestroyWindow(app.receipt.handle);
        if (app.book.handle) DestroyWindow(app.book.handle);
        return 1;
    }
    refreshPair(app);
    ShowWindow(app.book.handle, SW_SHOWNOACTIVATE);
    ShowWindow(app.receipt.handle, show);
    MSG msg{};
    int result;
    while ((result = GetMessageW(&msg, nullptr, 0, 0)) > 0) {
        if (!routeInput(app, msg)) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    return result < 0 ? 1 : static_cast<int>(msg.wParam);
}
