// SPDX-License-Identifier: MIT
#pragma once

// A view out of date (mitcad#3649): a base view placed with the whole
// design or a component whose component has placements the view does not
// show (added since it was recorded), or whose recorded bodies are gone.
// The `drawing` query gives each such view's `out_of_date`,
// `warn_out_of_date` (Warn When View Is Out of Date), `missing` and `gone`,
// a view projected, cut or enlarged from one `out_of_date_from` (its base
// view's id), and each sheet's `out_of_date_views` (core/model-api/src/
// reference/drawing-views.md, "Out-of-date views"). The sheet's marker, the sheet tab,
// the view's panel and the Drawings card read them through these.

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::drawings {

// How many placements the view does not show.
inline int staleMissing(const QJsonObject& view) {
  return static_cast<int>(view.value(QStringLiteral("missing")).toArray().size());
}

// How many of its recorded bodies or occurrences are gone.
inline int staleGone(const QJsonObject& view) {
  return static_cast<int>(view.value(QStringLiteral("gone")).toArray().size());
}

// Whether the sheet, its tab and the panel mark the view: out of date, its
// warning on and the view not hidden.
inline bool staleMarked(const QJsonObject& view) {
  return view.value(QStringLiteral("out_of_date")).toBool() &&
         view.value(QStringLiteral("warn_out_of_date")).toBool(true) &&
         !view.value(QStringLiteral("hidden")).toBool();
}

// What the marker says, in words without names: "8 bodies not shown",
// "1 recorded body gone", or both.
inline QString staleText(const QJsonObject& view) {
  const int missing = staleMissing(view);
  const int gone = staleGone(view);
  const QString shown =
      QCoreApplication::translate("DrawingStaleView", "%n body(s) not shown", nullptr, missing);
  const QString lost =
      QCoreApplication::translate("DrawingStaleView", "%n recorded body(s) gone", nullptr, gone);
  if (missing > 0 && gone > 0) {
    return QCoreApplication::translate("DrawingStaleView", "%1, %2").arg(shown, lost);
  }
  return gone > 0 ? lost : shown;
}

// The marker's accessible name and tooltip: what it says and what a click
// does.
inline QString staleTip(const QJsonObject& view) {
  return QCoreApplication::translate("DrawingStaleView", "View out of date: %1. Click to review it.")
      .arg(staleText(view));
}

} // namespace mitcad::drawings
