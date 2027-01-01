// SPDX-License-Identifier: MIT
#pragma once

// A drawing's sheet (mitcad#707): paints what the model's `drawing` query
// gives (core/model-api/src/reference/drawing-views.md, "Drawings in the design": groups
// of lines, arcs, polylines, fills, shading and texts in millimetres of
// paper drawn with the widths of its `pens`, the views' boxes, the
// annotations' boxes) on a sheet of paper,
// zoomed and panned with the wheel and the middle button (and a 3D mouse,
// mitcad#3132: setSpaceMouseRates), and turns the
// user's clicks into what the active tool waits for (DrawingTools.hpp).
// Nothing of the model is computed here: points go to the model in sheet
// millimetres, and the model says what a click on a view picks.
//
// Logs for UI tests: "Drawing sheet view x0,y0 x1,y1 x2,y2" (where the
// sheet points (0, 0), (100, 0) and (0, 100) are in the window) whenever
// that changes, "Drawing view <id> at x,y" (the middle of its box in the
// window), "Drawing view <id> label at x,y" (its label's middle, which a
// drag moves: "Drawing view <id> label dragged by dx,dy", mitcad#1909;
// "Drawing view <id> label offset x,y" or "none" as the model keeps it),
// "Drawing annotation <id> at x,y" (the middle of its box),
// "Drawing view <id> selected", "Drawing annotation <id> selected",
// "Drawing sheet drawn: <n> views, <n> items, <n> center marks" when a
// sheet comes, "Drawing annotations drawn: 1 = 20 ±0.1 | 2 broken" when
// its annotations change, "Drawing placing view" when a line, a circle or
// picks wait for the click that places what they make, "Drawing preview:
// <what>" when what is placed shows under the pointer meanwhile (a view's
// box, a dimension's lines, a leader), "Drawing selection: view 3, annotation
// 1" when Ctrl+click adds to the selection or takes from it, "Drawing point
// <n> at x,y" for each click of a line or an arc drawn outside the model
// (mitcad#729) and of a section's line or a break's sides (mitcad#1362:
// "(snapped)" to a point, "(at 90 degrees)" turned, after "Drawing snap:
// section line at 90 degrees"), "Drawing corner marker at x,y, radius <r> px, filled" (sheet
// mm) when a point under the pointer is marked, "Drawing corner dots: <n>,
// radius <r> px" or "Drawing corner dots: none" when they change
// (mitcad#1338). A view the
// model could not draw keeps a red box at its place, as does an annotation
// whose picks are gone, to be selected and deleted.
//
// Several items are selected with Ctrl+click or Shift+click (mitcad#725,
// mitcad#3893: Shift's click toggles on the release, so a Shift drag still
// moves an item freely): Delete deletes
// them and a drag moves them together; the right button asks for the
// sheet's menu of what is under the pointer, a double-click on a note for
// its text. A drag on the blank sheet selects with a box (mitcad#3651):
// from left to right what lies inside it, from right to left also what it
// crosses, as the 3D view's window; with Ctrl or Shift it adds to the
// selection.
// Logs "Drawing box selection: window|crossing, <n> items". Ctrl+C and
// Ctrl+V (the platform's Copy and Paste keys) ask the workspace to copy
// the selected items and paste them.
//
// A view out of date (mitcad#3649, StaleView.hpp: a whole design's or
// component's view that does not show placements added since, or whose
// recorded bodies are gone) has a warning marker beside its box: a button
// with the warning's triangle and how many bodies, placed clear of the
// views, their labels and the annotations, in pixels at any zoom. A click
// on it says `staleMarkerClicked`. Logged as "Drawing view <id> out-of-date
// marker at x,y: <n> not shown, <n> gone (clear)" ("(overlaps)" when no
// place beside the box was free).
//
// A title block's images (mitcad#1625, the groups' `image` items) are
// painted from their files (PNG, JPEG, SVG) under the lines. While the
// title block editor is on (setTitleBlockEditor) the left button's clicks
// and drags and Delete are its own, the model's title block is hidden and
// the editor's block painted instead: its grid, lines, fields (dashed
// cells with their labels and texts as typed), images, the selected item
// and a tool's line or box to the pointer. Logs "Title block <what>"
// ("Title block line added: 0,30 50,30", "Title block field 3 selected").

#include <cstdint>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QElapsedTimer>
#include <QFont>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineEdit>
#include <QLineF>
#include <QList>
#include <QMargins>
#include <QPen>
#include <QPixmap>
#include <QPoint>
#include <QPointer>
#include <QPointF>
#include <QPolygonF>
#include <QRect>
#include <QRectF>
#include <QSize>
#include <QString>
#include <QVector>
#include <QWidget>

#include "../view/SpaceMouseSheet.hpp"
#include "../view/SpaceMouseTiming.hpp"
#include "../view/SpaceMouseWheelGuard.hpp"
#include "DrawingTools.hpp"
#include "ViewPlacingPreview.hpp"

class QPaintDevice;
class QTimer;
class QToolButton;
class QTransform;

namespace mitcad::drawings {

class TitleBlockEditor;

// How the sheet paints a drawing text (mitcad#4412): in the font it writes
// Helvetica with (the platform's own, or its substitute), unhinted and
// unkerned at a whole pixel size, stretched by the painter so that the text
// is `pixels` per em and exactly `width` pixels wide, the model's width of
// it (the text item's `width`: Helvetica's advances, as the PDF writes it),
// whatever the platform's font measures. With no width (0 or less) it is
// as wide as the font writes it at that size. `device` is what it is
// painted on (its metrics), the screen's when null. `bold` and `italic`: a
// table's styled header (mitcad#5247) or a styled text (mitcad#5430), the
// text item's `bold` and `italic`.
struct SheetTextFace {
  QFont font;
  double stretchX = 1.0; // the painter's scales for the font
  double stretchY = 1.0;
  double advance = 0.0; // how wide it is painted, px
};
SheetTextFace sheetTextFace(const QString& text, double pixels, double width, const QPaintDevice* device = nullptr,
                            bool bold = false, bool italic = false);

// A shaded view's areas read for painting (mitcad#4558): each area's
// corners (sheet mm, `points` up to its `ends` entry) and its gradient,
// `first` at `from` and `second` at `to`, as the `drawing` query's `shade`
// items give them.
struct ShadeAreas {
  std::vector<QPointF> points;
  std::vector<int> ends;
  std::vector<QPointF> from;
  std::vector<QPointF> to;
  std::vector<QColor> first;
  std::vector<QColor> second;
  int size() const { return static_cast<int>(ends.size()); }
};

// Where a shaded view's layer is painted (mitcad#4558): the sheet's zoom and
// origin, the sheet picture's top left corner in the widget (pixels), its
// size in device pixels and its device pixel ratio.
struct ShadeFrame {
  double zoom = 0.0;
  QPointF origin;
  QPointF at;
  QSize pixels;
  qreal ratio = 1.0;
  bool operator==(const ShadeFrame& other) const {
    return zoom == other.zoom && origin == other.origin && at == other.at && pixels == other.pixels &&
           ratio == other.ratio;
  }
  bool operator!=(const ShadeFrame& other) const { return !(*this == other); }
};

// The first `count` items of a group's `items` read as shaded areas; items
// that are not `shade` items are passed over. Plain data: runs on a worker.
ShadeAreas readShadeAreas(const QJsonArray& items, int count);
// The areas painted into a transparent picture of `frame` (its size and
// ratio), as the sheet picture paints them there. Runs on a worker.
QImage paintShadeLayer(const ShadeAreas& areas, const ShadeFrame& frame);

// A view of the sheet, as the query gives it.
struct SheetView {
  int id = 0;
  QString type; // base, projected, section, detail
  int parent = 0;
  QRectF box; // on the sheet, mm; empty when it shows nothing
  QString label;
  // Its label's box on the sheet (mm), which a drag moves (mitcad#1909);
  // empty when it writes none.
  QRectF labelBox;
  // A section's two letters on its parent's cutting line (mitcad#3466),
  // the line's start's first: their boxes on the sheet (mm), which a drag
  // moves each on its own; empty when it draws none.
  QRectF letterBoxes[2];
  // A section's line on its parent as a drag edits it (mitcad#3954): its
  // kind (straight, offset or angled), its cut's corners, and each arrow's
  // end of the line with its way along its end leg away from the view, on
  // the sheet (mm), the line's start's first; no corners when it draws
  // none.
  QString cutKind;
  QVector<QPointF> cutCorners;
  QPointF arrowEnds[2];
  QPointF arrowOutward[2];
  // How many arrows it has there: a section line's two, an auxiliary
  // view's one viewing arrow (mitcad#5184: kind "view_arrow", no corners,
  // dragged along its line of sight as a section arrow is).
  int arrowCount = 0;
  // Where a section's depth ends on its parent (mitcad#6983), a line behind
  // each of its cutting legs, which a drag moves once it is selected: the
  // leg's index, the line on the sheet (mm) and the way the depth grows (a
  // unit vector); none without a depth.
  struct DepthLine {
    int leg = 0;
    QLineF line;
    QPointF behind;
  };
  QVector<DepthLine> depthLines;
  QString error;
  // A view of another sheet whose line, circle or arrow this one draws
  // (mitcad#6961, the query's `callouts`): it has these here alone, no box
  // and no label. Its letters are dragged, its line and its circle edited,
  // as those of a view beside its parent.
  bool callout = false;
  QJsonObject json; // all the query says of it
};

// An annotation of the sheet (a view's, or a text note), as the query
// gives it.
struct SheetAnnotation {
  int id = 0;
  int view = 0; // 0: a text note on the sheet
  QString type; // linear, angle, …, note, text
  QString label;
  bool broken = false;
  QString error;
  QRectF box;       // on the sheet, mm
  QJsonObject json; // all the query says of it
  // What it draws (its group `A<id>`), on the sheet: its lines and arcs as
  // segments, its texts and fills as areas. A click picks it on them, not
  // anywhere in its box (mitcad#717: a box could cover a view).
  QVector<QLineF> lines;
  QVector<QPolygonF> areas;
  // Where a click that selects takes it as well (mitcad#7454), after what
  // any annotation draws there: a text's or a note's block of text, a
  // table's cells (each block of a split one). Empty for the others.
  QVector<QPolygonF> blocks;
  // A point on it that picks it (its first text's middle, else its first
  // line's): where it is logged.
  QPointF handle;
  // A datum label's triangle or a feature control frame's arrow (its
  // first fill; mitcad#1295), a note's or a balloon's arrowhead
  // (mitcad#3186), a weld symbol's arrow or a surface finish symbol's
  // leader arrow, else a small square about its root (mitcad#4170): a drag
  // that starts on it slides the tip along its edge. Empty for the others.
  QPolygonF tip;
  // A hole callout's arrow (its first fill, its point first; mitcad#2212),
  // logged on the sheet. Empty for the others.
  QPolygonF arrow;
  // A drawn arc's or circle's centre and radius on the sheet (its first
  // arc; mitcad#4685: logged, as it follows the design), its turn in
  // radians; a radius of 0 for the others.
  QPointF arcCenter;
  double arcRadius = 0.0;
  double arcTurn = 0.0;
};

class DrawingSheetView : public QWidget {
  Q_OBJECT

public:
  explicit DrawingSheetView(QWidget* parent = nullptr);

