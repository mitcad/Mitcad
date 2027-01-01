// SPDX-License-Identifier: MIT
#pragma once

// What sketch mode draws over the 3D view: constraint glyphs and
// dimensions (both selectable), the active tool's preview, the snap marker,
// the sketch's axes and origin, the pointer's place and the degrees of
// freedom. Drawn with QPainter in view pixels, so text
// and glyphs keep their size at any zoom. The view draws it itself, in its
// overlay layer, painted with the frame that moves the camera (a
// ViewPaintLayer, mitcad#2296): no widget over the view, which Qt would
// paint and compose again after every frame. The mouse is the view's, and
// the controller asks the overlay what lies under the cursor.

#include <functional>
#include <map>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QFont>
#include <QLineF>
#include <QObject>
#include <QPointF>
#include <QPolygonF>
#include <QRect>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QWidget> // what the files that include this one draw on and over

#include "../framework/LengthUnits.hpp"
#include "DimensionHaloCurves.hpp"
#include "DimensionLabelLook.hpp"
#include "OverlayLayouts.hpp"
#include "PointMarkers.hpp"
#include "SketchLengthText.hpp"
#include "SketchModel.hpp"
#include "SketchView.hpp"

class QFontMetricsF;
class QPainter;

namespace mitcad {
class OcctViewer;
class ViewPaintLayer;
} // namespace mitcad

namespace mitcad::sketch {

class SketchController;
struct ToolPreview;

// A dimension as drawn, in view pixels.
struct DimensionShape {
  std::vector<QLineF> lines;              // extension and dimension lines
  // Angle and arc length arcs; on a curved face (Projection::bend) every
  // line too, bent with the face.
  std::vector<QPolygonF> arcs;
  std::vector<std::pair<QPointF, QPointF>> arrows; // tip and the direction it points to
  QPointF textAt;
  QString text;
  bool valid = false;
  // Its value drawn on the part of its arc in reach, not where it was
  // placed (mitcad#2809, dimensionShape's `reach`).
  bool valueMoved = false;
};

// Maps sketch coordinates to the view.
struct Projection {
  std::function<QPointF(const V2&)> toScreen;
  double pixel = 0.1; // mm per pixel
  // On a sketch's cylindrical or conical face (mitcad#1853, its
  // SketchSurface::step): the longest piece of a dimension's line or arc
  // drawn straight, so that its lines bend with the face as the sketch's
  // curves do (each then one of the shape's `arcs`). 0 on a plane: lines
  // drawn straight.
  double bend = 0.0;
};

// Lays out a dimension of a sketch (a placed one, or one being placed).
// `reach` (view pixels): where a value's middle keeps it readable and
// clickable in the view; an angle whose placed value lies outside it while
// part of its arc is inside draws the value there, on its arc
// (valueInReach, mitcad#2809), and keeps its arc, its side and its placed
// value. None: every value where it was placed.
DimensionShape dimensionShape(const DimensionData& dimension, const SketchModel& model,
                              const Projection& projection, const QString& text,
                              const std::optional<QRectF>& reach = std::nullopt);
// The default place of a dimension's value; a full circle's radius or
// diameter keeps clear of the values already near it in the view
// (mitcad#1673).
V2 defaultTextPosition(const DimensionData& dimension, const SketchModel& model, const Projection& projection);
// What a dimension measures on the current geometry (mm or radians), when
// it can be measured.
std::optional<double> measure(const DimensionData& dimension, const SketchModel& model);

// An angle dimension's corner, where its lines meet, and the unit rays from
// it that bound the sector it measures (mitcad#296): the lines' directions
// (start to end), reversed where its `reverse_a` and `reverse_b` say. One
// stored without them measures the angle closer to its value: with
// `byValue` the sector of that angle nearer to its text, else the
// directions. None for parallel lines.
struct AngleRays {
  V2 corner, da, db;
};
std::optional<AngleRays> angleRays(const DimensionData& dimension, const SketchModel& model, bool byValue = true);

class SketchOverlay : public QObject {
  Q_OBJECT

public:
  struct Hit {
    enum class Kind { None, Constraint, Fixed, Dimension };
    Kind kind = Kind::None;
    QString id; // k3; for Fixed the entity
    // Where the hit is taken (view pixels): the text's or the symbol's box
    // with its reach; the area a tooltip of the hit stays in (mitcad#4105).
    QRectF area;
    // A crowded row's compact mark (mitcad#4575; `id` its first symbol's):
    // the point or curve whose rest it stands for (the row's), and the ids
    // of the row's symbols (a fixed entity's Fix by the entity), which a
    // rest on it reveals. Empty for any other hit.
    QString row;
    QStringList members;
    bool valid() const { return kind != Kind::None; }
  };
  // Where a constraint's symbol is drawn (view pixels), its type and the
  // entity it is drawn at.
  struct GlyphPlace {
    QRectF rect;
    QString type;
    QString entity;
  };

