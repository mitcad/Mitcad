// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include "platform/SessionEndMessage.hpp"

// The end of the user's session: sign-out, shutdown, a remote session that
// ends (mitcad#5442). The system does not wait for questions then: a save
// question asked while it ends is left on a screen that may be gone, and
// MitCad hangs under it, half shut down. So MitCad asks nothing: every
// modified design's recovery copy is written at once (AutosaveManager::
// writeNow, the autosave's format and folder), and the next start offers it
// as it offers a crashed session's work. Nothing blocks the session's end
// either, with or without unsaved designs.
//
// How the end reaches MitCad:
// - Windows: WM_QUERYENDSESSION (Qt's commitDataRequest follows) writes the
//   copies; WM_ENDSESSION with wParam TRUE ends the session (Qt then quits
//   and closes every window); with wParam FALSE the end was cancelled.
// - Linux (X11 session management): the session manager's save request is
//   Qt's commitDataRequest, which writes the copies; its "die" is Qt's quit,
//   which ends the session when it follows such a request.
// - macOS: the system asks the application to quit as Quit does, and shows
//   its questions; nothing of this applies there.
//
// MainWindow::closeEvent asks ending(): while the session ends, the window
// closes without its questions, its copy kept.
namespace mitcad::session_end {

// Watches the system's messages and Qt's session manager. `writeRecovery`
// writes every window's recovery copy now; `ending` is true once the
// session ends for good (the copies are kept for the next start). Call
// after the QApplication exists; a further call only replaces the writer.
void install(std::function<void(bool ending)> writeRecovery);

// The session ends: windows close without questions.
bool ending();

// What a system message tells (the Windows messages, and Query for Qt's
// commitDataRequest); the unit test calls it directly.
void handle(win::SessionMessage message);

// A quit (Qt's QEvent::Quit) arrived: after a save request of the session
// manager that was not cancelled, the session ends.
void quitArrived();

// Tests only: as before install.
void resetForTests();

} // namespace mitcad::session_end
