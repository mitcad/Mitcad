// SPDX-License-Identifier: MIT
#pragma once

// A value field's sign reversed by a button beside it (mitcad#3416, GitHub
// mitcad/Mitcad#1148: Extrude's Flip Start Offset), in the expression's
// own text: a number keeps its unit, a formula keeps its parameters, and a
// second reversal gives the first text back.

#include <QString>

namespace mitcad {
class CommandState;
}

namespace mitcad::cmd {

// The expression with its sign reversed, not evaluated:
//   "-10 mm" -> "10 mm", "10 mm" -> "-10 mm" (a number keeps its unit;
//   zero, "0 mm", stays as it is);
//   "depth" -> "-depth", "-depth" -> "depth" (a parameter's name);
//   "2 * depth" -> "-(2 * depth)", "-(2 * depth)" -> "2 * depth";
//   "d31 = -10 mm" -> "d31 = 10 mm" (a typed name for the field's
//   parameter keeps it).
// An empty text stays empty.
QString reversedSign(const QString& expression);

// Reverses the sign of the value input `key` in the state (its text, and
// its expression until the session evaluates the text again): the value
// is made NaN, which the session evaluates as it does a typed text
// (CommandSession's checkChanged). A zero value, an invalid one (NaN) or
// an empty text is left as it is. Returns whether the text changed.
bool reverseValueSign(CommandState& state, const QString& key);

// A negative value's sign carried into a Flip (mitcad#4566, GitHub
// mitcad/Mitcad#1595: Extrude's Distance when Extent becomes All or To
// Next): when the value input `key` is negative, its sign is reversed as
// reverseValueSign does (a formula keeps its parameters) and the check
// `flip` is toggled, so that the side the two give together stays. The
// value is set to the reversed number at once (the input may be hidden,
// where the session evaluates nothing). Zero, a positive value or an
// invalid one changes nothing. Returns whether it did.
bool carrySignIntoFlip(CommandState& state, const QString& key, const QString& flip);

} // namespace mitcad::cmd
