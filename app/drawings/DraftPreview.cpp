// SPDX-License-Identifier: MIT
#include "drawings/DraftPreview.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <utility>

#include <QDebug>
#include <QJsonArray>
#include <QJsonValue>
#include <QLineF>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPolygonF>
#include <QTimer>
#include <QTransform>

#include "drawings/DraftBackground.hpp"
#include "framework/Theme.hpp"

namespace mitcad::drawings {
namespace {

std::optional<QPointF> optionalPoint(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  if (xy.size() != 2) {
    return std::nullopt;
  }
  return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
}

// One pen group of the answer, read as a tile's.
DraftingTile groupOf(const QJsonValue& value) {
  const QJsonObject group = value.toObject();
  if (group.isEmpty()) {
    return DraftingTile();
  }
  return parseDraftingTile(QJsonObject{{QStringLiteral("groups"), QJsonArray{group}}});
}

int countOf(const QJsonValue& value) {
  // The handles' list; a number is taken as the count.
  return value.isArray() ? static_cast<int>(value.toArray().size()) : value.toInt();
}

// A coordinate for the log: to four decimals, so that a computed
// 49.99999999 reads 50, and never "-0".
QString number(double value) {
  const double rounded = std::round(value * 1e4) / 1e4 + 0.0;
  return QString::number(rounded, 'g', 12);
}

QString pointText(const QPointF& p) { return QStringLiteral("%1,%2").arg(number(p.x()), number(p.y())); }

// The space's points to the painter's, as the hooks give them.
QTransform transformOf(const std::function<QPointF(const QPointF&)>& toWidget) {
  const QPointF o = toWidget(QPointF(0.0, 0.0));
  const QPointF x = toWidget(QPointF(1.0, 0.0)) - o;
  const QPointF y = toWidget(QPointF(0.0, 1.0)) - o;
  return QTransform(x.x(), x.y(), y.x(), y.y(), o.x(), o.y());
}

// A text's box: from its baseline's start along its turn, its width by its
// height.
QPolygonF textBox(const DraftingText& text) {
  const QPointF along(std::cos(text.rotation), std::sin(text.rotation));
  const QPointF up(-along.y(), along.x());
  return QPolygonF{text.at, text.at + along * text.width, text.at + along * text.width + up * text.height,
                   text.at + up * text.height};
}

} // namespace

DraftPreviewShapes DraftPreviewShapes::fromAnswer(const QJsonObject& answer) {
  DraftPreviewShapes s;
  s.previewed = answer.value(QStringLiteral("previewed")).toBool();
  s.command = answer.value(QStringLiteral("command")).toString();
  s.ask = answer.value(QStringLiteral("ask")).toString();
  s.base = optionalPoint(answer.value(QStringLiteral("base")));
  s.message = answer.value(QStringLiteral("message")).toString();
  // The object a click would pick (mitcad#5562), also where the step
  // refuses it.
  s.picked = answer.value(QStringLiteral("picked")).toString();
  s.pickedDraw = groupOf(answer.value(QStringLiteral("picked_draw")));
  if (!s.previewed) {
    return s;
  }
  s.added = countOf(answer.value(QStringLiteral("added")));
  s.changed = countOf(answer.value(QStringLiteral("changed")));
  s.removed = countOf(answer.value(QStringLiteral("removed")));
  s.draw = groupOf(answer.value(QStringLiteral("draw")));
  s.hide = groupOf(answer.value(QStringLiteral("hide")));
  s.drawn = answer.value(QStringLiteral("drawn")).toInt();
  s.more = answer.value(QStringLiteral("more")).toBool();
  return s;
}

std::optional<QRectF> DraftPreviewShapes::drawBox() const {
  double minX = std::numeric_limits<double>::infinity();
  double minY = minX;
  double maxX = -minX;
  double maxY = -minX;
  bool any = false;
  const auto take = [&](const QPointF& p) {
    minX = std::min(minX, p.x());
    minY = std::min(minY, p.y());
    maxX = std::max(maxX, p.x());
    maxY = std::max(maxY, p.y());
    any = true;
  };
  const auto takePath = [&take](const QPainterPath& path) {
    // An empty path given a fill rule holds Qt's lone move to 0,0: no
    // point of what is drawn.
    if (path.isEmpty()) {
      return;
    }
    for (int i = 0; i < path.elementCount(); ++i) {
      const QPainterPath::Element e = path.elementAt(i);
      take(QPointF(e.x, e.y));
    }
  };
  for (const DraftingPen& pen : draw.pens) {
    takePath(pen.lines);
    takePath(pen.fills);
    takePath(pen.bands);
    for (const QPointF& dot : pen.dots) {
      take(dot);
    }
    for (const DraftingText& text : pen.texts) {
      take(text.at);
    }
  }
  if (!any) {
    return std::nullopt;
  }
  return QRectF(QPointF(minX, minY), QPointF(maxX, maxY));
}

QString draftPreviewLog(const std::optional<QPointF>& pointer, const std::optional<QPointF>& base,
                        const DraftPreviewShapes& shapes) {
  if (!pointer) {
    return QStringLiteral("none");
  }
  QString line = QStringLiteral("%1 at %2").arg(shapes.command, pointText(*pointer));
  if (base) {
    line += QStringLiteral(" from %1").arg(pointText(*base));
  }
  const QString picks = shapes.picked.isEmpty() ? QString() : QStringLiteral(", picks %1").arg(shapes.picked);
  if (!shapes.previewed) {
    line += QStringLiteral(": not previewed");
    if (!shapes.message.isEmpty()) {
      line += QStringLiteral(": %1").arg(shapes.message);
    }
    return line + picks;
  }
  line += QStringLiteral(": %1 added, %2 changed, %3 removed")
              .arg(shapes.added)
              .arg(shapes.changed)
              .arg(shapes.removed);
  const std::optional<QRectF> box = shapes.drawBox();
  if (shapes.drawn > 0 || box) {
    line += QStringLiteral(", draws %1").arg(shapes.drawn);
    if (box) {
      line += QStringLiteral(" within %1 %2").arg(pointText(box->topLeft()), pointText(box->bottomRight()));
    }
  }
  if (shapes.more) {
    line += QStringLiteral(", more not drawn");
  }
  return line + picks;
}

DraftPreviewer::DraftPreviewer(QObject* parent) : QObject(parent), frame_(new QTimer(this)) {
  frame_->setSingleShot(true);
  connect(frame_, &QTimer::timeout, this, [this] { ask(); });
  sinceAsked_.start();
}

void DraftPreviewer::takeResponse(const QJsonObject& response) {
  // A new step: what was previewed for the one before is gone.
  ++step_;
  command_ = response.value(QStringLiteral("command")).toString();
  base_.reset();
  if (!command_.isEmpty()) {
    base_ = optionalPoint(response.value(QStringLiteral("prompt")).toObject().value(QStringLiteral("base")));
  }
  shapes_ = DraftPreviewShapes();
  shapesAt_.reset();
  // The pointer is given again for the new step: by the snap, asked again
  // after this answer (DraftSnapper::refresh), or by the next move.
  point_.reset();
  band_ = false;
  frame_->stop();
  if (command_.isEmpty()) {
    log();
  }
  repaint();
}

void DraftPreviewer::pointAt(std::optional<QPointF> at, double pixel, bool band) {
  if (!at || command_.isEmpty() || !active()) {
    const bool had = point_.has_value();
    point_.reset();
    band_ = false;
    shapes_ = DraftPreviewShapes();
    shapesAt_.reset();
    frame_->stop();
    log();
    if (had) {
      repaint();
    }
    return;
  }
  const bool same = point_ == at && band_ == band;
  point_ = at;
  pixel_ = pixel;
  band_ = band;
  if (same && shapesAt_ == at && shapesStep_ == step_) {
    return;
  }
  // The rubber band follows the pointer at once; the entities with the
  // next frame's answer.
  if (!same) {
    repaint();
  }
  schedule();
}

void DraftPreviewer::schedule() {
  if (!query_ || frame_->isActive()) {
    return;
  }
  const qint64 since = sinceAsked_.elapsed();
  frame_->start(since >= kFrameMs ? 0 : static_cast<int>(kFrameMs - since));
}

void DraftPreviewer::ask() {
  if (!point_ || !query_ || command_.isEmpty() || !active()) {
    return;
  }
  const QPointF at = *point_;
  const quint64 step = step_;
  sinceAsked_.restart();
  const QJsonObject answer = query_(at, pixel_);
  // The pointer moved or the step changed while it was asked: the answer is
  // of a place no longer shown, asked again.
  if (step != step_ || point_ != at) {
    if (point_) {
      schedule();
    }
    return;
  }
  shapes_ = DraftPreviewShapes::fromAnswer(answer);
  if (shapes_.command.isEmpty()) {
    shapes_.command = command_;
  }
  shapesAt_ = at;
  shapesStep_ = step;
  log();
  repaint();
}

void DraftPreviewer::log() {
  // The band's start only where it is drawn.
  const std::optional<QPointF> from = band_ ? (base_ ? base_ : shapes_.base) : std::nullopt;
  DraftPreviewShapes shown = shapes_;
  if (shown.command.isEmpty()) {
    shown.command = command_;
  }
  const QString line = draftPreviewLog(point_, from, shown);
  if (line == logged_ || (logged_.isEmpty() && line == QLatin1String("none"))) {
    return;
  }
  logged_ = line;
  qDebug().noquote() << QStringLiteral("Drafting preview: %1").arg(line);
}

void DraftPreviewer::repaint() {
  if (view_) {
    view_->update();
  }
}

void DraftPreviewer::paint(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget) const {
  if (!point_ || command_.isEmpty() || !active()) {
    return;
  }
  const QColor background = background_ ? background_() : QColor(Qt::white);
  // The preview's role (as a sketch's drawing tools draw what follows the
  // pointer), its variant by the background drawn (mitcad#5227).
  const QColor color = viewColor(ColorRole::SketchPreview, draftBackgroundIsDark(background));
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  const QTransform toDevice = transformOf(toWidget);
  // The object a click would pick (mitcad#5562), in the hover's color,
  // wider than the drawing's lines, under what the step adds.
  if (shapesStep_ == step_ && !shapes_.picked.isEmpty()) {
    const QColor hover = pickColor_ ? pickColor_() : color;
    QPen pick(hover, 3.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    pick.setCosmetic(true);
    for (const DraftingPen& pen : shapes_.pickedDraw.pens) {
      painter.setPen(pick);
      painter.setBrush(Qt::NoBrush);
      painter.drawPath(toDevice.map(pen.lines));
      painter.setBrush(hover);
      for (const QPointF& dot : pen.dots) {
        painter.drawEllipse(toDevice.map(dot), 3.0, 3.0);
      }
    }
  }
  if (shapesStep_ == step_ && shapes_.previewed) {
    // What the step changes or removes, as it is now: painted over in the
    // background, see-through, so that it shows dimmed.
    QColor gone = background;
    gone.setAlpha(190);
    QPen cover(gone, 3.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    cover.setCosmetic(true);
    for (const DraftingPen& pen : shapes_.hide.pens) {
      painter.setPen(cover);
      painter.setBrush(Qt::NoBrush);
      painter.drawPath(toDevice.map(pen.lines));
      painter.setPen(Qt::NoPen);
      painter.setBrush(gone);
      if (!pen.fills.isEmpty()) {
        painter.drawPath(toDevice.map(pen.fills));
      }
      if (!pen.bands.isEmpty()) {
        painter.drawPath(toDevice.map(pen.bands));
      }
      for (const QPointF& dot : pen.dots) {
        painter.drawEllipse(toDevice.map(dot), 3.0, 3.0);
      }
      for (const DraftingText& text : pen.texts) {
        painter.drawPolygon(toDevice.map(textBox(text)));
      }
    }
    // What the step adds, and the new form of what it changes.
    QPen line(color, 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    line.setCosmetic(true);
    QColor fill = color;
    fill.setAlpha(60);
    for (const DraftingPen& pen : shapes_.draw.pens) {
      if (!pen.fills.isEmpty()) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(fill);
        painter.drawPath(toDevice.map(pen.fills));
      }
      if (!pen.bands.isEmpty()) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(fill);
        painter.drawPath(toDevice.map(pen.bands));
      }
      painter.setPen(line);
      painter.setBrush(Qt::NoBrush);
      painter.drawPath(toDevice.map(pen.lines));
      painter.setBrush(color);
      for (const QPointF& dot : pen.dots) {
        painter.drawEllipse(toDevice.map(dot), 2.0, 2.0);
      }
      for (const DraftingText& text : pen.texts) {
        paintDraftingText(painter, toDevice, text, color);
      }
    }
  }
  // The rubber band from the step's base point to the pointer: dashed, thin,
  // as the sheet's placing previews draw theirs.
  const std::optional<QPointF> from = base_ ? base_ : shapes_.base;
  if (band_ && from) {
    QPen dashed(color, 1.0, Qt::DashLine);
    dashed.setCosmetic(true);
    painter.setPen(dashed);
    painter.setBrush(Qt::NoBrush);
    painter.drawLine(QLineF(toWidget(*from), toWidget(*point_)));
  }
  painter.restore();
}

} // namespace mitcad::drawings
