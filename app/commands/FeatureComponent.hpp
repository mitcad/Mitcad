// SPDX-License-Identifier: MIT
// The component a feature is in, as the commands ask it of their profiles'
// sketch (mitcad#6402). Read with `brief`: the `feature` query's answer has
// the component beside the definition, and a dense drawing's definition, each
// of its tens of thousands of curves written out and read back, took 0.1 s
// on the window's thread each time, ten times before one OK.
#pragma once

#include <QString>

namespace mitcad {
class CommandContext;
}

namespace mitcad::cmd {

// The component of feature `uid`: "C0" for the root's; empty when the model
// does not know the feature.
QString componentOfFeature(const QString& uid, const CommandContext& context);

// The active component ("C0" the root, also when the model cannot say).
QString activeComponentUid(const CommandContext& context);

} // namespace mitcad::cmd
