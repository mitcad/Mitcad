// SPDX-License-Identifier: MIT
#pragma once
// The joints' free motions as Drive Joint and Motion Link read them
// (mitcad#6427): the `joints` query without the degrees of freedom, whose
// analysis takes seconds in a large assembly and which neither command's
// availability nor its picks need.
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad {

class CommandContext;

namespace cmd {

// The joints and as-built joints in timeline order, as the `joints` query
// lists them; none when the model refuses the query.
QJsonArray jointList(const CommandContext& context);

// The free motions of a joint of that list ("tz", "rz"); none of a rigid one.
QStringList jointMotions(const QJsonObject& joint);

// Whether a joint of the design has a free motion: Drive Joint and Motion
// Link are available then.
bool anyFreeMotion(const CommandContext& context);

// Whether a free motion ("rz") is a turn; else a slide.
bool isTurn(const QString& motion);

// A free motion as the panels name it: Turn Z, Slide X. Without quotes: the
// lookup check would take them for texts that a catalogue must have.
QString motionLabel(const QString& motion);

// The joint of `uid` in that list; empty when there is none.
QJsonObject jointOf(const QString& uid, const CommandContext& context);

} // namespace cmd
} // namespace mitcad
