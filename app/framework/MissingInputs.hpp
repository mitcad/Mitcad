// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonObject>

namespace mitcad {

// The definition `def` of a feature an edit panel opens, without the
// profiles and curves that Replace Component marked (mitcad#7075): those of
// a sketch or curve feature the replacement does not have name a feature no
// design has (FeatureUid::MISSING, core/model-base/src/ids.rs). They are
// nothing to show, and beside them the model refuses every new pick, so the
// panel opens without them, as it does without profiles deleted from their
// sketch. A profile of curves or a Loft's section that held only such ones
// goes too, and so does a pattern's boundary that is one (mitcad#7250);
// `profiles` and `sections` stay as empty lists.
// `leftOut` is how many went.
QJsonObject withoutMissingInputs(const QJsonObject& def, int& leftOut);

} // namespace mitcad
