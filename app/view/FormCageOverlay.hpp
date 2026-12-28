// SPDX-License-Identifier: MIT
#pragma once

#include <map>
#include <optional>
#include <utility>
#include <vector>

#include <QPointF>
#include <QString>
#include <QWidget>

#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

#include "../commands/FormCage.hpp"
#include "../framework/EventFilterGuard.hpp"

class QPainter;

namespace mitcad {

class OcctViewer;

// A Form's control cage over the 3D view while Edit Form is open
// (mitcad#1757, app/COMMANDS.md "Form"): its edges (creased ones thicker,
// those behind the cage dashed, the mirrored half lighter), its vertices
// (corners as squares) and, in the kind a click picks, the picked faces,
// edges or vertices in the selection's blue and the one under the pointer
// in the hover color. Drawn with QPainter in view pixels; a left click on
// an element of the kind picked (a face facing the viewer under the
// pointer, an edge within 7 px, a vertex within 9 px) picks it, Ctrl or
// Shift adds it or takes it out (pickRequested). While vertices are picked,
// a press on a vertex that moves more than 5 px drags it instead, in the
// plane through it that faces the viewer, and its release asks for it
// there (dragRequested, mitcad#1810). A double-click on an edge picks its
// loop, one with Shift or Ctrl on a face beside the one picked face the
// strip of quads through both (mitcad#7440, forms::doubleClicked). A left
// drag that starts off the cage's elements picks with a box: to the right
// what lies in it whole, to the left also what it touches; Shift or Ctrl
// held at its press adds what it catches or takes it out (the view's
// PlaneDrag, so that a press the navigation takes stays the navigation's,
// no body is picked under it and Esc ends it). Elsewhere, and on the
// command's handles and the panels over the view, the mouse goes on to the
// view, so that it still turns, pans and zooms.
class FormCageOverlay : public QWidget {
  Q_OBJECT

public:
  explicit FormCageOverlay(OcctViewer& viewer);
  ~FormCageOverlay() override;

  // The cage (the `form_cage` answer read) in the Form's component's
  // coordinates, and where that component is seen in the design.
  void setCage(const forms::Cage& cage, const gp_Trsf& placement);
  // The picks drawn, the kind a click picks, whether clicks pick at all
  // (not while Symmetry is chosen), and whether the edit takes one edge
  // alone (forms::takesOneEdge): a double-click then picks no loop, and a
  // box that catches several edges leaves the picks as they are.
  void setPicked(const forms::Picked& picked, forms::Kind kind, bool picking, bool oneEdge);
  // Edit Form's Display Box (mitcad#5525): the cage's faces drawn flat
  // shaded, the far ones first, under its edges and vertices, while the
  // Form's body is left out of the view; the edges and vertices that only
  // faces turned away carry are not drawn then. Picking, hover and the
  // vertex drag stay as they are. Logged "Form cage look: shaded faces" or
  // "Form cage look: lines" when it changes.
  void setBoxLook(bool box);

signals:
  // A click asks for these picks (forms::pickedText).
  void pickRequested(const QString& picked);
  // A drag of a vertex asks for it where it was let go (forms::dragText, in
  // the Form's component's coordinates).
  void dragRequested(const QString& drag);
  // A box caught several edges for an edit that takes one.
  void oneEdgeWanted();

protected:
  void paintEvent(QPaintEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // What is under a point of the view.
  struct Hit {
    bool valid = false;
    forms::Kind kind = forms::Kind::Faces;
    qint64 id = 0;
    forms::EdgeIds edge{};
    bool operator==(const Hit& other) const {
      return valid == other.valid && kind == other.kind && id == other.id && forms::sameEdge(edge, other.edge);
    }
  };

  // A box being dragged (mitcad#7440), in view pixels.
  struct Box {
    QPointF from;
    QPointF to;
    bool toggle = false; // Shift or Ctrl held at its press
    std::optional<bool> crossing; // the look logged last
  };

  bool viewerEvent(QEvent* event);
  bool boxPressed(const QPointF& position);
  void boxMoved(const QPointF& position);
  void boxReleased(const QPointF& position);
  void boxCancelled();
  void paintBox(QPainter& painter) const;
  // What a second click right after the one before asks for.
  void doubleClick(const Hit& hit, bool add);
  // The first click puts the edit's handle at the pick's middle, under the
  // pointer: while a double-click would pick more than it did, this filter
  // sees the view's next press before the handles do.
  class SecondPress;
  bool secondPress(QEvent* event);
  Hit hitAt(const QPointF& position) const;
  gp_Pnt designPoint(const forms::Point& point) const;
  QPointF viewPoint(qint64 vertex) const;
  // Whether a face looks towards the viewer (every face of an open cage
  // does: both sides are seen).
  bool facesViewer(const forms::Face& face) const;
  // Whether a vertex or an edge is on a face that looks towards the viewer.
  bool vertexSeen(qint64 vertex) const;
  bool edgeSeen(const forms::EdgeIds& edge) const;
  // Display Box's faces, flat shaded by how squarely each faces the
  // viewer, the far ones first.
  void paintShadedFaces(QPainter& painter) const;
  // For UI tests: where each element of the kind picked is seen, one line
  // each ("Form cage face 3 (+z) at x,y"), when they change.
  void logPlaces();
  static std::pair<qint64, qint64> edgeKey(const forms::EdgeIds& edge);

  OcctViewer& m_viewer;
  EventFilterGuard m_viewerFilter{this};
  forms::Cage m_cage;
  gp_Trsf m_placement;
  forms::Picked m_picked;
  forms::Kind m_kind = forms::Kind::Faces;
  bool m_picking = true;
  bool m_oneEdge = false; // setPicked
  bool m_boxLook = false; // setBoxLook
  std::map<qint64, std::vector<std::size_t>> m_vertexFaces;              // the faces round each vertex
  std::map<std::pair<qint64, qint64>, std::vector<std::size_t>> m_edgeFaces; // the faces along each edge
  Hit m_hover;
  Hit m_pressed;
  QPointF m_pressAt;
  std::optional<Box> m_box;
  // The picks before the last click on the cage: a double-click works on
  // them, not on what its first click made of them.
  std::optional<forms::Picked> m_beforeClick;
  Hit m_clicked;                 // that click's element
  SecondPress* m_second = nullptr; // owned as a child
  // A double-click was taken: its moves and its release are too.
  bool m_doubleHeld = false;
  // A vertex dragged: where it was pressed (in the design) and where it is
  // now (in the Form's component), drawn there until the cage is read again.
  bool m_dragging = false;
  bool m_dragMoved = false;
  gp_Pnt m_dragFrom;
  forms::Point m_dragAt{};
  QString m_logged;
};

} // namespace mitcad
