// SPDX-License-Identifier: MIT
// The close-up beside the 3D view's pick list and the mark of the point a
// click takes (mitcad#3544, GitHub mitcad/Mitcad#1191): the widget and the
// mark's drawing; what it shows and what a mark does are the view's
// (view/PointPickCueView.cpp).
#include "PickCloseUp.hpp"

#include <cstddef>
#include <utility>

#include <QCoreApplication>
#include <QMouseEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QWheelEvent>

#include "../framework/Theme.hpp"
#include "PickCloseUpPlace.hpp"

namespace mitcad {
namespace {

// The mark's ring and dot, and a candidate's ring, in pixels.
constexpr double kCueRadius = 9.0;
constexpr double kCueLine = 2.0;
constexpr double kCueDot = 2.5;
constexpr double kCandidateRadius = 4.0;
constexpr double kCandidateLine = 1.5;
// The halo's width beyond a stroke, as the handles' (ManipulatorOverlay).
constexpr double kHaloExtra = 2.0;
// The ring's dashes: eight, each 30 degrees with 15 between them; the
// halo's dash a little longer at each end, so that it frames the dash.
constexpr int kDashes = 8;
constexpr double kDashDegrees = 30.0;
constexpr double kHaloDegrees = 6.0;

// The view's ink, see-through, under the strokes (the handles' halo).
QColor haloColor() {
  QColor halo = viewColor(ColorRole::ViewInk, false);
  halo.setAlpha(175);
  return halo;
}

} // namespace

void paintPointPickCue(QPainter& painter, const QPointF& at, const QColor& tint) {
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setBrush(Qt::NoBrush);
  const QRectF ring(at.x() - kCueRadius, at.y() - kCueRadius, 2.0 * kCueRadius, 2.0 * kCueRadius);
  const QColor halo = haloColor();
  const double step = 360.0 / kDashes;
  painter.setPen(QPen(halo, kCueLine + kHaloExtra, Qt::SolidLine, Qt::FlatCap));
  for (int i = 0; i < kDashes; ++i) {
    const double start = i * step - kHaloDegrees / 2.0;
    painter.drawArc(ring, qRound(start * 16.0), qRound((kDashDegrees + kHaloDegrees) * 16.0));
  }
  painter.setPen(QPen(tint, kCueLine, Qt::SolidLine, Qt::FlatCap));
  for (int i = 0; i < kDashes; ++i) {
    painter.drawArc(ring, qRound(i * step * 16.0), qRound(kDashDegrees * 16.0));
  }
  painter.setPen(QPen(halo, 1.5));
  painter.setBrush(tint);
  painter.drawEllipse(at, kCueDot, kCueDot);
  painter.restore();
}

void paintPointPickCandidate(QPainter& painter, const QPointF& at, const QColor& tint) {
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setBrush(Qt::NoBrush);
  painter.setPen(QPen(haloColor(), kCandidateLine + kHaloExtra));
  painter.drawEllipse(at, kCandidateRadius, kCandidateRadius);
  painter.setPen(QPen(tint, kCandidateLine));
  painter.drawEllipse(at, kCandidateRadius, kCandidateRadius);
  painter.restore();
}

PickCloseUp::PickCloseUp(QWidget* view) : QWidget(view) {
  setObjectName(QStringLiteral("pickCloseUp"));
  setMouseTracking(true);
  setFocusPolicy(Qt::NoFocus);
  setAccessibleName(QCoreApplication::translate("Selection", "Close-up of the points under the pointer"));
  hide();
}

void PickCloseUp::open(const QImage& picture, const QRect& place, std::vector<Mark> marks, const QColor& tint) {
  m_picture = picture;
  m_marks = std::move(marks);
  m_tint = tint;
  m_shown = -1;
  m_hovered = -1;
  m_pressed = -1;
  setGeometry(place);
  raise();
  show();
  update();
}

void PickCloseUp::dismiss() {
  m_shown = -1;
  m_hovered = -1;
  m_pressed = -1;
  m_picture = QImage();
  m_marks.clear();
  hide();
}

void PickCloseUp::showRow(int row) {
  if (row == m_shown) {
    return;
  }
  m_shown = row;
  update();
}

int PickCloseUp::rowAt(const QPointF& position) const {
  std::vector<QPointF> places;
  places.reserve(m_marks.size());
  for (const Mark& mark : m_marks) {
    places.push_back(mark.at);
  }
  const int index = closeUpMarkAt(places, position);
  return index < 0 ? -1 : m_marks[static_cast<std::size_t>(index)].row;
}

void PickCloseUp::setHovered(int row) {
  if (row == m_hovered) {
    return;
  }
  m_hovered = row;
  emit rowHovered(row);
}

void PickCloseUp::paintEvent(QPaintEvent* /*event*/) {
  QPainter painter(this);
  // At its own size (its device pixel ratio the view's): the marks are
  // placed by what it shows (OcctViewer::closeUpPicture's `drawn`), which
  // can be a fraction of a pixel smaller than the close-up; stretched to
  // it, the picture would slide under them (mitcad#3738).
  if (!m_picture.isNull()) {
    const qreal ratio = m_picture.devicePixelRatio() > 0.0 ? m_picture.devicePixelRatio() : 1.0;
    painter.drawImage(QRectF(QPointF(0.0, 0.0), QSizeF(m_picture.size()) / ratio), m_picture);
  }
  // The points offered, the one a click takes marked as in the view.
  for (const Mark& mark : m_marks) {
    if (mark.row != m_shown) {
      paintPointPickCandidate(painter, mark.at, m_tint);
    }
  }
  for (const Mark& mark : m_marks) {
    if (mark.row == m_shown) {
      paintPointPickCue(painter, mark.at, m_tint);
      break;
    }
  }
  // Framed as the list beside it.
  painter.setRenderHint(QPainter::Antialiasing, false);
  painter.setBrush(Qt::NoBrush);
  painter.setPen(themeColor(ColorRole::Line, palette()));
  painter.drawRect(rect().adjusted(0, 0, -1, -1));
}

void PickCloseUp::mouseMoveEvent(QMouseEvent* event) {
  setHovered(rowAt(event->position()));
  event->accept();
}

void PickCloseUp::mousePressEvent(QMouseEvent* event) {
  m_pressed = event->button() == Qt::LeftButton ? rowAt(event->position()) : -1;
  event->accept(); // not the view's under it
}

void PickCloseUp::mouseReleaseEvent(QMouseEvent* event) {
  const int row = rowAt(event->position());
  const bool chosen = event->button() == Qt::LeftButton && row >= 0 && row == m_pressed;
  m_pressed = -1;
  event->accept();
  if (chosen) {
    emit rowChosen(row, event->modifiers());
  }
}

void PickCloseUp::leaveEvent(QEvent* event) {
  setHovered(-1);
  QWidget::leaveEvent(event);
}

void PickCloseUp::wheelEvent(QWheelEvent* event) {
  event->accept(); // not a zoom of the view under it, which would close it
}

} // namespace mitcad
