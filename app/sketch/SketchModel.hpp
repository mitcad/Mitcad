// SPDX-License-Identifier: MIT
#pragma once

// The sketch being edited as the model's `sketch` query describes it
// (core/model-api/src/reference/sketch-geometry.md, "Sketch commands (S1)"): solved points
// and curves, constraints, dimensions and status, in sketch coordinates.

#include <optional>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>
#include <QString>
#include <QStringList>

#include "IdIndex.hpp"
#include "SketchGeometry.hpp"
#include "SketchSurface.hpp"
#include "mitcad/geometry/profile.hpp"

namespace mitcad {
struct SelectionItem;
}

namespace mitcad::sketch {

struct PointData {
  QString id; // p3
  V2 at;
  bool fixed = false;
  bool construction = false;
  bool reference = false;   // projected
  bool constrained = false; // fully constrained
  bool derived = false;     // computed by a derived offset (P4)
  QString axis;             // "x" or "y": the far end of an axis line (mitcad#500)
};

// A fit point's tangent handle of a fit point spline (mitcad#2627), as
// the model's sketch query lists them: where the point is, the tips before
// and after it (an open spline's ends have one), whether the point has a
// tangent of its own, and what a drag of a tip changes: "free" (direction
// and length), "length" (a tangency holds the direction), "held" (a
// smooth join holds it: no drag).
struct SplineHandle {
  QString point;
  V2 at;
  std::optional<V2> before;
  std::optional<V2> after;
  bool own = false;
  QString drag;
};

struct CurveData {
  QString id;   // c4
  QString type; // line, circle, arc, ellipse, elliptical_arc, spline, fitted_spline, conic
  Curve2 curve;
  QString start, end, center; // point ids, where the curve has them
  // A conic (mitcad#2236): its shoulder point, where its end tangents
  // meet, its Rho, and the expression of the parameter Rho follows (empty:
  // a plain number).
  QString apex;
  double rho = 0.5;
  QString rhoExpression;
  QStringList points;         // every point it refers to
  // A closed fitted spline (mitcad#783): no start or end, its points listed
  // once.
  bool closed = false;
  bool construction = false;
  bool centerline = false;
  bool fixed = false;
  bool reference = false;
  bool constrained = false;
  // "x" or "y": the line that stands for a sketch axis (mitcad#500), which
  // the overlay draws across the view instead.
  QString axis;
  // A fit point spline's tangent handles, one per fit point (mitcad#2627).
  std::vector<SplineHandle> handles;

  bool isLine() const { return type == QStringLiteral("line"); }
  bool isCircle() const { return type == QStringLiteral("circle"); }
  bool isArc() const { return type == QStringLiteral("arc"); }
  bool isCircular() const { return isCircle() || isArc(); }
  bool isEllipse() const {
    return type == QStringLiteral("ellipse") || type == QStringLiteral("elliptical_arc");
  }
  bool isSpline() const {
    return type == QStringLiteral("spline") || type == QStringLiteral("fitted_spline");
  }
  bool isConic() const { return type == QStringLiteral("conic"); }
};

struct ConstraintData {
  QString id; // k2
  QString type;
  QJsonObject json; // the definition's fields
  QStringList refs; // the entities, in the definition's order (an equal spacing's anchors)
  // Whether the solve applies it (mitcad#721): an inactive one is kept and
  // drawn, but constrains nothing until it is activated; `inactiveReason`
  // says why when something did ("not met in the imported file").
  bool active = true;
  QString inactiveReason;
  // Whether a coincident holds the tip of a Fit Point Spline's tangent
  // handle (`c4:p3:after`, mitcad#6707): `refs` then lists the handle's
  // spline and fit point, which lie on nothing by it.
  bool holdsTip() const {
    for (const char* field : {"point", "entity"}) {
      const QString held = json.value(QLatin1String(field)).toString();
      if (held.endsWith(QStringLiteral(":after")) || held.endsWith(QStringLiteral(":before"))) {
        return true;
      }
    }
    return false;
  }
};

// A point where the ends of two or more curves meet (the `sketch` query's
// `joints`, mitcad#5551): drawn with a Coincident symbol, selected as
// "joint:<point>", whose Delete separates the curves (`sketch.separate_point`).
struct JointData {
  QString id;         // its point, p3
  QStringList curves; // in the sketch's order; the first keeps the point
};

// An end of a profile curve that no other profile curve meets (the
// `sketch` query's `open_ends`, mitcad#5753): Show Open Ends marks it and
// counts it. Found by the model with the regions, never again here. Also a
// join where a closed outline is lost to the regions (`loop_break`,
// mitcad#7298), marked and counted the same.
struct OpenEndData {
  QString curve; // the curve that ends there, c3
  V2 at;         // its end, in sketch coordinates
};

// A joint's Coincident symbol as a selection item's name: "joint:p3".
inline QString jointItem(const QString& point) { return QStringLiteral("joint:") + point; }
// The point of a joint's selection item name, empty for any other name.
inline QString jointPoint(const QString& name) {
  return name.startsWith(QStringLiteral("joint:")) ? name.mid(6) : QString();
}

struct DimensionData {
  QString id; // k5
  QString type;
  QJsonObject json;
  QStringList refs;
  bool driven = false;
  // Inactive (mitcad#721): it keeps its value but drives nothing.
  bool active = true;
  QString inactiveReason;
  QString parameter;  // a driving dimension's parameter or a driven one's reference (d3)
  QString expression; // its expression ("d1 / 2")
  // Its value is a parameter's name alone (mitcad#7410, the
  // `parameter_link` of the `sketch` query): a user parameter's, or one
  // another dimension has too. `expression` is then that parameter's.
  bool parameterLink = false;
  QString comment;    // its parameter's comment ("Sketch1 distance")
  double measured = 0.0; // mm or radians
  std::optional<V2> text; // where its value is shown, when placed
  // A drawing tool's angular sector, preserving signed/reflex input.
  // Transient preview data only; never read from or written to a sketch.
  std::optional<double> previewSweep;
  // Which limit of its parameter changed the value ("min", "max", "step";
  // empty when none did) and the model's words for it (mitcad#665).
  QString limited;
  QString limitMessage;
  // A distance dimension of an offset (mitcad#3468, the `offset_label` of
  // the `sketch` query): the offset whose distance it shows ("k12"; empty
  // for any other dimension) and its rank among that distance's dimensions,
  // 0 the label (SketchModel::drawnDimensions).
  QString offsetLabel;
  int offsetRank = 0;
  // Its own tolerance in words, in the design's unit, as the model's
  // annotations write it ("±0.1", "h6", limits as the two sizes;
  // mitcad#8219, the `tolerance_text` of the `sketch` query); empty
  // without one. `json` has the `tolerance` itself.
  QString toleranceText;
  bool toleranceLimits = false; // the text stands in the value's place

