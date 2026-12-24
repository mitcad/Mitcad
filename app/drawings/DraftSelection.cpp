// SPDX-License-Identifier: MIT
#include "DraftSelection.hpp"

#include <algorithm>
#include <cmath>
#include <limits>

#include <QBrush>
#include <QJsonArray>
#include <QJsonValue>
#include <QLatin1String>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPolygonF>
#include <QSettings>
#include <QTransform>
#include <QVariant>

namespace mitcad::drawings {
namespace {

constexpr const char* kClassicKey = "drafting/classicSelection";

QJsonArray pointJson(const QPointF& p) { return QJsonArray{p.x(), p.y()}; }

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// The command's space: the drawing, and the sheet for a paper space.
QJsonObject spaceCommand(const DraftSelectSpace& space, const QString& how) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_select")},
                      {QStringLiteral("drawing"), space.drawing},
                      {QStringLiteral("how"), how}};
  if (space.sheet) {
    command.insert(QStringLiteral("sheet"), *space.sheet);
  }
  return command;
}

void addKeys(QJsonObject& command, Qt::KeyboardModifiers modifiers, bool classic) {
  // Command (macOS) arrives as Ctrl.
  if (modifiers & Qt::ControlModifier) {
    command.insert(QStringLiteral("ctrl"), true);
  }
  if (modifiers & Qt::ShiftModifier) {
    command.insert(QStringLiteral("shift"), true);
  }
  command.insert(QStringLiteral("rule"), draftSelectionRuleId(classic));
}

// The affine map `toWidget` is, from where it takes three points.
QTransform transformOf(const std::function<QPointF(const QPointF&)>& toWidget) {
  const QPointF o = toWidget(QPointF(0.0, 0.0));
  const QPointF x = toWidget(QPointF(1.0, 0.0)) - o;
  const QPointF y = toWidget(QPointF(0.0, 1.0)) - o;
  return QTransform(x.x(), x.y(), y.x(), y.y(), o.x(), o.y());
}

} // namespace

bool classicDraftSelection() { return QSettings().value(QLatin1String(kClassicKey), false).toBool(); }

bool saveClassicDraftSelection(bool on) {
  if (on == classicDraftSelection()) {
    return false;
  }
  QSettings().setValue(QLatin1String(kClassicKey), on);
  return true;
}

QString draftSelectionRuleId(bool classic) {
  return classic ? QStringLiteral("classic") : QStringLiteral("mitcad");
}

DraftSelectionState DraftSelectionState::fromAnswer(const QJsonObject& answer) {
  DraftSelectionState state;
  state.count = answer.value(QStringLiteral("count")).toInt();
  for (const QJsonValue& handle : answer.value(QStringLiteral("handles")).toArray()) {
    state.handles << handle.toString();
  }
  state.previous = answer.value(QStringLiteral("previous")).toInt();
  state.selecting = answer.value(QStringLiteral("selecting")).toBool();
  for (const QJsonValue& value : answer.value(QStringLiteral("grips")).toArray()) {
    const QJsonObject grip = value.toObject();
    const QJsonValue direction = grip.value(QStringLiteral("direction"));
    state.grips.append(DraftGrip{grip.value(QStringLiteral("handle")).toString(),
                                 pointOf(grip.value(QStringLiteral("at"))),
                                 grip.value(QStringLiteral("kind")).toString(),
                                 grip.value(QStringLiteral("shape")).toString(),
                                 direction.isArray() ? pointOf(direction) : QPointF()});
  }
  const QJsonObject highlight = answer.value(QStringLiteral("highlight")).toObject();
  if (!highlight.isEmpty()) {
    // One pen group, read as a tile's.
    state.highlight = parseDraftingTile(QJsonObject{{QStringLiteral("groups"), QJsonArray{highlight}}});
  }
  state.drawn = answer.value(QStringLiteral("drawn")).toInt();
  state.more = answer.value(QStringLiteral("more")).toBool();
  return state;
}

std::optional<int> draftGripNear(const QVector<DraftGrip>& grips, const QPointF& at, double reach) {
  std::optional<int> nearest;
  double best = std::numeric_limits<double>::infinity();
  for (int i = 0; i < grips.size(); ++i) {
    const QPointF d = grips.at(i).at - at;
    // Square, as the grip is drawn.
    const double apart = std::max(std::abs(d.x()), std::abs(d.y()));
    if (apart <= reach && apart < best) {
      best = apart;
      nearest = i;
    }
  }
  return nearest;
}

QString draftWindowKind(const QPointF& from, const QPointF& to) {
  return to.x() < from.x() ? QStringLiteral("crossing") : QStringLiteral("window");
}

QJsonObject draftSelectClickCommand(const DraftSelectSpace& space, const QPointF& at, double tolerance, int cycle,
                                    const QString& replacing, Qt::KeyboardModifiers modifiers, bool classic) {
  QJsonObject command = spaceCommand(space, QStringLiteral("click"));
  command.insert(QStringLiteral("at"), pointJson(at));
  command.insert(QStringLiteral("tolerance"), tolerance);
  if (cycle > 0) {
    command.insert(QStringLiteral("cycle"), cycle);
  }
  if (!replacing.isEmpty()) {
    command.insert(QStringLiteral("replacing"), replacing);
  }
  addKeys(command, modifiers, classic);
  return command;
}

