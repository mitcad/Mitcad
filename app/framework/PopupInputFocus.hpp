// SPDX-License-Identifier: MIT
#pragma once

// A popup's text field and the system's input method (mitcad#5556, GitHub
// mitcad/Mitcad#1763; app/COMMANDS.md "Popup text fields and the input
// method"). Qt shows a popup (Qt::Popup) without activating it: its window
// keeps the system's focus and the popup takes the keys through Qt's
// grab. Plain keys and pastes reach the popup's field that way, but the
// system's input method (a Japanese, Chinese or Korean one) follows the
// focused window: it stayed with the design window, which has no text
// field, and could not be switched on in the field. Where the system lets
// the application activate the popup, it is activated after it shows, so
// that the input method follows its field. Where it does not, the popup is
// left as Qt shows it: asking for the activation there made the system
// refuse it, Qt saw the application lose the focus and closed every popup
// as it opened (Windows session 0, mitcad#1477).
//
// popupFocusWay is pure (the unit test popup_input_focus);
// focusPopupField does it for a popup that has just been shown.

#include <QString>
#include <QtCore/qnamespace.h>

class QWidget;

namespace mitcad {

// How an open popup's field gets the keyboard:
// - Activate: the popup is activated, its field has the keyboard and the
//   system's input method;
// - Grab: as Qt shows a popup, without activation; its field gets the keys
//   through Qt's grab.
enum class PopupFocusWay { Activate, Grab };

// The way on the window system `platformName` (QGuiApplication::
// platformName()): `applicationActive`, the application is the active one
// and one of its windows has the focus; `systemAllows`, the window system
// lets it activate a window of its own (on Windows: the system's
// foreground window is the application's, systemLetsActivate). Grab where
// the application is not active or the system does not allow it, on
// Wayland (the compositor gives the keyboard and its input method to the
// popup it grabs) and on macOS (a popup does not become the key window
// there).
PopupFocusWay popupFocusWay(const QString& platformName, bool applicationActive, bool systemAllows);

// Whether the window system lets the application activate a window of its
// own now: on Windows, when the foreground window belongs to this process
// (the system refuses the foreground to others, as in session 0); true
// elsewhere.
bool systemLetsActivate();

// After `popup` (a Qt::Popup) is shown: activates it where popupFocusWay
// says Activate and gives `field` the keyboard for `reason`. `what` names
// the popup in the log lines "<what>: activated for the input method (focus
// window …, transient parent …, modal window …)", then "<what>: focus
// window …" each time the focused window changes while it is open, or
// "<what>: shown without activation".
void focusPopupField(QWidget* popup, QWidget* field, Qt::FocusReason reason, const char* what);

} // namespace mitcad
