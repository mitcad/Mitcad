// SPDX-License-Identifier: MIT
#include "drawings/DraftSnap.hpp"

#include <utility>

#include <QCoreApplication>
#include <QDebug>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QPainter>
#include <QPen>
#include <QRectF>
#include <QTimer>
#include <QWidget>

#include "framework/Theme.hpp"

namespace mitcad::drawings {
namespace {

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

// A coordinate for the log: up to eight significant digits, so that a
// computed 150.00000000000003 reads 150.
QString number(double value) { return QString::number(value, 'g', 8); }

// The snaps' color: the theme's Handle, as the sketch's markers
// (docs/ui-conventions.md "Sketch snap markers"), its light or dark variant
// by the background it is drawn on (mitcad#5227).
QColor snapColor(bool darkBackground) { return themeColor(ColorRole::Handle, darkBackground); }

} // namespace

DraftSnap DraftSnap::fromAnswer(const QJsonObject& answer) {
  DraftSnap s;
  if (!answer.contains(QStringLiteral("point"))) {
    return s;
  }
  s.valid = true;
  s.point = pointOf(answer.value(QStringLiteral("point")));
  s.snap = answer.value(QStringLiteral("snap")).toString();
  s.guide = answer.value(QStringLiteral("guide")).toString();
  s.hint = answer.value(QStringLiteral("hint")).toString();
  for (const QJsonValue& line : answer.value(QStringLiteral("lines")).toArray()) {
    const QJsonObject l = line.toObject();
    s.lines.append(QLineF(pointOf(l.value(QStringLiteral("from"))), pointOf(l.value(QStringLiteral("to")))));
  }
  for (const QJsonValue& a : answer.value(QStringLiteral("acquired")).toArray()) {
    s.acquired.append(pointOf(a.toObject().value(QStringLiteral("at"))));
  }
  s.object = answer.value(QStringLiteral("object")).toString();
  return s;
}

sketch::SnapMarker draftSnapMarker(const DraftSnap& s) {
  using sketch::SnapMarker;
  const QString& k = s.snap;
  if (k == QLatin1String("endpoint") || k == QLatin1String("origin")) {
    return SnapMarker::Point;
  }
  if (k == QLatin1String("midpoint")) {
    return SnapMarker::Midpoint;
  }
  if (k == QLatin1String("center")) {
    return SnapMarker::Center;
  }
  if (k == QLatin1String("quadrant")) {
    return SnapMarker::Quadrant;
  }
  if (k == QLatin1String("intersection") || k == QLatin1String("apparent_intersection")) {
    return SnapMarker::Intersection;
  }
  if (k == QLatin1String("extension")) {
    return SnapMarker::OnCurve;
  }
  if (k == QLatin1String("tangent")) {
    return SnapMarker::Tangent;
  }
  if (k == QLatin1String("perpendicular")) {
    return SnapMarker::Perpendicular;
  }
  if (k == QLatin1String("node")) {
    return SnapMarker::Node;
  }
  if (k == QLatin1String("insertion")) {
    return SnapMarker::Insertion;
  }
  if (k == QLatin1String("nearest")) {
    return SnapMarker::Nearest;
  }
  if (k == QLatin1String("parallel")) {
    return SnapMarker::Parallel;
  }
  // A guide: on one path the curve's x, where two cross the
  // intersection's; the grid none.
  if (s.guide.isEmpty() || s.guide == QLatin1String("grid")) {
    return SnapMarker::None;
  }
  return s.lines.size() >= 2 ? SnapMarker::Intersection : SnapMarker::OnCurve;
}

QString draftSnapName(const QString& kind) {
  struct Name {
    const char* kind;
    const char* name;
  };
  static const Name names[] = {
      {"endpoint", QT_TRANSLATE_NOOP("DraftSnap", "Endpoint")},
      {"midpoint", QT_TRANSLATE_NOOP("DraftSnap", "Midpoint")},
      {"center", QT_TRANSLATE_NOOP("DraftSnap", "Center")},
      {"node", QT_TRANSLATE_NOOP("DraftSnap", "Node")},
      {"quadrant", QT_TRANSLATE_NOOP("DraftSnap", "Quadrant")},
      {"intersection", QT_TRANSLATE_NOOP("DraftSnap", "Intersection")},
      {"apparent_intersection", QT_TRANSLATE_NOOP("DraftSnap", "Apparent intersection")},
      {"extension", QT_TRANSLATE_NOOP("DraftSnap", "Extension")},
      {"insertion", QT_TRANSLATE_NOOP("DraftSnap", "Insertion")},
      {"perpendicular", QT_TRANSLATE_NOOP("DraftSnap", "Perpendicular")},
      {"tangent", QT_TRANSLATE_NOOP("DraftSnap", "Tangent")},
      {"nearest", QT_TRANSLATE_NOOP("DraftSnap", "Nearest")},
      {"parallel", QT_TRANSLATE_NOOP("DraftSnap", "Parallel")},
      {"origin", QT_TRANSLATE_NOOP("DraftSnap", "Origin")},
      {"polar", QT_TRANSLATE_NOOP("DraftSnap", "Polar")},
      {"ortho", QT_TRANSLATE_NOOP("DraftSnap", "Ortho")},
      {"tracking", QT_TRANSLATE_NOOP("DraftSnap", "Tracking")},
      {"grid", QT_TRANSLATE_NOOP("DraftSnap", "Grid")},
  };
  for (const Name& n : names) {
    if (kind == QLatin1String(n.kind)) {
      return QCoreApplication::translate("DraftSnap", n.name);
    }
  }
  return QString();
}

QString draftSnapHint(const DraftSnap& s) {
  const QString name = draftSnapName(s.snap.isEmpty() ? s.guide : s.snap);
  if (name.isEmpty()) {
    return QString();
  }
  // A guide's length and angle, as the model wrote them in the drawing's
  // formats: the hint's part after its name.
  const qsizetype colon = s.hint.indexOf(QStringLiteral(": "));
  if (s.snap.isEmpty() && colon >= 0) {
    return QCoreApplication::translate("DraftSnap", "%1: %2").arg(name, s.hint.mid(colon + 2));
  }
  return name;
}

QString draftSnapLog(const DraftSnap& s) {
  if (s.valid && !s.object.isEmpty()) {
    return QStringLiteral("object %1 at %2,%3").arg(s.object, number(s.point.x()), number(s.point.y()));
  }
  if (!s.valid || !s.snapped()) {
    return QStringLiteral("none");
  }
  QString line = QStringLiteral("%1 at %2,%3")
                     .arg(s.snap.isEmpty() ? s.guide : s.snap, number(s.point.x()), number(s.point.y()));
  if (!s.acquired.isEmpty()) {
    line += QStringLiteral(" (%1 acquired)").arg(s.acquired.size());
  }
  return line;
}

DraftSnapper::DraftSnapper(QObject* parent) : QObject(parent), rest_(new QTimer(this)) {
  rest_->setSingleShot(true);
  rest_->setInterval(kRestMs);
  connect(rest_, &QTimer::timeout, this, [this] { ask(); });
  clock_.start();
}

bool DraftSnapper::active() const { return active_ && query_ && active_(); }

bool DraftSnapper::plain() const {
  if (plain_) {
    return plain_();
  }
  return QGuiApplication::keyboardModifiers().testFlag(Qt::ShiftModifier);
}

QString DraftSnapper::object() const {
  if (!current_.valid || current_.object.isEmpty() || plain()) {
    return QString();
  }
  return current_.object;
}

bool DraftSnapper::move(const QPointF& at, double mmPerPixel) {
  if (!active()) {
    if (current_.valid) {
      clear();
    }
    return false;
  }
  at_ = at;
  mmPerPixel_ = mmPerPixel;
  if (pointer_) {
    pointer_(at);
  }
  ask();
  rest_->start();
  return true;
}

bool DraftSnapper::press(const QPointF& at, double mmPerPixel) {
  if (!active() || !give_) {
    return false;
  }
  rest_->stop();
  at_ = at;
  mmPerPixel_ = mmPerPixel;
  // Where the press is, asked again: the last move's answer may be of
  // another place.
  const DraftSnap s = DraftSnap::fromAnswer(query_(at, kAperturePixels * mmPerPixel, std::nullopt));
  const QPointF point = s.valid ? s.point : at;
  // An object clicked away from a snap point, at a point step that takes
  // one too (mitcad#5562): the object, picked where the press is; Shift
  // held keeps the point.
  if (s.valid && !s.object.isEmpty() && givePick_ && !plain()) {
    qDebug().noquote() << QStringLiteral("Drafting snap click: %1").arg(draftSnapLog(s));
    givePick_(s.object, at);
    return true;
  }
  qDebug().noquote() << QStringLiteral("Drafting snap click: %1")
                            .arg(s.valid && s.snapped() ? draftSnapLog(s)
                                                        : QStringLiteral("free at %1,%2")
                                                              .arg(number(point.x()), number(point.y())));
  give_(point);
  return true;
}

void DraftSnapper::leave() {
  rest_->stop();
  at_.reset();
  if (pointer_) {
    pointer_(std::nullopt);
  }
  clear();
}

void DraftSnapper::refresh() {
  if (active() && at_) {
    ask();
  } else {
    rest_->stop();
    clear();
  }
}

void DraftSnapper::ask() {
  if (!at_ || !active()) {
    return;
  }
  // Every move sends the clock: resting on one snap point, even with small
  // moves on it, acquires it; the rest timer's query lets a still pointer
  // acquire.
  const double seconds = static_cast<double>(clock_.elapsed()) / 1000.0;
  show(DraftSnap::fromAnswer(query_(*at_, kAperturePixels * mmPerPixel_, seconds)));
}

void DraftSnapper::show(const DraftSnap& s) {
  const bool changed = s.valid != current_.valid || s.point != current_.point || s.snap != current_.snap ||
                       s.guide != current_.guide || s.lines != current_.lines || s.acquired != current_.acquired ||
                       s.hint != current_.hint;
  current_ = s;
  const QString line = draftSnapLog(s);
  if (line != logged_) {
    logged_ = line;
    qDebug().noquote() << QStringLiteral("Drafting snap: %1").arg(line);
  }
  if (changed && view_) {
    view_->update();
  }
  // The live preview follows where a click would land (mitcad#5542).
  if (snapped_ && at_) {
    snapped_(s.valid ? s.point : *at_, mmPerPixel_);
  }
}

void DraftSnapper::clear() {
  const bool had = current_.valid;
  current_ = DraftSnap();
  logged_.clear();
  if (had && view_) {
    view_->update();
  }
  if (snapped_) {
    snapped_(std::nullopt, mmPerPixel_);
  }
}

void DraftSnapper::paint(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const {
  if (!current_.valid) {
    return;
  }
  const QColor color = snapColor(dark_ && dark_());
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  // The guides' lines dotted, thin, under the marker.
  QPen dotted(color, 1.0, Qt::DotLine);
  dotted.setCosmetic(true);
  painter.setPen(dotted);
  painter.setBrush(Qt::NoBrush);
  for (const QLineF& line : current_.lines) {
    painter.drawLine(QLineF(toWidget(line.p1()), toWidget(line.p2())));
  }
  // The acquired tracking points: a small cross each.
  QPen solid(color, 1.0);
  solid.setCosmetic(true);
  painter.setPen(solid);
  constexpr double arm = 4.0;
  for (const QPointF& p : current_.acquired) {
    const QPointF c = sketch::snapMarkerCentre(toWidget(p));
    painter.drawLine(QLineF(c + QPointF(-arm, 0.0), c + QPointF(arm, 0.0)));
    painter.drawLine(QLineF(c + QPointF(0.0, -arm), c + QPointF(0.0, arm)));
  }
  painter.restore();
  const QPointF at = toWidget(current_.point);
  sketch::paintSnapMarker(painter, draftSnapMarker(current_), at, color);
  // The hint on a light box above right of the point, as a sheet's snap
  // hint (DrawingSheetView's paintSnapHint).
  const QString hint = draftSnapHint(current_);
  if (hint.isEmpty()) {
    return;
  }
  painter.save();
  const QFontMetricsF metrics(painter.font());
  const QRectF box(at.x() + 12.0, at.y() - 12.0 - metrics.height(), metrics.horizontalAdvance(hint) + 8.0,
                   metrics.height() + 4.0);
  QColor fill = themeColor(ColorRole::Surface, false);
  fill.setAlpha(220);
  painter.setPen(Qt::NoPen);
  painter.setBrush(fill);
  painter.drawRoundedRect(box, 3.0, 3.0);
  painter.setPen(themeColor(ColorRole::Select, false));
  painter.drawText(box, Qt::AlignCenter, hint);
  painter.restore();
}

} // namespace mitcad::drawings
