// SPDX-License-Identifier: MIT
#pragma once

// The bodies that a new Join or Intersect works on while none is picked
// under its Objects (Extrude's and Revolve's Local Bodies): those the view
// showed when the panel opened (mitcad#8054), as a cut's targets
// (cutTargetVisibility, mitcad#475). Kept in the command's state; an edited
// feature has none, so that its saved participants, or their empty list,
// stay as they are. The model's empty `participants` still mean every body.

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

#include "Command.hpp"

namespace mitcad {

// `shown` and `hidden`: the uids of the active component's bodies that an
// operation can work on (no mesh bodies), in the order of the `bodies`
// query, which is the model's. `components` and `bodies` are those queries'
// answers, `instances` that of the `instances` query with `shown`, which
// knows the light bulbs, the folders, View > Show and Isolate. A body placed
// several times is shown when one of its places is. Empty for a component
// that is placed nowhere: the view hides nothing of it.
QJsonObject shownTargets(const QJsonObject& components, const QJsonArray& bodies, const QJsonArray& instances);

// Asks the model for them now, into the state of a command that has an
// Operation and the bodies it works on (operationInputs); nothing for others.
// True when they are not those that it had.
bool takeShownTargets(CommandState& state, const CommandDef& def, const CommandContext& model);

// Whether the operation leaves hidden bodies out: a Join or Intersect
// without picked bodies, and the view hid one that it could work on.
bool hiddenTargetsLeftOut(const CommandState& state);

// The bodies it then works on, without those in `used`, and those left out.
QJsonArray shownParticipants(const CommandState& state, const QJsonArray& used);
QStringList hiddenTargets(const CommandState& state);

} // namespace mitcad
