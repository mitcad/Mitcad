// SPDX-License-Identifier: MIT
// The Snap Fit's figures (mitcad#6982): see SnapFitFigure.hpp.
#include "SnapFitFigure.hpp"

#include <QObject>
#include <QPointF>
#include <QRectF>

namespace mitcad::cmd {
namespace {

NoteFigure::Area box(double left, double bottom, double right, double top, bool made = false) {
  return {{QPointF(left, bottom), QPointF(right, bottom), QPointF(right, top), QPointF(left, top)}, made};
}

} // namespace

NoteFigure snapFitFigure() {
  // The side view's corners, as the model's side profile has them.
  const QPointF back(30, 14);
  const QPointF foot(38, 14);
  const QPointF ledge(38, 50);
  const QPointF nose(46, 50);
  const QPointF tip(38, 66);
  const QPointF top(30, 66);
  NoteFigure figure;
  figure.id = QStringLiteral("snap fit");
  figure.title = QObject::tr("Side and front of a snap fit with its sizes");
  // Room for the labels beside their lines at the panel's width.
  figure.bounds = QRectF(-8, 0, 154, 86);
  figure.areas = {box(4, 0, 82, 14),
                  {{back, foot, ledge, nose, tip, top}, true},
                  box(108, 0, 144, 14),
                  box(114, 14, 138, 66, true)};
  // The catch's ledge, seen from the front.
  figure.dashed = {{QPointF(114, 50), QPointF(138, 50)}};
  figure.sizes = {
      {back, top, QPointF(-8, 0), QObject::tr("Length"), QPointF(5.5, 40)},
      {QPointF(30, 24), QPointF(38, 24), QPointF(0, 6), QObject::tr("Thickness"), QPointF(60, 30)},
      {QPointF(114, 66), QPointF(138, 66), QPointF(0, 8), QObject::tr("Width"), QPointF(126, 80)},
      {tip, nose, QPointF(0, 8), QObject::tr("Catch Depth"), QPointF(42, 80)},
      {nose, tip, QPointF(10, 0), QObject::tr("Catch Length"), QPointF(83, 58)},
  };
  return figure;
}

NoteFigure snapWindowFigure() {
  // The arm's outline and the mating body's, cut through; the window goes
  // from the face at x = 48 to x = 64, the clearance (6) round the catch.
  const QPointF ledge(46, 34);
  const QPointF nose(58, 34);
  const QPointF tip(46, 54);
  NoteFigure figure;
  figure.id = QStringLiteral("snap window");
  figure.title = QObject::tr("Section of a snap fit's catch in its window with the clearance");
  figure.bounds = QRectF(-13, -14, 167, 98);
  figure.areas = {{{QPointF(48, 0), QPointF(82, 0), QPointF(82, 82), QPointF(48, 82), QPointF(48, 60), QPointF(64, 60),
                    QPointF(64, 28), QPointF(48, 28)},
                   false},
                  {{QPointF(36, 0), QPointF(46, 0), ledge, nose, tip, QPointF(36, 54)}, true}};
  figure.sizes = {
      {tip, QPointF(46, 60), QPointF(-14, 0), QObject::tr("Clearance"), QPointF(9, 57)},
      {ledge, QPointF(46, 28), QPointF(-14, 0), QObject::tr("Clearance"), QPointF(9, 31)},
      {QPointF(64, 60), QPointF(64, 28), QPointF(22, 0), QObject::tr("Window Length"), QPointF(121, 44), true},
      {QPointF(48, 28), QPointF(64, 28), QPointF(0, -34), QObject::tr("Window Depth"), QPointF(97, -6), true},
  };
  figure.names = {{QObject::tr("Mating Body"), QPointF(113, 74)}};
  return figure;
}

} // namespace mitcad::cmd