  // A sheet of the `drawing` query (its size, views, annotations and
  // groups); the view is fitted the first time and when the sheet's size
  // changes, and keeps its zoom and pan otherwise (mitcad#751: the next
  // model command does not undo a zoom).
  void setSheet(const QJsonObject& sheet);
  // What the clicks are for; None: the selection. With `place`, one more
  // click after a line or a circle says where the new view goes.
  void setPick(SheetPick pick, bool place = false);
  // How many clicks a Line pick takes before what it makes is placed
  // (mitcad#3954): 2, a section's straight line or a break's sides; 0, an
  // offset or an angled section's corners (mitcad#6983) until the last one
  // is clicked again. setPick sets it back to 2. `squared`: an offset
  // section's, whose legs run along its first leg or square to it.
  void setLineCorners(int corners, bool squared = false);
  // Whether a corner or a leg of a selected section's line is dragged
  // (mitcad#3954), or its depth line (mitcad#6983): it snaps as Section
  // View's clicks do.
  bool draggingCutLine() const;
  SheetPick pick() const { return m_pick; }
  // A line over the top of the sheet (the active tool's hint); none when
  // empty. Logged as "Drawing hint: <text>".
  void setHint(const QString& text);
  // The view picked first (a projected view's parent): the next clicks
  // beside it place views projected from it.
  void setParentView(int id);
  int parentView() const { return m_parentView; }

  // The view or the annotation selected alone, or the first one of several.
  int selectedView() const { return m_selected; }
  // Selects one view alone (0: nothing).
  void selectView(int id);
  const QVector<SheetView>& views() const { return m_views; }
  const SheetView* view(int id) const;
  // The view under a sheet point, the smallest first; 0 for none.
  int viewAt(const QPointF& sheet) const;
  // The view an annotation tool's click or hover there asks about: the
  // one under it, else, beside every view, the view of an Edge Extension's
  // line or a Line drawn in a view under it (mitcad#4500: they run past
  // their view's box, and an angle may pick them); 0 for none.
  int pickViewAt(const QPointF& sheet) const;
  // A view's out-of-date marker (mitcad#3649), none when it has none.
  QToolButton* staleMarker(int id) const;

  // The annotations: one is selected alone (then no view), or several
  // items with Ctrl+click.
  int selectedAnnotation() const { return m_selectedAnnotation; }
  void selectAnnotation(int id);
  // The column of a table its panel has selected (mitcad#4704): while the
  // table is selected alone, a drag of that column's right border (the
  // table's last border for its last column) sets the column's width. An
  // empty column: none.
  void setTableColumn(int annotation, const QString& column);
  // The row of a custom table its panel has selected (mitcad#5430): while
  // the table is selected alone, a drag of that row's lower border sets the
  // row's height. -1: none.
  void setTableRow(int annotation, int row);
  // Everything selected (mitcad#725): the views, the annotations, and how
  // many in all; nothing selected clears it.
  QList<int> selectedViews() const;
  QList<int> selectedAnnotations() const;
  int selectionSize() const;
  void clearSelection();
  // These views and annotations selected (mitcad#3651: a box selection,
  // the items just pasted), besides what is selected when `add`; ids the
  // sheet does not show are left out. Logs "Drawing selection: …".
  void selectItems(const QList<int>& views, const QList<int>& annotations, bool add);
  const QVector<SheetAnnotation>& annotations() const { return m_annotations; }
  const SheetAnnotation* annotation(int id) const;
  // The colors an annotation takes (mitcad#3188), as the drawing query
  // lists them (`annotation_colors`: each one's `color` name, its
  // `rgb` as #rrggbb and its DXF `index`).
  const QJsonArray& annotationColors() const { return m_annotationColors; }
  // The annotation whose lines or texts are under a sheet point (near
  // them on the screen), the nearest; one without any (a broken one) by
  // its box. While no tool picks, else the smallest text block or table
  // whose cells the point is in (mitcad#7454). 0 for none.
  int annotationAt(const QPointF& sheet) const;
  // The model's annotation a view brings in (Model Annotations) whose lines
  // or texts are under a sheet point, the nearest; none: nullptr. It is not
  // the drawing's own: its entry is the query's `model_items` one, its id
  // less than 0.
  const SheetAnnotation* modelItemAt(const QPointF& sheet) const;

