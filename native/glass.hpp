#pragma once
#include <windows.h>
#include "islands.hpp"

namespace optima::glass {

inline bool highContrast() {
    HIGHCONTRASTW hc{};
    hc.cbSize = sizeof(hc);
    return SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, &hc, 0) &&
           (hc.dwFlags & HCF_HIGHCONTRASTON) != 0;
}

inline COLORREF ink(bool hc) {
    return hc ? GetSysColor(COLOR_WINDOWTEXT) : RGB(0xf4, 0xf8, 0xfa);
}

inline COLORREF panel(bool hc) {
    return hc ? GetSysColor(COLOR_WINDOW) : RGB(0x17, 0x2a, 0x3b);
}

namespace detail {
inline constexpr COLORREF band = RGB(0x10, 0x1b, 0x28);
inline constexpr COLORREF shine = RGB(0x35, 0x4a, 0x5c);
inline constexpr COLORREF hover = RGB(0x26, 0x3d, 0x50);
inline constexpr COLORREF pressed = RGB(0x36, 0x54, 0x68);
inline constexpr COLORREF focus = RGB(0x8c, 0xe5, 0xd2);
inline constexpr COLORREF muted = RGB(0xa3, 0xb3, 0xbf);
inline constexpr COLORREF work = RGB(0xef, 0xf4, 0xf7);

inline LONG px(int dip, UINT dpi) {
    return MulDiv(dip, static_cast<int>(dpi ? dpi : 96), 96);
}
inline LONG width(RECT r) { return r.right - r.left; }
inline LONG height(RECT r) { return r.bottom - r.top; }
inline LONG smaller(LONG a, LONG b) { return a < b ? a : b; }
inline RECT inset(RECT r, LONG x, LONG y) {
    return {r.left + x, r.top + y, r.right - x, r.bottom - y};
}

struct SavedDC {
    HDC dc;
    int level;
    explicit SavedDC(HDC target) : dc(target), level(SaveDC(target)) {}
    ~SavedDC() { if (level) RestoreDC(dc, level); }
    SavedDC(const SavedDC&) = delete;
    SavedDC& operator=(const SavedDC&) = delete;
};

inline bool clip(HDC dc, RECT r) {
    if (IsRectEmpty(&r)) return false;
    const int kind = IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    return kind != ERROR && kind != NULLREGION;
}

inline void fill(HDC dc, RECT r, COLORREF color) {
    if (IsRectEmpty(&r)) return;
    if (const auto brush = CreateSolidBrush(color)) {
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    }
}

inline void roundFill(HDC dc, RECT r, LONG radius, COLORREF color) {
    if (IsRectEmpty(&r)) return;
    const LONG d = smaller(2 * radius, smaller(width(r), height(r)));
    if (d <= 1) {
        fill(dc, r, color);
        return;
    }
    if (const auto shape = CreateRoundRectRgn(r.left, r.top, r.right, r.bottom, d, d)) {
        if (const auto brush = CreateSolidBrush(color)) {
            FillRgn(dc, shape, brush);
            DeleteObject(brush);
        }
        DeleteObject(shape);
    }
}

inline void outline(HDC dc, RECT r, LONG radius, LONG weight, COLORREF edge, COLORREF face) {
    if (!weight) {
        roundFill(dc, r, radius, face);
        return;
    }
    roundFill(dc, r, radius, edge);
    roundFill(dc, inset(r, weight, weight), radius - weight, face);
}

// Own only fonts created here. Deselect each one before deleting it.
struct LabelFont {
    HDC dc;
    HGDIOBJ prior;
    HFONT owned{};
    explicit LabelFont(HDC target) : dc(target), prior(GetCurrentObject(target, OBJ_FONT)) {}
    ~LabelFont() {
        if (owned) {
            SelectObject(dc, prior);
            DeleteObject(owned);
        }
    }
    LabelFont(const LabelFont&) = delete;
    LabelFont& operator=(const LabelFont&) = delete;

