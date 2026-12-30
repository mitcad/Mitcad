// SPDX-License-Identifier: MIT
#pragma once

// A cut list's timber sections as its Nominal and Actual columns show them
// (mitcad#478, mitcad#3210, mitcad#3372): plain Qt Core, read by the unit
// test timber_sections.

#include <QJsonArray>
#include <QJsonValue>
#include <QString>

namespace mitcad::build {

// A timber section as its rows name it, thickness first: {width: 148,
// height: 48} is "48 × 148", with " mm" after it when `withUnit` (a column
// whose header names no unit), its spaces nonbreaking (mitcad#7793); a
// nominal section sold by its name (lumber's 2x4, mitcad#3210) is that
// name. Empty for no section.
QString sectionText(const QJsonValue& value, bool withUnit = false);

// Whether a cut list's rows sell a nominal section by its name: the
// Nominal column then names no unit and its metric sizes carry theirs
// (mitcad#3372).
bool namedNominals(const QJsonArray& rows);

// The Nominal column's header: "Nominal (mm)", or "Nominal" when a row
// is sold by its name.
QString nominalHeader(bool named);

} // namespace mitcad::build
