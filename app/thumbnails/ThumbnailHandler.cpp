// SPDX-License-Identifier: MIT
// mitcad-thumbnails.dll (mitcad#1695, Windows): Explorer's thumbnails and
// previews of MitCad designs, an in-process COM server of two classes
// (ThumbnailHandler.hpp's CLSIDs). This file has the thumbnail handler, the
// class factories and the DLL's exports; the preview handler (mitcad#7908)
// is in PreviewHandler.cpp, what both share in HandlerParts.cpp.
//
// Explorer, or the isolated process it runs thumbnail handlers in, gives the
// thumbnail handler the .mitcad file as a stream (IInitializeWithStream) and
// asks for a picture of at most cx pixels a side
// (IThumbnailProvider::GetThumbnail). The handler reads the stream and asks
// the thumbnailer's C ABI (core/thumbnailer-capi/include/mitcad_thumbnailer.h,
// the same reader as the Linux thumbnailer's) for the preview the design
// file carries, scaled down to fit and never up; it returns those pixels as
// a 32-bit top-down DIB section with alpha (WTSAT_ARGB).
//
// A design without a preview (saved before MitCad kept them, or by a
// program without a 3D view) gives no picture and no error of its own:
// WTS_E_FAILEDEXTRACTION, on which Explorer shows the file type's icon. A
// file that is no design, or whose preview cannot be read, gives
// HRESULT_FROM_WIN32(ERROR_INVALID_DATA); a file over kMaxFileBytes
// HRESULT_FROM_WIN32(ERROR_FILE_TOO_LARGE). Nothing is shown or logged.
//
// The installer registers the classes for .mitcad and removes them on
// uninstall (packaging/windows/filetype.nsh); the DLL needs no
// DllRegisterServer. Its exports: DllGetClassObject, DllCanUnloadNow
// (mitcad-thumbnails.def).

#include "ThumbnailHandler.hpp"

#include <objbase.h>
#include <propsys.h>
#include <thumbcache.h>

#include <atomic>
#include <cstdint>
#include <new>

#include "HandlerParts.hpp"

namespace {

using mitcad::thumbnails::gObjects;
using mitcad::thumbnails::kHandlerClsid;
using mitcad::thumbnails::kPreviewClsid;
using mitcad::thumbnails::makePreviewHandler;
using mitcad::thumbnails::readPicture;

// The class factories' locks: the DLL may be unloaded only when they and
// the objects alive are zero.
std::atomic<long> gLocks{0};

// RGBA pixels, row by row from the top, as a 32-bit top-down DIB section
// (BGRA, alpha not premultiplied, as WTSAT_ARGB wants); null on failure.
HBITMAP toBitmap(const MitcadThumbnail& thumbnail) {
  BITMAPINFO info{};
  info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
  info.bmiHeader.biWidth = static_cast<LONG>(thumbnail.width);
  info.bmiHeader.biHeight = -static_cast<LONG>(thumbnail.height);
  info.bmiHeader.biPlanes = 1;
  info.bmiHeader.biBitCount = 32;
  info.bmiHeader.biCompression = BI_RGB;
  void* bits = nullptr;
  HBITMAP bitmap = CreateDIBSection(nullptr, &info, DIB_RGB_COLORS, &bits, nullptr, 0);
  if (!bitmap || !bits) {
    if (bitmap) {
      DeleteObject(bitmap);
    }
    return nullptr;
  }
  auto* out = static_cast<std::uint8_t*>(bits);
  const std::size_t count = static_cast<std::size_t>(thumbnail.width) * thumbnail.height;
  for (std::size_t i = 0; i < count; ++i) {
    const std::uint8_t* rgba = thumbnail.pixels + i * 4;
    out[i * 4 + 0] = rgba[2];
    out[i * 4 + 1] = rgba[1];
    out[i * 4 + 2] = rgba[0];
    out[i * 4 + 3] = rgba[3];
  }
  GdiFlush();
  return bitmap;
}

class ThumbnailHandler final : public IInitializeWithStream, public IThumbnailProvider {
 public:
  ThumbnailHandler() { ++gObjects; }
  ThumbnailHandler(const ThumbnailHandler&) = delete;
  ThumbnailHandler& operator=(const ThumbnailHandler&) = delete;