    bool replace(const LOGFONTW& spec) {
        if (!prior) return false;
        const auto next = CreateFontIndirectW(&spec);
        if (!next) return false;
        if (!SelectObject(dc, next)) {
            DeleteObject(next);
            return false;
        }
        if (owned) DeleteObject(owned);
        owned = next;
        return true;
    }
};

inline SIZE measure(HDC dc, const wchar_t* text, int length, LONG maxWidth, bool wrap) {
    if (!wrap) {
        SIZE size{};
        return GetTextExtentPoint32W(dc, text, length, &size) ? size : SIZE{};
    }
    RECT measureRect{0, 0, maxWidth, 0};
    const int h = DrawTextW(dc, text, length, &measureRect, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    return {width(measureRect), h};
}

inline bool fits(SIZE size, RECT area) {
    return size.cy > 0 && size.cy <= height(area) && size.cx <= width(area);
}

inline SIZE fitLabel(LabelFont& font, LOGFONTW spec, UINT dpi, const wchar_t* text,
                     int length, RECT area, bool wrap) {
    if (IsRectEmpty(&area)) return {};
    SIZE size = measure(font.dc, text, length, width(area), wrap);
    if (fits(size, area)) return size;
    const LONG nominal = spec.lfHeight < 0 ? -spec.lfHeight : spec.lfHeight;
    spec.lfWidth = 0;
    for (LONG h = smaller(nominal - 1, px(14, dpi)); h >= px(8, dpi) && h > 0; --h) {
        spec.lfHeight = -h;
        if (!font.replace(spec)) continue;
        size = measure(font.dc, text, length, width(area), wrap);
        if (fits(size, area)) return size;
    }
    return {};
}

inline void drawLabel(HDC dc, const wchar_t* text, int length, RECT area, SIZE size, bool wrap) {
    if (!length || IsRectEmpty(&area)) return;
    if (wrap) {
        if (fits(size, area)) area.top += (height(area) - size.cy) / 2;
        DrawTextW(dc, text, length, &area, DT_CENTER | DT_WORDBREAK | DT_NOPREFIX);
    } else {
        DrawTextW(dc, text, length, &area, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
}

// Glyph geometry uses a 24 x 24 design grid. The same paths are used in every mode.
template<int N>
inline void shape(HDC dc, RECT r, const POINT (&path)[N], COLORREF color) {
    POINT points[N]{};
    for (int i = 0; i < N; ++i) {
        points[i] = {r.left + MulDiv(static_cast<int>(path[i].x), static_cast<int>(width(r)), 24),
                     r.top + MulDiv(static_cast<int>(path[i].y), static_cast<int>(height(r)), 24)};
    }
    SetDCBrushColor(dc, color);
    Polygon(dc, points, N);
}

inline void glyph(HDC dc, RECT r, int id, bool color, COLORREF fg, COLORREF face) {
    if (!SelectObject(dc, GetStockObject(DC_BRUSH)) ||
        !SelectObject(dc, GetStockObject(NULL_PEN))) return;
    SetROP2(dc, R2_COPYPEN);
    if (id == 201) {
        constexpr POINT paper[]{{4,3},{6,1},{18,1},{20,3},{20,23},{18,21},{16,23},
                                {14,21},{12,23},{10,21},{8,23},{6,21},{4,23}};
        constexpr POINT row1[]{{7,6},{17,6},{17,8},{7,8}};
        constexpr POINT row2[]{{7,10},{17,10},{17,12},{7,12}};
        constexpr POINT total[]{{11,15},{17,15},{17,17},{11,17}};
        const COLORREF lines = color ? RGB(0x53, 0x39, 0x25) : face;
        shape(dc, r, paper, color ? RGB(0xf7, 0xdb, 0xa2) : fg);
        shape(dc, r, row1, lines);
        shape(dc, r, row2, lines);
        shape(dc, r, total, lines);
    } else {
        constexpr POINT left[]{{1,4},{4,3},{8,3},{11,5},{11,21},{8,19},{4,19},{1,20}};
        constexpr POINT right[]{{13,5},{16,3},{20,3},{23,4},{23,20},{20,19},{16,19},{13,21}};
        constexpr POINT entryL[]{{3,8},{7,8},{9,9},{9,11},{7,10},{3,10}};
        constexpr POINT entryR[]{{15,9},{17,8},{21,8},{21,10},{17,10},{15,11}};
        const COLORREF lines = color ? RGB(0x1b, 0x46, 0x54) : face;
        shape(dc, r, left, color ? RGB(0x8c, 0xe5, 0xd2) : fg);
        shape(dc, r, right, color ? RGB(0xa5, 0xca, 0xf4) : fg);
        shape(dc, r, entryL, lines);
        shape(dc, r, entryR, lines);
    }
}
} // namespace detail

inline void background(HDC dc, RECT client, RECT system, RECT islands,
                       const RECT* frames, int nFrames, UINT dpi, bool hc) {
    using namespace detail;
    if (!dc || IsRectEmpty(&client)) return;
    const SavedDC saved(dc);
    if (!saved.level || !clip(dc, client)) return;
    fill(dc, client, hc ? GetSysColor(COLOR_WINDOW) : work);
    const COLORREF strip = hc ? GetSysColor(COLOR_BTNFACE) : band;
    fill(dc, system, strip);
    fill(dc, islands, strip);
    if (!frames || nFrames <= 0 || !clip(dc, islands)) return;
    const COLORREF edge = hc ? ink(true) : shine;
    const COLORREF face = panel(hc);
    for (int i = 0; i < nFrames; ++i) {
        outline(dc, frames[i], px(10, dpi), px(1, dpi), edge, face);
    }
}

inline void button(HDC dc, RECT r, UINT dpi, int id, GlyphMode mode, const wchar_t* text,
                   HFONT font, UINT state, bool hot, bool hc) {
    using namespace detail;
    if (!dc || IsRectEmpty(&r) || id < 201 || id > 204) return;
    const SavedDC saved(dc);
    if (!saved.level || !clip(dc, r)) return;

    const bool doc = id == 201 || id == 202;
    const bool disabled = (state & ODS_DISABLED) != 0;
    const bool down = !disabled && (state & ODS_SELECTED) != 0;
    const bool over = !disabled && (hot || (state & ODS_HOTLIGHT) != 0);
    const bool focused = !disabled && (state & ODS_FOCUS) && !(state & ODS_NOFOCUSRECT);
    const COLORREF strip = hc ? GetSysColor(COLOR_BTNFACE) : band;
    const COLORREF base = doc ? panel(hc) : strip;
    COLORREF fg = ink(hc);
    COLORREF edge = shine;
    COLORREF face = disabled ? RGB(0x1c, 0x2b, 0x38) : down ? pressed : over ? hover : panel(false);
    if (hc) {
        fg = disabled ? GetSysColor(COLOR_GRAYTEXT) : down ? GetSysColor(COLOR_HIGHLIGHTTEXT) :
             doc ? ink(true) : GetSysColor(COLOR_BTNTEXT);
        face = down ? GetSysColor(COLOR_HIGHLIGHT) : base;
        edge = down ? fg : over ? GetSysColor(COLOR_HIGHLIGHT) : fg;
        if (focused) edge = down ? fg : GetSysColor(COLOR_HIGHLIGHT);
    } else {
        if (disabled) fg = muted;
        if (focused) edge = focus;
    }
    const LONG one = px(1, dpi);
    fill(dc, r, base);
    const LONG stroke = focused ? px(2, dpi) : (hc || !doc || over || down ? one : 0L);
    outline(dc, inset(r, one, one), px(7, dpi), stroke, edge, face);

    const RECT content = inset(r, px(5, dpi), px(3, dpi));
    if (IsRectEmpty(&content)) return;
    if (!font || !SelectObject(dc, font)) SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, fg);
    SetTextAlign(dc, TA_LEFT | TA_TOP | TA_NOUPDATECP);
    SetTextCharacterExtra(dc, 0);
    LabelFont labelFont(dc);
    LOGFONTW spec{};
    if (const auto active = GetCurrentObject(dc, OBJ_FONT)) {
        GetObjectW(active, sizeof(spec), &spec);
    }
    if (hc && spec.lfQuality != NONANTIALIASED_QUALITY) {
        spec.lfQuality = NONANTIALIASED_QUALITY;
        if (spec.lfHeight) labelFont.replace(spec);
    }

    const int length = text ? lstrlenW(text) : 0;
    if (!doc) {
        if (length) {
            const SIZE size = fitLabel(labelFont, spec, dpi, text, length, content, true);
            drawLabel(dc, text, length, content, size, true);
        }
        return;
    }

    const LONG side = px(24, dpi);
    const bool color = !disabled && !hc && mode == GlyphMode::original;
    const LONG y = content.top + (height(content) - side) / 2;
    if (!length) {
        if (side > 0 && side <= width(content) && side <= height(content)) {
            const LONG x = content.left + (width(content) - side) / 2;
            glyph(dc, {x, y, x + side, y + side}, id, color, fg, face);
        }
        return;
    }

    const SIZE full = measure(dc, text, length, width(content), false);
    const LONG gap = px(4, dpi);
    const LONG row = side + gap + full.cx;
    if (side > 0 && side <= height(content) && row <= width(content) && fits(full, content)) {
        const LONG x = content.left + (width(content) - row) / 2;
        glyph(dc, {x, y, x + side, y + side}, id, color, fg, face);
        drawLabel(dc, text, length, {x + side + gap, content.top, x + row, content.bottom}, full, false);
        return;
    }

    // Keep the 24-DIP glyph; fit the caption in the remaining height beneath it.
    if (side > 0 && side <= width(content)) {
        const LONG labelGap = px(1, dpi);
        RECT below = content;
        below.top += side + labelGap;
        const SIZE small = fitLabel(labelFont, spec, dpi, text, length, below, false);
        if (fits(small, below)) {
            const LONG x = content.left + (width(content) - side) / 2;
            const LONG top = content.top + (height(content) - side - labelGap - small.cy) / 2;
            glyph(dc, {x, top, x + side, top + side}, id, color, fg, face);
            below.top = top + side + labelGap;
            below.bottom = below.top + small.cy;
            drawLabel(dc, text, length, below, small, false);
            return;
        }
    }
    // Outside the supported geometry, prefer the caption to a clipped glyph.
    const SIZE size = fitLabel(labelFont, spec, dpi, text, length, content, true);
    drawLabel(dc, text, length, content, size, true);
}
} // namespace optima::glass
