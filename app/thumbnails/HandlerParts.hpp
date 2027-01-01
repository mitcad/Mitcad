// SPDX-License-Identifier: MIT
// What the two shell handlers of mitcad-thumbnails.dll share (mitcad#1695,
// mitcad#7908): the count of objects alive, and the reading of a design's
// saved preview from the stream the shell gives. Windows only.
#pragma once

#include <windows.h>

#include <objidl.h>

#include <atomic>
#include <cstdint>

#include "mitcad_thumbnailer.h"

namespace mitcad::thumbnails {

// The handlers alive (of both classes): the DLL may be unloaded only when
// there is none.
extern std::atomic<long> gObjects;

// The preview the design in `stream` carries, at most `size` pixels a side,
// scaled down to fit and never up. S_OK: `picture` holds it, given back with
// mitcad_thumbnail_free. S_FALSE: a design without a preview. Otherwise an
// error: ERROR_FILE_TOO_LARGE over kMaxFileBytes, ERROR_INVALID_DATA for a
// file that is no design or whose preview cannot be read.
HRESULT readPicture(IStream* stream, std::uint32_t size, MitcadThumbnail& picture);

// A new preview handler's interface `riid` (PreviewHandler.cpp).
HRESULT makePreviewHandler(REFIID riid, void** object);

// Takes back the preview's window class, before the DLL is unloaded.
void unregisterPreviewWindow();

}  // namespace mitcad::thumbnails