  // What the model found for an annotation tool's clicks so far, drawn
  // over the sheet (the `drawing_pick` query's `items`); empty: none.
  // An item with `pending` true is geometry Re-attach has not confirmed yet
  // (mitcad#7753): in the hover's color under the hover's marks and the
  // picks made, which stay in the handles' orange over it. One with `asked`
  // true too is the pick a click replaces or Enter keeps: kAskedMarkMargin
  // wider on each side.
  void setPickMarks(const QJsonArray& items);
  const QJsonArray& pickMarks() const { return m_pickMarks; }
  // What a Ctrl+click on a view without a tool asks first (mitcad#5933):
  // whether it took an edge of the view there (into the edges Edit Line…
  // changes at once, or out of them); when it did not, the click adds the
  // view to the selection or takes it out, as before.
  void setEdgeToggle(std::function<bool(int view, QPointF at)> toggle) { m_edgeToggle = std::move(toggle); }
  // What an annotation tool's click would pick where the pointer is
  // (mitcad#725), drawn lighter; empty: nothing. A point (a corner, a
  // centre) is a filled marker of kCornerMarkerRadius (mitcad#1338); an
  // `outline` item (a list of sheet points) a line of the body the pick
  // is on, drawn narrower under the pick's mark (mitcad#1691).
  void setHoverMarks(const QJsonArray& items);
  // That marker's radius, logical pixels (which follow the display's
  // scale): larger than the largest corner dot, so that it shows over them.
  static constexpr double kCornerMarkerRadius = 6.0;
  // The width of a line's, a circle's or an arc's mark, hovered or picked,
  // logical pixels (mitcad#1618): as wide as the line it marks is drawn at
  // the zoom (the item's `pen`, at least a pixel) and kMarkMargin more on
  // each side, never narrower than kHoverMarkWidth (the hover) or
  // kPickMarkWidth (a pick); those alone for an item without a pen.
  double markWidth(const QJsonObject& item, bool picked) const;
  static constexpr double kHoverMarkWidth = 2.0;
  static constexpr double kPickMarkWidth = 2.5;
  static constexpr double kMarkMargin = 2.0;
  // How much wider on each side the mark of the pick Re-attach asks for is
  // than the hover's (mitcad#7753), logical pixels: a line's and a point's.
  static constexpr double kAskedMarkMargin = 2.5;
  // The width of the hovered pick's body's lines (an `outline` item of the
  // hover's marks, mitcad#1691), logical pixels.
  static constexpr double kOutlineMarkWidth = 1.5;
  // The pen a line of `pens` (the `drawing` query's table) named `name` is
  // painted with at `zoom` logical pixels per sheet millimetre, in sheet
  // millimetres: ordinarily at least a pixel (mitcad#2477), with the
  // outline-to-center-mark ratio kept for a center mark (mitcad#4258). A
  // widened dashed pen keeps its pattern on the sheet: each painted dash,
  // its round caps included, covers what it covers on paper at the pen's
  // own width (the PDF's and the printed SVG's), centred where it is
  // there, and the pattern's period stays; a dash shorter than the
  // widening is a dot at its middle. `dashScale` makes the pen's dashes
  // and gaps that many times as long (a title block line's Pattern Scale,
  // the `drawing` query's `dash_scale`, mitcad#6007).
  static QPen sheetPen(const QJsonObject& pens, const QString& name, double zoom, bool centerMark = false,
                       double dashScale = 1.0);
  // Logical pixels per sheet millimetre.
  double zoom() const { return m_zoom; }
  // The corners the views show (sheet mm), each drawn as a filled dot of
  // `radius` logical pixels while Always show corners is on (mitcad#1338);
  // empty: none. On the screen only.
  void setCornerDots(const QVector<QPointF>& points, double radius);
  int cornerDotCount() const { return static_cast<int>(m_cornerDots.size()); }
  // An annotation tool's picks are there (or it takes none): the next
  // click places what it makes.
  void startPlacing();
  // Whether a placing click is awaited.
  bool isPlacing() const { return m_placing; }
  // What follows the pointer while an annotation is placed (mitcad#725):
  // "dimension" (lines from the two points, sheet mm, to a dimension line
  // through the pointer), "leader" (a line from the point to the pointer
  // and a box there), empty for none; a word after it says more for the
  // log ("dimension aligned", "leader diameter"). A dimension's
  // `direction` (a unit vector on the sheet, mitcad#1272) is what it
  // measures along, as the model says; null: horizontal or vertical,
  // whichever its points lie further apart along. "ordinate" (mitcad#3566):
  // an ordinate's origin and point, `direction` the axis it measures along;
  // its line from the point across that axis to the pointer's level.
  // "angle a-" (mitcad#4500): an angle's corner and a unit step from it
  // along each ray of the sector the click would measure (the model's,
  // its reversed rays named "a" and "b"); its arc through the pointer.
  void setPlacingPreview(const QString& kind, const QVector<QPointF>& points,
                         const QPointF& direction = QPointF());
  // What the placed annotation writes, as the model's `drawing_snap` says
  // (mitcad#1691: a dimension's value, in its own words and precision),
  // written on the preview; empty: nothing. Logged "Drawing preview value:
  // 1449.2". `at`: where a linear dimension's text goes along its line
  // while the place snaps to the grid (mitcad#4276, sheet mm); none: over
  // the middle of its line.
  void setPlacingLabel(const QString& label, std::optional<QPointF> at = std::nullopt);
  QString placingLabel() const { return m_previewLabel; }
  // What is under the pointer in words ("Corner of Tube 2", mitcad#1691),
  // in a pill at the foot of the sheet (the tool's hint is at its top);
  // empty: none. Logged "Drawing hover words: …" when it changes.
  void setHoverWords(const QString& words);
  // While a placing click is awaited a click may still pick (the
  // Dimension tool's Auto with one pick, mitcad#1272): the pointer asks
  // what a click there would pick (`hoverRequested`) meanwhile.
  void setPicksWhilePlacing(bool on);
  // The tool's place click snaps to what is drawn on the sheet
  // (mitcad#5682: Text, Custom Table, a table once its view is picked):
  // the pointer asks what it would snap to (`hoverRequested`) while such a
  // click is awaited. Kept until the tool changes.
  void setPlaceSnaps(bool on);
  // Where the clicks of a line or an arc drawn outside the model go
  // (mitcad#1272), and since mitcad#1362 a section's line's and a break's
  // sides': the view under the click (0: none; a section's or a break's
  // second click: the view of its first) and the click give the point it
  // snaps to (sheet mm), none for the click itself. A section's second
  // click that snaps to no point turns onto 0°, 45°, 90° or a multiple
  // from its first (snapLineAngle). Shift, or Alt where the desktop
  // leaves it to the application (dragsFreely): as clicked.
  void setPointSnap(std::function<std::optional<QPointF>(int view, const QPointF& at)> snap);
  // Auxiliary View's first click (SheetPick::EdgeThenPlace, mitcad#5184):
  // the straight edge of the view under it on the sheet (mm), none where
  // there is none (the click then waits for another).
  void setEdgeLine(std::function<std::optional<QLineF>(int view, const QPointF& at)> edge);
  // Line's second click, drawn In the View Clicked (mitcad#5003): near no
  // point it snaps to and off the grid (Snap to Grid off), it turns onto
  // 0°, 45°, 90° or a multiple from its first (on a view), or along the
  // last straight edge the pointer passed over (setEdgeDirection) or
  // square to it, within 4° (snapLineAngleAlong), the angle shown beside
  // the pointer. Shift, or Alt
  // (dragsFreely): as clicked. Off (On the Sheet, the other tools): as
  // before.
  void setSegmentAngles(bool on);
  // The direction (degrees on the sheet) of a straight edge under the
  // pointer while Line's second end is placed (mitcad#5003): kept until
  // the line is drawn or its picks are dropped; none forgets it.
  // Section View's next corner turns along it or square to it the same way
  // (mitcad#6983), and a dragged end of a section's line.
  void setEdgeDirection(std::optional<double> degrees);
  // Asks for the direction of the straight edge of a view at a sheet point
  // (mitcad#6983), which comes by setEdgeDirection when there is one: under
  // Section View's first click, and as an end of a section's line is
  // dragged.
  void setEdgeDirectionAt(std::function<void(int view, const QPointF& at)> ask);
  // Whether Section View's line has a corner clicked and its next awaited
  // (mitcad#6983).
  bool placesSectionCorner() const {
    return m_pick == SheetPick::Line && m_place && !m_placing && !m_picks.points.isEmpty();
  }
  // Whether Line's first end is clicked and its second awaited.
  bool placesSegmentEnd() const { return m_pick == SheetPick::Segment && m_picks.points.size() == 1; }
  // Whether an end handle of a selected line or arc drawn outside the
  // model is dragged (mitcad#5003): it snaps as Line's clicks do.
  bool draggingSketchEnd() const;
  // The drawn items whose end or corner is dragged (mitcad#5553): the line
  // or arc, or a rectangle's four sides; empty while none is. Their own
  // points are no snap of the drag.
  QList<int> draggedSketchItems() const;
  // A drawn line's or arc's points where it is drawn now (sheet mm;
  // mitcad#5003): a line's two ends, an arc's centre, start and end; empty
  // for a circle and for anything else.
  static QVector<QPointF> sketchPoints(const SheetAnnotation& a);
  // A drawn item's grips (sheet mm): a line's or an arc's sketchPoints, a
  // circle's centre and its four quadrants, right, top, left and bottom
  // (mitcad#5357); empty for anything else.
  static QVector<QPointF> sketchGrips(const SheetAnnotation& a);
  // The sides of the drawn rectangle the line `id` is a side of
  // (mitcad#5357), in their order, while all four are there and each
  // starts where the one before ends; empty for anything else (four lines
  // drawn one by one, a rectangle that lost a side).
  QList<int> rectangleSides(int id) const;
  // The annotations the hover marks (mitcad#5496): the one under the
  // pointer, or the four sides of the drawn rectangle it is a side of, as
  // a click selects them; empty over none.
  QList<int> hoveredAnnotations() const;
  // The sides of the one drawn rectangle the selection is, else empty.
  QList<int> selectedRectangle() const;
  // A drawn rectangle's four corners after its corner `corner` is dragged
  // to `to` (mitcad#5357): the opposite corner kept, its sides along the
  // sheet's axes, the first and the third corner the ones the model takes.
  static QVector<QPointF> rectangleCornerMoved(const QVector<QPointF>& corners, int corner, QPointF to);
  // Where a dimension placed goes when it snaps to the spacing of the one
  // before (mitcad#1173): its preview there (sheet mm) instead of at the
  // pointer, with a short hint beside it ("12 mm × 2"); `snapped` false:
  // at the pointer.
  void setPlacingSnap(bool snapped, const QPointF& at, const QString& hint);
  // A dimension dragged alone snaps likewise: its outline moves by
  // `delta` (sheet mm) instead of the pointer's drag; so does a note's
  // text, a datum's square or a frame, its leader to 45 degrees
  // (mitcad#1294). A hole callout's preview is the model's drawing of it
  // at that place, with the arrow on the hole (mitcad#2253).
  void setDragSnap(bool snapped, const QPointF& delta, const QString& hint, const QJsonObject& preview);
  // Keep the final callout preview until setSheet replaces it with the
  // settled drawing. Clear it explicitly when the edit fails.
  void setDraggedCallout(const QJsonObject& preview);
  // Show Dimension Drag Box, the drawing's setting (mitcad#3466): off, a
  // dimension dragged alone shows only itself where it goes (the model's
  // preview), without its whole box.
  void setDragBox(bool shown) { m_dragBox = shown; }
  // A new view's preview while a view tool places it (mitcad#5931,
  // ViewPlacingPreview.hpp): the model's answer for the picks of a click at
  // the pointer, painted as its lines and its box at the place a click at
  // the pointer gives it (on the grid unless Shift or Alt is held) instead
  // of the quick box placingViewPicks' gestures draw; none: that box again
  // (Preview drawing views while placing off, or the answer still to come).
  // Picks reset (a click placed the view, Esc, another tool) drop it.
  void setViewPlacingPreview(const std::optional<ViewPlacingPreview>& preview);
  bool hasViewPlacingPreview() const { return m_viewPreview.has_value(); }
  // The picks a click at the pointer would give a view tool now: Base
  // View's and Flat Pattern View's point, a projected view's parent and
  // point (dragged out of a view, or clicked beside the parent), a
  // section's line, a detail's circle or an auxiliary view's edge with the
  // place; nullopt when such a click would place no view (the pointer off
  // the sheet, a line or a circle still drawn).
  std::optional<ToolPicks> placingViewPicks() const;
  // The middle of a view's box on the sheet (mm); nullopt for none.
  std::optional<QPointF> viewMiddle(int id) const;
  // An auxiliary view's edge picked on its parent (sheet mm); empty
  // before it is picked.
  QLineF auxiliaryEdge() const { return m_auxEdge; }
  // Snap to Grid, the drawing's setting (mitcad#4137): its grid's points
  // drawn on the sheet while it is on, where they are far enough apart to
  // see; `step` in sheet mm. Only on the screen: prints and the exported
  // files are the model's drawing, without them.
  void setGrid(bool shown, double step);
  bool gridShown() const { return m_gridShown; }
  // A view dragged alone snaps its place to the sheet's grid (mitcad#4137),
  // several selected items dragged together by the snap of the one the
  // drag was started on: the outlines move by `delta` (sheet mm) instead of
  // the pointer's drag; `snapped` false: by the pointer's drag.
  void setViewDragSnap(bool snapped, const QPointF& delta);
  // A view's label or a section's or a detail's letter dragged alone snaps
  // its anchor to the sheet's grid (mitcad#4635): its box moves by `delta`
  // (sheet mm) instead of the pointer's drag; `snapped` false: by the
  // pointer's drag.
  void setLabelDragSnap(bool snapped, const QPointF& delta);
  // Snap to Grid of a tool's clicks (mitcad#4635): the view the pick is
  // drawn in (the one under its first click, then that one's; 0: none) and
  // the click give the grid point it lands on (sheet mm), none where the
  // grid does not apply (Snap to Grid off, a tool that does not use it). A
  // Line pick (Break; a section's line has setSectionGrid) takes it before
  // setPointSnap's point, Segment and ArcPoints (Line, Arc) after it, a
  // Circle (Detail View) for its middle and its edge. Shift, or Alt
  // (dragsFreely): as clicked. The pointer shows where a click would land.
  void setGridSnap(std::function<std::optional<QPointF>(int view, const QPointF& at)> snap);
  // Snap to Grid of a section's line (mitcad#6124): where Section View's
  // click, or a placed section's dragged corner or leg, near no point of
  // the parent (setPointSnap) lands on the sheet's grid (sheet mm); none
  // where the grid does not apply. With `slide`, a direction, it stays on
  // the line along it through the point: the end of a line turned onto a
  // multiple of 45 degrees, an offset section's end along its leg, a leg
  // across itself. Shift, or Alt (dragsFreely): as clicked or dropped.
  void setSectionGrid(
      std::function<std::optional<QPointF>(const QPointF& at, const std::optional<QPointF>& slide)> grid);
  // Where the landing cross stands (mitcad#4635, mitcad#6124): on the
  // point a tool's next click lands on, or on the corner or the middle of
  // the leg of a section's line dragged, while the grid takes part.
  std::optional<QPointF> landingCross() const;
  // A tool's next click turned down (mitcad#4635): the picks so far and
  // the point the click lands on; true keeps the pick waiting for another
  // click (the workspace says why), as a break's two sides at the same
  // place, a section's line's two or a detail's edge on its middle. Asked
  // for a Line pick's clicks after the first (not the one that ends an
  // offset section's line) and a Circle's edge.
  void setPickRefused(std::function<bool(const ToolPicks& picks, const QPointF& next)> refused);
  // A tool's first click turned down for the view it is on (mitcad#6960):
  // true where the tool makes no view from that one (the workspace says
  // why); nothing is picked, dragged or placed by the click.
  void setParentRefused(std::function<bool(int view)> refused);
  // A new view's place on the grid for a click at the pointer (mitcad#5970):
  // the preview's (setViewPlacingPreview, mitcad#5931) place while it
  // snaps to the drawing's grid, Shift or Alt not held; none otherwise.
  // The preview draws a landing cross on it.
  std::optional<QPointF> viewLanding(bool freely) const;
  // A selected section's or auxiliary view's viewing arrow dragged while
  // Snap to Grid is on (mitcad#5970): the view, the arrow and how far it
  // is dragged along its leg give how far it moves (whole steps of the
  // grid, the model's `drawing_snap`); none: as dragged. Shift or Alt
  // (dragsFreely): as dragged.
  void setArrowSnap(std::function<std::optional<double>(int view, int end, double by)> snap);
  // Whether the last arrow dropped moved by the grid's steps.
  bool arrowSnapped() const { return m_arrowSnapped; }
  // The section letter the last context menu was opened on (mitcad#3466:
  // Reset Label Position): 0 at the cutting line's start, 1 at its end, -1
  // for none.
  int menuLetter() const { return m_menuLetter; }
  // The keyboard modifiers of the last mouse button released: with Shift
  // (or Alt, dragsFreely) a dimension is placed or dragged freely, without
  // its snap.
  Qt::KeyboardModifiers releaseModifiers() const { return m_releaseModifiers; }
  // Whether a click or a drag with these modifiers goes where it is
  // clicked or dropped, without any of the drawing's snaps: Shift, or Alt
  // where the desktop leaves Alt-drags to the application (Linux desktops
  // move windows with them; mitcad#1294, for every snap since
  // mitcad#1362).
  static bool dragsFreely(Qt::KeyboardModifiers modifiers) {
    return modifiers.testFlag(Qt::ShiftModifier) || modifiers.testFlag(Qt::AltModifier);
  }

