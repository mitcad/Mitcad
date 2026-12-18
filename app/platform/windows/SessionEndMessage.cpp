// SPDX-License-Identifier: MIT
#include "../SessionEndMessage.hpp"

#include <windows.h>

namespace mitcad::win {

SessionMessage sessionMessage(const void* message) {
  const auto* msg = static_cast<const MSG*>(message);
  switch (msg->message) {
  case WM_QUERYENDSESSION:
    return SessionMessage::Query;
  case WM_ENDSESSION:
    return msg->wParam != 0 ? SessionMessage::Ends : SessionMessage::Continues;
  default:
    return SessionMessage::None;
  }
}

} // namespace mitcad::win