  // IUnknown
  IFACEMETHODIMP QueryInterface(REFIID riid, void** object) override {
    if (!object) {
      return E_POINTER;
    }
    if (riid == IID_IUnknown || riid == __uuidof(IInitializeWithStream)) {
      *object = static_cast<IInitializeWithStream*>(this);
    } else if (riid == __uuidof(IThumbnailProvider)) {
      *object = static_cast<IThumbnailProvider*>(this);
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

  // IInitializeWithStream: the file, once.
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

  // IThumbnailProvider: the preview at most cx pixels a side.
  IFACEMETHODIMP GetThumbnail(UINT cx, HBITMAP* bitmap, WTS_ALPHATYPE* alpha) override {
    if (!bitmap || !alpha) {
      return E_POINTER;
    }
    *bitmap = nullptr;
    *alpha = WTSAT_UNKNOWN;
    if (!stream_) {
      return E_UNEXPECTED;
    }
    if (cx == 0) {
      return E_INVALIDARG;
    }
    MitcadThumbnail thumbnail{};
    const HRESULT read = readPicture(stream_, static_cast<std::uint32_t>(cx), thumbnail);
    if (read != S_OK) {
      return read == S_FALSE ? WTS_E_FAILEDEXTRACTION : read;
    }
    HBITMAP made = toBitmap(thumbnail);
    mitcad_thumbnail_free(&thumbnail);
    if (!made) {
      return E_OUTOFMEMORY;
    }
    *bitmap = made;
    *alpha = WTSAT_ARGB;
    return S_OK;
  }

 private:
  ~ThumbnailHandler() {
    if (stream_) {
      stream_->Release();
    }
    --gObjects;
  }

  std::atomic<ULONG> references_{1};
  IStream* stream_ = nullptr;
};

HRESULT makeThumbnailHandler(REFIID riid, void** object) {
  auto* handler = new (std::nothrow) ThumbnailHandler();
  if (!handler) {
    return E_OUTOFMEMORY;
  }
  const HRESULT hr = handler->QueryInterface(riid, object);
  handler->Release();
  return hr;
}

// The factory of one class, whose objects `make` makes.
class ClassFactory final : public IClassFactory {
 public:
  using Make = HRESULT (*)(REFIID riid, void** object);
  explicit ClassFactory(Make make) : make_(make) {}

  IFACEMETHODIMP QueryInterface(REFIID riid, void** object) override {
    if (!object) {
      return E_POINTER;
    }
    if (riid == IID_IUnknown || riid == IID_IClassFactory) {
      *object = static_cast<IClassFactory*>(this);
      AddRef();
      return S_OK;
    }
    *object = nullptr;
    return E_NOINTERFACE;
  }
  // Static factories: their references keep nothing alive (LockServer
  // does).
  IFACEMETHODIMP_(ULONG) AddRef() override { return 2; }
  IFACEMETHODIMP_(ULONG) Release() override { return 1; }

  IFACEMETHODIMP CreateInstance(IUnknown* outer, REFIID riid, void** object) override {
    if (!object) {
      return E_POINTER;
    }
    *object = nullptr;
    if (outer) {
      return CLASS_E_NOAGGREGATION;
    }
    return make_(riid, object);
  }
  IFACEMETHODIMP LockServer(BOOL lock) override {
    if (lock) {
      ++gLocks;
    } else {
      --gLocks;
    }
    return S_OK;
  }

 private:
  Make make_;
};

ClassFactory gThumbnailFactory{&makeThumbnailHandler};
ClassFactory gPreviewFactory{&makePreviewHandler};

}  // namespace

BOOL WINAPI DllMain(HINSTANCE instance, DWORD reason, LPVOID reserved) {
  if (reason == DLL_PROCESS_ATTACH) {
    DisableThreadLibraryCalls(instance);
  } else if (reason == DLL_PROCESS_DETACH && !reserved) {
    // Unloaded while the process goes on: a window class left behind would
    // name code that is gone.
    mitcad::thumbnails::unregisterPreviewWindow();
  }
  return TRUE;
}

STDAPI DllGetClassObject(REFCLSID clsid, REFIID riid, LPVOID* object) {
  if (!object) {
    return E_POINTER;
  }
  *object = nullptr;
  if (clsid == kHandlerClsid) {
    return gThumbnailFactory.QueryInterface(riid, object);
  }
  if (clsid == kPreviewClsid) {
    return gPreviewFactory.QueryInterface(riid, object);
  }
  return CLASS_E_CLASSNOTAVAILABLE;
}

STDAPI DllCanUnloadNow() {
  return gObjects == 0 && gLocks == 0 ? S_OK : S_FALSE;
}