  // Drops a tool's picks so far (and a placing click awaited); false when
  // there were none.
  bool cancelPicks();

  // The pick list of an annotation tool's clicks (mitcad#3190, GitHub
  // mitcad/Mitcad#1099, the 3D view's gesture): a left press held still
  // for kPickListHoldMs (moved at most kHoldPixels) while the tool takes
  // picks, also while one pick of the Dimension tool's Auto is placed
  // (setPicksWhilePlacing), asks `hold` with the view under it (0: none),
  // the sheet point and the widget point. True: a list opened, and the
  // press is the list's: its moves ask no hover and its release clicks
  // nothing. False, or no hold given: the release clicks as before.
  void setPickHold(std::function<bool(int view, const QPointF& at, const QPoint& pointer)> hold);
  // The active tool's own right-click menu (mitcad#4285: the Dimension
  // tool's Center, Tangent Near and Tangent Far over a circle or an arc):
  // a right click while a tool picks asks `menu` with the view under it
  // (0: none), the sheet point and the screen point. True: it showed a
  // menu, and the click is no Esc ("Drawing right-click: the tool's
  // menu"). False, or no menu given: the tool's Esc as before (mitcad#1404).
  void setToolMenu(std::function<bool(int view, const QPointF& at, const QPoint& global)> menu);
  // A middle click (mitcad#5674: a press and release at most
  // kRightClickPixels apart) asks `click`; true: it finished a step (Auto
  // Re-attach on its first pick alone), logged "Drawing middle click: taken".
  // A middle drag still pans, a middle double-click still fits.
  void setMiddleClick(std::function<bool()> click);
  static constexpr double kHoldPixels = 4.0;
  // What covers the widget at its sides (setFitMargins).
  QMargins fitMargins() const { return m_fitMargins; }

  // Views whose new scale the model works out (mitcad#1997): their lines
  // as the sheet has them now, each scaled by `factor` about its place,
  // drawn lighter, with a dashed box and "Updating…" over it, until the
  // next sheet comes (setSheet) or clearUpdating(). A factor of 1 (a scale
  // the model has yet to choose) marks them only. Logged "Drawing views
  // updating: 1, 2 by 0.5" and "Drawing views updating: none".
  void showUpdating(const QList<int>& viewIds, double factor);
  void clearUpdating();
  QList<int> updatingViews() const { return m_updating.keys(); }
  // A note over the top of the sheet while the model draws it in a job of
  // its own (mitcad#1997: "Drawing the views…"), the sheet as it was
  // drawn under it; empty: none. Logged "Drawing note: <text>" ("none").
  void setBusyNote(const QString& text);
  QString busyNote() const { return m_busyNote; }

  // The whole sheet in the widget, less its covered margins.
  void fit();
  // The next resizes that change only its height (the drafting command
  // line's strip under it taking or giving back its lines, mitcad#5381,
  // in one or more layout passes) keep the sheet where it is on the
  // screen, fitted or not: only the
  // area's bottom edge moves; a later resize fits a fitted sheet again.
  void holdPlaceOnNextResize() { m_holdPlace = true; }
  // Pixels at its bottom its fit leaves free (the command line's strip
  // takes them when a command first asks, mitcad#5381): the sheet held
  // in place then is not covered.
  void setRoomBelow(int pixels);
  // What covers the widget at its sides (mitcad#1008: the Floating
  // layout's browser card over the sheet's left): the sheet is fitted
  // beside it; a sheet shown as fitted is fitted again.
  void setFitMargins(const QMargins& margins);
  QPointF toSheet(const QPointF& widget) const;
  QPointF toWidget(const QPointF& sheet) const;
  // The title block editor (mitcad#1625) the sheet's clicks go to, or none
  // (null); the view does not own it.
  void setTitleBlockEditor(TitleBlockEditor* editor);
  TitleBlockEditor* titleBlockEditor() const { return m_blockEditor; }
  // The editor changed outside the sheet (its panel): painted again.
  void titleBlockChanged() { update(); }

  // How many times the sheet itself (the paper and the groups' lines,
  // fills and texts) was painted (mitcad#759): it is kept as a picture
  // painted again only for a new sheet, a fit or another size, and the
  // selection, the hover and the previews are painted over it. A pan or a
  // zoom by the mouse, the wheel or a 3D mouse (mitcad#3390) shows that
  // picture moved and scaled to the sheet's new place: it is painted again
  // when the zoom has gone past half or twice the picture's
  // (kPictureRescale), when it no longer covers what is in sight, and
  // kPictureSettleMs after the motion ends (a drag with the middle button
  // or a 3D mouse's motion: after it), so that the lines and texts are
  // crisp at the sheet's own place again. The picture covers the widget
  // and a third of its size more on each side (kPictureMargin). Logged
  // "Drawing sheet painted (<why>): <n> shaded areas, <m> pan or zoom
  // steps since its last paint", <why> one of changed, another size, zoom
  // resolution, more in sight, motion ended, shading ready (mitcad#4558).
  // For tests.
  int sheetPaints() const { return m_sheetPaints; }
  // The pan and zoom steps (a move of the middle button's drag, a wheel
  // event, a 3D mouse's frame) since the sheet was last painted.
  int motionSteps() const { return m_motionSteps; }
  // Shaded views reused (mitcad#4558): a group that starts with at least
  // layeredShades() shaded areas (the `drawing` query's `shade_key` and
  // `shade_count`) has them read and painted into a layer of its own on a
  // worker thread, which the sheet picture paints under the group's lines;
  // the layer is kept by its key, so that an answer that leaves its areas
  // out (`shades_kept`) reuses it: an annotation's edit paints no area
  // again. A layer painted at another zoom or origin shows scaled while it
  // is painted again on a worker; one not painted yet shows nothing. Logs
  // "Drawing shaded view <group>: <n> areas, read in <ms> ms, painted in
  // <ms> ms" for each layer painted (read only the first time) and
  // "Drawing shaded layers: <n> reused, <m> painting" when the sheet
  // picture with layers is painted ("Drawing sheet painted (shading
  // ready)" when a layer came).
  // `scope` names what the layers are of (the drawing and its sheet); the
  // layers of others are kept for a while, without their pictures.
  void setShadeScope(const QString& scope);
  // The scope's layers as the `drawing` query's `known_shading`: each
  // group's id with its `shade_key`.
  QJsonObject knownShading() const;
  // The layers painted so far, and the scope's layers not painted for the
  // sheet picture as it is now (both for tests).
  int shadeLayerPaints() const { return m_shadeLayerPaints; }
  int shadeLayersPending() const;
  // How many areas make a group's shading a layer of its own;
  // kLayeredShades unless set (tests) or MITCAD_SHADE_LAYER_AREAS says.
  static int layeredShades();
  static void setLayeredShades(int areas);
  static constexpr int kLayeredShades = 20000;
  // How many areas of layers of other scopes are kept.
  static constexpr int kKeptShadeAreas = 3000000;
  static constexpr double kPictureRescale = 2.0;
  static constexpr double kPictureMargin = 1.0 / 3.0;
  static constexpr int kPictureSettleMs = 250;
  // An edit's time to the screen (mitcad#4659): from markEdit (a drop, a
  // drawing command's start) to each paint of the sheet picture after the
  // model's next sheet came, logged "Drawing <what> shown in <ms> ms
  // (<why>, <n> shaded layers painting)" until no layer is left to paint.
  // A mark made while an earlier one still waits for its sheet (less than
  // kEditMarkKeptMs ago) keeps the earlier one: a drop's command starts
  // after the drop. clearEdit: the edit was refused, nothing to time.
  void markEdit(const QString& what);
  void clearEdit();
  static constexpr int kEditMarkKeptMs = 2000;

  // A 3D mouse on the sheet (mitcad#3132, view/SpaceMouseSheet.hpp): the
  // sheet pans and zooms by `rates` (their rotation ignored: the sheet
  // stays planar) in `mode`'s direction at each frame of its own timer,
  // about the middle of what it shows, until zero rates stop it; a hidden
  // sheet keeps still, and one hidden during a motion stops. Logs "Drawing
  // sheet 3D mouse motion: <n> frame(s), panned <p> view heights, zoom
  // <z>x, <mode> mode" as the motion ends, and the sheet's places then.
  void setSpaceMouseRates(const SpaceMouseRates& rates, SpaceMouseMode mode);
  bool spaceMouseMoving() const { return m_spaceMouse.moving(); }
  // One frame of the motion, `seconds` long (its timer's paced step; a
  // unit test's own time).
  void stepSpaceMouse(double seconds);
  // Whether the cap is deflected (mitcad#1981): the wheel, which the
  // vendor driver may emulate from the cap, does not zoom the sheet during
  // a motion nor shortly after it ("3D mouse: wheel ignored on the sheet
  // during a motion").
  void spaceMouseInput(bool deflected);
  // Whether the wheel's zoom is reversed (mitcad#5407): Navigation's
  // Reverse the zoom direction, read at each wheel event, so a change in
  // Preferences applies to the next one. A forward wheel zooms in when it
  // is off (or no reader is set), out when it is on, as in the 3D view.
  // Logs "Drawing sheet: wheel zoom reversed on|off" when the read value
  // is new.
  void setReverseZoomReader(std::function<bool()> reader);

