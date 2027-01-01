// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>
#include <limits>
#include <optional>
#include <utility>
#include <vector>

#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QPolygonF>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QWidget>

#include "Command.hpp"
#include "EventFilterGuard.hpp"

namespace mitcad {

class OcctViewer;
class PickList;

// The handles of a running command drawn over the 3D view (U4): an arrow
// that drags a distance along its direction, a ring that turns an angle
// about its axis. Drawn with QPainter in view
// pixels; the mouse goes through to the view except on a handle, which a
// left drag moves. A press that starts on a handle stays with it: without
// a drag it does nothing, and it never reaches the view or the
// orientation cube as a click (mitcad#1105). A handle seen edge-on yields
// to the arrows (seenEdgeOn, mitcad#1707). The values come from the
// command's value inputs and go
// back to them as numbers rounded to a step that fits the zoom, or the
// size of the geometry a handle works on when that is finer (mitcad#1431,
// HandleStep.hpp).
class ManipulatorOverlay : public QWidget {
  Q_OBJECT

public:
  struct Handle {
    QString key;   // the value input it drags
    QString label; // for the log; a marker's is drawn beside it
    Manipulator manipulator;
    double value = 0.0; // mm or radians
    // The value as the box shows it ("12.5 mm", Manipulator::valueBox).
    QString text = QString();
    // A length: its value at a drag's start may count as the arrow's scale
    // (Manipulator::valueScale, mitcad#1431).
    bool length = false;
    // The last decimal the value box shows, in the value's unit: an
    // arrow's step from its scale is not finer (mitcad#1431). 0: no floor.
    double finest = 0.0;
    // A pick's marker (CommandDef::pickMarkers and hoverMarker,
    // mitcad#3467): drawn in this colour, its selection input's, as a
    // filled dot in a white ring over the dark halo, its label beside it
    // with a swatch of the colour; provisional (what a click would take):
    // a hollow, dashed ring of it. Invalid: a preview's marker. Logged as
    // "Pick marker <command> <label>[ provisional] world x,y,z at x,y
    // color #rrggbb on a light|dark view".
    QColor tint = QColor();
    bool provisional = false;
    // The field's label as the panel shows it now (InputDef::labelIn): an
    // arrow's tooltip (mitcad#3833); `label` when empty.
    QString field = QString();
    // An arrow or a ring without a value box of its own
    // (Manipulator::valueBox) whose value's panel field may take the
    // keyboard: while it is dragged, a box at its knob shows `text`, the
    // value as it changes, where the value editor would open
    // (editorPlace; mitcad#4638). Not while the value editor of its input
    // is open (setEditorKey): that one box follows the drag instead.
    bool dragBox = false;
    // A preview's marker: its name in the log (PreviewMarker::logged,
    // mitcad#6920); `label` when empty.
    QString logged = QString();
  };

  ManipulatorOverlay(OcctViewer& viewer, const QString& command);
  ~ManipulatorOverlay() override;