QJsonObject draftSelectWindowCommand(const DraftSelectSpace& space, const QPointF& from, const QPointF& to,
                                     Qt::KeyboardModifiers modifiers, bool classic) {
  QJsonObject command = spaceCommand(space, QStringLiteral("window"));
  command.insert(QStringLiteral("corners"), QJsonArray{pointJson(from), pointJson(to)});
  command.insert(QStringLiteral("kind"), draftWindowKind(from, to));
  addKeys(command, modifiers, classic);
  return command;
}

QJsonObject draftSelectionQuery(const DraftSelectSpace& space, const QRectF& window, double pixel) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_selection")},
                    {QStringLiteral("drawing"), space.drawing}};
  if (space.sheet) {
    query.insert(QStringLiteral("sheet"), *space.sheet);
  }
  if (window.isValid() && pixel > 0.0) {
    query.insert(QStringLiteral("window"),
                 QJsonArray{pointJson(window.topLeft()), pointJson(window.bottomRight())});
    query.insert(QStringLiteral("pixel"), pixel);
  }
  return query;
}

void paintDraftSelection(QPainter& painter, const DraftSelectionState& state,
                         const std::function<QPointF(const QPointF&)>& toWidget, const QColor& select,
                         const QColor& hover, std::optional<int> hot) {
  if (state.count == 0) {
    return;
  }
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  const QTransform toDevice = transformOf(toWidget);
  for (const DraftingPen& pen : state.highlight.pens) {
    // The lines over the ink, a little wider, so that the ink's own color
    // still shows at their sides.
    QPen line(select, 2.0);
    line.setCosmetic(true);
    painter.setPen(line);
    painter.setBrush(Qt::NoBrush);
    painter.drawPath(toDevice.map(pen.lines));
    // Fills and the areas polylines' widths cover (mitcad#6196).
    for (const QPainterPath* area : {&pen.fills, &pen.bands}) {
      if (area->isEmpty()) {
        continue;
      }
      QColor fill = select;
      fill.setAlpha(60);
      painter.setPen(Qt::NoPen);
      painter.setBrush(fill);
      painter.drawPath(toDevice.map(*area));
    }
    painter.setPen(line);
    painter.setBrush(Qt::NoBrush);
    for (const QPointF& dot : pen.dots) {
      painter.drawEllipse(toDevice.map(dot), 3.0, 3.0);
    }
    // A text by the box it fills.
    for (const DraftingText& text : pen.texts) {
      const QPointF along(std::cos(text.rotation), std::sin(text.rotation));
      const QPointF up(-along.y(), along.x());
      const QPolygonF box{text.at, text.at + along * text.width, text.at + along * text.width + up * text.height,
                          text.at + up * text.height};
      painter.drawPolygon(toDevice.map(box));
    }
  }
  // The grips over the highlight.
  const double half = kGripPixels / 2.0;
  painter.setRenderHint(QPainter::Antialiasing, false);
  for (int i = 0; i < state.grips.size(); ++i) {
    const DraftGrip& grip = state.grips.at(i);
    const QPointF at = toWidget(grip.at);
    const QColor color = hot == i ? hover : select;
    painter.setPen(QPen(color, 1.0));
    painter.setBrush(color);
    const QString& shape = grip.shape;
    if (shape.isEmpty() || shape == QLatin1String("square")) {
      painter.drawRect(QRectF(at.x() - half, at.y() - half, kGripPixels, kGripPixels));
      continue;
    }
    // A dynamic grip's own shape (mitcad#5230), antialiased: it is not
    // along the pixels.
    painter.setRenderHint(QPainter::Antialiasing, true);
    if (shape == QLatin1String("circle")) {
      painter.drawEllipse(at, half, half);
    } else if (shape == QLatin1String("triangle")) {
      painter.drawPolygon(QPolygonF{at + QPointF(-half, -half), at + QPointF(half, -half), at + QPointF(0.0, half)});
    } else {
      // Its direction on the screen (y down there), from the space's.
      QPointF along = toWidget(grip.at + grip.direction) - at;
      const double length = std::hypot(along.x(), along.y());
      along = length > 0.0 ? along / length : QPointF(1.0, 0.0);
      const QPointF across(-along.y(), along.x());
      // An arrow whose tip is `tip` and whose base is `back` from it.
      const auto arrow = [&](const QPointF& tip, const QPointF& back) {
        painter.drawPolygon(QPolygonF{tip, tip - back + across * half, tip - back - across * half});
      };
      if (shape == QLatin1String("arrow_pair")) {
        // Two pixels apart at the grip's point, their outlines (half a
        // pixel wide) included.
        arrow(at + along * half, along * (half - 1.5));
        arrow(at - along * half, -along * (half - 1.5));
      } else {
        arrow(at + along * half, along * kGripPixels);
      }
    }
    painter.setRenderHint(QPainter::Antialiasing, false);
  }
  painter.restore();
}

} // namespace mitcad::drawings