  // The distance label of an offset of an ellipse, a spline or another such
  // offset (mitcad#7206, the `derived_offset_labels` of the `sketch` query):
  // no dimension of the sketch. Its id is the offset's, `refs` its source
  // and copy, and `json` has where it stands (`from`, `to`). It is shown,
  // picked and edited as an offset's label; nothing of it can be deleted,
  // deactivated, made driven or placed elsewhere.
  bool isDerivedOffset() const { return type == QStringLiteral("derived_offset"); }
  // Its value is an angle (an arc's sweep, mitcad#3389, a spline handle's,
  // mitcad#3619, and a control polygon segment's, mitcad#4706, too).
  bool isAngle() const {
    return type == QStringLiteral("angle") || type == QStringLiteral("arc_angle") ||
           type == QStringLiteral("handle_angle") || type == QStringLiteral("segment_angle");
  }
  bool isAxisDistance() const {
    return type == QStringLiteral("horizontal_distance") || type == QStringLiteral("vertical_distance");
  }
};

struct TextData {
  QString id; // t5
  QString text;
  V2 at;              // the anchor: the start of the first line's baseline
  double height = 5.0; // mm (the font size)
  double angle = 0.0;  // from the sketch x axis
  QString font;        // empty: the bundled font
  bool bold = false;
  bool italic = false;
  QString align = QStringLiteral("left");      // left, center, right
  QString valign = QStringLiteral("baseline"); // baseline, bottom, middle, top
  double spacing = 0.0;                         // percent
  QStringList frame;   // the frame's corner points (a text in a frame)
  QString path;        // the curve a text runs along
  bool above = true;
  // Which height of the text is on its path (mitcad#5231): the path's
  // valign, else baseline (above) or top.
  QString pathValign = QStringLiteral("baseline");
  bool fit = false;
  bool flipX = false;
  bool flipY = false;
  bool outlined = false; // the model gave its glyph outlines
  // Those outlines' curves, every contour's (File › Print draws them,
  // mitcad#1089; the view draws the model's own).
  std::vector<Curve2> outline;
  QString fontFile;      // the font file its font comes from (mitcad#473)
  // A text in a frame breaks its lines at spaces to the frame's width
  // (mitcad#2029; the model's `wrap`).
  bool wrap = false;
  // The lines the model laid it out in (its `lines`; 0 for a QR code).
  int lines = 0;
  // A QR code of `text` (mitcad#473): `height` is a module's size, `at` its
  // lower left corner; `ecc` its error correction (L, M, Q, H).
  bool code = false;
  QString ecc;
  // The text parameter its text follows (mitcad#664), as the Edit Text
  // panel shows it: the parameter's name, or the expression of the
  // sketch's own one; empty when it follows none.
  QString value;
  // Its numbers that follow parameters (mitcad#4328, the model's `numbers`),
  // as Edit Text and Edit QR Code show them: a parameter's name or the
  // expression of the sketch's own one; empty for a number of its own.
  // `height` is a QR code's module size, x and y its corner.
  QString heightExpression;
  QString xExpression;
  QString yExpression;
  QString angleExpression;
  QString spacingExpression;
  // Edit Text's Line Spacing, Width Scale (%), Frame Margin and Fit to Frame
  // (mitcad#5708; the model's `line_spacing` in mm, 0 for the font's,
  // `width_scale` in percent, `frame_margin` in mm, `fit_frame`), their
  // parameters' as above, and the height Fit to Frame laid the text out at
  // where it made it smaller (`height_used`, mm; 0: its own height).
  double lineSpacing = 0.0;
  double widthScale = 100.0;
  double frameMargin = 0.0;
  bool fitFrame = false;
  double heightUsed = 0.0;
  QString lineSpacingExpression;
  QString widthScaleExpression;
  QString frameMarginExpression;
};

// A pattern of the sketch (reference/sketch-geometry.md, `sketch.circular_pattern`).
struct PatternData {
  QString id;   // k7
  QString type; // circular, rectangular
  int count = 2;
  // A rectangular pattern's second count; a circular one's radial rows
  // (mitcad#2693).
  int count2 = 1;
  // The values' expressions (angle and, with radial rows, their spacing;
  // or the two spacings).
  QStringList values;
  // A circular pattern's originals in the middle, the copies turned to both
  // sides (mitcad#2693).
  bool symmetric = false;
  QStringList entities; // originals
  QStringList copies;   // every copy
  // A rectangular pattern's directions (unit vectors); without a second
  // one the rows run at right angles to the first (mitcad#1969).
  V2 direction{1.0, 0.0};
  std::optional<V2> direction2;
  // A rectangular pattern's guide curve and guided point, and the
  // dimension of its size increment, whose step is `values[2]`
  // (mitcad#3525); empty when it has none.
  QString guideCurve;
  QString guidePoint;
  QString sizeDimension;
  // A rectangular pattern's Distance Types (mitcad#3957): spacing,
  // extent or fit; and the expressions of its Minimum Gaps, empty when it
  // has none.
  QString distanceType1 = QStringLiteral("spacing");
  QString distanceType2 = QStringLiteral("spacing");
  QString gap1;
  QString gap2;
};

// An instance of a design's sketch block (mitcad#2110; reference/sketch-geometry.md,
// "Sketch blocks"): the `sketch` query's `blocks`.
struct BlockInstanceData {
  QString id;        // k9
  int block = 0;     // the block's number
  QString name;      // the block's name
  QString base;      // its base point, p20
  QString direction; // its direction line, c22
  QStringList entities; // every point and curve of it
  bool open = false;    // its block is being edited here
  bool temporary = false; // in a sketch made for the edit, which goes with it
  int since = 0;          // open: the entities numbered from this on joined it
  QStringList beside;     // open: but for these, which stay the sketch's (mitcad#6916)
  int lost = 0;         // constraints an edit of the block took the geometry of
};

// An offset of the sketch (reference/sketch-geometry.md, `sketch.offset`).
struct OffsetData {
  QString id; // k9
  QStringList curves; // its source chain
  QStringList made;   // the curves it made
  QString expression; // of its distance
  bool left = false;
  bool derived = false;
  bool round = false; // Corners: Round (mitcad#1774)
  // The offset on the other side of the same source made with it
  // (mitcad#3215, Direction: Two Sides or Symmetric), and whether the two
  // share one distance (Symmetric).
  QString pair;
  bool symmetric = false;
};

// A linked Convert to Curve (the `sketch` query's `curve_fits`,
// mitcad#4153): its splines follow their original pieces; Edit Convert to
// Curve opens with its settings.
struct CurveFitData {
  QString id;           // k9
  QStringList sources;  // the original pieces in path order
  QStringList splines;  // its splines in path order
  bool closed = false;
  bool autoTolerance = true; // Tolerance: Auto
  double tolerance = 0.0;    // mm, when not Auto
  int maxControlPoints = 0;  // 0: Auto
  bool keepCorners = false;
  double cornerAngle = 30.0; // degrees
  QString start = QStringLiteral("position"); // the end conditions
  QString end = QStringLiteral("position");
  bool outOfDate = false;
  QString reason; // why it is out of date, in words
};

// An equation curve's formulas (the `sketch` query's `equations`,
// mitcad#2237): Edit Equation Curve opens with them.
struct EquationData {
  QString curve; // c9, its fit point spline
  QString mode;  // explicit, parametric or polar
  QString x;     // parametric x(t)
  QString y;     // explicit y(x), parametric y(t)
  QString r;     // polar r(t)
  QString start; // the range, expressions in the design's units (or the curve's own)
  QString end;
  double tolerance = 0.01; // mm
  int pointCount = 0;
  QString variableUnit = QStringLiteral("none"); // none, length or angle (mitcad#2264)
  // A copied curve's own units, {"length": "mm", "angle": "deg"}
  // (mitcad#6908); empty: the design's.
  QJsonObject expressionUnits;
};

// An airfoil drawn from its values (the `sketch` query's `airfoils`,
// mitcad#6184): one object of the sketch, which Edit Airfoil opens.
struct AirfoilData {
  QString id;          // k7
  QString upper;       // its upper surface, which it always has
  QStringList members; // its curves, all their points and its reference points
  QJsonObject section; // the definition, each value its parameter's name
};

// An edge that could have taken the place of a lost projection's source
// (the query's `candidates` and `candidate_curves`, mitcad#1794): Project
// Again offers each by its kind and size, never its name.
struct SuccessorData {
  QString edge; // its name, for the model's `successor` and the hover's place
  QString type; // line, arc or circle; empty: another kind
  double length = 0.0;
  double radius = 0.0;
  QString body;       // its projection's body (empty: any body)
  QString occurrence; // its projection's link's source (another component's)
};

// A linked projection of the sketch (the `sketch` query's `projections`): its
// source and the entities made from it, which a tool reuses for another
// dimension or point on the same body edge or vertex (mitcad#256).
struct ProjectionData {
  QString source;      // E{…}, V{…} or a face
  QString body;        // empty: any body
  QString occurrence;  // its link's source: where another component's geometry was picked
  bool linked = false; // it has a link (geometry of another component)
  // Its source is a body's edge, face or vertex or a whole body (not another sketch's
  // geometry, a construction item or an intersection curve): with a link
  // from another component it can be seen in a saved Position
  // (mitcad#3705, `set_projection_position`).
  bool topo = false;
  // The saved Position it is seen in (its link's `position`, the id as
  // text, mitcad#3395); empty: the design as it is.
  QString position;
  QStringList entities;
  bool stale = false; // it did not follow its source all the way (kept, lost, unfollowed, stale)
  bool section = false; // section curves: where the sketch's plane cuts the source face (mitcad#389)
  // The face's outline the sketch got when it was made (mitcad#2197), and
  // its curves chosen to bound profiles (Profile Boundary, mitcad#2551).
  bool automatic = false;
  QStringList boundaries;
  // Its source edge is gone and these could have taken its place, none
  // alone (mitcad#1794): Project Again asks which.
  std::vector<SuccessorData> candidates;
};

class SketchModel {
public:
  // Reads a `sketch` query's answer; false when the sketch has no frame
  // (it did not evaluate).
  bool load(const QJsonObject& sketch);

