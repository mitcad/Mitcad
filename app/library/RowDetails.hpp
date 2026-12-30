// SPDX-License-Identifier: MIT
#pragma once

// What a library says of the size chosen of one of its components
// (mitcad#949, mitcad#979): the designation the component would get and its
// suppliers' articles, asked with `library_configure`. Shown under the size
// in Insert from Library where it is chosen there (Replace Component's) and
// on Place Component's card (mitcad#6923, PlacingOptions); and the size a
// choice of a component brings with it (mitcad#6923): a search that names
// one row, or the one row starred in the component picker.

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>

#include "PartFavourites.hpp"
#include "PartOptions.hpp"
#include "SupplierPartsRequest.hpp"

namespace mitcad {

struct RowDetailsRequest {
  // The component at its version: {"id", "url", "rev", "component"}.
  QJsonObject library;
  QString name; // the component's, for the articles' title without a row
  QString row;  // the row the values are, empty for none
  QString standard; // the Standard filter's, empty for All
  // The options' values tried; none for a closed table or no table.
  std::optional<QJsonObject> values;
  QJsonObject component; // library_show's entry of the component
  QJsonArray suppliers;  // the library's ({id, name, url})
  // The row of the component's table, with its `supplier_parts` and
  // `supplier_url`.
  QJsonObject tableRow;
};

struct RowDetails {
  QString designation;           // empty for none
  SupplierPartsRequest supplier; // the articles, `parts` empty for none
  // library_configure's answer, empty when nothing had to be asked.
  QJsonObject configured;
  // "row M5x16: designation ISO 4762 M5x16; supplier part numbers …", or
  // "component spacer: supplier part numbers …"; empty for nothing to log.
  QString log;
};

// `libraryRun` runs the library commands.
RowDetails rowDetails(const JsonRunner& libraryRun, const RowDetailsRequest& request);

// The row of `table` (library_show's `configurations`) that a search text
// names: an article or part number of one row, or words that together name
// one row by its name, its designation or its options' values ("M5 16",
// "M5x16"); words that no row has (the component's own) count for nothing.
// Empty when it names none, or several.
QString rowOfSearch(const QJsonObject& table, const QString& text);

// The size a search starts Place Component with (mitcad#7929): rowOfSearch's
// row, else of `found`, the rows library_search found by the size named
// ("M5"): the only one, or the one most like the component's default row,
// with `option` the only thing the search chose of it, the first option.
// (A table chosen by its rows' names has no option to name.) Empty when the
// search names no size.
struct FoundRow {
  QString row;
  QString option;
};
FoundRow startRowOfSearch(const QJsonObject& table, const QString& text, const QStringList& found);

// The one row of the component starred in the component picker that the
// table has; empty for none or several.
QString starredRow(const QJsonObject& table, const QList<PartStar>& stars, const QString& library,
                   const QString& component);

} // namespace mitcad
