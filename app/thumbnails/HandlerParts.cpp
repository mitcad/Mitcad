// SPDX-License-Identifier: MIT
#include "HandlerParts.hpp"

#include <cstddef>
#include <new>
#include <vector>

#include "ThumbnailHandler.hpp"

namespace mitcad::thumbnails {

std::atomic<long> gObjects{0};

namespace {

// The whole stream from its current position; false when it cannot be
// read or is larger than kMaxFileBytes (tooLarge then true).
bool readAll(IStream* stream, std::vector<std::uint8_t>& bytes, bool& tooLarge) {
  tooLarge = false;
  STATSTG stat{};
  if (SUCCEEDED(stream->Stat(&stat, STATFLAG_NONAME))) {
    if (stat.cbSize.QuadPart > kMaxFileBytes) {
      tooLarge = true;
      return false;
    }
    bytes.reserve(static_cast<std::size_t>(stat.cbSize.QuadPart));
  }
  std::uint8_t chunk[64 * 1024];
  for (;;) {
    ULONG read = 0;
    const HRESULT hr = stream->Read(chunk, static_cast<ULONG>(sizeof chunk), &read);
    if (FAILED(hr)) {
      return false;
    }
    if (read > 0) {
      if (bytes.size() + read > kMaxFileBytes) {
        tooLarge = true;
        return false;
      }
      bytes.insert(bytes.end(), chunk, chunk + read);
    }
    // Nothing more: the end of the stream.
    if (read == 0) {
      return true;
    }
  }
}

}  // namespace

HRESULT readPicture(IStream* stream, std::uint32_t size, MitcadThumbnail& picture) {
  picture = MitcadThumbnail{};
  try {
    std::vector<std::uint8_t> bytes;
    bool tooLarge = false;
    if (!readAll(stream, bytes, tooLarge)) {
      return tooLarge ? HRESULT_FROM_WIN32(ERROR_FILE_TOO_LARGE) : E_FAIL;
    }
    const std::int32_t result = mitcad_thumbnail_pixels(bytes.data(), bytes.size(), size, &picture);
    if (result == MITCAD_THUMBNAIL_NONE) {
      return S_FALSE;
    }
    if (result != MITCAD_THUMBNAIL_PICTURE || !picture.pixels || picture.width == 0 || picture.height == 0 ||
        picture.length != static_cast<std::size_t>(picture.width) * picture.height * 4) {
      mitcad_thumbnail_free(&picture);
      return HRESULT_FROM_WIN32(ERROR_INVALID_DATA);
    }
    return S_OK;
  } catch (const std::bad_alloc&) {
    return E_OUTOFMEMORY;
  } catch (...) {
    return E_FAIL;
  }
}

}  // namespace mitcad::thumbnails
