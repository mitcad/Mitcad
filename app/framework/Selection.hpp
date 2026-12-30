// SPDX-License-Identifier: MIT
#pragma once

#include <array>
#include <cstddef>
#include <functional>
#include <optional>
#include <vector>

#include <QFlags>
#include <QHashFunctions>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QVector>

#include "LengthUnits.hpp"

namespace mitcad {

struct DocumentSnapshot;

// What can be picked in the 3D view; the selection filters.
enum class SelectKind : unsigned {
  None = 0,
  Face = 1u << 0,
  Edge = 1u << 1,
  Vertex = 1u << 2,
  Body = 1u << 3,
  Profile = 1u << 4,
  SketchCurve = 1u << 5,
  SketchPoint = 1u << 6,
  Plane = 1u << 7, // origin and construction planes
  Axis = 1u << 8,  // origin and construction axes
  Point = 1u << 9, // the origin and construction points
  Component = 1u << 10,
  // Sketch mode (U2): picked from the glyphs and values drawn over the
  // view, not by the view itself. A fixed entity's lock is "fix:<entity>".
  SketchConstraint = 1u << 11,
  SketchDimension = 1u << 12,
  // The browser and the timeline (U3): a whole sketch, picked there rather
  // than in the view.
  Sketch = 1u << 13,
  // A timeline feature (U4: patterns and mirrors of features), picked in
  // the timeline or through a face it made.
  Feature = 1u << 14,
};
Q_DECLARE_FLAGS(SelectFilter, SelectKind)
Q_DECLARE_OPERATORS_FOR_FLAGS(SelectFilter)

constexpr SelectFilter kConstructionGeometry =
    SelectKind::Plane | SelectKind::Axis | SelectKind::Point;

// A picked entity, named as the model names it (core/model-api/src/reference/core.md).
struct SelectionItem {
  SelectKind kind = SelectKind::None;
  // Body uid (F2.b0) of faces, edges, vertices and bodies; sketch uid of
  // profiles, sketch curves, points, constraints, dimensions and sketches;
  // datum uid (xy, x, origin, F5); component uid (C1) of components.
  QString owner;
  // Face, edge or vertex name, region key, curve, point, constraint or
  // dimension id; empty for bodies and datums.
  QString name;
  // Surface or curve type for finer filters: plane, cylinder, cone, sphere,
  // torus, line, circle, arc, ellipse, other.
  QString geometry;
  // The occurrence that places the item in the design (components, F6):
  // the uids of the occurrences from the root, "O1/O4"; empty in the root
  // component. A body of a component placed twice is two items.
  QString occurrence = QString();
  // Where a click hit it, in its component's coordinates (U4: hole
  // positions, primitives placed by a click); not part of its identity.
  std::optional<std::array<double, 3>> at = std::nullopt;
  // The line of a coordinate system's triad a click picked its frame on
  // (mitcad#5469): 0, 1 or 2 for X, Y or Z; -1 for every other pick (the
  // Browser's row too). Create Sketch takes the frame's YZ or XZ plane
  // from it; not part of its identity.
  int frameAxis = -1;

  bool isValid() const { return kind != SelectKind::None; }
  bool operator==(const SelectionItem& other) const {
    return kind == other.kind && owner == other.owner && name == other.name &&
           occurrence == other.occurrence;
  }
  bool operator!=(const SelectionItem& other) const { return !(*this == other); }

  // How a feature definition refers to it ("References to geometry").
  QJsonValue reference() const;
  // "Face F2:end(...) of F2.b0": the kind, the internal name and the owner's
  // id, for log lines, keys and agents only (mitcad#1741). Never in text a
  // person sees: pickListText or sketchItemCard say it in words
  // (docs/ui-conventions.md, "What a text says"); tools/check-all.sh's
  // grep keeps it out of tr() texts.
  QString logDescription() const;
  // The feature that created the entity (F3 of F3:side(c1)), or empty.
  QString creatingFeature() const;
  // The feature that generated the wall of a sheet metal body this face is:
  // F5 of F3:sheet_side0(F5:sheet_curve(2)), whose panel F3 made and whose
  // boundary there a corner feature, a cut or a hole made (mitcad#7818).
  // Empty for a wall along a sketch's curve, a copied body's face (the
  // copy's own, F6:inst1(...)) and every other item. For the marks of what
  // is picked only: commands take creatingFeature().
  QString wallFeature() const;