  // 2D drafting snaps (mitcad#4738, drawings/DraftSnap.hpp): while a
  // drafting command asks for a point and no sheet tool runs, `move`
  // takes the pointer's moves (sheet mm, the view's millimetres per
  // pixel), `press` a left press (its release is then no click of the
  // sheet's, and the keys stay where they are: the command line's),
  // `leave` the pointer leaving, and `paint` draws the snap over the
  // sheet; `move` and `press` return whether they took the event. The keys
  // held come with them: Shift or Alt places freely (dragsFreely).
  // While a drafting command runs (`running`, mitcad#7453) a right click is
  // its Esc as it is a tool's (toolCancelled), and Enter goes to the
  // command line (`key`).
  // With no command and no tool on (mitcad#7453,
  // DrawingWorkspaceSheetSelect.cpp), before the sheet's views but after
  // its annotations and handles: `take` a left press on a drafting entity
  // of the paper space or a grip, whose moves past a click then go to
  // `drag` and whose release to `drop` (`moved`: it was a drag; Esc ends it
  // with dragCancelled); `hover` the pointer (none: over nothing of the
  // drafting's), returning whether an entity is under it; `menu` a context
  // menu's place, returning whether the menu is an entity's; `erase` Delete
  // with nothing of the sheet's own selected.
  struct DraftHooks {
    std::function<bool(const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers)> move;
    std::function<bool(const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers)> press;
    std::function<void()> leave;
    std::function<void(QPainter& painter, const std::function<QPointF(const QPointF&)>& toWidget)> paint;
    std::function<bool()> running;
    std::function<bool(QKeyEvent* event)> key;
    std::function<bool(const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers)> take;
    std::function<void(const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers)> drag;
    std::function<void(const QPointF& at, double mmPerPixel, Qt::KeyboardModifiers modifiers, bool moved)> drop;
    std::function<bool(const std::optional<QPointF>& at, double mmPerPixel)> hover;
    std::function<bool(const QPointF& at, double mmPerPixel)> menu;
    std::function<bool()> erase;
  };
  void setDraftHooks(DraftHooks hooks) { m_draftHooks = std::move(hooks); }
  // Where text typed over the sheet goes while a drafting command runs (the
  // command line's field, which then takes the keys), as the Model tab's
  // drawing area has it (DraftingCanvas::setKeyTarget, mitcad#7747): before
  // the window's shortcuts, not while a field open over the sheet has the
  // keyboard. With no command running the keys stay the sheet's and the
  // window's (mitcad#6800).
  void setDraftKeyTarget(QWidget* target) { m_draftKeyTarget = target; }