  void setHandles(std::vector<Handle> handles);
  // A line over the top of the view (Inspection::viewHint, mitcad#394);
  // none when empty. Logged as "View hint <command>: <text>". Drawn as a
  // pill below the cards floating over the view's top and below the view's
  // banner (viewHintRect, mitcad#2190), in the free room between the cards
  // over the view and the orientation cube's corner with its buttons, its
  // whole text on one line or wrapped, never elided (freeViewHintRect,
  // mitcad#5568); its place is logged when it changes as "View hint at x,y
  // WxH, N line(s)" (in the window).
  void setHint(const QString& text);
  // The hint's pill in the view's coordinates while it shows, empty when
  // there is none: the view's other notices (the rendered view's message,
  // mitcad#3054) keep below it; hintMoved follows a change.
  QRectF shownHint() const;
  // Lines of the command's own drawn over the view (mitcad#656: a belt's
  // pitch line), in design coordinates; none when empty.
  void setLines(std::vector<std::vector<gp_Pnt>> lines);
  // Lines of the command's own in colours of their own (CommandDef::
  // viewZones, mitcad#3997: a grid's cells under the pointer or a drag),
  // drawn under the handles; the same ones again repaint nothing.
  void setZones(std::vector<ViewZone> zones);
  // The inputs whose handles have value boxes, in the handles' order, and
  // where a box is (the view's coordinates; its handle's knob while it is
  // hidden at 0): Tab steps through them (mitcad#656).
  QStringList boxKeys() const;
  std::optional<QPoint> boxCentre(const QString& key) const;
  // Where a value editor for input `key` opens when the first key is typed
  // into its panel field (mitcad#4142): the knob of its first arrow or ring
  // drawn in the view (`overBox` false), or the centre of that handle's
  // value box when it shows one (`overBox` true, as a click on the box
  // gives). None while the handles are hidden, or when the input has no
  // arrow or ring drawn in the view.
  struct EditorAnchor {
    QPoint at;
    bool overBox = false;
  };
  std::optional<EditorAnchor> editorAnchor(const QString& key) const;
  bool isDragging() const { return m_drag >= 0; }
  // Whether a press at the position (the view's coordinates) goes to a
  // handle or a value box (a drag or a click of the overlay's own).
  bool takesPress(const QPointF& position) const {
    return !handlesHidden() && (handleAt(position) >= 0 || boxAt(position) >= 0);
  }
  // Where a value editor of `size` goes for a handle clicked at `knob`
  // (mitcad#3828): above the knob, so that the handle stays in sight and
  // can still be dragged, else below it; pushed out of the panels floating
  // over the view and off the value boxes shown, inside the view. A value
  // box clicked (`overBox`): centred on the box it replaces, likewise kept
  // out of the panels and inside the view.
  QRect editorPlace(const QPoint& knob, const QSize& size, bool overBox) const;
  // Where a value editor at `placed` (the view's coordinates) lies, in
  // words, for UI tests (mitcad#3917): "inside the 3D View, clear of the
  // panels over it, clear of the value boxes", each part turned ("outside
  // the 3D View", "over a panel", "over a value box") where it is not so;
  // the value boxes of input `key`, which the editor replaces, left out.
  QString editorPlaceNote(const QRect& placed, const QString& key) const;
  // The value input whose value editor is open over the view (empty:
  // none, mitcad#4638): a drag of its handle draws no box of its own
  // (Handle::dragBox), the editor follows the handle instead.
  void setEditorKey(const QString& key);
  // The value input whose arrow or ring a left press at the position
  // (the view's coordinates) would drag or click; empty on a value box, a
  // toggle or nothing (mitcad#4638: a press on the open editor's own
  // handle keeps the editor).
  QString pressedValueKey(const QPointF& position) const;
  // Hidden with the command's preview while Ctrl is held (mitcad#1421):
  // neither drawn nor taking the mouse, and the view picks where its value
  // boxes were; shown again as they were.
  void setHandlesShown(bool shown);
  // Held with the command's preview while Ctrl is held (mitcad#1421,
  // mitcad#4873): the handles, the value boxes, the command's lines and
  // the hint neither drawn nor taking the mouse, as setHandlesShown(false)
  // leaves them; the picks' markers (Handle::tint) stay drawn and logged,
  // for what a Ctrl + click there would do (Hole's "Next hole", or in the
  // error colour where it gives nothing). Released: all shown as they were.
  void setHandlesHeld(bool held);
  // The arrow of value input `key` as it is drawn, if it has one (a drag
  // proxy's direction, mitcad#636).
  std::optional<Manipulator> arrowOf(const QString& key) const {
    for (const Handle& handle : m_handles) {
      if (handle.key == key && handle.manipulator.kind == Manipulator::Kind::Arrow) {
        return handle.manipulator;
      }
    }
    return std::nullopt;
  }
  // The smallest and largest value of value input `key`'s handle
  // (Manipulator::minimum, maximum): the one dragged, else its first; a
  // value dragged reads within them (mitcad#3098). Unbounded without one.
  std::pair<double, double> boundsOf(const QString& key) const {
    const Handle* found = nullptr;
    if (m_drag >= 0 && static_cast<std::size_t>(m_drag) < m_handles.size() &&
        m_handles[static_cast<std::size_t>(m_drag)].key == key) {
      found = &m_handles[static_cast<std::size_t>(m_drag)];
    }
    for (std::size_t index = 0; !found && index < m_handles.size(); ++index) {
      if (m_handles[index].key == key) {
        found = &m_handles[index];
      }
    }
    if (!found) {
      return {-std::numeric_limits<double>::infinity(), std::numeric_limits<double>::infinity()};
    }
    return {found->manipulator.minimum, found->manipulator.maximum};
  }

signals:
  // A drag of the handle began: `element` is its Manipulator::element (one
  // of an input's several handles, mitcad#1747), -1 for most.
  void dragStarted(const QString& key, int element);
  // A plane handle's drag (mitcad#5529) gives its partner's value
  // (Manipulator::partner) first, then its own, each when it changed.
  void dragged(const QString& key, double value);
  void dragFinished(const QString& key);
  // The dragged handle moved on the screen (its knob follows the pointer,
  // also between the values given by `dragged`): a value editor kept open
  // through the drag follows it (mitcad#4638).
  void dragMoved(const QString& key);
  // The drag ended by the mouse button's release (after dragFinished; not
  // when a dialog took the input): the command panel's field of the value
  // takes the keyboard (mitcad#3828).
  void dragReleased(const QString& key);
  // An arrow or a ring pressed and released without a drag (mitcad#3828):
  // `at` is its knob in the view's coordinates, where a value editor
  // opens. The click never reaches the view (mitcad#1105).
  void handleClicked(const QString& key, const QPoint& at);
  // A toggle was clicked (P9: a pattern's instance).
  // `modifiers`: the keys held at the click.
  void toggled(const QString& key, int element, Qt::KeyboardModifiers modifiers);
  // A handle's value box was clicked (Manipulator::valueBox, mitcad#656):
  // `at` is the box's centre in the view's coordinates.
  void valueBoxClicked(const QString& key, const QPoint& at);
  // The hint's pill came, went or moved (shownHint, mitcad#3054).
  void hintMoved();
  // The pointer came over a value arrow, with no button held (mitcad#3833):
  // the scoped key of the value input a drag of it changes, its panel row
  // highlighted meanwhile. Empty: it left the arrow, or a press (a drag, a
  // navigation), the wheel, a dialog, the handles hidden or made again
  // without the arrow under it ended the hover. Emitted on a change only.
  void arrowPointed(const QString& key);

protected:
  void paintEvent(QPaintEvent* event) override;
  void hideEvent(QHideEvent* event) override;
  // Hidden, or held with the preview (setHandlesHeld): no handle, value
  // box, line or hint drawn or taking the mouse.
  bool handlesHidden() const { return isHidden() || m_held; }
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  friend class TestDriver;
  struct Drawn {
    QPointF origin; // the arrow's start or the ring's centre
    QPointF handle; // where it is grabbed
    QPointF tip;    // the arrow's head
    QPolygonF ring;
    QRectF box; // the value box (Manipulator::valueBox); empty without one
    QRectF name; // its zone's name (Manipulator::byName)
    QPolygonF arc; // a ring's angle as an arc from its zero (with a value box)
    QPointF zero;  // the end of a ring's zero line
    bool valid = false;
  };

