// SPDX-License-Identifier: MIT
#include "drawings/ViewportPlacing.hpp"

#include <algorithm>
#include <cmath>

#include <QJsonValue>
#include <QLocale>
#include <QSizeF>
#include <QStringList>

namespace mitcad::drawings {
namespace {

std::optional<double> numberOf(const QString& text) {
  bool ok = false;
  const double value = QLocale::c().toDouble(text.trimmed(), &ok);
  if (!ok || !std::isfinite(value)) {
    return std::nullopt;
  }
  return value;
}

// A number as a ratio's side: whole where it is whole, else up to six
// significant digits.
QString side(double value) {
  if (std::abs(value - std::round(value)) < 1e-9 * std::max(1.0, std::abs(value))) {
    return QString::number(static_cast<qlonglong>(std::llround(value)));
  }
  return QString::number(value, 'g', 6);
}

std::optional<QPointF> pointOfJson(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  if (xy.size() < 2 || !xy.at(0).isDouble() || !xy.at(1).isDouble()) {
    return std::nullopt;
  }
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

} // namespace

QList<QPair<QString, QString>> viewportScaleChoices(const QString& fitLabel, const QString& sheetLabel) {
  QList<QPair<QString, QString>> out{{QStringLiteral("fit"), fitLabel}};
  if (!sheetLabel.isEmpty()) {
    out.append({QStringLiteral("sheet"), sheetLabel});
  }
  for (const char* scale : {"1:1", "1:2", "1:5", "1:10", "1:20", "1:50", "1:100", "1:200", "1:500", "1:1000", "2:1",
                            "5:1"}) {
    out.append({QString::fromLatin1(scale), QString::fromLatin1(scale)});
  }
  return out;
}

QString viewportScaleText(double ratio) {
  if (!(ratio > 0.0) || !std::isfinite(ratio)) {
    return QString();
  }
  if (ratio >= 1.0) {
    return side(ratio) + QStringLiteral(":1");
  }
  return QStringLiteral("1:") + side(1.0 / ratio);
}

std::optional<double> viewportScaleOf(const QString& text, bool* fit) {
  const QString typed = text.trimmed();
  if (fit != nullptr) {
    *fit = false;
  }
  if (typed.compare(QLatin1String("fit"), Qt::CaseInsensitive) == 0 ||
      typed.compare(QLatin1String("f"), Qt::CaseInsensitive) == 0) {
    if (fit != nullptr) {
      *fit = true;
    }
    return 0.0;
  }
  const QStringList sides = typed.split(QLatin1Char(':'));
  if (sides.size() != 2) {
    return std::nullopt;
  }
  const std::optional<double> a = numberOf(sides.at(0));
  const std::optional<double> b = numberOf(sides.at(1));
  if (!a || !b || !(*a > 0.0) || !(*b > 0.0)) {
    return std::nullopt;
  }
  const double ratio = *a / *b;
  if (!std::isfinite(ratio) || !(ratio > 0.0)) {
    return std::nullopt;
  }
  return ratio;
}

std::optional<QPointF> typedPoint(const QString& text) {
  const QString typed = text.trimmed();
  QStringList parts = typed.split(QLatin1Char(','));
  if (parts.size() != 2) {
    parts = typed.split(QLatin1Char(' '), Qt::SkipEmptyParts);
  }
  if (parts.size() != 2) {
    return std::nullopt;
  }
  const std::optional<double> x = numberOf(parts.at(0));
  const std::optional<double> y = numberOf(parts.at(1));
  if (!x || !y) {
    return std::nullopt;
  }
  return QPointF(*x, *y);
}

double millimetresPerUnit(const QJsonObject& units) {
  const QString unit = units.value(QStringLiteral("unit")).toString().toLower();
  static const QList<QPair<QString, double>> known{
      {QStringLiteral("millimeters"), 1.0},     {QStringLiteral("centimeters"), 10.0},
      {QStringLiteral("meters"), 1000.0},       {QStringLiteral("kilometers"), 1.0e6},
      {QStringLiteral("inches"), 25.4},         {QStringLiteral("feet"), 304.8},
      {QStringLiteral("yards"), 914.4},         {QStringLiteral("miles"), 1609344.0},
      {QStringLiteral("mils"), 0.0254},         {QStringLiteral("microinches"), 2.54e-5},
      {QStringLiteral("decimeters"), 100.0},    {QStringLiteral("microns"), 0.001},
      {QStringLiteral("nanometers"), 1.0e-6}};
  for (const auto& [name, mm] : known) {
    if (unit == name) {
      return mm;
    }
  }
  return 1.0;
}

QRectF viewportFrame(const QRectF& window, double scale, double mmPerUnit, const QPointF& place) {
  const double k = scale * mmPerUnit;
  const QSizeF size(window.width() * k, window.height() * k);
  return QRectF(place.x() - size.width() / 2.0, place.y() - size.height() / 2.0, size.width(), size.height());
}

bool viewportSidesSwapped(double rotation) { return std::llround(rotation / 90.0) % 2 != 0; }

QRectF viewportFrame(const ViewportPlacement& placement, double mmPerUnit) {
  const QRectF upright = viewportFrame(placement.window, placement.scale, mmPerUnit, placement.place);
  if (!viewportSidesSwapped(placement.rotation)) {
    return upright;
  }
  const QSizeF size = upright.size().transposed();
  return QRectF(placement.place.x() - size.width() / 2.0, placement.place.y() - size.height() / 2.0, size.width(),
                size.height());
}

QTransform viewportTransform(const ViewportPlacement& placement, double k) {
  const QPointF middle = placement.window.center();
  // Counter-clockwise with y up; quarter turns exact.
  QTransform turn;
  turn.rotate(placement.rotation);
  return QTransform::fromTranslate(-middle.x(), -middle.y()) * QTransform::fromScale(k, k) * turn *
         QTransform::fromTranslate(placement.place.x(), placement.place.y());
}

QPointF viewportPan(const QPointF& dragged, double rotation, double k) {
  if (!(k > 0.0)) {
    return {};
  }
  QTransform back;
  back.rotate(-rotation);
  return back.map(-dragged) / k;
}

ViewportPlacement fittedViewport(const QRectF& window, const QRectF& frame, double mmPerUnit) {
  ViewportPlacement out;
  out.window = window.normalized();
  const QRectF box = frame.normalized();
  out.place = box.center();
  if (out.window.width() <= 0.0 || out.window.height() <= 0.0 || box.width() <= 0.0 || box.height() <= 0.0 ||
      !(mmPerUnit > 0.0)) {
    return out;
  }
  out.scale = std::min(box.width() / out.window.width(), box.height() / out.window.height()) / mmPerUnit;
  return out;
}

QPointF viewportToSheet(const ViewportPlacement& placement, double mmPerUnit, const QPointF& model) {
  return viewportTransform(placement, placement.scale * mmPerUnit).map(model);
}

QPointF viewportToModel(const ViewportPlacement& placement, double mmPerUnit, const QPointF& sheet) {
  const double k = placement.scale * mmPerUnit;
  if (!(k > 0.0)) {
    return placement.window.center();
  }
  return viewportTransform(placement, k).inverted().map(sheet);
}

FrameHandle frameHandleAt(const QRectF& frame, const QPointF& at, double reach) {
  const QRectF box = frame.normalized();
  const auto within = [&at, reach](const QPointF& p) {
    return std::abs(at.x() - p.x()) <= reach && std::abs(at.y() - p.y()) <= reach;
  };
  for (const FrameHandle corner :
       {FrameHandle::BottomLeft, FrameHandle::BottomRight, FrameHandle::TopLeft, FrameHandle::TopRight}) {
    if (within(frameHandlePoint(box, corner))) {
      return corner;
    }
  }
  const bool withinX = at.x() >= box.left() - reach && at.x() <= box.right() + reach;
  const bool withinY = at.y() >= box.top() - reach && at.y() <= box.bottom() + reach;
  if (withinY && std::abs(at.x() - box.left()) <= reach) {
    return FrameHandle::Left;
  }
  if (withinY && std::abs(at.x() - box.right()) <= reach) {
    return FrameHandle::Right;
  }
  // QRectF's top is its least y: the sheet's bottom.
  if (withinX && std::abs(at.y() - box.top()) <= reach) {
    return FrameHandle::Bottom;
  }
  if (withinX && std::abs(at.y() - box.bottom()) <= reach) {
    return FrameHandle::Top;
  }
  return FrameHandle::None;
}

QPointF frameHandlePoint(const QRectF& frame, FrameHandle handle) {
  const QRectF box = frame.normalized();
  const double low = box.top();
  const double high = box.bottom();
  const double middleY = (low + high) / 2.0;
  const double middleX = box.center().x();
  switch (handle) {
  case FrameHandle::Left:
    return {box.left(), middleY};
  case FrameHandle::Right:
    return {box.right(), middleY};
  case FrameHandle::Bottom:
    return {middleX, low};
  case FrameHandle::Top:
    return {middleX, high};
  case FrameHandle::BottomLeft:
    return {box.left(), low};
  case FrameHandle::BottomRight:
    return {box.right(), low};
  case FrameHandle::TopLeft:
    return {box.left(), high};
  case FrameHandle::TopRight:
    return {box.right(), high};
  case FrameHandle::None:
    break;
  }
  return box.center();
}

QRectF draggedFrame(const QRectF& frame, FrameHandle handle, const QPointF& to, double least) {
  const QRectF box = frame.normalized();
  double left = box.left();
  double right = box.right();
  double low = box.top();
  double high = box.bottom();
  const bool movesLeft =
      handle == FrameHandle::Left || handle == FrameHandle::BottomLeft || handle == FrameHandle::TopLeft;
  const bool movesRight =
      handle == FrameHandle::Right || handle == FrameHandle::BottomRight || handle == FrameHandle::TopRight;
  const bool movesLow =
      handle == FrameHandle::Bottom || handle == FrameHandle::BottomLeft || handle == FrameHandle::BottomRight;
  const bool movesHigh =
      handle == FrameHandle::Top || handle == FrameHandle::TopLeft || handle == FrameHandle::TopRight;
  if (movesLeft) {
    left = std::min(to.x(), right - least);
  }
  if (movesRight) {
    right = std::max(to.x(), left + least);
  }
  if (movesLow) {
    low = std::min(to.y(), high - least);
  }
  if (movesHigh) {
    high = std::max(to.y(), low + least);
  }
  return QRectF(QPointF(left, low), QPointF(right, high));
}

QString frameHandleName(FrameHandle handle) {
  switch (handle) {
  case FrameHandle::Left:
    return QStringLiteral("left");
  case FrameHandle::Right:
    return QStringLiteral("right");
  case FrameHandle::Bottom:
    return QStringLiteral("bottom");
  case FrameHandle::Top:
    return QStringLiteral("top");
  case FrameHandle::BottomLeft:
    return QStringLiteral("bottom left");
  case FrameHandle::BottomRight:
    return QStringLiteral("bottom right");
  case FrameHandle::TopLeft:
    return QStringLiteral("top left");
  case FrameHandle::TopRight:
    return QStringLiteral("top right");
  case FrameHandle::None:
    break;
  }
  return QStringLiteral("none");
}

QJsonArray rectCornersJson(const QRectF& rect) {
  const QRectF box = rect.normalized();
  return QJsonArray{QJsonArray{box.left(), box.top()}, QJsonArray{box.right(), box.bottom()}};
}

std::optional<QRectF> rectOfCorners(const QJsonValue& value) {
  std::optional<QPointF> a;
  std::optional<QPointF> b;
  if (value.isArray() && value.toArray().size() == 2) {
    a = pointOfJson(value.toArray().at(0));
    b = pointOfJson(value.toArray().at(1));
  } else if (value.isObject()) {
    a = pointOfJson(value.toObject().value(QStringLiteral("min")));
    b = pointOfJson(value.toObject().value(QStringLiteral("max")));
  }
  if (!a || !b) {
    return std::nullopt;
  }
  return QRectF(*a, *b).normalized();
}

} // namespace mitcad::drawings
