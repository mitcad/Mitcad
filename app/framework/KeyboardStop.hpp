// SPDX-License-Identifier: MIT
// A button of a card that takes Return and Enter for itself while it has the
// keyboard (the settings button, a choice's tile) has it only because the
// user moved it there: else Return would press the button instead of being
// the card's OK (mitcad#7863). The Sketch Palettes' settings button, in no
// command's card, follows the same rule for its Space: in a sketch Space
// turns the symbol or the block being placed, and where the palette is a
// window of its own, a click in it would give the button the keyboard.
//
// Qt gives the keyboard to the next widget of the window's Tab order, or
// back to the one the window remembers, in three cases without the user:
//   - a field that has it is hidden or disabled (QWidget::hide,
//     QWidget::setEnabled), with Tab's own reason (mitcad#7660), also when
//     a popup is open over it;
//   - a window becomes active and its field has gone, or it had none
//     (mitcad#6317);
//   - the last popup closes (a drop-down's list, a menu) and the window's
//     field went before.
// Such a button lets the keyboard go then, and the keys are the window's. It
// does so from its focus event, and once the events are handled also where it
// is its window's focus widget and no such event told it, whether that window
// is the active one or not (mitcad#8133).
// It keeps what the user gave it with Tab, also while another window or a
// popup has the keyboard meanwhile, and what asks for it by name
// (QWidget::setFocus with another reason, as a screen reader does).
#pragma once

class QFocusEvent;
class QWidget;

namespace mitcad::keyboardstop {

// Once `button` is made: it follows the rule, and the user's Tab is followed
// from then on.
void watch(QWidget* button);

// The user gives `button` the keyboard: said before QWidget::setFocus where
// its window may not be the active one yet and takes it as it becomes active.
void give(QWidget* button);

// From the button's focusInEvent: lets the keyboard go when the user did not
// give it. Logged "Keyboard stop <name>: has the keyboard" or "… not taken,
// <why>".
void focusIn(QWidget* button, const QFocusEvent& event);

// From the button's focusOutEvent: still given to it while it is its
// window's focus widget (another window or a popup has the keyboard).
void focusOut(QWidget* button);

} // namespace mitcad::keyboardstop
