// SPDX-License-Identifier: MIT
// The setup sheet's pictures (cam/CamSheetPictures.hpp).
#include "CamSheetPictures.hpp"

#include <cmath>


namespace mitcad::cam {
namespace {

Point3 unit(const Point3& v) {
  const double length = std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
  if (length < 1e-12) {
    return v;
  }
  return {v[0] / length, v[1] / length, v[2] / length};
}

} // namespace

SheetView sheetView(const WorkFrame& frame, bool top) {
  SheetView view;
  if (top) {
    view.direction = unit(frame.directionToModel({0.0, 0.0, -1.0}));
    view.up = unit(frame.directionToModel({0.0, 1.0, 0.0}));
  } else {
    // The eye at the front right above (+X, -Y, +Z): looking back along it.
    view.direction = unit(frame.directionToModel({-1.0, 1.0, -1.0}));
    view.up = unit(frame.directionToModel({0.0, 0.0, 1.0}));
  }
  return view;
}

QString putSheetPicture(const QString& html, const QString& key, const QByteArray& png, int* filled) {
  const QString place = QStringLiteral("data-mitcad-picture=\"%1\"").arg(key);
  const QString source = QStringLiteral("src=\"data:image/png;base64,%1\"").arg(QString::fromLatin1(png.toBase64()));
  QString out = html;
  const int count = static_cast<int>(out.count(place));
  out.replace(place, source);
  if (filled != nullptr) {
    *filled = count;
  }
  return out;
}

QString dropSheetPictures(const QString& html, int setup) {
  const QString start = QStringLiteral("<!--mitcad pictures %1-->").arg(setup);
  const QString end = QStringLiteral("<!--/mitcad pictures %1-->").arg(setup);
  QString out = html;
  const qsizetype from = out.indexOf(start);
  const qsizetype to = from < 0 ? -1 : out.indexOf(end, from);
  if (to < 0) {
    return out;
  }
  qsizetype stop = to + end.size();
  if (stop < out.size() && out.at(stop) == QLatin1Char('\n')) {
    ++stop;
  }
  out.remove(from, stop - from);
  return out;
}

} // namespace mitcad::cam
