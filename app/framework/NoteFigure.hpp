// SPDX-License-Identifier: MIT
// A dimensioned figure in a panel's note row (InputNote::figure,
// mitcad#6571: the Weld panel's section with the size each field sets;
// app/COMMANDS.md, "Figures in panels"): areas, lines and dimensions with
// their labels, in the figure's own units with y up, not to the values'
// scale. NoteRow draws it under the note's text in the chrome's colors; a
// size the panel only shows (a reference) is drawn quiet and in italics.
#pragma once

#include <vector>

#include <QColor>
#include <QPointF>
#include <QRectF>
#include <QString>

class QPainter;

namespace mitcad {

struct NoteFigure {
  // A filled outline: a part, or what the command makes of it (`made`).
  struct Area {
    std::vector<QPointF> outline;
    bool made = false;
    bool operator==(const Area& other) const { return outline == other.outline && made == other.made; }
  };
  // A dashed line: an edge that is hidden or gone.
  struct Line {
    QPointF from;
    QPointF to;
    bool operator==(const Line& other) const { return from == other.from && to == other.to; }
  };
  // A distance from `from` to `to`, measured across `shift`: its line lies
  // `shift` from `from`, with extension lines to both points; its label's
  // middle at `at`.
  struct Size {
    QPointF from;
    QPointF to;
    QPointF shift;
    QString label;
    QPointF at;
    bool reference = false;
    bool operator==(const Size& other) const {
      return from == other.from && to == other.to && shift == other.shift && label == other.label && at == other.at &&
             reference == other.reference;
    }
  };
  // An angle at `center` from `start` to `end` degrees, counter-clockwise
  // from +x, its arc of `radius`; the lines along its sides start `inner`
  // from the center (0: at it).
  struct Angle {
    QPointF center;
    double radius = 0.0;
    double start = 0.0;
    double end = 0.0;
    QString label;
    QPointF at;
    bool reference = false;
    double inner = 0.0;
    bool operator==(const Angle& other) const {
      return center == other.center && radius == other.radius && start == other.start && end == other.end &&
             label == other.label && at == other.at && reference == other.reference && inner == other.inner;
    }
  };
  // A name in the figure, its middle at `at`.
  struct Name {
    QString text;
    QPointF at;
    bool operator==(const Name& other) const { return text == other.text && at == other.at; }
  };

  // What it shows, for the log ("fillet") and for the screen readers.
  QString id;
  QString title;
  // The figure's room: its lowest corner and its size.
  QRectF bounds;
  std::vector<Area> areas;
  std::vector<Line> dashed;
  std::vector<Size> sizes;
  std::vector<Angle> angles;
  std::vector<Name> names;

  bool isEmpty() const { return areas.empty(); }
  bool operator==(const NoteFigure& other) const {
    return id == other.id && title == other.title && bounds == other.bounds && areas == other.areas &&
           dashed == other.dashed && sizes == other.sizes && angles == other.angles && names == other.names;
  }
  bool operator!=(const NoteFigure& other) const { return !(*this == other); }
};

// The figure in one line for the log: "fillet: z1, z2, s; reference a,
// Alpha, Beta".
QString figureLog(const NoteFigure& figure);

// Where a point of the figure is in `area` (y down there): the whole figure
// as large as fits, in the middle.
QPointF figurePlace(const QPointF& point, const NoteFigure& figure, const QRectF& area);

struct NoteFigureColors {
  QColor part;
  QColor made;
  QColor ink;   // outlines, names and the sizes the fields set
  QColor quiet; // the reference sizes
};

// Draws the figure in `area` with the painter's font; a label that would
// leave the area is moved into it.
void paintFigure(QPainter& painter, const QRectF& area, const NoteFigure& figure, const NoteFigureColors& colors);

} // namespace mitcad