  QString uid;
  QString name;
  // As the query gives it, in the sketch's component's coordinates; sketch
  // mode's model has it in the design's, placed where the view shows the
  // component (SketchHost::sketchPlacement, mitcad#505).
  geometry::Frame frame;
  // The cylindrical or conical face of a sketch on one (the query's
  // `surface`, mitcad#1768), placed as `frame` is; none on a plane. The
  // frame is then the face's carrier plane, and the sketch's coordinates
  // are the face's developed ones.
  std::optional<SketchSurface> surface;
  // Where a sketch point is in the model (on the face of a sketch on a
  // curved one, else on the plane), and the normal there (the face's out of
  // the material, else the plane's).
  gp_Pnt place(const V2& p) const;
  gp_Dir normalAt(const V2& p) const;
  bool solved = false;
  QString error;
  // What the evaluation warns about (linked projections that could not
  // follow their sources, mitcad#232).
  QStringList warnings;
  // The entities each warning is about, one list per warning (the query's
  // `warning_entities`, mitcad#264): empty for a warning about nothing in
  // particular.
  std::vector<QStringList> warningEntities;
  // How many of `warnings`, from the first, are the sketch feature's own
  // (the query's `feature_warnings`): those the timeline shows and
  // Acknowledge Warning takes together; the others (redundant constraints)
  // are the query's own. And whether the user acknowledged them (the
  // query's `warnings_acknowledged`, mitcad#3956).
  int featureWarnings = 0;
  bool warningsAcknowledged = false;
  // Linked projections that do not follow their sources (kept, lost or with
  // entities that found nothing): Clean Up Stale Projections tidies them,
  // and the palette offers it (mitcad#252).
  bool staleProjections = false;
  // Of them, those whose sources are there (not lost), or lost with edges
  // that could have taken their places (mitcad#1794): Project Again
  // projects them anew (mitcad#1303), and the palette offers it.
  bool projectAgain = false;
  // The edges every lost projection could follow instead, in the order of
  // the projections (mitcad#1794): Project Again's list of them.
  std::vector<SuccessorData> successors() const;
  // The earlier sketches whose curves it projects, linked (a whole sketch
  // picked gives a projection per curve), each once with the occurrence
  // path it is projected through (empty in the sketch's own component), in
  // the order of the projections: what Project Sketch Again brings up to
  // date (mitcad#4678).
  std::vector<std::pair<QString, QString>> projectedSketches() const;
  int dof = 0;
  std::vector<PointData> points;
  std::vector<CurveData> curves;
  std::vector<ConstraintData> constraints;
  // Shared curve ends that can be separated (mitcad#5551).
  std::vector<JointData> joints;
  // The profile curves' open ends (mitcad#5753), in the model's order.
  std::vector<OpenEndData> openEnds;
  // Where a profile curve's end touches a curve but is not attached to it
  // by a shared point or a constraint (the query's `touching_ends`,
  // mitcad#7657), in sketch coordinates: Open Ends draws a circle round each
  // and does not count it.
  std::vector<V2> touchingEnds;
  std::vector<DimensionData> dimensions;
  std::vector<TextData> texts;
  std::vector<PatternData> patterns;
  std::vector<OffsetData> offsets;
  // Linked Convert to Curve records (mitcad#4153).
  std::vector<CurveFitData> curveFits;
  // Equation curves' formulas (mitcad#2237).
  std::vector<EquationData> equations;
  // Airfoils drawn from their values (mitcad#6184).
  std::vector<AirfoilData> airfoils;
  // Instances of the design's sketch blocks (mitcad#2110).
  std::vector<BlockInstanceData> blocks;
  std::vector<ProjectionData> projections;
  // The entities of projections of an assembly linked to its file (the
  // `sketch` query's `assembly_projections`, mitcad#3496): Freeze Projection
  // and Update Assembly Projections take them.
  QStringList assemblyLinked;
  // The entities of Project results with Projection Link off whose sources
  // are remembered (the `sketch` query's `unlinked_projections`,
  // mitcad#3836): Projection Link turns them on again.
  QStringList unlinkedProjected;
  // Whether the curve or point `id` follows a source: listed by a linked
  // projection or an assembly projection (Freeze Projection, mitcad#3496).
  bool followsSource(const QString& id) const;
  // Whether `id` is listed by a linked projection whose link Projection
  // Link switches (mitcad#3836): not section curves, an automatic face
  // outline or a projection seen in a saved Position.
  bool linkSwitchable(const QString& id) const;
  // Endpoint ids sharing a source point, used only to order Offset chains.
  QHash<QString, QString> offsetPointAliases;
  std::vector<QStringList> conflicts;
  // The inactive constraints and dimensions the geometry does not meet
  // (mitcad#721): activating one of them moves it.
  QStringList unmetInactive;
  // The solve's notices (mitcad#1040): did not solve an error, redundant
  // constraints a warning, unmet inactive ones information; and its
  // redundant constraints.
  QJsonArray notices;
  QStringList redundant;
  // The redundant constraints that still take freedom away, with how many
  // degrees of freedom each (the `sketch` query's `partly_redundant`,
  // mitcad#1992): marked as information, not as following from the others.
  QHash<QString, int> partlyRedundant;
  // The line distances between lines that are not parallel (the `sketch`
  // query's `not_parallel`, mitcad#1774): drawn as in conflict.
  QStringList notParallel;
  // The regions a text's contours bound, by region key (the Profile pick's
  // name): the text they belong to, for a letter and its counter alike
  // (the `sketch` query's regions with a `text`, mitcad#1369).
  QHash<QString, QString> regionTexts;
  // The regions Convert to Unlinked Sketch Geometry takes, by region key
  // (mitcad#2051): with projected curves on their boundaries (`projected`)
  // or bounded by the supporting face's edges (`face_bounded`).
  QStringList convertibleRegions;
  // The points, curves, constraints and dimensions in the order they were
  // made (the `sketch` query's `order`, mitcad#1492): sketch mode's list
  // of them in the timeline's place.
  QStringList order;
  // The work steps that made them (the `sketch` query's `steps`,
  // mitcad#1750): sketch mode's list shows one cell per step. A step
  // without an id is an item no recorded step holds (an older design, an
  // import), listed alone.
  struct StepData {
    QString id;   // "s3"; empty for an item alone
    QString kind; // the command that made it: "rectangle", "project", …
    QStringList items;   // made or changed, then its texts
    QStringList changed; // of them, those it changed that another step made (a trim)
  };
  std::vector<StepData> steps;