  // Drawn by `view` (a layer of its own, hidden at first).
  SketchOverlay(SketchController& controller, SketchView& view);

  // Drawn by the view or not (as a widget's show and hide): hidden, the
  // next sketch edit logs its axes, highlights and badge again.
  void show();
  void hide();
  bool isVisible() const;
  // How often it was shown or hidden (mitcad#2997): the places
  // SketchController::logView logs are worked out again after a change of
  // it, as hide() lets the next edit log them again.
  quint64 showings() const { return m_showings; }
  // What it draws changed: painted again with the view's next frame.
  void update();
  // The view's area, in view pixels, as it is drawn over.
  QRect rect() const;
  int width() const;
  int height() const;
  // Its text's font (Text size, mitcad#1556).
  const QFont& font() const { return m_font; }

  Hit hitTest(const QPointF& position) const;
  // The dimensions' values and constraint glyphs a window holds (view
  // pixels): wholly inside it, or with `crossing` also those it touches
  // (mitcad#217). Only those shown.
  std::vector<Hit> hitsIn(const QRectF& area, bool crossing) const;
  // Where a dimension's value is drawn.
  QRectF dimensionTextRect(const QString& id) const;
  // Where the last frame drew a running tool's preview dimension's value
  // (the box's centre, view pixels); none when it drew none (mitcad#4792).
  std::optional<QPointF> previewValuePainted() const { return m_previewValue; }
  // The text a dimension shows: its value, "fx:" for an expression or a
  // parameter's name alone (mitcad#7410), parentheses when driven, and its
  // own tolerance (mitcad#8219).
  QString dimensionText(const DimensionData& dimension) const;
  // A dimension's tooltip: its name, its expression, its value in the
  // document's unit and its comment ("d3 = d1 / 2 → 20 mm (Sketch1
  // distance)", mitcad#231).
  QString dimensionTooltip(const DimensionData& dimension) const;
  // An inactive constraint's or dimension's tooltip line (mitcad#721): "Not
  // applied: <why>"; empty for an active one.
  static QString inactiveTooltip(bool active, const QString& reason);
  // The two above for any sketch (mitcad#1772: a shown sketch's dimensions
  // outside sketch mode, ShownDimensions): lengths in the document's unit
  // (`lengthScale` mm per unit, `lengthUnit` its symbol) with `decimals`
  // places (the unit's Sketch length decimal places, mitcad#3401), angles
  // in degrees with `angleStyle` (the design's angle places, four unless
  // chosen, mitcad#3618); `textMode` the palette's Dimension text
  // (SketchController::DimensionText as int: value, name, name = value);
  // `display` the design's display of lengths (mitcad#3252): fractional
  // inches (`2 1/2"`) instead of the unit's decimals.
  static QString dimensionText(const DimensionData& dimension, double lengthScale, int textMode, NumberStyle decimals,
                               LengthDisplay display = LengthDisplay::Decimal,
                               NumberStyle angleStyle = NumberStyle(kAngleDecimals));
  static QString dimensionTooltip(const DimensionData& dimension, double lengthScale, const QString& lengthUnit,
                                  NumberStyle decimals, LengthDisplay display = LengthDisplay::Decimal,
                                  NumberStyle angleStyle = NumberStyle(kAngleDecimals));
  // Where a dimension's value is drawn: its box round `text` at `at` in the
  // overlay's font (`metrics`).
  static QRectF dimensionTextRect(const QFontMetricsF& metrics, const QPointF& at, const QString& text);
  // The halo under a dimension's lines, arcs and arrowheads (mitcad#633):
  // wider strokes in `halo`, the opposite tone of the lines, so that they
  // show over a body's face of their own tone. Painted for all dimensions
  // before any `paintDimension`, so that a halo never cuts another
  // dimension's line.
  static void paintDimensionHalo(QPainter& painter, const DimensionShape& shape, const QColor& halo);
  // A dimension's halo to paint, at its opacity (dimmed behind a body,
  // mitcad#1762).
  struct HaloItem {
    const DimensionShape* shape = nullptr;
    double opacity = 1.0;
  };
  // Where the halos of `halos` reach (view pixels).
  static QRectF dimensionHalosBounds(const std::vector<HaloItem>& halos);
  // The curves of `model` as the view draws them (mitcad#4948): their
  // paths through `projection` and their widths (Projected line width for a
  // projected curve, mitcad#4536; the custom width of fully constrained
  // curves where that style is on, mitcad#3201; else the plain width), of
  // those that come near `area` (view pixels). Not a line standing for a
  // sketch axis, which the overlay draws itself, nor a body edge a tool can
  // pick (mitcad#7744), which is no curve of the sketch.
  static std::vector<CurveStroke> curveStrokes(const SketchModel& model, const Projection& projection,
                                               const SketchView& viewer, const QRectF& area);
  // The halos of `halos` as paintDimensionHalo paints them, each one that
  // reaches a curve of `curves` kept off the curves' strokes
  // (mitcad#4948, DimensionHaloCurves.hpp), so that a sketch curve stays
  // visible in its own colour under a dimension's line; `view` is the
  // view's rectangle (view pixels). Returns how many reached a curve.
  static int paintDimensionHalos(QPainter& painter, const std::vector<HaloItem>& halos, const QColor& halo,
                                 const std::vector<CurveStroke>& curves, const QRectF& view);
  // `look`: the value's text, box and frame (mitcad#6956); `lines`: the
  // dimension and extension lines and arrows, light on a dark background.
  static void paintDimension(QPainter& painter, const DimensionShape& shape, const QRectF& textRect,
                             const DimensionLabelLook& look, const QColor& lines, bool inactive = false);
  // Its lines and arrows alone, without its value: a drawing tool's value
  // field moved off its dimension (mitcad#4283).
  static void paintDimensionLines(QPainter& painter, const DimensionShape& shape, const QColor& lines,
                                  bool inactive = false);
  // A dimension's value's colour and its lines' as sketch mode draws it
  // unselected: driven ones and inactive ones in their own styles, `hovered`
  // in the hover's colour; the lines light on a `dark` background.
  static std::pair<QColor, QColor> dimensionColors(bool driven, bool inactive, bool hovered, bool dark);
  // Where every shown constraint symbol is drawn, with its constraint's id,
  // in the order they are laid out: a constraint drawn at two entities (a
  // parallel's two lines) has two (mitcad#1594), its first one first.
  std::vector<std::pair<QString, GlyphPlace>> constraintGlyphPlaces() const;
  // Every shown symbol's bounds, including repeated constraints and fixed
  // entities, as used by painting and picking.
  std::vector<QRectF> constraintGlyphBounds() const;
  // Every symbol and value drawn now (view pixels), as painting and
  // picking take them: what a click at its middle should pick, and whether
  // the hover reveals it (mitcad#3707, for the UI tests).
  struct DrawnAnnotation {
    Hit hit;
    QRectF rect;
    bool revealed = false;
  };
  std::vector<DrawnAnnotation> drawnAnnotations() const;
  // How often the dimensions and the symbols were laid out since it was
  // made, and what the kept layout (laidOut) has other than one worked out
  // now, empty when they agree (mitcad#6625, for the UI tests): a key that
  // leaves out something the places come from shows here.
  OverlayLayoutCounts layoutCounts() const { return m_layouts->counts(); }
  QString layoutDifference() const;
  // The crowded rows collapsed into a compact mark (mitcad#4575), in the
  // order they are laid out: where the mark is drawn with its frame (view
  // pixels), the point or curve of its row and its symbols' ids. Laid out
  // whatever Show constraints says; drawn while it is on.
  struct CompactMark {
    QRectF rect;
    QString entity;
    QStringList members;
  };
  std::vector<CompactMark> compactMarks() const;
  // Where every fixed point's or curve's Fix symbol is laid out, with the
  // entity's id, in the order they are laid out (a collapsed row's where
  // its reveal draws it, not its compact mark), for the UI tests
  // (mitcad#5820).
  std::vector<std::pair<QString, QRectF>> fixGlyphPlaces() const;
  // The symbol filter's types (symbolFilterType) of every symbol the
  // sketch has, whatever the Sketch Palette shows: the types its filter
  // lists (mitcad#3239), "fix" among them when a fixed point or curve has
  // its symbol. In the order the symbols are laid out.
  QStringList symbolTypes() const;
  // How many symbols of each of those types are drawn (none with Show
  // constraints off), for the log.
  std::map<QString, int> shownSymbols() const;
  // Logs "Sketch inactive drawn: k5 constraint, k7 dimension" when what is
  // drawn inactive changes, for the UI tests (mitcad#721).
  void logInactive();
  // Logs "Sketch dimensions of the preview: k9 in #266ee8" when it changes,
  // for the UI tests (mitcad#6690): the dimensions a command's applied
  // preview made and the colour they are drawn in, or "none". Called at each
  // reload of the sketch: OK ends the preview with one, without a pick, a
  // selection or a hover that changes.
  void logPreviewedDimensions();
  // Logs "Sketch dimension halos: <count> dark|light" when it changes, for
  // the UI tests (mitcad#633). Called when the overlay paints, when the
  // background's tone changes and when the sketch's edit starts: a session
  // without a desktop (Windows session 0) may never paint it.
  void logDimensionHalos();
  // Logs "Sketch dimensions on its face: 2 drawn, 6 line(s) laid onto it,
  // 0 straight, 2 bent with it" (laid pieces more than a pixel off the
  // straight line between their ends) when it changes, for the UI tests
  // (mitcad#1853): a sketch on a cylindrical or conical face draws its
  // dimensions' lines on the face, as its curves. Nothing for a sketch on a
  // plane. Called with the other logs of a reload and of the view, also
  // where the view never paints (Windows session 0).
  void logDimensionsOnFace();
  // Logs "Sketch axes drawn: origin at x,y in the view; x axis x,y to x,y;
  // y axis x,y to x,y" (window coordinates; "outside the view", "none")
  // when what paintAxes draws changes, for the UI tests (mitcad#739: the
  // sketch draws its origin and axes whatever the Origin folder's light
  // bulb says). Called with the "Sketch view" line (SketchController::
  // logView), once the camera rests: not at each frame of a navigation
  // (mitcad#2296).
  void logAxes();
  // Logs "Sketch overlay: point markers over highlights; 1 curve, 0 points
  // highlighted, 3 markers over them" when it changes, for the UI tests
  // (mitcad#946): the highlights of the selection, picks and hover and the
  // point markers painted over them. Called when the overlay paints and
  // when the selection or the hover changes, as a session without a
  // desktop may never paint it.
  void logHighlights();
  // The points and curves of the constraint symbol hovered now
  // (mitcad#5820, GitHub mitcad/Mitcad#1821; SymbolHover.hpp): of the
  // controller's hovered symbol (its symbol under the pointer, its row in
  // the step list, a Sketch Palette notice about it) the geometry it holds,
  // painted in the hover's colour with the hover's highlights. None while a
  // tool runs or a command's panel takes the view's input, for a dimension,
  // and no projected geometry while the Sketch Palette's filter hides it.
  QStringList symbolHoverEntities() const;
  // Logs "Sketch symbol hover: k12 shows c5 c7 in #e040e0" (or "Sketch
  // symbol hover: none") when it changes, for the UI tests: called when the
  // hovered symbol changes and with logHighlights.
  void logSymbolHover();
  // Logs "Sketch badge '<text>' at x,y WxH, pointer place x,y WxH, view
  // x,y WxH" (window coordinates; the pointer's place as it is kept free
  // above the badge, also while the pointer is outside the view) when it
  // changes, for the UI tests (mitcad#1756: clear of the floating cards),
  // and "Sketch badge middle at x,y", where a click on it is (mitcad#2026).
  void logBadge(const QString& status, const QRect& badge, const QRect& place);
  // In a window Qt never exposes, which never paints the overlay (Windows
  // session 0, mitcad#1787): places the badge as the paint would, gives the
  // view the room it takes (the navigation bar keeps right of it) and logs
  // it. Nothing in an exposed window, where the paint does it.
  void placeBadge();
  // Whether a place in the view (view pixels) is on the degrees of freedom
  // badge: a click there is Show Unconstrained (mitcad#2026). The overlay
  // stays transparent to the mouse; the controller asks it.
  bool badgeAt(const QPointF& position) const;

private:
  // Paints it, in view pixels (the view's frame, ViewPaintLayer).
  void paint(QPainter& painter);
  struct Glyph {
    QString constraint; // k3, or empty for a fixed entity
    QString entity;     // what it is drawn at
    QString type;       // constraint type, or "fix"
    QRectF rect;
    bool inactive = false; // an inactive constraint's (mitcad#721), drawn pink
    // A place of its own instead of beside `entity`: a Perpendicular with a
    // circle or an arc, where the curves meet (mitcad#2114).
    std::optional<V2> at;
    // The first symbol of a row carries its leader when the row moves far.
    std::optional<QLineF> leader = std::nullopt;
    // A crowded row that found no place near its point or curve, collapsed
    // (mitcad#4575): its first symbol drawn once more nearby in a square
    // frame (`mark`, with the row's symbols' ids in `members`), and the
    // row's symbols (`collapsed`) drawn where the row was displaced only
    // while the row is revealed. `row`: the row's point or curve.
    bool mark = false;
    bool collapsed = false;
    QString row = QString();
    QStringList members = QStringList();
    // A collapsed row's first symbol: the leader from its mark, drawn
    // instead of `leader` while the mark is.
    std::optional<QLineF> markLeader = std::nullopt;
  };
  struct DimensionLayout {
    QString id;
    DimensionShape shape;
    QRectF textRect;
  };
  // The status badge and the pointer's place above it, as the overlay
  // draws them (view pixels); with Show viewport size (mitcad#3234) the
  // view's size between them. Every row shown is as wide as the widest
  // (mitcad#4493); the badge's rectangle is also where a click is its.
  struct BadgeLayout {
    QString status;
    bool conflict = false; // the badge's outline in the error's color
    QString pointer; // empty: no place drawn
    QRectF badge;
    QRectF place;
    QString size; // empty: Show viewport size is off, no row for it
    QRectF sizePlace;
    int room = 0; // the view's badge width (OcctViewer::setBadgeWidth)
  };
  BadgeLayout badgeLayout() const;
  // The viewport size's text (mitcad#3234), "view 120.00 × 80.00 mm", with
  // "at the target depth" in perspective; `width` and `height` as shown.
  QString viewportSizeText(const QString& width, const QString& height) const;
  // Logs "Sketch viewport size '<text>' at x,y WxH, extent W x H mm
  // orthographic|perspective, per pixel a x b, sketch pixel c" (window
  // coordinates; the extent in mm whatever the design's unit, per pixel
  // the extent over the view's width and height in pixels, the sketch's
  // own pixel() beside it), or "Sketch viewport size hidden", when it
  // changes, for the UI tests (mitcad#3234). Not while the view is
  // navigated: once it rests.
  void logViewportSize(const BadgeLayout& layout);