  // 2D drafting on the sheet (mitcad#4737, DrawingSheetViewDraft.cpp): what
  // `paint` draws (the paper space's entities and the model space
  // viewports' tiles of `drafting_view`) goes into the sheet's picture over
  // the groups' items; `paint` gets the sheet-to-widget transform (sheet
  // millimetres, y up) and the pixels per millimetre. draftingChanged
  // paints the picture again (its tiles changed, the sheet did not).
  void setDraftingOverlay(std::function<void(QPainter&, const QTransform&, double)> paint);
  void draftingChanged();
  // The model's answer came with the sheet as it was (a drafting edit: its
  // tiles change, setSheet's items do not): what setSheet ends (an
  // update's marks, an edit's timing) ends, nothing is drawn again. Logs
  // "Drawing sheet unchanged".
  void sheetUnchanged();
  // The drafting command line's Zoom and Pan on the sheet: a window of
  // the sheet shown whole, a zoom about the middle (2: twice as large),
  // what is shown moved by `by` sheet millimetres.
  void showSheetWindow(const QRectF& window);
  void zoomAboutMiddle(double factor);
  void panSheetBy(const QPointF& by);
  // What the widget shows of the sheet, in sheet millimetres (y up), and
  // its pixels per millimetre.
  QRectF shownSheetWindow() const;
  double pixelsPerMillimetre() const { return m_zoom; }
  // The sheet's background round the paper (and the Model tab's), light or
  // dark with the palette.
  static QColor backgroundColor(const QPalette& palette);
  // The 2D drafting backgrounds of Preferences › Display (mitcad#5227,
  // DraftBackground.hpp, DrawingSheetViewDraft.cpp): the paper's color
  // (white by default) and what the sheet lies on (none: the theme's,
  // backgroundColor); the picture painted again. The groups' ink without a
  // color of their own and the grid's points follow the paper drawn: black
  // on a light one, white on a dark one. On the screen only.
  void setDraftBackgrounds(const QColor& paper, const std::optional<QColor>& surroundings);
  QColor paperColor() const { return m_paper; }
  QColor surroundingsColor() const;

signals:
  void viewSelected(int id);
  // A view's out-of-date marker clicked (mitcad#3649).
  void staleMarkerClicked(int id);
  // The model left out shaded areas whose layer is not held (mitcad#4558):
  // the sheet is to be asked again, the areas with it.
  void shadingMissing();
  // A view dragged with the selection, by this on the sheet.
  void viewMoved(int id, QPointF delta);
  // What a tool waits for came: the view it is on (0: none) and the
  // points; a circle's radius on the sheet.
  void picked(const ToolPicks& picks);
  void deleteRequested(int id);
  // A selected detail's circle dragged on its parent: its new centre (sheet
  // mm).
  void detailCircleMoved(int id, QPointF center);
  // A view's label dragged, by this on the sheet (mitcad#1909).
  void viewLabelMoved(int id, QPointF delta);
  // A section's letter on its parent's cutting line dragged (mitcad#3466):
  // the section view, which letter (0 at the line's start, 1 at its end)
  // and by how much on the sheet. A detail's letter beside its circle
  // likewise, its one letter 0 (mitcad#4635).
  void sectionLetterMoved(int id, int end, QPointF delta);
  // A view's label (letter -1) or one of its letters (0 or 1) dragged
  // alone while the grid is shown (mitcad#4635): where its anchor snaps is
  // asked (setLabelDragSnap answers).
  void labelDragged(int id, int letter, QPointF delta, bool freely);
  // A selected section's line on its parent dragged (mitcad#3954): the
  // section view and its cut's corners where they now are (sheet mm).
  void sectionLineEdited(int id, QVector<QPointF> corners);
  // A selected section's depth line dragged on its parent (mitcad#6983):
  // the section view, the cutting leg it lies behind and the point of the
  // sheet the depth reaches.
  void sectionDepthDragged(int id, int leg, QPointF to);
  // A selected section's arrow dragged along its end leg (mitcad#3954): the
  // section view, which arrow (0 at the line's start, 1 at its end) and how
  // far, sheet mm, away from the view positive.
  void sectionArrowMoved(int id, int end, double by);
  // An end handle of a selected line or arc drawn outside the model dragged
  // (mitcad#5003): the annotation, which of its points (sketchPoints: a
  // line's 0 or 1, an arc's start 1 or end 2) and where it now is (sheet
  // mm), snapped as Line's clicks are. A circle's grip (mitcad#5357): its
  // index in sketchGrips, 0 its centre, 1 to 4 its quadrants.
  void sketchEndDragged(int id, int point, QPointF to);
  // A corner of a selected drawn rectangle dragged (mitcad#5357): the
  // rectangle (its first side), which corner (0 to 3, the start of that
  // side) and where it now is (sheet mm), snapped as an end handle is.
  void rectangleCornerDragged(int rectangle, int corner, QPointF to);
  // An annotation tool's click (SheetPick::Picks) before its placing one:
  // the view under it (0: none) and where it is; the workspace asks the
  // model what it picks.
  void pickRequested(int view, QPointF at);
  void annotationSelected(int id);
  // An annotation dragged with the selection, by this on the sheet.
  void annotationMoved(int id, QPointF delta);
  // A datum label's triangle, a frame's arrow, or a note's or a balloon's
  // arrowhead dragged, by this on the sheet (mitcad#1295, mitcad#3186):
  // its tip slides along its edge.
  void annotationTipMoved(int id, QPointF delta);
  // Esc while a drag was under way (mitcad#4659): it ended where it began,
  // nothing moved; the snap it asked for is not wanted any more.
  void dragCancelled();
  // A table's selected column's right border dragged (mitcad#4704, see
  // setTableColumn): the table, the column's key and its new width, sheet
  // mm.
  void tableColumnResized(int id, const QString& column, double width);
  // The outer edge of the text of the note selected alone dragged
  // (mitcad#8119): the note and its text's new width, sheet mm.
  void noteWidthDragged(int id, double width);
  // The frame of the page of the Notebook selected alone dragged by its
  // right or lower edge or the corner between them (mitcad#8137): the page
  // and the frame's new size, sheet mm.
  void pageFrameDragged(int id, QSizeF size);
  // A custom table's selected row's lower border dragged (mitcad#5430, see
  // setTableRow): the table, the row and its new height, sheet mm.
  void tableRowResized(int id, int row, double height);
  // A cell of the custom table selected alone clicked (mitcad#5430): its
  // row and column, from 0.
  void tableCellChosen(int id, int row, int column);
  // A cell's text typed in place (mitcad#5430: a double-click on a custom
  // table's cell opens a field over it; Enter or leaving it keeps the text,
  // Esc drops it).
  void tableCellTyped(int id, int row, int column, const QString& text);
  // A cell of an inspection table typed in place (mitcad#6963): the item's
  // balloon and the column's key.
  void inspectionCellTyped(int balloon, const QString& column, const QString& text);
  void annotationDeleteRequested(int id);
  // Esc: the picks so far, the tool, the selection or the drawing is done
  // (the workspace says which). Also a right click while a tool picks
  // (mitcad#1404): the picks so far, else the tool.
  void toolCancelled();
  // A tool's line or circle is drawn: the next click places its view.
  void placing();
  // The pointer moved, or a drag out of a view moved, while a view tool
  // may place (mitcad#5931): the workspace looks at placingViewPicks for
  // the preview it shows.
  void viewPlacingMoved();
  // The pointer moved while an annotation tool waits for a pick (or a
  // line or an arc drawn outside the model for a click that snaps,
  // mitcad#1272, a section's line or a break's sides, mitcad#1362: after
  // its first click the view of that one): the view under it (0: none)
  // and where it is; the
  // workspace asks the model what a click there would pick. A view of -1:
  // the pointer left the sheet.
  void hoverRequested(int view, QPointF at);
  // The selection changed by Ctrl+click (several items, or one again).
  void selectionChanged();
  // Several selected items dragged together, by this on the sheet; the
  // view or the annotation the drag was started on (the other 0), whose
  // snap the selection takes while Snap to Grid is on (mitcad#4137).
  void selectionMoved(QPointF delta, int grabbedView, int grabbedAnnotation);
  // Several selected items being dragged while the grid is shown
  // (mitcad#4137): the one the drag was started on, the drag, Alt held.
  void selectionDragged(int grabbedView, int grabbedAnnotation, QPointF delta, bool freely);
  // Delete with several items selected.
  void deleteSelectionRequested();
  // Copy and Paste of drawing items (mitcad#3651), the standard keys with
  // no tool on: `at` the pointer on the sheet when `atPointer`.
  void copyRequested();
  void pasteRequested(QPointF at, bool atPointer);
  // The right button on the sheet (with no tool): what is under the
  // pointer is selected first; `at` on the sheet, `global` on the screen.
  void contextMenuRequested(QPointF at, QPoint global);
  // A double-click on an annotation (with no tool).
  void annotationDoubleClicked(int id);
  // The pointer moved (or Shift or Alt was pressed or released) while what
  // an annotation tool picked is placed: where it is, and whether Shift or
  // Alt is held (dragsFreely, mitcad#1362); the workspace asks where a
  // dimension snaps (mitcad#1173).
  void placingMoved(QPointF at, bool freely);
  // An annotation dragged alone, by this so far (or Alt pressed or
  // released meanwhile).
  void annotationDragged(int id, QPointF delta, bool freely);
  // A view dragged alone, by this so far (or Alt pressed or released
  // meanwhile): the workspace asks where it snaps to the grid
  // (mitcad#4137).
  void viewDragged(int id, QPointF delta, bool freely);
  // A click or a drag of the title block editor changed it or its
  // selection (mitcad#1625).
  void titleBlockEdited();

protected:
  // Whether the pointer asks what a click would pick (`hoverRequested`):
  // an annotation tool's picks, a line's or an arc's snapping clicks.
  bool asksHover() const;
  // Whether it asks it for a place click that snaps to what is drawn on
  // the sheet (setPlaceSnaps, mitcad#5682).
  bool asksPlaceHover() const;
  bool event(QEvent* event) override;
  void paintEvent(QPaintEvent* event) override;
  void changeEvent(QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;
  void hideEvent(QHideEvent* event) override;
  void showEvent(QShowEvent* event) override;
  void mousePressEvent(QMouseEvent* event) override;
  void mouseMoveEvent(QMouseEvent* event) override;
  void mouseReleaseEvent(QMouseEvent* event) override;
  void mouseDoubleClickEvent(QMouseEvent* event) override;
  void contextMenuEvent(QContextMenuEvent* event) override;
  void enterEvent(QEnterEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void wheelEvent(QWheelEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void keyReleaseEvent(QKeyEvent* event) override;

private:
  // Shift or Alt pressed or released: where a dimension placed or dragged
  // goes is asked again (placingMoved, annotationDragged).
  void askSnap(bool freely);
  // Whether an annotation is dragged alone (its drag snaps).
  bool draggedAlone() const;
  // Whether several selected items are dragged while the grid is shown
  // (their drag snaps, mitcad#4137).
  bool draggedTogether() const;
  // Esc during a drag of a view, an annotation, a label, a letter, a
  // detail's circle, a section line's handle or a selection box
  // (mitcad#4659): the drag ends where it began, its preview goes, the
  // release does nothing; logs "Drawing drag canceled (Esc): <what>
  // <id>". False when no such drag is under way.
  bool cancelDrag();
  // A dragged balloon's preview as it came (mitcad#4659, for tests): its
  // number and where its number goes, how far it moved from where the
  // sheet draws it, whether that is the pointer's drag or its snap
  // (`snapped` with `delta`), and whether its leader still ends at its
  // anchor; logged when it changes.
  void logBalloonPreview(bool snapped, const QPointF& delta);
  // Where a section's line's or a break's side's click at `at` goes
  // (mitcad#1362): to `snap` (the point a click there snaps to, none when
  // nothing is near), else a section's next corner turned onto a multiple
  // of 45 degrees from the one before, or along the straight edge the
  // pointer passed over or square to it (mitcad#6983); `freely`: at `at`. `angle` (when
  // given) gets the angle it was turned onto, -1 when it was not.
  QPointF lineEnd(const QPointF& at, const std::optional<QPointF>& snap, bool freely,
                  double* angle = nullptr) const;
  // The point the hover's marks show a click snapping to (the model's
  // answer for the pointer, mitcad#1362), if any.
  std::optional<QPointF> hoverPoint() const;
  // Paints the paper and the groups' items into the sheet's picture at
  // `ratio` device pixels per pixel: the widget and kPictureMargin of its
  // size more on each side, its corner on a whole device pixel; logs why
  // (sheetPaints).
  void paintSheet(qreal ratio, const QString& why);
  // The sheet's picture is painted again before the next paint.
  void sheetMoved();
  // Only the sheet's transform changed by a pan or a zoom (mitcad#3390):
  // the next paint shows the picture moved, unless it needs painting
  // again (sheetPaints).
  void sheetMotion();
  // Whether the picture was painted at another zoom or origin than the
  // sheet has now.
  bool pictureMoved() const;
  // Whether the picture, moved to the sheet's place now, covers what of
  // the sheet's paper, views and annotations is in sight.
  bool pictureCovers() const;
  // The picture painted again kPictureSettleMs after the last moved frame,
  // unless the middle button still pans or a 3D mouse still moves it.
  void settleLater();
  // Whether what is painted follows the pointer (a tool's rubber band or
  // preview): every move paints again then, else only a change of what is
  // under the pointer does.
  bool followsPointer() const;
  // Paints the groups' items with the sheet's transform; with `frame` (the
  // sheet picture's, mitcad#4558) a group's shaded layer under its items.
  void paintItems(QPainter& painter, const QJsonArray& groups, const QString& hiddenGroup = {},
                  const ShadeFrame* frame = nullptr) const;
  // A shaded view's layer (mitcad#4558, setShadeScope): its key and how many
  // areas, the areas once read (until then the group's items they are read
  // from), its picture with the frame it was painted at, whether a worker
  // paints it and the frame wanted next, and when it was last used.
  struct ShadeLayer {
    QString key;
    int count = 0;
    std::shared_ptr<const ShadeAreas> areas;
    QJsonArray items;
    QImage image;
    ShadeFrame frame;
    bool busy = false;
    std::optional<ShadeFrame> wanted;
    quint64 used = 0;
  };
  // Takes a sheet's groups with their shaded layers out (setSheet): the
  // groups without the areas of their layers; how many areas are layered.
  QJsonArray takeShadeLayers(const QJsonArray& groups, int* layeredAreas);
  // Asks the layers of the sheet for `frame`, those not painted for it on
  // workers; logs what it reuses.
  void prepareShadeLayers(const ShadeFrame& frame);
  // Starts a worker for a layer's wanted frame.
  void startShadeLayer(const QString& slot);
  // A worker's layer: kept when it is still the layer's.
  void shadeLayerDone(const QString& slot, const QString& key, const std::shared_ptr<const ShadeAreas>& areas,
                      const QImage& image, const ShadeFrame& frame, qint64 readMs, qint64 paintMs);
  // A layer's picture under its group, mapped from the frame it was
  // painted at to the sheet's place now; scaled about `place` (sheet mm)
  // by `factor` and lighter for a view whose scale is worked out.
  void paintShadeLayerOf(QPainter& painter, const ShadeLayer& layer, bool dim, const QPointF& place,
                         double factor) const;
  // Paints a title block's image over a box (sheet mm), its proportions
  // kept; false when its file could not be read.
  bool paintImage(QPainter& painter, const QString& base64, const QString& format, const QRectF& box) const;
  // Paints the title block editor's block over the sheet (mitcad#1625).
  void paintBlockEditor(QPainter& painter) const;
  // Paints the annotations' selection, broken ones and an annotation
  // tool's picks.
  void paintAnnotations(QPainter& painter) const;
  // The circle of a detail view on its parent (sheet mm): false when the
  // view is no detail.
  bool detailCircle(int id, QPointF* center, double* radius) const;
  void logPlaces();
  void logAnnotations();
  // The out-of-date markers made again for the sheet's views
  // (mitcad#3649), and moved to their places for the zoom and the pan.
  void updateStaleMarkers();
  void placeStaleMarkers();
  // Where a marker of `size` pixels goes beside a view's box, in the
  // widget: the first place round the box clear of the other views, their
  // labels, the annotations and the markers in `taken`, else the first
  // place; `clear` gets whether it is clear.
  QRect staleMarkerPlace(const SheetView& v, const QSize& size, const QVector<QRect>& taken, bool* clear) const;
  // The view whose label is under a sheet point (mitcad#1909), 0 for none.
  int labelAt(const QPointF& sheet) const;
  // The section view one of whose letters on its parent's cutting line is
  // under a sheet point (mitcad#3466), 0 for none; `end` gets which (0 at
  // the line's start, 1 at its end).
  int letterAt(const QPointF& sheet, int* end) const;
  // "Drawing view <id> label offset x,y" (or "none") when they change.
  void logLabels();
  void resetPicks();
  // Ctrl+click: the view or annotation goes into the selection, or out of
  // it when it is in.
  void toggleSelected(int view, int annotation);
  bool isSelectedView(int id) const;
  bool isSelectedAnnotation(int id) const;
  void logSelection();
  // A box selection's end (mitcad#3651): from m_dragFrom to `to` (sheet
  // mm), a window or a crossing one.
  void finishBox(const QPointF& to);
  // The preview of what is placed under the pointer (mitcad#725).
  void paintPreview(QPainter& painter) const;
  // The box a view would have at the pointer while it is placed, sheet
  // mm: the parent's for a projected view or a section, the detail's
  // circle at twice its parent's scale; empty when it is not known.
  QRectF previewBox() const;
  void logPreview(const QString& what);

  // The views being updated (showUpdating, mitcad#1997): by view id, the
  // factor their lines are scaled by; and the note over the sheet.
  QHash<int, double> m_updating;
  QString m_busyNote;
  // The title block editor on (mitcad#1625), none: off.
  TitleBlockEditor* m_blockEditor = nullptr;
  // The images' files read, by their base64 (a PNG's or a JPEG's pixels).
  mutable QHash<QString, QImage> m_imageCache;
  QVector<SheetView> m_views;
  // The out-of-date markers by view id (mitcad#3649).
  QHash<int, QToolButton*> m_staleMarkers;
  QVector<SheetAnnotation> m_annotations;
  // The model's annotations the views bring in, drawn but not selected.
  QVector<SheetAnnotation> m_modelItems;
  QJsonArray m_groups;
  // The pens' widths and dashes by name, as the model's writers draw them
  // (the query's `pens`).
  QJsonObject m_pens;
  // The colors an annotation takes (the query's `annotation_colors`,
  // mitcad#3188).
  QJsonArray m_annotationColors;
  double m_width = 297.0; // mm
  double m_height = 210.0;
  // Pixels per millimetre and where the sheet's lower left corner is.
  double m_zoom = 1.0;
  QPointF m_origin;
  // Showing the whole sheet: a resize fits it again. A zoom or a pan ends
  // it.
  bool m_fitted = false;
  // holdPlaceOnNextResize asked (mitcad#5381), and the settle timers its
  // held resizes started that have not run out.
  bool m_holdPlace = false;
  int m_holdSettling = 0;
  int m_roomBelow = 0; // setRoomBelow
  // Fitted once: a later sheet of the same size keeps the zoom and the pan
  // (mitcad#751).
  bool m_everFitted = false;
  QMargins m_fitMargins; // setFitMargins
  // The paper with the groups' items, as painted last (mitcad#759).
  QPixmap m_sheetPicture;
  bool m_sheetPainted = false;
  int m_sheetPaints = 0;
  // The picture's place (mitcad#3390): the zoom and the origin it was
  // painted at, its top left corner in the widget then (pixels, on a whole
  // device pixel) and the widget's size; why it is painted next; the pan
  // and zoom steps since; the timer that paints it again after a motion;
  // the shaded areas of the sheet (its log) and the box of its paper,
  // views and annotations (sheet mm: what must stay covered).
  double m_pictureZoom = 1.0;
  QPointF m_pictureOrigin;
  QPointF m_pictureAt;
  QSize m_pictureSize;
  QString m_paintWhy = QStringLiteral("changed");
  int m_motionSteps = 0;
  QTimer* m_settleTimer = nullptr;
  int m_shadedAreas = 0;
  QRectF m_contentBox;
  // The shaded views' layers (mitcad#4558) by their slots (`<scope>|<group
  // id>`), the sheet's groups that have one (their slots by group id), the
  // scope, the use counter, the layers painted, and this view as the
  // workers find it when they are done.
  QHash<QString, ShadeLayer> m_shadeLayers;
  QHash<QString, QString> m_layeredGroups;
  QString m_shadeScope;
  quint64 m_shadeUse = 0;
  int m_shadeLayerPaints = 0;
  std::shared_ptr<QPointer<DrawingSheetView>> m_self;

  SheetPick m_pick = SheetPick::None;
  bool m_place = false;   // a placing click after the line or circle
  bool m_placing = false; // the line or circle drawn, waiting for it
  QString m_hint;
  int m_selected = 0;
  int m_selectedAnnotation = 0;
  // Further items Ctrl+click selected besides the first.
  QList<int> m_moreViews;
  QList<int> m_moreAnnotations;
  // A press on an item of several selected keeps them for a drag; a
  // click without a drag then selects it alone.
  bool m_dragSelection = false;
  // A Shift press on an item (mitcad#3893): its release without a drag
  // adds it to the selection or takes it out; a drag moves it as before
  // (a dimension then placed freely).
  bool m_shiftToggle = false;
  // A drag ended by Esc (mitcad#4659): its release does nothing.
  bool m_dragCancelled = false;
  // A dragged balloon's preview as logged last (mitcad#4659).
  QString m_loggedBalloonPreview;
  // An edit timed to the screen (markEdit, mitcad#4659): since when, what,
  // and whether the model's sheet after it came.
  QElapsedTimer m_editClock;
  QString m_editWhat;
  bool m_editSheetCame = false;
  QJsonArray m_hoverMarks;
  QString m_loggedMarker;
  QVector<QPointF> m_cornerDots;
  double m_cornerDotRadius = 0.0;
  QString m_previewKind;
  QVector<QPointF> m_previewPoints;
  QPointF m_previewDirection; // a dimension's, mitcad#1272; null: H or V
  QString m_previewLabel;     // what it writes, mitcad#1691
  std::optional<QPointF> m_previewLabelAt; // where, on the grid (mitcad#4276)
  QString m_hoverWords;    // what is under the pointer, mitcad#1691
  bool m_picksWhilePlacing = false;
  bool m_placeSnaps = false; // setPlaceSnaps (mitcad#5682)
  std::function<std::optional<QPointF>(int, const QPointF&)> m_pointSnap;
  // Auxiliary View's edge (setEdgeLine, mitcad#5184), and the edge picked:
  // the view placed slides along the line square to it through its middle.
  std::function<std::optional<QLineF>(int, const QPointF&)> m_edgeLine;
  QLineF m_auxEdge;
  // Snap to Grid of a tool's clicks (setGridSnap, setPickRefused,
  // mitcad#4635), and where a click at the pointer lands on the grid.
  std::function<std::optional<QPointF>(int, const QPointF&)> m_gridSnap;
  std::function<bool(const ToolPicks&, const QPointF&)> m_pickRefused;
  std::function<bool(int)> m_parentRefused; // setParentRefused (mitcad#6960)
  std::optional<QPointF> m_gridPointer;
  // Whether m_gridPointer goes before the model's point there (a break's
  // side), not after it.
  bool m_gridFirst = false;
  // Where a tool's click at `at` lands on the grid (mitcad#4635); none
  // without it, freely or while a view is placed. `first` (when given):
  // whether it goes before the model's point.
  std::optional<QPointF> gridClick(const QPointF& at, bool freely, bool* first = nullptr) const;
  // A section's line on the grid (setSectionGrid, mitcad#6124).
  std::function<std::optional<QPointF>(const QPointF&, const std::optional<QPointF>&)> m_sectionGrid;
  // Where a section's line's click at `at` lands on the grid: turned onto
  // a multiple of 45 degrees as lineEnd turns it, along that direction.
  std::optional<QPointF> sectionGridClick(const QPointF& at) const;
  // Where a click at the pointer goes, for a tool's rubber band
  // (mitcad#4635): while it lands on the grid, the point the model snaps
  // to there if any (a break's: the grid first), else the grid's; at the
  // pointer otherwise.
  QPointF landing() const;
  // Logs where a new view's placing click lands on the grid (viewLanding,
  // mitcad#5970), once for each place.
  void logViewLanding(bool freely);
  // A viewing arrow's drag on the grid (setArrowSnap, mitcad#5970): how far
  // the dragged arrow moves while it snaps, and whether the last drop did.
  std::function<std::optional<double>(int, int, double)> m_arrowSnap;
  std::optional<double> m_arrowSnapBy;
  bool m_arrowSnapped = false;
  // How far the dragged arrow moves on the grid; none freely or without it.
  std::optional<double> arrowSnap(bool freely) const;
  QString m_loggedPreview;
  // A new view's preview (setViewPlacingPreview, mitcad#5931) and its
  // painting at the pointer.
  std::optional<ViewPlacingPreview> m_viewPreview;
  void paintViewPlacingPreview(QPainter& painter) const;
  int m_parentView = 0;
  int m_hovered = 0;
  int m_hoveredAnnotation = 0;
  // Where each view's label was dragged, as logged last (mitcad#1909).
  QString m_loggedLabels;
  // Whether the sheet shows a frame and a title block, as logged last
  // (mitcad#2325).
  QString m_loggedBorder;
  // Whether its frame is marked with zones, as logged last (mitcad#6959).
  bool m_loggedZones = false;
  // The annotations drawn in a color of their own, as logged last
  // (mitcad#3188).
  QString m_loggedColors;
  // A tool's picks so far, and the pointer for the rubber band.
  ToolPicks m_picks;
  QJsonArray m_pickMarks;
  std::function<bool(int, QPointF)> m_edgeToggle; // setEdgeToggle (mitcad#5933)
  QPointF m_pointer; // sheet mm
  bool m_pointerIn = false;
  // A drag: of a view or an annotation with the selection, of the sheet
  // with the middle button, out of a view with the projected view's tool,
  // of a selected detail's circle on its parent, of a view's label
  // (mitcad#1909), a box selection on the blank sheet (mitcad#3651).
  enum class Drag {
    None,
    View,
    Pan,
    OutOfView,
    DetailCircle,
    Annotation,
    Label,
    Letter,
    Box,
    CutCorner,
    CutLeg,
    Depth, // a section's depth line (mitcad#6983)
    Arrow,
    TableColumn,
    SketchEnd,
    TableRow,
    NoteEdge, // a note's text's outer edge (mitcad#8119)
    PageFrame, // the frame of a page of the Notebook (mitcad#8137)
    Draft // a drafting entity or a grip (DraftHooks::take, mitcad#7453)
  };
  // The end handle of the one selected drawn line or arc under a sheet
  // point (mitcad#5003): its point's index in sketchPoints, -1 for none. A
  // selected circle's grip (mitcad#5357): its index in sketchGrips.
  int sketchEndAt(const QPointF& sheet) const;
  // The corner handle of the one selected drawn rectangle under a sheet
  // point (mitcad#5357): 0 to 3, -1 for none.
  int rectangleCornerAt(const QPointF& sheet) const;
  // A drawn rectangle's corners (sheet mm), each its side's start, from
  // its sides as rectangleSides gives them; empty for none.
  QVector<QPointF> cornersOf(const QList<int>& sides) const;
  // A drawn rectangle's corner dragged (mitcad#5357, Drag::SketchEnd):
  // m_dragView its first side, m_dragHandle the corner.
  bool m_dragCorner = false;
  // Where a dragged end of a drawn line or arc goes (mitcad#5003): onto
  // the point of its view it snaps to, else on the grid, else a line's
  // turned onto an angle from its other end (as Line's second click); with
  // `freely` where it is. `angle` gets the angle it was turned onto, -1
  // when it was not.
  QPointF sketchEndTarget(const QPointF& at, bool freely, double* angle) const;
  // Line's second end turned at all (mitcad#5003, setSegmentAngles) and
  // the last straight edge's direction under the pointer.
  bool m_segmentAngles = false;
  std::optional<double> m_edgeDirection;
  // The selected column's right border of the table setTableColumn named
  // under a sheet point (mitcad#4704), while that table is selected alone:
  // the column's left and right border and the table's grid's top and
  // bottom (sheet mm) in *border; false for none.
  struct TableBorder {
    double left = 0.0;
    double right = 0.0;
    double top = 0.0;
    double bottom = 0.0;
  };
  bool tableBorderAt(const QPointF& sheet, TableBorder* border) const;
  // The selected column's borders while its table is selected alone
  // (mitcad#4758: its right border's place is logged for UI tests).
  bool tableBorder(TableBorder* border) const;
  // The selected column's borders in each block of its table (mitcad#5522:
  // a split table's blocks side by side, the first block's first); one
  // for a table that is not split, none while no column is selected.
  QList<TableBorder> tableBorders() const;
  int m_tableColumnAnnotation = 0;
  QString m_tableColumn;
  // A column's border dragged (Drag::TableColumn): where it started; the
  // pointer over such a border (its resize cursor shown).
  TableBorder m_dragBorder;
  bool m_overTableBorder = false;
  // The box of the text of the note selected alone (mitcad#8119, the
  // model's `text_box`) and whether its outer edge, the one away from the
  // leader, is its right one; false for none. noteEdgeAt: a sheet point on
  // that edge. Dragged as Drag::NoteEdge, the box where it started in
  // m_dragBorder.
  bool noteBox(TableBorder* box, bool* right) const;
  bool noteEdgeAt(const QPointF& sheet, TableBorder* box, bool* right) const;
  bool m_dragRight = true;
  // The frame (sheet mm) of the page of the Notebook selected alone
  // (mitcad#8137); null for none. pageFrameAt: a sheet point on its right
  // edge, its lower edge or, both true, their corner. Dragged as
  // Drag::PageFrame, the frame where it started in m_dragFrame and what is
  // held in m_dragRight and m_dragLower; draggedFrame is where it goes, its
  // upper left corner kept.
  QRectF pageFrame() const;
  bool pageFrameAt(const QPointF& sheet, bool* right, bool* lower) const;
  QRectF draggedFrame() const;
  QRectF m_dragFrame;
  bool m_dragLower = false;
  // The pointer over such an edge: its resize cursor, else the arrow.
  Qt::CursorShape m_overPageFrame = Qt::ArrowCursor;
  // Where the sheet shows pages of the Notebook, kept out of agents'
  // pictures (agent::kPrivateAreas).
  void markPrivateAreas();
  // The selected row's lower border of the custom table setTableRow named
  // (mitcad#5430), while that table is selected alone: the row's top in
  // `top`, its lower border in `bottom`, the table's sides in `left` and
  // `right` (sheet mm); false for none. Dragged as Drag::TableRow.
  bool tableRowBorderAt(const QPointF& sheet, TableBorder* border) const;
  bool tableRowBorder(TableBorder* border) const;
  int m_tableRowAnnotation = 0;
  int m_tableRow = -1;
  bool m_overTableRow = false;
  // The cell of a custom table under a sheet point (mitcad#5430), by the
  // `grid` of its entry; false outside it.
  static bool customTableCell(const SheetAnnotation& table, const QPointF& sheet, int* row, int* column);
  // A cell's field typed in place (mitcad#5430), over the cell.
  void editTableCell(int id, int row, int column);
  // The field over a cell (its box on the sheet) that types its text:
  // `typed` with the new one, once, on Enter or when it is left.
  void openCellEditor(const QRectF& cell, const QString& before, const std::function<void(const QString&)>& typed);
  // The cell of an inspection table under a sheet point that takes a text
  // (mitcad#6963, an entry of its `typed_cells`); empty for none.
  static QJsonObject inspectionCell(const SheetAnnotation& table, const QPointF& sheet);
  void editInspectionCell(int id, const QJsonObject& cell);
  // The number of the inspection item under a sheet point: of a balloon, a
  // fiducial or a row of an inspection table; 0 for none.
  int inspectionItemAt(const QPointF& sheet) const;
  QPointer<QLineEdit> m_cellEditor;
  // A handle of the selected section's line under a sheet point
  // (mitcad#3954): an arrow's end (Drag::Arrow), a corner of its cut
  // (Drag::CutCorner; an offset section's ends only) or the middle of an
  // offset section's leg (Drag::CutLeg), or the middle of a line where its
  // depth ends (Drag::Depth, mitcad#6983), its index in *index; Drag::None
  // for none.
  Drag cutHandleAt(const QPointF& sheet, int* index) const;
  // The dragged section's cut's corners as the drag leaves them, and how
  // far its dragged arrow moves along its end leg (mitcad#3954).
  QVector<QPointF> editedCorners() const;
  // How far the dragged arrow moves: on the grid's steps while it snaps
  // (mitcad#5970), else as dragged (dragArrowMove).
  double arrowMove() const;
  double dragArrowMove() const;
  // The handle dragged (mitcad#3954) and where the pointer, snapped, now is.
  int m_dragHandle = 0;
  QPointF m_dragTo;
  // Where the dragged corner or leg of a section's line goes for a pointer
  // at `at` (mitcad#3954, mitcad#6124), into m_dragTo: onto the parent's
  // point near it, else on the grid (m_cutGridded): an offset section's
  // end along its leg, a leg or a depth line across itself, another end
  // turned onto a multiple of 45 degrees from its neighbour along that
  // direction; another end off the grid too along the straight edge the
  // pointer passed over or square to it (mitcad#6983), its angle in
  // m_cutAngle (-1: not turned); `freely`, or with none of them: at `at`.
  void dragCutTo(const QPointF& at, bool freely);
  // How far the dragged depth line goes behind its leg from where it is
  // (mitcad#6983), sheet mm.
  double depthMove() const;
  // The straight edge at `at` for the angle snap (setEdgeDirectionAt).
  std::function<void(int, const QPointF&)> m_edgeDirectionAt;
  double m_cutAngle = -1.0;
  bool m_cutGridded = false;
  bool m_cutSnapped = false; // onto a point of the parent
  // Clicks a Line pick takes (setLineCorners), and whether its legs are
  // squared to the first.
  int m_lineCorners = 2;
  bool m_lineSquared = false;
  // A box selection started with Ctrl: it adds to the selection.
  bool m_boxAdds = false;
  // A section letter's drag (Drag::Letter, mitcad#3466): which of its
  // view's two; the letter a context menu was opened on, -1 for none.
  int m_dragLetter = 0;
  int m_menuLetter = -1;
  // Show Dimension Drag Box (mitcad#3466): a dimension dragged alone shows
  // its whole box as well as its preview where it goes.
  bool m_dragBox = false;
  Drag m_drag = Drag::None;
  int m_dragView = 0; // the view, the detail or the annotation dragged
  QPointF m_dragFrom;   // sheet mm (a pan: widget px)
  QPointF m_dragOffset; // a view's drag so far, mm
  bool m_dragMoved = false;
  // An annotation's drag that started on its tip (a datum's triangle, a
  // frame's arrow; mitcad#1295).
  bool m_dragTip = false;
  QString m_loggedPlaces;
  QString m_loggedAnnotations;
  // The views' phantom lines as last logged (mitcad#2113).
  QString m_loggedPhantom;
  // A dimension's snapped place while it is placed, or its snapped drag
  // (mitcad#1173), and the hint shown beside it.
  bool m_snapped = false;
  QPointF m_snapAt;
  bool m_dragSnapped = false;
  QPointF m_dragSnap;
  // Snap to Grid (mitcad#4137): the grid shown and its step, and where a
  // view dragged alone snaps.
  bool m_gridShown = false;
  double m_gridStep = 5.0;
  bool m_viewDragSnapped = false;
  QPointF m_viewDragSnap;
  QJsonObject m_draggedCallout; // model's group and box in sheet millimetres
  QString m_snapHint;
  Qt::KeyboardModifiers m_releaseModifiers;
  // The last right press (mitcad#1404): whether a tool was picking then,
  // and where (widget px). Its release, moved at most 4 px, is the tool's
  // Esc, and its context menu (on Windows after the release) is none.
  bool m_rightPressTool = false;
  QPointF m_rightPressAt;

  // A press held still for the pick list (setPickHold, mitcad#3190): the
  // question, the timer that waits for the hold, where the press is
  // (widget px), whether it is still waited for, and whether the press
  // opened a list (its moves and release are the list's).
  void armHold(const QPointF& position);
  void disarmHold();
  void holdStill();
  std::function<bool(int, const QPointF&, const QPoint&)> m_pickHold;
  std::function<bool(int, const QPointF&, const QPoint&)> m_toolMenu; // setToolMenu, mitcad#4285
  std::function<bool()> m_middleClick;                                // setMiddleClick, mitcad#5674
  QPointF m_middlePressAt;                                            // widget px
  QTimer* m_holdTimer = nullptr;
  QPointF m_holdAt;
  bool m_holdArmed = false;
  bool m_holdTaken = false;

  // A 3D mouse's motion (mitcad#3132): its rates (pan and zoom only) and
  // mode, the frames' timer, clock and pacing (view/SpaceMouseTiming.hpp),
  // what the motion did so far for its log line, and the wheel ignored
  // during it (mitcad#1981).
  void endSpaceMouse();
  std::int64_t spaceMouseNow();
  SpaceMouseRates m_spaceMouse;
  SpaceMouseMode m_spaceMouseMode = SpaceMouseMode::Object;
  QTimer* m_spaceMouseTimer = nullptr;
  QElapsedTimer m_spaceMouseClock;
  SpaceMouseFramePacer m_spaceMousePacer;
  int m_spaceMouseFrames = 0;
  double m_spaceMousePanned = 0.0; // view heights
  double m_spaceMouseStartZoom = 1.0;
  SpaceMouseWheelGuard m_spaceMouseWheel;
  QElapsedTimer m_spaceMouseWheelClock;
  // Reverse the zoom direction, read at each wheel event (mitcad#5407),
  // and the value logged last (none yet: nothing logged).
  std::function<bool()> m_reverseZoom;
  std::optional<bool> m_loggedReverseZoom;

  // 2D drafting snaps (setDraftHooks, mitcad#4738) and whether the left
  // press was theirs.
  DraftHooks m_draftHooks;
  bool m_draftPressed = false;
  // Whether a drafting command runs (mitcad#7453), not while the title
  // block editor is on.
  bool draftRuns() const { return m_blockEditor == nullptr && m_draftHooks.running && m_draftHooks.running(); }
  // setDraftKeyTarget, and whether a key is text for it now.
  QPointer<QWidget> m_draftKeyTarget;
  bool typedForDraft(const QKeyEvent* key) const;
  // Whether a handle of what the sheet has selected (a table's border, a
  // drawn item's end or corner, a section's line's) is under a sheet point:
  // it goes before a drafting entity there.
  bool ownHandleAt(const QPointF& sheet) const;
  // Shift or Alt pressed or let go: a drafting command's point, or what is
  // dragged, asked again where the pointer is.
  void askDraftSnap(Qt::KeyboardModifiers modifiers);

  // 2D drafting over the sheet (mitcad#4737, setDraftingOverlay).
  std::function<void(QPainter&, const QTransform&, double)> m_draftingOverlay;

  // The paper's color and what the sheet lies on (setDraftBackgrounds,
  // mitcad#5227).
  QColor m_paper = QColor(Qt::white);
  std::optional<QColor> m_surroundings;
};

} // namespace mitcad::drawings
