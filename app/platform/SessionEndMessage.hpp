// SPDX-License-Identifier: MIT
#pragma once

#include <QtGlobal>

// The system's messages about the end of the user's session (mitcad#5442,
// framework/SessionEnd.hpp) on Windows: WM_QUERYENDSESSION asks whether the
// session may end, WM_ENDSESSION tells whether it does. Portable code calls
// this without #ifdefs: elsewhere it is an inline stub (the session's end
// reaches Qt as its session manager's commitDataRequest and a quit). The
// Windows implementation is platform/windows/SessionEndMessage.cpp.
namespace mitcad::win {

enum class SessionMessage {
  None,      // not about the session's end
  Query,     // WM_QUERYENDSESSION: the session is about to end
  Ends,      // WM_ENDSESSION, wParam TRUE: it ends now
  Continues  // WM_ENDSESSION, wParam FALSE: its end was cancelled
};

#ifdef Q_OS_WIN

// What a native message of Qt's event dispatcher ("windows_generic_MSG", a
// MSG) says about the session's end.
SessionMessage sessionMessage(const void* message);

#else

inline SessionMessage sessionMessage(const void*) { return SessionMessage::None; }

#endif

} // namespace mitcad::win
