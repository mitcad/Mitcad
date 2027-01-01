// SPDX-License-Identifier: MIT
// The preview handler of MitCad designs (mitcad#7908, Windows), the second
// class of mitcad-thumbnails.dll: the preview pane of Explorer and of the
// system's file dialogs. Windows runs it in a process of its own
// (prevhost.exe, at low integrity), gives it the .mitcad file as a stream
// (IInitializeWithStream) and a window with a rectangle
// (IPreviewHandler::SetWindow), and asks for the preview (DoPreview).
//
// The handler reads the preview the design file carries, as the thumbnail
// handler does (readPicture), and draws it in a child window: scaled to fit
// the rectangle with its aspect ratio kept, centred, on the background the
// pane asks for (IPreviewHandlerVisuals), else the system's window colour. A
// design without a preview leaves the pane empty and is no error. For a file
// that is no design DoPreview fails, and Windows says in the pane that the
// file cannot be previewed.

#include "HandlerParts.hpp"

#include <objbase.h>
#include <ocidl.h>
#include <oleidl.h>
#include <propsys.h>
#include <shobjidl.h>

#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <new>
#include <vector>

// The module's own header, which the linker provides: its address is the
// DLL's instance.
extern "C" IMAGE_DOS_HEADER __ImageBase;

namespace {

using mitcad::thumbnails::gObjects;
using mitcad::thumbnails::readPicture;

const wchar_t* const kWindowClass = L"MitcadDesignPreview";

// The size asked of the reader: the largest side a design's preview has
// (core/model-base/src/design_preview.rs, MAX_SIDE), so that the window
// scales the preview itself and once.
constexpr std::uint32_t kLargestSide = 1024;

HINSTANCE moduleInstance() {
  return reinterpret_cast<HINSTANCE>(&__ImageBase);
}

class PreviewHandler final : public IInitializeWithStream,
                             public IPreviewHandler,
                             public IPreviewHandlerVisuals,
                             public IObjectWithSite,
                             public IOleWindow {
 public:
  PreviewHandler() { ++gObjects; }
  PreviewHandler(const PreviewHandler&) = delete;
  PreviewHandler& operator=(const PreviewHandler&) = delete;

  // IUnknown
  IFACEMETHODIMP QueryInterface(REFIID riid, void** object) override {
    if (!object) {
      return E_POINTER;
    }
    if (riid == IID_IUnknown || riid == __uuidof(IInitializeWithStream)) {
      *object = static_cast<IInitializeWithStream*>(this);
    } else if (riid == __uuidof(IPreviewHandler)) {
      *object = static_cast<IPreviewHandler*>(this);
    } else if (riid == __uuidof(IPreviewHandlerVisuals)) {
      *object = static_cast<IPreviewHandlerVisuals*>(this);
    } else if (riid == __uuidof(IObjectWithSite)) {
      *object = static_cast<IObjectWithSite*>(this);
    } else if (riid == __uuidof(IOleWindow)) {
      *object = static_cast<IOleWindow*>(this);
    } else {
      *object = nullptr;
      return E_NOINTERFACE;
    }
    AddRef();
    return S_OK;
  }
  IFACEMETHODIMP_(ULONG) AddRef() override { return ++references_; }
  IFACEMETHODIMP_(ULONG) Release() override {
    const ULONG left = --references_;
    if (left == 0) {
      delete this;
    }
    return left;
  }

  // IInitializeWithStream: the file, once until Unload.
  IFACEMETHODIMP Initialize(IStream* stream, DWORD /*mode*/) override {
    if (!stream) {
      return E_INVALIDARG;
    }
    if (stream_) {
      return HRESULT_FROM_WIN32(ERROR_ALREADY_INITIALIZED);
    }
    stream_ = stream;
    stream_->AddRef();
    return S_OK;
  }

  // IPreviewHandler: the window to draw in and the place in it, which may
  // change while the preview is shown.
  IFACEMETHODIMP SetWindow(HWND parent, const RECT* rect) override {
    if (!parent || !rect) {
      return E_INVALIDARG;
    }
    parent_ = parent;
    if (window_) {
      SetParent(window_, parent_);
    }
    return SetRect(rect);
  }
  IFACEMETHODIMP SetRect(const RECT* rect) override {
    if (!rect) {
      return E_INVALIDARG;
    }
    rect_ = *rect;
    if (window_) {
      SetWindowPos(window_, nullptr, rect_.left, rect_.top, rect_.right - rect_.left, rect_.bottom - rect_.top,
                   SWP_NOZORDER | SWP_NOACTIVATE);
    }
    return S_OK;
  }
  IFACEMETHODIMP DoPreview() override {
    if (!stream_ || !parent_ || window_) {
      return E_UNEXPECTED;
    }
    MitcadThumbnail picture{};
    const HRESULT read = readPicture(stream_, kLargestSide, picture);
    if (FAILED(read)) {
      return read;
    }
    HRESULT kept = S_OK;
    if (read == S_OK) {
      kept = keep(picture);
      mitcad_thumbnail_free(&picture);
    }
    return FAILED(kept) ? kept : openWindow();
  }
  IFACEMETHODIMP Unload() override {
    if (window_) {
      DestroyWindow(window_);
    }
    if (stream_) {
      stream_->Release();
      stream_ = nullptr;
    }
    rgba_.clear();
    drawn_.clear();
    width_ = 0;
    height_ = 0;
    return S_OK;
  }
  IFACEMETHODIMP SetFocus() override {
    if (!window_) {
      return S_FALSE;
    }
    ::SetFocus(window_);
    return S_OK;
  }
  IFACEMETHODIMP QueryFocus(HWND* window) override {
    if (!window) {
      return E_POINTER;
    }
    *window = ::GetFocus();
    return *window ? S_OK : S_FALSE;
  }
  // The preview has no keys of its own: they are the pane's.
  IFACEMETHODIMP TranslateAccelerator(MSG* message) override {
    HRESULT result = S_FALSE;
    IPreviewHandlerFrame* frame = nullptr;
    if (site_ && SUCCEEDED(site_->QueryInterface(__uuidof(IPreviewHandlerFrame), reinterpret_cast<void**>(&frame)))) {
      result = frame->TranslateAccelerator(message);
      frame->Release();
    }
    return result;
  }

  // IPreviewHandlerVisuals: the pane's colours; the preview has no text.
  IFACEMETHODIMP SetBackgroundColor(COLORREF color) override {
    background_ = color;
    compose();
    if (window_) {
      InvalidateRect(window_, nullptr, FALSE);
    }
    return S_OK;
  }
  IFACEMETHODIMP SetFont(const LOGFONTW* /*font*/) override { return S_OK; }
  IFACEMETHODIMP SetTextColor(COLORREF /*color*/) override { return S_OK; }

  // IObjectWithSite
  IFACEMETHODIMP SetSite(IUnknown* site) override {
    if (site) {
      site->AddRef();
    }
    if (site_) {
      site_->Release();
    }
    site_ = site;
    return S_OK;
  }
  IFACEMETHODIMP GetSite(REFIID riid, void** site) override {
    if (!site) {
      return E_POINTER;
    }
    *site = nullptr;
    return site_ ? site_->QueryInterface(riid, site) : E_FAIL;
  }

  // IOleWindow
  IFACEMETHODIMP GetWindow(HWND* window) override {
    if (!window) {
      return E_POINTER;
    }
    *window = parent_;
    return parent_ ? S_OK : E_FAIL;
  }
  IFACEMETHODIMP ContextSensitiveHelp(BOOL /*enter*/) override { return E_NOTIMPL; }

 private:
  ~PreviewHandler() {
    if (window_) {
      DestroyWindow(window_);
    }
    if (stream_) {
      stream_->Release();
    }
    if (site_) {
      site_->Release();
    }
    --gObjects;
  }

  HRESULT keep(const MitcadThumbnail& picture) {
    try {
      rgba_.assign(picture.pixels, picture.pixels + picture.length);
      drawn_.resize(picture.length);
    } catch (const std::bad_alloc&) {
      rgba_.clear();
      return E_OUTOFMEMORY;
    }
    width_ = static_cast<int>(picture.width);
    height_ = static_cast<int>(picture.height);
    compose();
    return S_OK;
  }

  // The picture on the background, as GDI draws it (BGRX).
  void compose() {
    const unsigned behind[3] = {GetBValue(background_), GetGValue(background_), GetRValue(background_)};
    for (std::size_t i = 0; i + 3 < rgba_.size(); i += 4) {
      const unsigned alpha = rgba_[i + 3];
      for (std::size_t channel = 0; channel < 3; ++channel) {
        const unsigned over = rgba_[i + 2 - channel];
        drawn_[i + channel] = static_cast<std::uint8_t>((over * alpha + behind[channel] * (255 - alpha) + 127) / 255);
      }
      drawn_[i + 3] = 0;
    }
  }

  HRESULT openWindow() {
    WNDCLASSEXW type{};
    type.cbSize = sizeof type;
    type.style = CS_HREDRAW | CS_VREDRAW;
    type.lpfnWndProc = &PreviewHandler::windowProc;
    type.hInstance = moduleInstance();
    type.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));  // IDC_ARROW
    type.lpszClassName = kWindowClass;
    if (!RegisterClassExW(&type)) {
      const DWORD error = GetLastError();
      if (error != ERROR_CLASS_ALREADY_EXISTS) {
        return HRESULT_FROM_WIN32(error);
      }
    }
    window_ = CreateWindowExW(0, kWindowClass, L"", WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, rect_.left, rect_.top,
                              rect_.right - rect_.left, rect_.bottom - rect_.top, parent_, nullptr, moduleInstance(),
                              this);
    return window_ ? S_OK : HRESULT_FROM_WIN32(GetLastError());
  }

  void paint(HWND window, HDC dc) const {
    RECT pane{};
    GetClientRect(window, &pane);
    if (pane.right <= 0 || pane.bottom <= 0) {
      return;
    }
    const int saved = SaveDC(dc);
    if (!drawn_.empty()) {
      int width = pane.right;
      int height = MulDiv(height_, pane.right, width_);
      if (height > pane.bottom) {
        width = MulDiv(width_, pane.bottom, height_);
        height = pane.bottom;
      }
      width = std::max(width, 1);
      height = std::max(height, 1);
      const int left = (pane.right - width) / 2;
      const int top = (pane.bottom - height) / 2;
      BITMAPINFO info{};
      info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
      info.bmiHeader.biWidth = width_;
      info.bmiHeader.biHeight = -height_;
      info.bmiHeader.biPlanes = 1;
      info.bmiHeader.biBitCount = 32;
      info.bmiHeader.biCompression = BI_RGB;
      SetStretchBltMode(dc, HALFTONE);
      SetBrushOrgEx(dc, 0, 0, nullptr);
      StretchDIBits(dc, left, top, width, height, 0, 0, width_, height_, drawn_.data(), &info, DIB_RGB_COLORS, SRCCOPY);
      // Only what is around the picture is filled, so that it does not
      // flicker as the pane is resized.
      ExcludeClipRect(dc, left, top, left + width, top + height);
    }
    if (HBRUSH brush = CreateSolidBrush(background_)) {
      FillRect(dc, &pane, brush);
      DeleteObject(brush);
    }
    RestoreDC(dc, saved);
  }

  static LRESULT CALLBACK windowProc(HWND window, UINT message, WPARAM wparam, LPARAM lparam) {
    if (message == WM_NCCREATE) {
      const auto* create = reinterpret_cast<const CREATESTRUCTW*>(lparam);
      SetWindowLongPtrW(window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(create->lpCreateParams));
      return DefWindowProcW(window, message, wparam, lparam);
    }
    auto* handler = reinterpret_cast<PreviewHandler*>(GetWindowLongPtrW(window, GWLP_USERDATA));
    if (!handler) {
      return DefWindowProcW(window, message, wparam, lparam);
    }
    switch (message) {
      case WM_ERASEBKGND:
        return 1;  // paint draws all of it
      case WM_PAINT: {
        PAINTSTRUCT painting{};
        if (HDC dc = BeginPaint(window, &painting)) {
          handler->paint(window, dc);
          EndPaint(window, &painting);
        }
        return 0;
      }
      case WM_PRINTCLIENT:
        handler->paint(window, reinterpret_cast<HDC>(wparam));
        return 0;
      case WM_NCDESTROY:
        // Also when the pane destroys its window with this one in it.
        SetWindowLongPtrW(window, GWLP_USERDATA, 0);
        handler->window_ = nullptr;
        break;
      default:
        break;
    }
    return DefWindowProcW(window, message, wparam, lparam);
  }

  std::atomic<ULONG> references_{1};
  IStream* stream_ = nullptr;
  IUnknown* site_ = nullptr;
  HWND parent_ = nullptr;
  RECT rect_{};
  HWND window_ = nullptr;
  COLORREF background_ = GetSysColor(COLOR_WINDOW);
  // The design's preview (RGBA) and its picture on the background (BGRX),
  // row by row from the top; empty for a design without one.
  int width_ = 0;
  int height_ = 0;
  std::vector<std::uint8_t> rgba_;
  std::vector<std::uint8_t> drawn_;
};

}  // namespace

namespace mitcad::thumbnails {

HRESULT makePreviewHandler(REFIID riid, void** object) {
  auto* handler = new (std::nothrow) PreviewHandler();
  if (!handler) {
    return E_OUTOFMEMORY;
  }
  const HRESULT hr = handler->QueryInterface(riid, object);
  handler->Release();
  return hr;
}

void unregisterPreviewWindow() {
  UnregisterClassW(kWindowClass, moduleInstance());
}

}  // namespace mitcad::thumbnails
