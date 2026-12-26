// SPDX-License-Identifier: MIT
#pragma once

// What the suppliers' articles' table shows (mitcad#979,
// SupplierPartsDialog.hpp): a row's articles and where they link. Plain Qt
// Core, for the unit tests of what is asked for it (RowDetails.hpp).

#include <QJsonArray>
#include <QString>

namespace mitcad {

struct SupplierPartsRequest {
  QString row;           // the row's name, for the log ("M5x16")
  QString title;         // the part's designation or name, for the title
  QJsonArray parts;      // the row's `supplier_parts`
  QJsonArray suppliers;  // the library's suppliers ({id, name, url})
  QString productPage;   // the row's or the component's `supplier_url`
  QString firstSupplier; // the Supplier filter's id: its articles first
};

} // namespace mitcad