  // The zones' names as they are drawn (ViewZone::label): each beside its
  // zone's corner furthest right on the screen, down clear of the one above
  // and out of the panels over the view. One whose input has a handle
  // (Manipulator::byName) is that handle.
  struct ZoneName {
    QString key;
    QString text;
    QColor color;
    gp_Pnt point;   // the zone's corner
    QPointF corner; // and on the screen
    QRectF box;
    bool held = false; // a handle that drags (nameDrags)
  };
  std::vector<ZoneName> zoneNames() const;
  void drawZoneNames(QPainter& painter) const;
  // Where an arrow starts, its value `base`: its origin; one held by its
  // zone's name, on the line through the zone's corner, the same one through
  // a whole drag.
  gp_Pnt startOf(const Handle& handle) const;
  // Whether the pointer is over a zone's name that drags, or drags it.
  void showNameCursor();
  // Where each value box goes (m_boxes, by handle): off the others and
  // out of the panels floating over the view (mitcad#656).
  void layoutBoxes();
  // The value boxes' places to the view, which offers no picks there, and
  // where the handles take the mouse (mitcad#1105).
  void publishBoxes();
  bool viewerEvent(QEvent* event);
  Drawn draw(const Handle& handle) const;
  int handleAt(const QPointF& position) const;
  // How far into the view a handle's origin lies (greater: further away).
  double depthOf(const Handle& handle) const;
  // The pick targets (Manipulator::target) within a click's reach of the
  // position, nearest to the viewer first.
  std::vector<int> targetsAt(const QPointF& position) const;
  // A pick target's dot's radius: smaller while the targets' dots would
  // cover one another.
  double targetRadius() const;
  // A press held still where several pick targets are (mitcad#7752): their
  // names in the shared pick list; the row under the pointer lights its
  // dot, a row clicked is a click on its dot.
  void openTargetList();
  void closeTargetList(const QString& why);
  // The handle whose value box is at the position; -1 when none.
  int boxAt(const QPointF& position) const;
  struct DragValue {
    double snapped;
    double continuous;
  };
  // Only snapped goes to the command. Continuous is local presentation;
  // it must never require a model query while the document worker is busy.
  DragValue valueAt(const Handle& handle, const QPointF& position);
  // A ring: the angle of the position about its centre; NaN when edge-on.
  double ringAngle(const Handle& handle, const QPointF& position) const;
  // A plane handle (Manipulator::Kind::Plane, mitcad#5529): its own value
  // and its partner's where the pointer at the position puts the point
  // it was grabbed by, each rounded as an arrow's; as they are when its
  // plane is seen edge-on.
  std::pair<double, double> planeValues(const Handle& handle, const QPointF& position) const;
  // An arrow: the step its value rounds to, in the value's unit, from the
  // zoom at its origin, its scale or the value the drag started from, and
  // the zoom's step alone (HandleStep.hpp, mitcad#1431).
  struct ArrowStep {
    double step;
    double zoom;
  };
  ArrowStep arrowStep(const Handle& handle) const;
  double pixelSize(const gp_Pnt& at) const; // mm per pixel near a point
  // A ring's radius in the design (mm): round its geometry
  // (Manipulator::radius) or the usual size on the screen.
  double ringRadius(const Manipulator& m) const;
  // Whether handle `index` or its value box is under the mouse or dragged.
  bool isActive(int index) const;
  // Whether the view sees a handle too obliquely to drag it well
  // (mitcad#1707): a ring whose plane is within about 15 degrees of the
  // view direction (drawn as a line or a thin ellipse), which takes no
  // press within an arrow's reach; a large arrow (Free Move's) within
  // about 15 degrees of the view direction, which takes no press at all.
  // Both are drawn fainter while not hovered or dragged.
  bool seenEdgeOn(const Manipulator& m) const;
  // Whether the name of `m`'s zone (Manipulator::byName) drags it: not seen
  // within about 10 degrees of its direction, where a few pixels would move
  // it far. A click still types the value.
  bool nameDrags(const Manipulator& m) const;
  void logPlaces();
  void logDragFeedback() const;
  // The live value's box of the handle dragged (Handle::dragBox,
  // mitcad#4638) in the view's coordinates: where editorPlace puts a value
  // editor of its text's size at the knob as it is drawn now; empty while
  // none shows (no drag, a handle with a value box of its own, its value
  // editor open, no text).
  QRectF dragBoxRect() const;
  // Logged for UI tests when its text changes, "Drag value box <command>
  // <key>: <text> at x,y" (its centre in the window).
  void logDragBox();
  // The hint's pill in the view's coordinates (freeViewHintRect; empty
  // without a hint), its whole text wrapped to its width.
  QRectF hintRect() const;
  // On how many lines the hint's text is in a pill of hintRect's.
  int hintLines(const QRectF& box) const;
  // The hint's place logged when it changed ("View hint at x,y WxH" in the
  // window), and the overlay drawn again.
  void placeHint();
  // The value arrow under the pointer (mitcad#3833): handle `index` of
  // handleAt where it is an arrow with a value input and no value box is
  // under the pointer, else -1.
  int arrowAt(int index, int box) const;
  // The arrow pointed at now (arrowAt; -1: none): arrowPointed on a
  // change; a tooltip of the arrow shown goes or says the new one's field.
  void pointArrow(int index);
  // The arrow's tooltip at `global`: its field's label, one line
  // (logged "Handle tooltip <command> <key>: <label>").
  void showArrowTip(int index, const QPoint& global);

