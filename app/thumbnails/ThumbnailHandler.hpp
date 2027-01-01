// SPDX-License-Identifier: MIT
// Windows Explorer's thumbnails (mitcad#1695) and previews (mitcad#7908) of
// MitCad designs: the classes of mitcad-thumbnails.dll, an in-process COM
// server. The thumbnail handler (ThumbnailHandler.cpp) has
// IInitializeWithStream and IThumbnailProvider; the preview handler
// (PreviewHandler.cpp) draws the design's saved preview in the preview pane
// of Explorer and of the system's file dialogs. The installer registers both
// for .mitcad (packaging/windows/filetype.nsh, which repeats the CLSIDs);
// the test app/tests/thumbnail_handler_windows.cpp checks that they agree.
#pragma once

#include <windows.h>

namespace mitcad::thumbnails {

// {3A94966B-4167-4E3A-81FA-E3F4B2233496}
inline constexpr CLSID kHandlerClsid = {
    0x3a94966b, 0x4167, 0x4e3a, {0x81, 0xfa, 0xe3, 0xf4, 0xb2, 0x23, 0x34, 0x96}};
inline constexpr const wchar_t* kHandlerClsidText = L"{3A94966B-4167-4E3A-81FA-E3F4B2233496}";

// The preview handler: {86218075-7A76-49A0-B144-599C10A0793E}
inline constexpr CLSID kPreviewClsid = {
    0x86218075, 0x7a76, 0x49a0, {0xb1, 0x44, 0x59, 0x9c, 0x10, 0xa0, 0x79, 0x3e}};
inline constexpr const wchar_t* kPreviewClsidText = L"{86218075-7A76-49A0-B144-599C10A0793E}";

// The shell's key under a file type's ShellEx for its thumbnail handler
// (IThumbnailProvider's interface id).
inline constexpr const wchar_t* kThumbnailProviderKey = L"{e357fccd-a995-4576-b01f-234630154e96}";

// The one for its preview handler (IPreviewHandler's interface id).
inline constexpr const wchar_t* kPreviewHandlerKey = L"{8895b1c6-b41f-4c1c-a562-0d564250836f}";

// The AppID of Windows' own process for 64-bit preview handlers
// (prevhost.exe), which the preview handler's class names.
inline constexpr const wchar_t* kPreviewHostAppId = L"{6d2b5079-2f0f-48dd-ab7f-97cec514d30b}";

// The largest design file the handlers read, in bytes: a larger one gets no
// thumbnail (Explorer shows the file type's icon) and no preview.
inline constexpr unsigned long long kMaxFileBytes = 512ull * 1024 * 1024;

}  // namespace mitcad::thumbnails
