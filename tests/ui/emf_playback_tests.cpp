#include "test_helpers.h"

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <objidl.h>
#include <gdiplus.h>
#include <cmath>

// Exercise both standard Windows playback APIs using the exported file, not
// the engine's record parser. In particular, a valid but empty EMF must fail.
void checkEmfPlayback(const QString &file) {
    ULONG_PTR token = 0;
    Gdiplus::GdiplusStartupInput input;
    check(Gdiplus::GdiplusStartup(&token, &input, nullptr) == Gdiplus::Ok, "GDI+ startup failed");
    {
        const auto path = file.toStdWString();
        Gdiplus::Metafile emf(path.c_str());
        Gdiplus::MetafileHeader header;
        check(emf.GetLastStatus() == Gdiplus::Ok && emf.GetMetafileHeader(&header) == Gdiplus::Ok,
              "Windows could not read exported EMF");
        check(header.IsEmfPlusDual() && emf.GetWidth() == 3600 && emf.GetHeight() == 2560,
              "EMF must include dual vector records and its full intrinsic preview size");
        check(std::abs(header.GetDpiX() - 384.f) < 0.1f && std::abs(header.GetDpiY() - 384.f) < 0.1f,
              "EMF physical dimensions changed");
        auto ink = [](Gdiplus::Bitmap &bitmap) {
            unsigned count = 0;
            for (UINT y = 0; y < bitmap.GetHeight(); y += 2) {
                for (UINT x = 0; x < bitmap.GetWidth(); x += 2) {
                    Gdiplus::Color color;
                    check(bitmap.GetPixel(x, y, &color) == Gdiplus::Ok, "EMF pixel read failed");
                    if (color.GetR() < 245 || color.GetG() < 245 || color.GetB() < 245)
                        ++count;
                }
            }
            return count;
        };
        Gdiplus::Bitmap modern(900, 640, PixelFormat32bppARGB);
        Gdiplus::Bitmap classic(900, 640, PixelFormat32bppARGB);
        {
            Gdiplus::Graphics graphics(&modern);
            graphics.Clear(Gdiplus::Color(255, 255, 255));
            check(graphics.DrawImage(&emf, 0, 0, 900, 640) == Gdiplus::Ok, "EMF+ playback failed");
        }
        {
            Gdiplus::Graphics graphics(&classic);
            graphics.Clear(Gdiplus::Color(255, 255, 255));
            auto handle = GetEnhMetaFileW(path.c_str());
            check(handle != nullptr, "Classic EMF load failed");
            const RECT rect{0, 0, 900, 640};
            auto dc = graphics.GetHDC();
            const bool played = PlayEnhMetaFile(dc, handle, &rect) != FALSE;
            graphics.ReleaseHDC(dc);
            DeleteEnhMetaFile(handle);
            check(played, "Classic EMF playback failed");
        }
        const auto modernInk = ink(modern), classicInk = ink(classic);
        check(modernInk > 100 && classicInk > 100 && modernInk < classicInk * 4 && classicInk < modernInk * 4,
              "EMF render is empty or the two playback paths diverge substantially");
    }
    Gdiplus::GdiplusShutdown(token);
}
