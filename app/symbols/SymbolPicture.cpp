// SPDX-License-Identifier: MIT
#include "SymbolPicture.hpp"

#include <algorithm>

#include <QJsonArray>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPixmap>
#include <QTransform>
#include <QWidget>

#include "../drawings/DraftingTiles.hpp"
#include "../framework/Theme.hpp"

namespace mitcad::symbols {

namespace {

// Around the picture, in the area's units (pixels).
constexpr double kMargin = 4.0;
// Half of the base point's cross.
constexpr double kCross = 5.0;

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

} // namespace

void paintSymbolPicture(QPainter& painter, const QRectF& area, const QJsonObject& picture, const QColor& ink,
                        const QColor& paper, bool base) {
  const QJsonArray corners = picture.value(QStringLiteral("rect")).toArray();
  if (corners.size() != 2 || area.isEmpty()) {
    return;
  }
  QRectF rect = QRectF(pointOf(corners.at(0)), pointOf(corners.at(1))).normalized();
  if (base) {
    // The base point is in the picture also where it is beside the symbol.
    const QRectF origin(QPointF(0.0, 0.0), QSizeF(1e-9, 1e-9));
    rect = rect.united(origin);
  }
  const double width = std::max(rect.width(), 1e-9);
  const double height = std::max(rect.height(), 1e-9);
  const double scale =
      std::min((area.width() - 2.0 * kMargin) / width, (area.height() - 2.0 * kMargin) / height);
  if (!(scale > 0.0)) {
    return;
  }
  // The space's y goes up, the painter's down.
  const QTransform toArea = QTransform::fromTranslate(-rect.center().x(), -rect.center().y()) *
                            QTransform::fromScale(scale, -scale) *
                            QTransform::fromTranslate(area.center().x(), area.center().y());
  const QString token = QStringLiteral("symbol");
  drawings::DraftingTiles tiles;
  drawings::DraftingViewKey key;
  key.space = token;
  key.window = rect;
  tiles.take(key, {{QStringLiteral("chunks"), QJsonArray{token}},
                   {QStringLiteral("tiles"),
                    QJsonArray{QJsonObject{{QStringLiteral("token"), token},
                                           {QStringLiteral("groups"),
                                            QJsonArray{picture.value(QStringLiteral("draw"))}}}}}});
  tiles.paint(painter, toArea, 0.0, ink, paper);
  if (base) {
    const QPointF at = toArea.map(QPointF(0.0, 0.0));
    painter.save();
    painter.setRenderHint(QPainter::Antialiasing, true);
    painter.setPen(QPen(themeColor(ColorRole::Hover), 2.0));
    painter.drawLine(QPointF(at.x() - kCross, at.y()), QPointF(at.x() + kCross, at.y()));
    painter.drawLine(QPointF(at.x(), at.y() - kCross), QPointF(at.x(), at.y() + kCross));
    painter.restore();
  }
}

QIcon symbolIcon(const QJsonObject& picture, const QSize& size, const QWidget* widget) {
  const qreal ratio = widget != nullptr ? widget->devicePixelRatioF() : 1.0;
  QPixmap pixmap(size * ratio);
  pixmap.setDevicePixelRatio(ratio);
  pixmap.fill(Qt::transparent);
  const QPalette palette = widget != nullptr ? widget->palette() : QPalette();
  QPainter painter(&pixmap);
  paintSymbolPicture(painter, QRectF(QPointF(0.0, 0.0), QSizeF(size)), picture,
                     themeColor(ColorRole::Text, palette), palette.color(QPalette::Base));
  painter.end();
  return QIcon(pixmap);
}

} // namespace mitcad::symbols