  // Defined here, not in SketchModel.cpp (mitcad#4966): code built into
  // targets without SketchModel.cpp (SymbolFilter.cpp in test_app) looks
  // entities up too.
  const PointData* point(const QString& id) const { return findById(points, m_pointIndex, id); }
  const CurveData* curve(const QString& id) const { return findById(curves, m_curveIndex, id); }
  const TextData* text(const QString& id) const;
  // The text a pick of this sketch stands for (mitcad#1369): a text's
  // outline (a pick named by the text's id), or a region its contours
  // bound, inside a letter or a letter's counter (the hole of an 'o'); none
  // for a region bounded by no text or by several texts' curves.
  const TextData* textOfPick(const SelectionItem& item) const;
  // The pattern an entity is an original or a copy of, and the offset that
  // made a curve.
  const PatternData* patternOf(const QString& entity) const;
  // The block instance an entity is part of, open ones too (mitcad#2110).
  const BlockInstanceData* instanceOf(const QString& entity) const;
  const OffsetData* offsetOf(const QString& curve) const;
  // The offset on the other side of `offset`'s source made with it
  // (mitcad#3215); null for an offset to one side.
  const OffsetData* otherSideOf(const OffsetData& offset) const;
  // The formulas of an equation curve (mitcad#2237); null for another.
  const EquationData* equationOf(const QString& curve) const;
  // The airfoil a curve or a point belongs to (mitcad#6184); null for
  // another.
  const AirfoilData* airfoilOf(const QString& entity) const;
  // The linked Convert to Curve whose spline `curve` is (mitcad#4153); null
  // for another curve. The first one out of date, null when none is.
  const CurveFitData* curveFitOf(const QString& curve) const;
  const CurveFitData* outOfDateFit() const;
  // A curve of the face's outline the sketch got when it was made
  // (mitcad#2197), and whether it is chosen to bound profiles (Profile
  // Boundary, mitcad#2551).
  bool automaticCurve(const QString& curve) const;
  bool profileBoundary(const QString& curve) const;
  // Whether Convert to Unlinked Sketch Geometry takes the curve or point
  // `id` (mitcad#2840, GitHub mitcad/Mitcad#906): projected geometry, as
  // the model tells it (reference geometry, or listed by a linked
  // projection without the reference flag), or a curve an offset made
  // (mitcad#1755). In SketchConvertible.cpp: the app's unit tests take it.
  bool convertible(const QString& id) const;
  const ConstraintData* constraint(const QString& id) const;
  // The joint at `point` (mitcad#5551), or null.
  const JointData* joint(const QString& point) const;
  const DimensionData* dimension(const QString& id) const;
  // Which dimensions a view draws (mitcad#3468, GitHub mitcad/Mitcad#1179),
  // by index into `dimensions`, of those it can draw (`drawable`, by the
  // same index): every one but the distance dimensions of an offset, of
  // which each offset distance draws one label, its drawable one of the
  // lowest rank. Sketch mode, the finished sketch's Show Dimensions, Print
  // Sketch and the parameter picker (mitcad#7208) draw these. In
  // SketchOffsetLabels.cpp: the app's unit tests take it.
  std::vector<bool> drawnDimensions(const std::vector<bool>& drawable) const;
  // Adds the distance labels of derived offsets to `dimensions`
  // (mitcad#7206), from the `sketch` query's answer; load() calls it.
  void addDerivedOffsetLabels(const QJsonObject& sketch);
  // Where point `id` is; also the midpoint of a line or an arc by its
  // midpoint id (`c4:mid`, mitcad#3356), and the tip of a Fit Point
  // Spline's tangent handle by the handle's (`c4:p3:after`, mitcad#6707).
  std::optional<V2> pointAt(const QString& id) const;
  // The midpoint of a line or an arc as a constraint's point (mitcad#3356):
  // `c4:mid` for curve `c4`, a position the curve gives and no entity of its
  // own. midpointCurve() is the line or arc a midpoint id names, else
  // empty (another id, or a curve of another kind).
  static QString midpointId(const QString& curve);
  QString midpointCurve(const QString& id) const;
  bool isMidpoint(const QString& id) const { return !midpointCurve(id).isEmpty(); }
  // A Fit Point Spline's tangent handle as a pick (mitcad#3619): the tip
  // before or after a fit point, `c4:p3:before` or `c4:p3:after`, a line
  // from the fit point to the tip that the handle constraints and
  // dimensions hold. handle() is where the model places it; none for
  // another id, a side the spline has no tip on, or an equation curve.
  struct HandlePick {
    QString curve;
    QString point;
    bool after = true;
    V2 at;
    V2 tip;
  };
  static QString handleId(const QString& curve, const QString& point, bool after);
  std::optional<HandlePick> handle(const QString& id) const;
  bool isHandle(const QString& id) const { return handle(id).has_value(); }
  // A Control Point Spline's control polygon segment as a pick
  // (mitcad#4706): the span from a control point to the next, `c7:p3-p4`,
  // a line from `a` to `b` that the segment constraints and dimensions
  // hold. segment() is where its points are; none for another id, points
  // that are not consecutive control points of the spline, or a curve
  // that is no Control Point Spline.
  struct SegmentPick {
    QString curve;
    QString a;
    QString b;
    V2 from;
    V2 to;
  };
  static QString segmentId(const QString& curve, const QString& a, const QString& b);
  std::optional<SegmentPick> segment(const QString& id) const;
  bool isSegment(const QString& id) const { return segment(id).has_value(); }
  // The segments of a Control Point Spline, in order. A spline's `points`
  // are its `control` list as the model has it (the sketch query writes no
  // start, end or other point fields for one), so the segments follow the
  // control order also after Insert Point and its Undo (mitcad#4836,
  // tools/ui-sketch-polygon-segments-test.sh).
  std::vector<SegmentPick> segmentsOf(const CurveData& curve) const;
  // Those a tool picks and a snap goes onto (mitcad#6573): none of a
  // projected or reference spline, whose control points stay where the
  // source has them, and none at a computed control point.
  std::vector<SegmentPick> editableSegments(const CurveData& curve) const;
  // A fixed point at the sketch origin, which stands for the origin.
  QString originPoint() const;
  // The sketch's axes and origin as picks (mitcad#500). The line that
  // stands for axis "x" or "y", when the sketch has it.
  QString axisLine(const QString& axis) const;
  // "x" or "y" for an axis line or an axis pick, else empty.
  QString axisOf(const QString& id) const;
  // The unit direction of line `id`, from its start to its end; the
  // sketch's x or y axis, by its line or its pick, runs along (1, 0) or
  // (0, 1) (mitcad#1655: Rectangular Pattern's Direction). None for
  // anything else or a line of no length.
  std::optional<V2> lineDirection(const QString& id) const;
  // An axis line, an axis pick, the origin point or the origin pick: what
  // the sketch fixes in place, so that a constraint or dimension takes at
  // most one of them.
  bool isAxisOrOrigin(const QString& id) const;
  // Adds the picks of the axes and origin the sketch lacks (axisPick ids)
  // as the fixed entities the model would make, so that the tools decide
  // with them as with any line and point; SketchOp::axisInput makes them.
  void addAxisPicks();
  // The axes and origin selected with no tool running (mitcad#899): the
  // selection keeps them by their pick ids. The entity that stands for a
  // pick in this sketch is the one the model made, or the pick id until a
  // step makes it (a tool's view adds it, addAxisPicks); any other id as
  // it is.
  QString axisEntity(const QString& id) const;
  // What a click with no tool running selects of what entityAt() found
  // there: an axis by its pick id (also where the model made its line),
  // the origin's pick; empty for anything else, which is the view's to
  // pick.
  QString axisSelectionPick(const QString& entity) const;
  // The picks a selection's curve and point ids of this sketch give a tool,
  // in their order: an axis or origin pick as axisEntity(); with `axes`
  // false (Fix/Unfix), the axes and origin left out.
  QStringList selectionPicks(const QStringList& names, bool axes) const;
  // The axes point `id` lies on by what the sketch holds it with
  // (mitcad#948): "xy" for the origin point, else "x", "y" or both for its
  // active coincident constraints on the axes' lines; empty otherwise.
  QString pointAxes(const QString& id) const;
  // Curves with a point as an end (or their centre, with `centers`).
  QStringList curvesAt(const QString& point, bool centers = false) const;
  // Whether everything is constrained (and there is something).
  bool fullyConstrained() const { return dof == 0 && !points.empty(); }