  // The sketch's origin and its x and y axes as paintAxes draws them, in
  // view pixels: each axis a line across the view from its negative to its
  // positive end, none when the plane is seen edge on or the axis misses
  // the view.
  struct AxesShape {
    QPointF origin;
    std::optional<QLineF> x;
    std::optional<QLineF> y;
    // In a view that leaves parts out (mitcad#6318) the axes in the pieces
    // shown (then `x` and `y` are the last ones of them), and whether the
    // origin is.
    std::vector<QLineF> xPieces;
    std::vector<QLineF> yPieces;
    bool originShown = true;
  };

  Projection projection() const;
  AxesShape axesShape() const;
  // The dimensions and symbols as laid out for the camera, the sketch and
  // the options as they are now (mitcad#6625): kept while none of them
  // changes, so a pointer move's hit test, the paint after it, the places
  // and the logs share one. Everything here that reads places takes them
  // from it; hold it while reading its parts.
  using Layouts = OverlayLayouts<DimensionLayout, Glyph>;
  std::shared_ptr<Layouts::Layout> laidOut() const;
  OverlayLayoutKey layoutKey() const;
  // The symbols laid out in view pixels, those the Sketch Palette's symbol
  // filter shows (mitcad#3239), beside the dimensions already laid out
  // (`laidOutDimensions`: every value that can be drawn, also while Show
  // dimensions hides them, mitcad#3707), which the rows keep clear of;
  // glyphEntries: every symbol, not yet laid out. Worked out anew: laidOut()
  // has the kept ones.
  std::vector<Glyph> layOutGlyphs(const std::vector<DimensionLayout>& laidOutDimensions) const;
  std::vector<Glyph> glyphEntries() const;
  // A sketch point's place, or a curve as a polyline, in view pixels.
  std::vector<QPointF> entityOutline(const QString& entity) const;
  // The place of a curve nearest `t` that the view shows (`t` itself where
  // it leaves nothing out); none when it shows nothing of the curve.
  std::optional<double> shownParameter(const CurveData& c, double t) const;
  // The dimensions laid out anew, as layOutGlyphs.
  std::vector<DimensionLayout> layOutDimensions() const;
  QRectF textRect(const QPointF& at, const QString& text) const;
  // The sketch's x and y axes across the view, its origin, and the design
  // origin's place when the sketch's origin is elsewhere (mitcad#254).
  void paintAxes(QPainter& painter) const;
  // Whether the sketch's "x" or "y" axis is drawn while the Sketch
  // Palette's Show axes is off (mitcad#4352): while it is under the
  // pointer, a drawing tool snaps onto it, a tool has picked it, a
  // command's input holds it or it is selected.
  bool axisRevealed(const QString& axis) const;
  // `conflicted`: it blocks a refused edit (mitcad#1566), in the error's
  // colours unless selected or hovered.
  void paintGlyph(QPainter& painter, const Glyph& glyph, bool selected, bool hovered,
                  bool conflicted = false) const;
  void paintPreview(QPainter& painter, const ToolPreview& preview) const;
  // A tool preview's dimension's halo, kept off the curves of `model` (the
  // preview's sketch; mitcad#4948).
  void paintPreviewHalo(QPainter& painter, const DimensionShape& shape, const SketchModel& model) const;
  void paintSnap(QPainter& painter) const;
  // A running tool's badges beside the view's arrow when Sketch precision
  // cross is off (mitcad#4442, framework/Cursors.hpp paintPointerBadges).
  void paintPointerBadges(QPainter& painter) const;
  // The Curvature comb option's combs (mitcad#2520): the teeth and their
  // envelope in the inspection's colour, each inflection point a ring.
  void paintCurvatureComb(QPainter& painter) const;
  // The tangent handles of the selected fit point splines (mitcad#2627).
  void paintSplineHandles(QPainter& painter) const;
  // Show Open Ends' marks (mitcad#5753): a hollow square in SketchOpenEnd
  // round each of the model's open ends, over the curves and their point
  // markers, which show and are picked through it, and a hollow circle of
  // the same size round each end that touches a curve but is not attached
  // (mitcad#7657). Logged when what it draws changes ("Sketch open ends
  // drawn: 6 on a light background", "Sketch touching ends drawn: 1 on a
  // light background").
  void paintOpenEnds(QPainter& painter);
  // The control polygons of the control point splines (mitcad#4358): thin
  // dashed lines between each one's control points in its curve's colour
  // dimmed, while the sketch is edited. Logged when they change ("Sketch
  // control polygons: c5 (0, 0) (10, 5) …"). The tools that take segments
  // pick them (mitcad#4706): a segment picked or under the pointer is
  // drawn solid in the selection or hover color, logged as "Sketch control
  // polygon segments shown: c5:p1-p2 picked; c5:p2-p3 hover".
  void paintControlPolygons(QPainter& painter);
  // What a command's panel shows in the sketch (mitcad#1563): the points
  // its inputs picked with the sketch's snaps (Point to Point's, joined
  // from the first to the second), its handle (Move/Copy's arrow pair)
  // and the snap of either.
  void paintCommandPicks(QPainter& painter) const;
  // What highlightLayers gives to paint: the entities drawn as strokes
  // (curves, lines, axes) and as balls (points), the plain point markers
  // over them, and whether they are painted after the strokes.
  struct HighlightSummary {
    int curves = 0;
    int points = 0;
    int markers = 0;
    bool markersOver = false;
    // The highlighted sketch curves' line types, once per curve
    // ("solid", "dashed", "dash-dot"; mitcad#1619).
    QStringList curveLines;
    // The strokes of dashed and dash-dot curves painted as the view's
    // pieces of the curve (mitcad#3076), and how many pieces.
    int laidStrokes = 0;
    int laidPieces = 0;
  };
  // The highlights with no tool or a picking tool running: the selection's
  // curves and points, the axes a command's input holds, a tool's picks and
  // the hover, each in its colour, later ones over earlier ones.
  std::vector<std::pair<QString, QColor>> idleHighlights() const;
  // The hover's highlights alone (its block instance's members too), the
  // last of idleHighlights; painted again over a tool's dimension preview
  // (mitcad#4792).
  std::vector<std::pair<QString, QColor>> hoverHighlights() const;
  // Show › Unconstrained's highlights (mitcad#5804), the first of
  // idleHighlights: the curves and points that are not fully constrained
  // while the option is on, the points only while Show points is on; and
  // their colour (sketchUnconstrainedHighlight, see-through).
  QStringList unconstrainedHighlights() const;
  QColor unconstrainedColor() const;
  // The colour a picking tool's accepted picks are painted in (mitcad#3648).
  QColor pickedColor() const;
  // Sketch entities (and body geometry as sketch entities, mitcad#256)
  // highlighted, in view pixels: a curve's or an axis's 4 px line, a
  // point's ball, and the plain markers of the highlighted curves' points,
  // which paintHighlightLayers (sketch/PointMarkers.hpp) paints over the
  // lines (mitcad#946).
  HighlightLayers highlightLayers(const std::vector<std::pair<QString, QColor>>& entities,
                                  HighlightSummary* summary) const;
  void paintHighlights(QPainter& painter, const std::vector<std::pair<QString, QColor>>& entities) const;
  void logHighlightSummary(const HighlightSummary& summary);
  // An equal spacing's anchors joined in order and numbered (mitcad#221).
  void paintChain(QPainter& painter, const QStringList& anchors, const QColor& color) const;
  bool isSelected(const QString& kind, const QString& id) const;
  // Whether the dimension or constraint symbol `key` drawn at `at` (view
  // pixels) lies behind a body seen from the camera (mitcad#1762): the
  // point of the sketch plane under it is not in sight
  // (OcctViewer::inSight). Kept per item while the camera moves or
  // geometry is dragged, and found again once the camera rests, when the
  // bodies change, or where the item moved.
  bool behindBodies(const QString& key, const QPointF& at);
  // The camera as the items' sight was last found with.
  QString cameraKey() const;
  // Logs "Sketch overlay through the bodies: <n> dimension(s), <m>
  // constraint symbol(s) dimmed" when it changes (for the UI tests).
  void logThrough(int dimensions, int glyphs);
  // logDimensionHalos with the dimensions the paint laid out (`count`), not
  // laid out once more for the line (mitcad#2997). And the labels' own
  // tone, "Sketch dimension labels: 2 dark, #e6e8ec on #1f2024", as a plain
  // one is drawn (mitcad#6956).
  void logDimensionHaloCount(std::size_t count);
  // Logs "Sketch dimension halos off curves: <clipped> of <count>,
  // projected curves <w> px" when it changes, for the UI tests
  // (mitcad#4948): of the halos the paint drew, how many reached a sketch
  // curve and were kept off it, and the projected curves' width (logical
  // pixels) the curves were kept clear at.
  void logDimensionHalosOffCurves(std::size_t count, int clipped);
  // The hover's reveal (mitcad#3205, SketchController::revealedEntity):
  // whether a symbol or dimension belongs to the curve or point the
  // pointer rests on, and whether it is drawn and picked (its kind shown,
  // or revealed).
  bool glyphRevealed(const Glyph& g) const;
  bool glyphShown(const Glyph& g) const;
  // Of `laidOut` (layOutGlyphs), those drawn and picked now (mitcad#4575): each
  // glyphShown, but a collapsed row's mark while Show constraints is on,
  // and its symbols only while one of them is drawn on its own (revealed,
  // by the step list, a snap's alignment), then all of them while Show
  // constraints is on.
  std::vector<Glyph> shownGlyphs(std::vector<Glyph> laidOut) const;
  // Where a symbol is drawn with its frame (a compact mark's is wider), and
  // where a click takes it.
  static QRectF glyphBounds(const Glyph& g);
  static QRectF glyphPickArea(const Glyph& g);
  // A symbol's hit (its constraint, or a fixed entity's Fix; a compact
  // mark's with its row).
  static Hit glyphHit(const Glyph& g);
  bool dimensionShown(const QString& id) const;
  // Logs "Sketch hover reveal drawn for <entity>: <n> dimension(s), <m> constraint
  // symbol(s); highlighted <ids>" while a reveal is drawn, and "none" once
  // it ends (for the UI tests).
  void logRevealDrawn(int dimensions, int glyphs, const QStringList& highlighted);
  // Logs the symbols drawn only because the step list reveals their
  // constraints (mitcad#3647), when that changed.
  void logStepRevealDrawn(const std::vector<Glyph>& drawn);

