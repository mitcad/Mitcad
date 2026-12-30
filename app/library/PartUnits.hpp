// SPDX-License-Identifier: MIT
#pragma once

// The part grid's Units filter (mitcad#7713; app/command-notes/library-units.md):
// metric and inch components, metric ones only or inch ones only. A
// component's system is the library commands' `unit_system` ("metric",
// "inch", "both", "" not known); only one that is wholly of the other
// system is hidden. Until the user chooses, the filter follows Preferences'
// Default units for new designs; the choice is kept in the settings
// ("partPicker/units"). Plain Qt Core, so that the unit tests
// (tests/part_picker_data.cpp) build it on its own. The Standards filter and
// the components under both: PartRegions.hpp.

#include <QString>

namespace mitcad {

enum class UnitsShown { Both, Metric, Inch };

// The choice as the settings and the log write it: "both", "metric", "inch".
QString unitsName(UnitsShown shown);
// Whether a component of this system is shown.
bool unitsShow(UnitsShown shown, const QString& system);
// The filter for a length unit of new designs: inch for "in" and "ft".
UnitsShown unitsOfDesigns(const QString& lengthUnit);
// The choice kept in the settings, else the one of the new designs' unit.
UnitsShown savedUnits(const QString& newDesignUnit);
// Keeps the user's choice; false when it was the one kept already.
bool saveUnits(UnitsShown shown);

} // namespace mitcad
