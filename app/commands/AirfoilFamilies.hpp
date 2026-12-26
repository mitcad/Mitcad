// SPDX-License-Identifier: MIT
#pragma once

// The NACA families beside the four-digit one in an airfoil's profile rows
// (mitcad#6187, app/COMMANDS.md "Airfoil profile rows"): their rows, and
// what a change of family does to the values. The model decides what stays
// (`airfoil_profile` with `family`): the values both families have keep
// their texts, formulas among them. A formula of a value the new family
// does not have is left out and named in the panel; back in a family with
// that value, it is there again.

#include <vector>

#include <QJsonObject>
#include <QStringList>

#include "AirfoilInputs.hpp"

namespace mitcad::cmd {

// Five-digit, modified four-digit, 6-series and 6A-series, as entries of
// airfoilTypes().
std::vector<AirfoilType> nacaFamilyTypes();

// A profile changed to another family.
struct AirfoilFamilyChange {
  QJsonObject profile; // the new one's inputs, as the model's commands take them
  QJsonObject texts;   // its values as their rows show them, by field
  QJsonObject leftOut; // the formulas without a row now, by field
};

// `profile` (a definition's `profile`; empty: none yet) as one of the
// family `type`, with the formulas in `leftOut` it has rows for again.
// Throws what the query throws.
AirfoilFamilyChange changedFamily(const QJsonObject& profile, const QJsonObject& leftOut, const AirfoilType& type,
                                  const CommandContext& context);

// "NACA 5-Digit does not use Camber: its formula Bend / 2 is left out.",
// one line for each formula.
QStringList leftOutLines(const QJsonObject& leftOut, const AirfoilType& type);

} // namespace mitcad::cmd