  SketchController& m_c;
  SketchView& m_view;
  std::unique_ptr<SketchViewLayer> m_layer; // what the view draws it in
  std::unique_ptr<Layouts> m_layouts;       // laidOut()
  QFont m_font;
  // The badge's room last given to the view (OcctViewer::setBadgeWidth).
  int m_badgeRoom = 0;
  // The badge block (the badge, the pointer's place and the view's size)
  // last given to the view, which a moved orientation cube keeps off
  // (OcctViewer::setBadgeArea, mitcad#3347).
  QRect m_badgeArea;
  // The items' sight (behindBodies): where each was drawn and whether it
  // lay behind a body; the camera it was found for, and the wait for the
  // camera to rest.
  std::map<QString, std::pair<QPointF, bool>> m_behind;
  QString m_sightCamera;
  QTimer m_sightTimer;
  // The last "Sketch overlay through the bodies:" line logged.
  QString m_loggedThrough;
  // The last "Sketch dimension halos:" line logged (for UI tests).
  QString m_loggedDimensionHalos;
  QString m_loggedDimensionLabels;
  // The last "Sketch dimension halos off curves:" line logged (mitcad#4948).
  QString m_loggedHalosOffCurves;
  // The last "Sketch dimensions on its face:" line logged (mitcad#1853).
  QString m_loggedDimensionsOnFace;
  // The last "Sketch inactive drawn:" line logged (mitcad#721).
  QString m_loggedInactive;
  // The last "Sketch hidden axes drawn:" line logged by paintAxes, which
  // is const (mitcad#4352); empty while Show axes is on.
  mutable QString m_loggedHiddenAxes;
  // The last "Sketch axes drawn:" line logged (mitcad#739); cleared when
  // the overlay hides, so that every sketch edit logs it again.
  QString m_loggedAxes;
  // The last "Sketch overlay:" line logged (mitcad#946).
  QString m_loggedHighlights;
  QString m_loggedHover; // "Sketch overlay hover:" (mitcad#3270)
  QString m_loggedPicks; // "Sketch overlay picks:" (mitcad#3648)
  QString m_loggedUnconstrained; // "Sketch overlay unconstrained:" (mitcad#5804)
  QString m_loggedPreviewed = QStringLiteral("none"); // "Sketch dimensions of the preview:" (mitcad#6690)
  // The last "Sketch overlay lines:" line logged (mitcad#1619).
  QString m_loggedHighlightLines;
  QString m_loggedLaidDashes; // "Sketch overlay laid dashes:" (mitcad#3076)
  // The last "Sketch overlay highlight look:" line logged (mitcad#1803).
  QString m_loggedHighlightLook;
  // The last "Sketch overlay hover color:" line logged (mitcad#3270).
  QString m_loggedHoverColor;
  // The last "Sketch badge" line logged (mitcad#1756); cleared when the
  // overlay hides.
  QString m_loggedBadge;
  // Preferences › Sketch › Show viewport size (mitcad#3234): read when a
  // sketch opens, changed by SketchPreferenceNotifier while it is open.
  bool m_showViewportSize = false;
  // The last "Sketch viewport size" line logged; cleared when the overlay
  // hides.
  QString m_loggedViewportSize;
  QString m_loggedReadoutPaint; // "Sketch readouts painted:" (mitcad#4543).
  // showings() (mitcad#2997).
  quint64 m_showings = 0;
  // The last "Sketch hover reveal drawn:" line logged (mitcad#3205).
  QString m_loggedRevealDrawn;
  QString m_loggedStepRevealDrawn;
  // The last "Sketch control polygons:" line logged (mitcad#4358).
  QString m_loggedControlPolygons;
  // The last "Sketch control polygon segments shown:" line (mitcad#4706).
  QString m_loggedSegments;
  // Where the last frame drew a running tool's dimension value (the box's
  // centre, view pixels; previewValuePainted, mitcad#4792): paintPreview is
  // const.
  mutable std::optional<QPointF> m_previewValue;
  // The last "Sketch overlay hover over the preview:" line logged
  // (mitcad#4792).
  QString m_loggedHoverOverPreview;
  // The last "Sketch open ends drawn:" line logged (mitcad#5753).
  QString m_loggedOpenEnds;
  // The last "Sketch touching ends drawn:" line logged (mitcad#7657).
  QString m_loggedTouchingEnds;
  // The last "Sketch symbol hover:" line logged (mitcad#5820).
  QString m_loggedSymbolHover = QStringLiteral("none");
};

} // namespace mitcad::sketch