  // Equal spacing (mitcad#221): where an anchor is (a point, a circle's or
  // an arc's centre, a line's midpoint), the first equal spacing an entity
  // is an anchor of, and an equal spacing's common spacing dimension.
  std::optional<V2> anchorAt(const QString& id) const;
  const ConstraintData* equalSpacingOf(const QString& entity) const;
  const DimensionData* spacingDimension(const QString& constraint) const;

private:
  // Where each id of `points` and `curves` is, for point() and curve()
  // (IdIndex.hpp, mitcad#4966); reset by load().
  mutable IdIndex m_pointIndex;
  mutable IdIndex m_curveIndex;
  // The joints' (mitcad#5551): their symbols ask joint() once each, which
  // went through the whole list (a dense drawing has tens of thousands).
  mutable IdIndex m_jointIndex;
};

// A sketch loaded apart from the window (mitcad#6364): its model, and what
// load() said of it.
struct LoadedSketch {
  SketchModel model;
  bool framed = false;
};

// The ids that stand for the sketch's origin and axes in the picking tools
// until a step makes them (mitcad#500): "origin", "x_axis", "y_axis".
QString originPick();
QString axisPick(const QString& axis);
bool isAxisPick(const QString& id);
// What `sketch.axis` takes for a pick ("origin", "x", "y"), or empty.
QString axisPickName(const QString& id);
// How long the model makes an axis line (core/sketch/src/axes.rs).
constexpr double kAxisLineLength = 100.0;
// The selection's item for an axis or origin pick of sketch `sketch`
// (mitcad#899): a sketch curve of geometry "line" for an axis (what a line
// input such as Mirror's Mirror Line takes, mitcad#876), a sketch point for
// the origin.
SelectionItem axisSelectionItem(const QString& sketch, const QString& pick, const QString& occurrence);
// Whether a selection item is such a pick: no entity of the sketch (yet),
// so only the tools and the inputs that take the axes take it; Delete,
// drags, copies, Fix/Unfix and other commands' inputs leave it out.
bool isAxisSelection(const SelectionItem& item);
// How far a view position is from an axis drawn across the view through
// `origin` (view pixels) along `along` (the view offset of a step along the
// axis); none when the sketch plane is seen edge on.
std::optional<double> axisScreenDistance(const QPointF& screen, const QPointF& origin, const QPointF& along);
// The item an edit panel of texts takes for a pick (mitcad#1369): a Profile
// pick of `model`'s sketch whose region a text's contours bound becomes the
// text's sketch curve pick, as a click on its outline gives it; any other
// item stays as it is.
SelectionItem textSelectionItem(const SketchModel& model, const SelectionItem& item);
// A place picked with the sketch's snaps where no point of the sketch is
// (InputDef::sketchSnaps, mitcad#1563: a line's middle, a quadrant, a
// crossing, the grid): its pick id, "@x,y" in sketch millimetres, and the
// place back from such an id (none for any other).
QString placePick(const V2& at);
std::optional<V2> pickedPlace(const QString& id);
// Where a pick of `model` is: a point's place, or a placePick's; none for
// anything else.
std::optional<V2> pickPlace(const SketchModel& model, const QString& id);
// The middle of points, curves and texts of `model` (mitcad#1563): the
// center of the box round their points, a circle's whole round included,
// a text by its anchor or its frame's corners (mitcad#1911), as the model's
// Rotate turns about without a pivot; none without any.
std::optional<V2> middleOf(const SketchModel& model, const QStringList& entities);
// Move/Copy's objects (mitcad#1911): the points and curves for the model's
// `entities`, the texts (QR codes too) for its `texts`.
struct MoveObjects {
  QStringList entities;
  QStringList texts;
};
MoveObjects moveObjects(const SketchModel& model, const QStringList& objects);
// The first of `objects` that is a text on a path, which follows its curve
// and does not move by itself (mitcad#1911); empty without one.
QString textOnPath(const SketchModel& model, const QStringList& objects);
// Where a text's anchor is (mitcad#1911): a text's `at`, the corner of a
// text in a frame; none for a text on a path or anything else. A drag of
// the text moves it, Move/Copy's log lines show it.
std::optional<V2> textAnchor(const SketchModel& model, const QString& id);
// A text's Position as Edit Text and Edit QR Code show it (mitcad#1911):
// its `at`, for a text without a frame or a path only.
std::optional<V2> freeTextPosition(const TextData& text);
// The Position those panels send back as the model's `at` (mitcad#1911):
// the typed place (mm) when it is finite and not the text's own `at`, for a
// text without a frame or a path; none otherwise.
std::optional<V2> changedTextPosition(const TextData& text, double x, double y);
// Whether `typed` is a plain number as a value field takes it (mitcad#4328):
// a number with an optional sign and unit ("12", "-3,5 mm", "30 deg"), or
// nothing typed. Anything else is a formula the model keeps.
bool plainNumberText(const QString& typed);
// Whether those panels send their Position as the typed expressions
// (mitcad#4328): for a text without a frame or a path whose place follows a
// parameter, or with a formula typed into Position X or Y.
bool positionAsExpressions(const TextData& text, const QString& typedX, const QString& typedY);

// The sketch point of a 3D frame point and back.
V2 toSketch(const geometry::Frame& frame, const gp_Pnt& point);
gp_Pnt toModel(const geometry::Frame& frame, const V2& point);
// A curve from the model's JSON: an entity's `type` and its `geometry`
// (as the `sketch` query gives them).
Curve2 curveFromJson(const QString& type, const QJsonObject& geometry);

} // namespace mitcad::sketch