  // The kind's English id ("face", with a count other than 1 "faces"), for
  // log lines, keys and the API: the same in every interface language.
  static QString kindName(SelectKind kind, int count = 1);
  // The kind as user-facing text, in the interface language (mitcad#1471):
  // "face", with a count other than 1 "faces" (the plural without a count,
  // as in "pick the body's own faces").
  static QString kindText(SelectKind kind, int count = 1);
  // A count and the kind, in the interface language: "1 face", "2 faces".
  static QString countText(SelectKind kind, int count);
};

using Selection = QVector<SelectionItem>;

// For sets of items (mitcad#1631: a window over a large design picks tens
// of thousands of edges; QVector::contains for each made that quadratic).
// Hashes what operator== compares.
inline size_t qHash(const SelectionItem& item, size_t seed = 0) noexcept {
  return qHashMulti(seed, static_cast<unsigned>(item.kind), item.owner, item.name, item.occurrence);
}

// The curve of an Intersection Curve (mitcad#1405, mitcad#1417): a feature
// item whose geometry is "curve" (featureCurveGeometry), as the view's drawn
// curve, its Browser row and its timeline entry give it. Inputs that take
// it rather than whole features (the sketch's Project and Intersect, Rib,
// Web) tell it from other features by this.
QString featureCurveGeometry();
SelectionItem featureCurveItem(const QString& feature, const QString& occurrence = QString());
bool isFeatureCurve(const SelectionItem& item);

// A fixed plane of a definition (`{"origin", "normal"[, "x_axis"]}`,
// core/model-api/src/reference/core.md "References to geometry") as an item
// (mitcad#1137): a plane owned by "fixed" whose name is its reference as
// compact JSON, so that `reference()` gives it back unchanged. Nothing in
// the view picks one; a placement row shows a definition's fixed plane so.
SelectionItem fixedPlaneItem(const QJsonObject& plane, const QString& occurrence = QString());
bool isFixedPlane(const SelectionItem& item);
// Whether a definition's reference is a fixed plane.
bool isFixedPlaneRef(const QJsonValue& ref);

// A fixed axis of a definition (`{"origin", "direction"}`) as an item
// (mitcad#6685), as a fixed plane is: an axis owned by "fixed" whose name is
// its reference as compact JSON, so that `reference()` gives it back
// unchanged. Nothing in the view picks one; a CAM setup's work axis kept as
// one stays picked so in its panel.
SelectionItem fixedAxisItem(const QJsonObject& axis, const QString& occurrence = QString());
bool isFixedAxis(const SelectionItem& item);
// Whether a definition's reference is a fixed axis.
bool isFixedAxisRef(const QJsonValue& ref);
// The pick of a reference that is a fixed plane or a fixed axis, in the
// coordinates of `occurrence` (mitcad#6685); an invalid item for another
// reference.
SelectionItem fixedDirectionItem(const QJsonValue& ref, const QString& occurrence = QString());

// A place clicked, kept as a point of its own (mitcad#6197): a point owned
// by "fixed" whose name is its reference `{"point": [x, y, z]}` as compact
// JSON, in the coordinates of its occurrence's component, so that
// `reference()` gives it back unchanged and two places on one edge are two
// items. Nothing in the view picks one; a CAM Contour's Tab Positions keep
// each click so.
SelectionItem fixedPointItem(const std::array<double, 3>& at, const QString& occurrence = QString());
bool isFixedPoint(const SelectionItem& item);
// Where it is, in its component's coordinates; none for any other item.
std::optional<std::array<double, 3>> fixedPointOf(const SelectionItem& item);

// A derived part's mount frame of a definition (`{"mount":
// "F7:mount(end_a)"}`, a BUILD joint's origin) as an item (mitcad#1885): a
// plane owned by "mount" whose name is the frame's reference text, so that
// `reference()` gives it back unchanged. Nothing in the view picks one; an
// edited joint shows its origin on a mount frame so.
SelectionItem mountFrameItem(const QString& mount, const QString& occurrence = QString());
bool isMountFrame(const SelectionItem& item);
// The mount frame's name ("end_a" of "F7:mount(end_a)") and the derived
// part it is of ("F7"); empty when the text is no mount frame's.
QString mountFrameName(const SelectionItem& item);
QString mountFramePart(const SelectionItem& item);

// An opening of a surface body, as one of its free edges is picked
// (mitcad#1927): an edge item of the body whose name is the opening as a
// definition refers to it, `{"faces": [...], "index": k}` (the faces its
// edges bound and its place among the openings along the same faces,
// core/model-api/src/reference/sweeps-surfaces.md "patch"), as compact JSON. Free edges
// (edges of one face only) have no names of their own: the view names a
// picked one so while an input takes openings (InputDef::takesOpenings),
// and the item stands for the whole loop of free edges.
SelectionItem openingEdgeItem(const QString& body, const QJsonObject& opening,
                              const QString& occurrence = QString());
// Inline: InputDef::accepts (framework/Command.cpp) asks it, and test
// targets compile Command.cpp without Selection.cpp (test_drag_proxy).
inline bool isOpeningEdge(const SelectionItem& item) {
  // A named edge is "E{...}"; an opening's name is a JSON object.
  return item.kind == SelectKind::Edge && item.name.startsWith(QLatin1Char('{'));
}
// The opening of such an item (of a single free edge's too); empty for any
// other item.
QJsonObject openingOf(const SelectionItem& item);

// A single free edge (mitcad#1955): an edge item of the body whose name is
// the edge as a definition's `openings` entry picks it, `{"at": [x, y, z],
// "opening": {...}}` (compact JSON, its keys sorted: the opening, and a
// point on the edge, its middle as the view names it, in the component's
// coordinates). The view names every picked free edge so (with no command,
// and while an input takes openings); an input whose Whole Opening check
// is on keeps it as its whole opening (InputDef::takenIn).
inline SelectionItem freeEdgeItem(const QString& body, const QJsonObject& opening, const std::array<double, 3>& at,
                                  const QString& occurrence = QString()) {
  QJsonArray point;
  for (const double v : at) {
    point.append(v);
  }
  const QJsonObject edge{{QStringLiteral("opening"), opening}, {QStringLiteral("at"), point}};
  return {SelectKind::Edge, body, QString::fromUtf8(QJsonDocument(edge).toJson(QJsonDocument::Compact)),
          QStringLiteral("other"), occurrence};
}
// Inline, as isOpeningEdge.
inline bool isFreeEdge(const SelectionItem& item) {
  return isOpeningEdge(item) && item.name.startsWith(QLatin1String("{\"at\":"));
}
// The point of a single free edge; none for any other item.
inline std::optional<std::array<double, 3>> freeEdgePoint(const SelectionItem& item) {
  if (!isFreeEdge(item)) {
    return std::nullopt;
  }
  const QJsonArray at = QJsonDocument::fromJson(item.name.toUtf8()).object().value(QStringLiteral("at")).toArray();
  if (at.size() != 3) {
    return std::nullopt;
  }
  return std::array<double, 3>{at[0].toDouble(), at[1].toDouble(), at[2].toDouble()};
}
// A single free edge as the measure query's selection takes it
// (mitcad#6374): `{"body": ..., "opening": {...}, "at": [x, y, z]}`; empty
// for any other item.
inline QJsonObject freeEdgeReference(const SelectionItem& item) {
  if (!isFreeEdge(item)) {
    return {};
  }
  QJsonObject reference = QJsonDocument::fromJson(item.name.toUtf8()).object();
  reference.insert(QStringLiteral("body"), item.owner);
  return reference;
}
// The whole opening of a single free edge, the edge's point kept in `at`
// (so that Whole Opening turned off takes that edge again); any other item
// as it is.
inline SelectionItem wholeOpeningItem(const SelectionItem& item) {
  if (!isFreeEdge(item)) {
    return item;
  }
  const QJsonObject edge = QJsonDocument::fromJson(item.name.toUtf8()).object();
  SelectionItem whole{SelectKind::Edge, item.owner,
                      QString::fromUtf8(QJsonDocument(edge.value(QStringLiteral("opening")).toObject())
                                            .toJson(QJsonDocument::Compact)),
                      QStringLiteral("other"), item.occurrence};
  whole.at = freeEdgePoint(item);
  return whole;
}
// A whole opening taken by one of its free edges back as that edge (its
// point in `at`); any other item as it is.
inline SelectionItem singleFreeEdgeItem(const SelectionItem& item) {
  if (!isOpeningEdge(item) || isFreeEdge(item) || !item.at) {
    return item;
  }
  return freeEdgeItem(item.owner, QJsonDocument::fromJson(item.name.toUtf8()).object(), *item.at, item.occurrence);
}

// A drafted line, arc, circle or polyline segment a model space view shows
// (mitcad#6831), as Project of a drawing sketch picks it on the sheet: an
// edge item owned by "drafting" whose name is "drafted:" and what the
// `drafting_viewport_curve` query names it by (`{"entity", "segment",
// "references"}`), compact JSON. Of no body. Inline, as isOpeningEdge.
inline SelectionItem draftedCurveItem(const QJsonObject& drafted, const QString& geometry) {
  return {SelectKind::Edge, QStringLiteral("drafting"),
          QStringLiteral("drafted:") + QString::fromUtf8(QJsonDocument(drafted).toJson(QJsonDocument::Compact)),
          geometry};
}
inline bool isDraftedCurve(const SelectionItem& item) {
  return item.kind == SelectKind::Edge && item.owner == QLatin1String("drafting") &&
         item.name.startsWith(QLatin1String("drafted:"));
}
// What such an item names; empty for any other item.
inline QJsonObject draftedCurveOf(const SelectionItem& item) {
  if (!isDraftedCurve(item)) {
    return {};
  }
  return QJsonDocument::fromJson(item.name.mid(QLatin1String("drafted:").size()).toUtf8()).object();
}

// Order in which a window selection prefers kinds: it keeps one kind.
SelectKind preferredKind(const Selection& items);
// The kinds in the order preferredKind tries them (mitcad#5721: the view
// names a window's owners kind by kind in this order and stops at the
// first kind it takes). A kind not listed is never kept by a window.
const std::array<SelectKind, 15>& preferredKindOrder();
// What a window that keeps one kind keeps of the owners it held
// (mitcad#5721), each known by its kind alone (`kinds`, in the window's
// order): kind by kind in preferredKindOrder(), `resolve(i)` names and tests
// owner i (none: refused), its items kept once each in the window's order;
// the first kind with items is the one kept and no owner of a later kind is
// resolved. The same items as resolving every owner and keeping those of
// preferredKind() of them.
Selection itemsOfFirstKind(const std::vector<SelectKind>& kinds,
                           const std::function<std::optional<SelectionItem>(std::size_t)>& resolve);

// Selection inputs keep each model item once (mitcad#199). A profile is a
// region of a sketch: the occurrence that places the sketch in the view is
// not part of the region, and a region keeps the key a definition stored
// for it after the sketch changed while the view names it by its current
// key. A resolver names the regions an item means now (the model's
// `profile` query's `regions`, the main one first: several when a sketch
// edit split the region, mitcad#407), empty when it cannot tell.
using ItemResolver = std::function<QStringList(const SelectionItem&)>;

// Whether `item` is a whole sketch text as one profile (mitcad#4339): the
// region key `r{t<n>}`, every letter of the text as it lays out at each
// evaluation. Such an entry is one entry by its name alone, never the
// same as the letters it means now; a letter clicked while it is held is
// a piece of it (removeEntry keeps the other letters, each its own).
bool isWholeTextProfile(const SelectionItem& item);
// Whether `item` is a sketch text's outline as the view picks it, the
// text's curve pick `t<n>` (mitcad#4339).
bool isTextOutline(const SelectionItem& item);
// Whether `item` is a region bounded by a sketch text's glyph curves alone,
// a letter or a counter (its key starts with them: `r{t<n>.g…`), which a
// text's outline gives way to (OcctViewer::setTextOutlinesBehindLetters).
bool isTextRegion(const SelectionItem& item);

// Whether two items are one entry of a selection input: equal, or profiles
// of the same sketch with the same key or keys the resolver resolves to
// the same regions.
bool sameEntry(const SelectionItem& a, const SelectionItem& b, const ItemResolver& resolve = {});
// Whether `item` is in the selection: one of its entries, or a piece of a
// profile entry whose region a sketch edit split (every region the item
// means is one the entry means, mitcad#410).
bool containsEntry(const Selection& items, const SelectionItem& item,
                   const ItemResolver& resolve = {});
// Takes `item` out: the entries that are it go, and an entry it is a piece
// of keeps its other pieces, under their own current keys in its place
// (mitcad#410). How many entries went or changed.
int removeEntry(Selection& items, const SelectionItem& item, const ItemResolver& resolve = {});
// A click on `item`: takes out the entries that are it, else appends it.
// True when it was appended. Clicking the same region twice gives back the
// selection before, whatever the order of the clicks.
bool toggleEntry(Selection& items, const SelectionItem& item, const ItemResolver& resolve = {});
// A list given as a whole (a definition loaded for editing, the selection
// made before a command): each profile once, the first entry kept in its
// place (a piece of a split region after its entry goes); other items as
// they are.
Selection uniqueProfiles(const Selection& items, const ItemResolver& resolve = {});

// Text such as "2 edges, 1 face", in English for log lines.
QString summarize(const Selection& items);
// The same in the interface language, for user-facing text (mitcad#1471).
QString summarizeText(const Selection& items);

// Compact rich text for one item returned by the model's measure query.
// Missing properties are omitted; circular edges include radius and diameter.
// The query's mm, mm² and mm³ are shown in the design's length unit `unit`
// ("in", "cm"; empty or unknown: mm) and its square and cube, converted as
// Measure converts them (lengthUnitSize), six significant digits
// (mitcad#2787). Lengths follow the design's display of lengths `display`
// as Measure shows them (mitcad#3252: `122 1/2"`); areas and volumes stay
// decimals.
// `shown` leaves out the Area and Volume lines (Preferences › Display ›
// Selection card, mitcad#4624); the other lines always show.
struct MeasurementLines {
  bool area = true;
  bool volume = true;
};
QString selectionMeasurementText(const QJsonObject& measured, const QString& unit = QString(),
                                 LengthDisplay display = LengthDisplay::Decimal, MeasurementLines shown = {});

// One measured value as selectionMeasurementText writes it, without its
// label: `power` 1 a length in mm (in the fractional display where the
// design has one), 2 an area in mm², 3 a volume in mm³, in the design's
// length unit `unit` ("6.28319 in", "2 in²"); the selection card's totals
// (mitcad#4624).
QString selectionQuantityText(double value, int power, const QString& unit = QString(),
                              LengthDisplay display = LengthDisplay::Decimal);

// Rich-text owner lines for a body or one of its faces, edges and vertices.
// Occurrence names include their full assembly path; root bodies omit it.
// `component` and `body` false leave out the Component line (with its
// machined note) and the Body line (Preferences › Display › Selection card,
// mitcad#4624): empty when both are left out.
QString selectionOwnerText(const SelectionItem& item, const DocumentSnapshot& snapshot, bool component = true,
                           bool body = true);

// An item of the view's pick list in words (mitcad#1703), in the interface
// language: its occurrence's names, its owner's name and its kind,
// "Bracket:1: Body2: Edge", "Sketch2: Profile", "Origin: XY"; never a
// topological name or an id (a name not in the snapshot is left out).
QString pickListText(const SelectionItem& item, const DocumentSnapshot& snapshot);

// What a sketch lies on (mitcad#4296, GitHub mitcad/Mitcad#1456), in the
// interface language, for its Browser tooltip, the Timeline's tooltip, the
// idle card and the Sketch Palette: "On: XY plane of Origin" (an origin
// plane; "of Bracket:1's Origin" for a sketch not in the root), "On:
// Plane1" (a construction plane; "On: YZ plane of CoordinateSystem1" for a
// coordinate system's YZ or XZ plane as an own frame, mitcad#5469), "On:
// a face of Body1" ("a curved face"
// on a developed face, mitcad#1768; "in Group:1 › Bracket:1" for a body
// in another component), then the placement Redefine Sketch Plane gave it
// where it is not zero (", offset 5 mm, angle 30 deg, flipped"). `lost`:
// the plane or face is gone ("On: a face that is gone"), shown in the
// warning colour. Empty for a 3D sketch (no plane) and for a feature that
// is no sketch. `definition` is the `feature` query's `def` of the sketch
// `sketchUid`; `valueText` gives a placement value's text (a parameter's
// expression, CommandContext::valueText; without it a number or the name
// as stored). Computed from the snapshot alone, no geometry query; never
// an id or a topological name (mitcad#1741).
struct SketchPlaneText {
  QString text;
  bool lost = false;
};
SketchPlaneText sketchPlaneText(const QJsonObject& definition, const QString& sketchUid,
                                const DocumentSnapshot& snapshot,
                                const std::function<QString(const QJsonValue&)>& valueText = {});

// A selected profile, sketch curve, point, constraint or dimension on the
// idle card (mitcad#1741), in the interface language: its kind and where it
// is (`title`: "Profile of Sketch3", "Line of Sketch3", "Horizontal
// constraint in Sketch1"), and what can be measured (`measurements`, rich
// text as selectionMeasurementText's: a profile's area and perimeter, a
// line's length, a circle's or an arc's radius and diameter, a dimension's
// value). `sketch` is the `sketch` query's answer for the item's sketch
// (empty when it could not be asked), `sketchName` the sketch's name
// (empty: unknown) and `constraintName` a constraint type's name
// (sketch::constraintName). Never the region key, an item's id or a
// coordinate. Lengths, areas and a length dimension's value are in the
// design's length unit `unit` (mitcad#2787; empty: mm).
// `measured` is what the card measured of a profile or a curve, in the
// measure query's form and mm (`area`, `perimeter`, `length`, `circle`):
// the selection card's totals add it up (mitcad#4624). `shown` leaves out
// a profile's Area line as selectionMeasurementText's.
struct SketchItemCard {
  QString title;
  QString measurements;
  QJsonObject measured;
};
SketchItemCard sketchItemCard(const SelectionItem& item, const QJsonObject& sketch, const QString& sketchName,
                              const std::function<QString(const QString&)>& constraintName,
                              const QString& unit = QString(), MeasurementLines shown = {});

// A pick of a selection input that a notice of the shown preview is about
// (mitcad#5895, GitHub mitcad/Mitcad#1842): its place in the input's
// picks, whether the notice is an error (else a warning) and its message
// as the model gave it. The panel's chip counts such picks and its list
// marks each with the level's icon and colour (noticedPicks, InputPicks.hpp).
struct PickNotice {
  int index = -1;
  bool error = false;
  QString message;
  bool operator==(const PickNotice& other) const {
    return index == other.index && error == other.error && message == other.message;
  }
  bool operator!=(const PickNotice& other) const { return !(*this == other); }
};

// A saved input that a panel's pickers cannot show, kept as saved
// (mitcad#4669: a loft's rail of fixed geometry, a point section given as
// coordinates, a profile of curves with portions): a feature item owned by
// "kept" whose name is the saved value as compact JSON, so that
// `reference()` gives it back unchanged, and whose geometry says what it
// is ("fixed_path", "curves", "fixed_point", "profile_curves", "section",
// "match"). The panel lists it among the input's picks in words ("Fixed
// path, kept as saved"), to keep, remove, or replace by picking. Nothing in
// the view picks one, nor draws it.
SelectionItem keptInputItem(const QJsonValue& saved, const QString& what);
bool isKeptInput(const SelectionItem& item);
// The saved value of such an item; undefined for any other item.
QJsonValue keptInputValue(const SelectionItem& item);
// Such an item in words, in the interface language: "Fixed path, kept as
// saved".
QString keptInputText(const SelectionItem& item);

} // namespace mitcad