  OcctViewer& m_viewer;
  EventFilterGuard m_viewerFilter{this}; // its input; the view may go first (mitcad#226)
  // The view's banner (ModeBanner, a child of the view named "modeBanner"),
  // watched for showing, hiding and moving: the hint keeps below it.
  EventFilterGuard m_bannerFilter{this};
  QPointer<QWidget> m_banner;
  QString m_command;
  std::vector<Handle> m_handles;
  int m_hover = -1;
  int m_drag = -1;
  int m_pending = -1; // pressed, not moved yet: a drag or a click
  QString m_boxKey; // a value box pressed: a click on it edits the value
  int m_boxHover = -1; // the value box under the mouse
  std::vector<QRectF> m_boxes; // layoutBoxes(), by handle; empty: none shown
  std::vector<bool> m_boxesOverMarks; // those with no room beside a dot, for the log
  std::vector<std::vector<gp_Pnt>> m_lines; // setLines()
  std::vector<ViewZone> m_zones;            // setZones()
  QPointF m_pressAt;
  double m_dragStart = 0.0; // the value when the drag began
  double m_dragSent = 0.0;  // the value the drag gave the command last (an arrow, a ring)
  double m_dragStep = 0.0;  // an arrow: the step it rounds to, fixed when the drag began
  QPointF m_grab;           // an arrow: the cursor from the handle then
  std::optional<gp_Pnt> m_nameStart; // a zone's name dragged: its start (startOf)
  bool m_nameCursor = false;         // showNameCursor
  bool m_dragFine = false;  // the fine modifier is held (Manipulator::ringFine)
  bool m_firstMove = false; // the drag's first move is still to come (logged, mitcad#2508)
  double m_angleLast = 0.0; // a ring: the cursor's last angle
  double m_turned = 0.0;    // and how far it turned since the drag began
  std::optional<double> m_visualValue;
  unsigned m_dragMoves = 0;
  unsigned m_semanticChanges = 0; // the values the drag changed to, one sent again not counted
  unsigned m_visualUpdates = 0;
  unsigned m_dragPaints = 0;
  QString m_logged;
  QString m_hint;
  QString m_hintLogged; // "View hint at x,y WxH", last logged
  QRectF m_hintPlaced;  // the pill's place hintMoved was last emitted for
  // The arrow pointed at (mitcad#3833): its key as arrowPointed last gave
  // it, whether its tooltip shows, and where the pointer was last seen in
  // the view with no button held (the handles made again look there).
  QString m_pointed;
  QString m_tipShown; // the key whose tooltip shows; empty: none of ours
  QString m_tipText;  // and its text
  QPointF m_pointer;
  bool m_pointerIn = false;
  QString m_editorKey;     // setEditorKey (mitcad#4638)
  QString m_dragBoxLogged; // logDragBox's last text; empty: none logged this drag
  // Held with the preview while Ctrl is held (setHandlesHeld, mitcad#4873):
  // only the picks' markers drawn and logged.
  bool m_held = false;
  // The pick targets' list (openTargetList): the press that may open it,
  // the list, its rows' targets, the one under the pointer (-1: none) and
  // whether the press that opened it is still held.
  QTimer m_targetHold;
  QPointer<PickList> m_targetList;
  std::vector<std::pair<QString, int>> m_targetRows; // input key, element
  int m_targetRow = -1;
  bool m_targetPress = false;
};

} // namespace mitcad
