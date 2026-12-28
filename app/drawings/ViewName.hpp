// SPDX-License-Identifier: MIT
#pragma once

// What a drawing view is named where its kind is not told (mitcad#6224): the
// sheet's problem, warning and out-of-date lines, the error drawn on a view
// that cannot be drawn, what an annotation dialog says it is on, and the
// list of several selected items. A model space view is Model Space View N,
// N its own number (mitcad#6105, the `drawing` query's
// `model_space_number`), as its panel and the Drawings card name it; every
// other view is View N, N its id. Commands, queries and the log's `view N`
// take the id of both.

#include <QCoreApplication>
#include <QJsonObject>
#include <QString>

#include "StaleView.hpp"

namespace mitcad::drawings {

// `view` is what the `drawing` query says of the view, empty for one not on
// the sheet; `id` its id.
inline QString viewName(const QJsonObject& view, int id) {
  const int number = view.value(QStringLiteral("model_space_number")).toInt();
  return number > 0 ? QCoreApplication::translate("DrawingViewName", "Model Space View %1").arg(number)
                    : QCoreApplication::translate("DrawingViewName", "View %1").arg(id);
}

// Whether a view of the `drawing` query shows the drawing's 2D model space:
// a model space view, or a detail view of one (mitcad#6960).
inline bool showsModelSpace(const QJsonObject& view) {
  return view.value(QStringLiteral("model_space")).toBool() ||
         view.value(QStringLiteral("subject")).toObject().value(QStringLiteral("type")).toString() ==
             QLatin1String("model_space");
}

// Why the view cannot be drawn, or a warning about it: "View 1: …".
inline QString viewProblemText(const QJsonObject& view, int id, const QString& problem) {
  return QCoreApplication::translate("DrawingViewName", "%1: %2").arg(viewName(view, id), problem);
}

// "View 1 out of date: 8 bodies not shown".
inline QString viewOutOfDateText(const QJsonObject& view, int id) {
  return QCoreApplication::translate("DrawingViewName", "%1 out of date: %2").arg(viewName(view, id), staleText(view));
}

} // namespace mitcad::drawings
