// SPDX-License-Identifier: MIT
#include "ViewCubeLabel.hpp"

#include <algorithm>

#include <QFont>
#include <QRectF>
#include <QTransform>

namespace mitcad {

bool isCubeLabelHeight(int percent) {
  return std::find(kCubeLabelHeights.cbegin(), kCubeLabelHeights.cend(), percent) != kCubeLabelHeights.cend();
}

QPainterPath viewCubeLabelPath(const QString& label, int face, int heightPercent) {
  const int n = face;
  QFont font;
  font.setFamilies({QStringLiteral("Segoe UI"), QStringLiteral("Helvetica Neue"), QStringLiteral("Inter"),
                    QStringLiteral("DejaVu Sans")});
  font.setStyleHint(QFont::SansSerif);
  font.setWeight(QFont::Bold);
  font.setLetterSpacing(QFont::PercentageSpacing, 106);
  // Of the face: as large on the screen as on AIS_ViewCube's larger face
  // (0.17 of it; the cube's face is 0.86 of its size), and the widest
  // names a little wider on it.
  constexpr double kLetters = 0.20;
  font.setPixelSize(qRound(n * kLetters));
  QPainterPath path;
  path.addText(0, 0, font, label);
  QRectF bounds = path.boundingRect();
  const double room = n * kCubeLabelRoom;
  if (bounds.width() > room) {
    font.setPixelSize(qRound(n * kLetters * room / bounds.width()));
    path = QPainterPath();
    path.addText(0, 0, font, label);
    bounds = path.boundingRect();
  }
  // Taller, not wider (mitcad#3131): the letters stretched up and down
  // only, within the face. At 100 % nothing changes.
  if (isCubeLabelHeight(heightPercent) && heightPercent != 100 && bounds.height() > 0.0) {
    const double stretch = std::min(heightPercent / 100.0, room / bounds.height());
    if (stretch > 1.0) {
      path = QTransform::fromScale(1.0, stretch).map(path);
      bounds = path.boundingRect();
    }
  }
  path.translate(n / 2.0 - bounds.center().x(), n / 2.0 - bounds.center().y());
  return path;
}

QString viewCubeFaceName(const QString& translated) { return translated.toUpper(); }

} // namespace mitcad
