// SPDX-License-Identifier: MIT
#pragma once

// The shape of a board that Bend Board bent, as its Browser row shows it:
// the badge after the board's name, its word and its tooltip. The shape is
// the `board_states` query's ("flat" or "bent"; "" for a body it does not
// list: no badge). Header only, so that the panel's unit tests need no
// source of its own.

#include <QCoreApplication>
#include <QString>

namespace mitcad {

// The badge's word.
inline QString browserBoardText(const QString& shape) {
  if (shape == QLatin1String("flat")) {
    return QCoreApplication::translate("BrowserBoard", "Flat");
  }
  if (shape == QLatin1String("bent")) {
    return QCoreApplication::translate("BrowserBoard", "Bent");
  }
  return QString();
}

// The badge's tooltip: the shape and what a click does.
inline QString browserBoardTip(const QString& shape) {
  if (shape == QLatin1String("flat")) {
    return QCoreApplication::translate("BrowserBoard", "Flat. Click to bend the board again");
  }
  if (shape == QLatin1String("bent")) {
    return QCoreApplication::translate("BrowserBoard", "Bent. Click to flatten the board");
  }
  return QString();
}

} // namespace mitcad
