// SPDX-License-Identifier: MIT
#pragma once

// The part grid's Standards filter (mitcad#7833;
// app/command-notes/library-units.md): the components of one region's
// standards, beside the Units filter. A component's regions are the library
// commands' `standards_regions` ("international", "europe", ...; none when
// not known); one of other regions alone is hidden. Until the user chooses,
// the filter follows the system's country; the choice is kept in the
// settings ("partPicker/standards"). And the name a new placement starts
// with, where a size has one of the region (mitcad#949's row standards).
// Plain Qt Core, so that the unit tests (tests/part_picker_data.cpp) build
// it on its own.

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QString>
#include <QStringList>

#include "PartUnits.hpp"

namespace mitcad {

enum class StandardsShown { All, Europe, NorthAmerica, Korea, Japan, China, India };

// Every choice, in the filter's order.
const QList<StandardsShown>& allStandards();
// The choice as the settings, the log and `standards_regions` write it:
// "all", "europe", "north_america", ...
QString standardsName(StandardsShown shown);
// The choice's words in the filter: "Europe", "All".
QString standardsLabel(StandardsShown shown);
// A component's `standards_regions` (null: none).
QStringList standardsRegionsOf(const QJsonValue& regions);
// Whether a component of these regions is shown: of the region, of the
// international standards, or not known.
bool standardsShow(StandardsShown shown, const QStringList& regions);
// The choices the filter offers for components of these regions: those that
// some component names, the one in use, and All last.
QList<StandardsShown> standardsOffered(const QList<QStringList>& regions, StandardsShown inUse);

// The region of a locale's country ("fi_FI": Europe), All for any other
// country and for a locale without one.
StandardsShown standardsOfCountry(const QString& locale);
// The system's locale by its name, as `supplier_shops` is asked with.
// MITCAD_STANDARDS_REGION names a choice in its place: the UI tests set it,
// so that none depends on the machine's country.
StandardsShown standardsOfSystem();
// The choice kept in the settings, else `start`.
StandardsShown savedStandards(StandardsShown start = standardsOfSystem());
// Keeps the user's choice; false when it was the one kept already.
bool saveStandards(StandardsShown shown);
// The `standards_region` a Build command names its new parts by
// (mitcad#7938): the choice kept; empty with Europe and All, which leave the
// component's own order.
QString placedStandardsRegion();

// Components under the Units and the Standards filter, by their systems and
// their regions: the places of those shown, in order, and how many are
// hidden, each once, also one that both hide.
struct PartsListing {
  QList<int> shown;
  int hidden = 0;
  int byUnits = 0;     // of those, the ones that Units hides
  int byStandards = 0; // the ones that Standards hides
};
PartsListing underFilters(const QStringList& systems, const QList<QStringList>& regions, UnitsShown units,
                          StandardsShown standards);
// The standard a new placement of a size starts to be named by: the first
// of the row's `standards` that is of the region, by the component's
// `regions_by_standard`. Empty for the component's own order: with Europe
// and All, when the row has none of the region, and when that is its first.
QString regionStandard(const QJsonArray& standards, const QJsonObject& regionsByStandard, StandardsShown shown);
// The same of the row `row` of `component` (library_show's entry of it).
QString regionStandardOfRow(const QJsonObject& component, const QString& row, StandardsShown shown);

} // namespace mitcad
