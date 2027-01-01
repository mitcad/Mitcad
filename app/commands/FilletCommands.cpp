// SPDX-License-Identifier: MIT
// Press Pull, Fillet and Chamfer (U4): fillets and chamfers with sets of
// edges, each set its own size (reference/dress-ups.md, "fillet",
// "chamfer"); Press Pull turns into the feature its selection asks for
// (a face continued Straight or Along the walls: press_pull, mitcad#1850),
// on a fillet's face opens the fillet (P6) and on a feature's end may
// open that feature.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <exception>
#include <limits>
#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QLocale>
#include <QRegularExpression>
#include <QString>

#include <BRep_Tool.hxx>
#include <Geom_Curve.hxx>
#include <TopExp.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../framework/HandleStep.hpp"
#include "../framework/ModelShapes.hpp"
#include "ChamferHandles.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"
#include "mitcad/geometry/naming.hpp"

namespace mitcad::cmd {
namespace {

const QString kSets = QStringLiteral("sets");
const QString kMid = QStringLiteral("mid");
const QString kControl = QStringLiteral("control");

QString rowKey(int row, const char* id) { return CommandState::rowKey(kSets, row, QString::fromLatin1(id)); }
QString midKey(int row, const char* id) { return CommandState::rowKey(kMid, row, QString::fromLatin1(id)); }
QString controlKey(int row, const char* id) {
  return CommandState::rowKey(kControl, row, QString::fromLatin1(id));
}

// The knots of a spline radius of `count` control radii (mitcad#464): the
// numbers typed (commas or spaces between them), or with none typed a
// clamped knot vector of degree 3 at most with its inner knots evenly
// spaced. Empty when what is typed is not a list of numbers.
std::optional<QJsonArray> splineKnots(const QString& typed, int count) {
  QJsonArray knots;
  const QString text = typed.trimmed();
  if (text.isEmpty()) {
    const int degree = std::min(3, count - 1);
    const int inner = count - degree - 1;
    for (int k = 0; k <= degree; ++k) {
      knots.append(0.0);
    }
    for (int k = 1; k <= inner; ++k) {
      knots.append(static_cast<double>(k) / (inner + 1));
    }
    for (int k = 0; k <= degree; ++k) {
      knots.append(1.0);
    }
    return knots;
  }
  static const QRegularExpression separators(QStringLiteral("[,;\\s]+"));
  for (const QString& part : text.split(separators, Qt::SkipEmptyParts)) {
    bool ok = false;
    const double knot = part.toDouble(&ok);
    if (!ok) {
      return std::nullopt;
    }
    knots.append(knot);
  }
  return knots;
}

// An edge of a body where a fillet or a chamfer takes it (EdgeSides:
// its middle, direction, faces' normals and convexity there), placed as
// the view shows the body, with the body and the edge's two faces (the
// first and second face the model measures on).
struct EdgeAt {
  EdgeSides sides;
  std::shared_ptr<geometry::Shape> body;
  std::array<int, 2> faces{-1, -1};
};

std::optional<EdgeAt> edgeAt(const SelectionItem& item, const CommandContext& model) {
  if (item.kind != SelectKind::Edge) {
    return std::nullopt;
  }
  const auto body = model.bodyShape(item.owner);
  if (!body) {
    return std::nullopt;
  }
  const std::vector<int> found = body->find_edges(item.name.toStdString());
  if (found.empty()) {
    return std::nullopt;
  }
  const int index = found.front();
  const std::array<int, 2> faces = body->edge_faces(index);
  if (faces[0] < 0 || faces[1] < 0 || faces[0] == faces[1]) {
    return std::nullopt;
  }
  // Read in the body's own coordinates, where its solid classifies the
  // edge as convex or concave; then placed as the view shows the body.
  const std::optional<EdgeSides> sides =
      edgeSides(body->occt(), body->edge(index), body->face(faces[0]), body->face(faces[1]));
  if (!sides) {
    return std::nullopt;
  }
  const gp_Trsf placement = model.itemShape(item).Location().Transformation();
  return EdgeAt{placed(*sides, placement), body, faces};
}

// How far an edge of a set lies on the screen from the double-click that
// opened the edit (CommandContext::editClickDistance, mitcad#4637): the
// nearest of points spread along it as the view shows the body (its
// middle, where the handle stands, among them), so a click anywhere along
// a long edge's rounding finds that edge. None without such a click, or
// for an item that is no edge of a body.
std::optional<double> clickDistance(const SelectionItem& item, const CommandContext& model) {
  constexpr int kSteps = 16;
  // Any point tells whether there is such a click.
  if (item.kind != SelectKind::Edge || !model.editClickDistance(gp_Pnt(0.0, 0.0, 0.0))) {
    return std::nullopt;
  }
  const auto body = model.bodyShape(item.owner);
  if (!body) {
    return std::nullopt;
  }
  const std::vector<int> found = body->find_edges(item.name.toStdString());
  if (found.empty()) {
    return std::nullopt;
  }
  const TopoDS_Edge& edge = body->edge(found.front());
  double first = 0.0;
  double last = 0.0;
  // In the body's coordinates (BRep_Tool applies the edge's own location),
  // then placed as the view shows the body, as edgeAt places the handle.
  const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
  if (curve.IsNull() || !std::isfinite(first) || !std::isfinite(last)) {
    return std::nullopt;
  }
  const gp_Trsf placement = model.itemShape(item).Location().Transformation();
  std::optional<double> nearest;
  for (int step = 0; step <= kSteps; ++step) {
    const double at = first + (last - first) * step / kSteps;
    const std::optional<double> distance = model.editClickDistance(curve->Value(at).Transformed(placement));
    if (distance && (!nearest || *distance < *nearest)) {
      nearest = distance;
    }
  }
  return nearest;
}

// The arrow of a set's handle (Fillet's Radius, Chamfer's Distance and
// Distance 2, mitcad#534): `arrowOf` gives an edge's arrow, or none where
// the edge takes no handle. Without a double-click that opened the edit,
// the first edge of the set that takes one; after one (mitcad#4637), the
// edge that takes one nearest the click on the screen (clickDistance; the
// earlier edge of two as near), placed once: the handle stays there while
// the pointer moves. A face picked in Edges takes none.
template <typename ArrowOf>
std::optional<EdgeArrow> setArrow(const Selection& edges, const CommandContext& model, const ArrowOf& arrowOf) {
  std::vector<std::pair<double, int>> order;
  order.reserve(static_cast<std::size_t>(edges.size()));
  bool clicked = false;
  for (int k = 0; k < edges.size(); ++k) {
    const std::optional<double> distance = clickDistance(edges.at(k), model);
    clicked = clicked || distance.has_value();
    // An edge measured nowhere comes after the measured ones.
    order.emplace_back(distance ? *distance : std::numeric_limits<double>::infinity(), k);
  }
  if (clicked) {
    std::stable_sort(order.begin(), order.end(),
                     [](const std::pair<double, int>& a, const std::pair<double, int>& b) { return a.first < b.first; });
  }
  for (const std::pair<double, int>& entry : order) {
    const SelectionItem& item = edges.at(entry.second);
    const auto at = edgeAt(item, model);
    if (!at) {
      continue;
    }
    if (const std::optional<EdgeArrow> shown = arrowOf(item, *at)) {
      return shown;
    }
  }
  return std::nullopt;
}

// The size a drag of a set's handle steps by (Manipulator::scale,
// mitcad#1431): the shortest of its edges and of the faces next to them
// (shapeScale: a face's 4 area / perimeter), over the first 16 edges; 0
// when none is found. A fillet on a 10 mm cube's edge steps by 0.1 mm.
double edgesScale(const Selection& edges, const CommandContext& model) {
  constexpr int kMeasured = 16;
  double scale = 0.0;
  int measured = 0;
  const auto take = [&scale](double size) {
    if (size > 0.0 && (scale <= 0.0 || size < scale)) {
      scale = size;
    }
  };
  for (const SelectionItem& item : edges) {
    if (item.kind != SelectKind::Edge) {
      continue;
    }
    if (measured++ >= kMeasured) {
      break;
    }
    const auto body = model.bodyShape(item.owner);
    if (!body) {
      continue;
    }
    // The first edge the name gives, as the handle stands on.
    const std::vector<int> found = body->find_edges(item.name.toStdString());
    if (found.empty()) {
      continue;
    }
    take(shapeScale(body->edge(found.front())));
    for (const int face : body->edge_faces(found.front())) {
      if (face >= 0) {
        take(shapeScale(body->face(face)));
      }
    }
  }
  return scale;
}

// A chamfer set's handle for its Distance (`second` false) or its Distance
// 2 (mitcad#534), on the set's first edge that can take it (after a
// double-click that opened the edit, the one nearest it: setArrow,
// mitcad#4637): Distance at
// the middle of the bevel for an equal distance, else along the face the
// model measures the first distance on (the reference face, Flip);
// Distance 2 along the other face, for two distances only.
std::optional<Manipulator> chamferHandle(const CommandState& row, const CommandContext& model, bool second) {
  const QString type = row.choice(QStringLiteral("type"));
  // A set of all edges has no picked edge to show it on (mitcad#793).
  if ((second && type != QStringLiteral("two_distances")) || row.checked(QStringLiteral("all_edges"))) {
    return std::nullopt;
  }
  const bool equal = type == QStringLiteral("equal_distance");
  const Selection& reference = row.items(QStringLiteral("reference"));
  const bool flip = row.checked(QStringLiteral("flip"));
  const Selection& edges = row.items(QStringLiteral("edges"));
  const std::optional<EdgeArrow> shown =
      setArrow(edges, model, [&](const SelectionItem& item, const EdgeAt& at) -> std::optional<EdgeArrow> {
        if (equal) {
          return equalChamferArrow(at.sides);
        }
        bool on[2] = {false, false};
        if (!reference.isEmpty() && reference.first().owner == item.owner) {
          const std::string name = reference.first().name.toStdString();
          for (std::size_t k = 0; k < 2; ++k) {
            on[k] = geometry::face_matches(at.body->face_names(at.faces[k]), name);
          }
        }
        const std::optional<int> side = measuredSide(!reference.isEmpty(), on[0], on[1], flip);
        if (!side) {
          return std::nullopt;
        }
        return faceDistanceArrow(at.sides, second ? 1 - *side : *side);
      });
  if (!shown) {
    return std::nullopt;
  }
  Manipulator handle = arrow(shown->origin, shown->direction);
  handle.factor = shown->factor;
  handle.scale = edgesScale(edges, model);
  return handle;
}

// A set of every edge of its body (`all_edges`, mitcad#793): the set's
// All Edges is on; it names the body instead of edges.
bool allEdges(const CommandState& row) { return row.checked(QStringLiteral("all_edges")); }
bool pickedEdges(const CommandState& row) { return !allEdges(row); }

// A set's All Edges check, and the body it then works on.
InputDef allEdgesInput(const QString& tip) {
  return checkInput(QStringLiteral("all_edges"), QObject::tr("All Edges"), false).withTooltip(tip);
}
InputDef allEdgesBody() {
  return selectionInput(QStringLiteral("body"), QObject::tr("Body"), SelectKind::Body, 1, 1)
      .withTooltip(QObject::tr("The body whose every edge the set takes"))
      .withVisible(allEdges);
}

// Every edge and face of the sets (or, for a set of all edges, its body),
// for the body they must share.
Selection allItems(const CommandState& state) {
  Selection items;
  for (int i = 0; i < state.rows(kSets); ++i) {
    items += allEdges(state.row(kSets, i)) ? state.items(rowKey(i, "body")) : state.items(rowKey(i, "edges"));
  }
  return items;
}

// A set of all edges is the feature's only set (the model's rule).
std::optional<Built> allEdgesAlone(const CommandState& state) {
  const int count = state.rows(kSets);
  for (int i = 0; i < count && count > 1; ++i) {
    if (allEdges(state.row(kSets, i))) {
      return Built::failure(QObject::tr("All Edges takes every edge of the body: remove the other sets."),
                            rowKey(i, "all_edges"));
    }
  }
  return std::nullopt;
}

// Whether the panel's first set is of all edges (for the timeline's text).
bool firstAllEdges(const CommandState& state) {
  return state.rows(kSets) > 0 && allEdges(state.row(kSets, 0));
}

// Edges and faces of a set of the model's definition.
Selection setItems(const QJsonObject& set, const QString& body) {
  Selection items;
  for (const QJsonValue& edge : set.value(QStringLiteral("edges")).toArray()) {
    items.append({SelectKind::Edge, body, edge.toString(), QString()});
  }
  for (const QJsonValue& face : set.value(QStringLiteral("faces")).toArray()) {
    items.append({SelectKind::Face, body, face.toString(), QString()});
  }
  return items;
}

// The set's edges and faces, or `all_edges` for a set of all edges.
void addEdges(QJsonObject& set, const CommandState& row) {
  if (allEdges(row)) {
    set.insert(QStringLiteral("all_edges"), true);
    return;
  }
  const Selection& items = row.items(QStringLiteral("edges"));
  const QJsonArray edges = names(items, SelectKind::Edge);
  const QJsonArray faces = names(items, SelectKind::Face);
  if (!edges.isEmpty()) {
    set.insert(QStringLiteral("edges"), edges);
  }
  if (!faces.isEmpty()) {
    set.insert(QStringLiteral("faces"), faces);
  }
}

// A set of the definition into the panel's row: its edges and faces, or
// All Edges on with the feature's body.
void loadEdges(CommandState& state, int row, const QJsonObject& set, const QString& body) {
  if (set.value(QStringLiteral("all_edges")).toBool()) {
    state.setChecked(rowKey(row, "all_edges"), true);
    state.setItems(rowKey(row, "body"), {{SelectKind::Body, body, QString(), QString()}});
    return;
  }
  state.setItems(rowKey(row, "edges"), setItems(set, body));
}

// The sets of a definition: its short form is one set.
QJsonArray setsOf(const QJsonObject& feature) {
  if (feature.contains(kSets)) {
    return feature.value(kSets).toArray();
  }
  QJsonObject set = feature;
  set.remove(QStringLiteral("type"));
  set.remove(QStringLiteral("body"));
  set.remove(QStringLiteral("uid"));
  return {set};
}

bool sameChain(const QJsonArray& sets) {
  bool first = true;
  bool chain = true;
  for (const QJsonValue& value : sets) {
    const bool on = value.toObject().value(QStringLiteral("tangent_chain")).toBool(true);
    if (!first && on != chain) {
      return false;
    }
    chain = on;
    first = false;
  }
  return true;
}

const Choices kFilletSizes = {{QStringLiteral("constant"), QStringLiteral("Constant")},
                              {QStringLiteral("chord_length"), QStringLiteral("Chord Length")},
                              {QStringLiteral("variable"), QStringLiteral("Variable")},
                              {QStringLiteral("asymmetric"), QStringLiteral("Asymmetric")},
                              {QStringLiteral("spline"), QStringLiteral("Spline")},
                              {QStringLiteral("full_round"), QStringLiteral("Full Round")}};

// Full Round (mitcad#2279): the radius follows from the face it rounds
// away, so a set of it has no Radius, and it takes that face's two edges,
// not the face.
bool fullRound(const CommandState& row) { return row.choice(QStringLiteral("size")) == QStringLiteral("full_round"); }

// A tangent set of a constant radius or a chord length, whose tangency
// weight other than 1 makes its rounding the conic between the circular
// rounding's contact lines (mitcad#4862).
bool weightedTangentSize(const CommandState& row) {
  const QString size = row.choice(QStringLiteral("size"));
  return row.choice(QStringLiteral("continuity")) != QStringLiteral("curvature") &&
         (size == QStringLiteral("constant") || size == QStringLiteral("chord_length"));
}

// Topology (mitcad#8064): which edges of a set's picked faces it rounds. The
// inside kind's Fillet is translated here with a disambiguation: the Fillet of
// "Choice" without one is Weld's type, a fillet weld in every language. A
// function, because the language is installed after the lists made at start.
Choices filletTopologies() {
  return Choices{{QStringLiteral("both"), QStringLiteral("Rounded and Fillet")},
                 {QStringLiteral("rounded"), QStringLiteral("Rounded")},
                 {QStringLiteral("fillet"), QCoreApplication::translate("Choice", "Fillet", "inside edges")}};
}

// The other labels of the list above, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kTopologyChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Rounded and Fillet"), QT_TRANSLATE_NOOP("Choice", "Rounded")};

// Whether a set rounds the edges of a picked face.
bool pickedFaces(const CommandState& row) {
  return !allEdges(row) && !fullRound(row) && !names(row.items(QStringLiteral("edges")), SelectKind::Face).isEmpty();
}

QString fullRoundTakesEdges() {
  return QObject::tr("Full Round takes the two edges of the face it rounds away, not the face: pick the face's "
                     "two edges.");
}

// Whether any set of the panel has a radius of this type (mid radii are
// the variable ones', control radii the spline ones').
bool anySize(const CommandState& state, const QString& size) {
  for (int i = 0; i < state.rows(kSets); ++i) {
    if (state.row(kSets, i).choice(QStringLiteral("size")) == size) {
      return true;
    }
  }
  return false;
}

bool anyVariable(const CommandState& state) { return anySize(state, QStringLiteral("variable")); }

bool anySpline(const CommandState& state) { return anySize(state, QStringLiteral("spline")); }

const Choices kChamferTypes = {{QStringLiteral("equal_distance"), QStringLiteral("Equal Distance")},
                               {QStringLiteral("two_distances"), QStringLiteral("Two Distances")},
                               {QStringLiteral("distance_angle"), QStringLiteral("Distance and Angle")}};

// ---------------------------------------------------------------------------
// Several bodies (mitcad#3829, GitHub mitcad/Mitcad#1338): the picks of
// the sets may be on several bodies of one component. OK adds a Fillet or
// Chamfer feature for each body, made of the sets as they reach that body
// (each set's values, its edges and faces there), all of them one undo
// step (Built::more); the preview computes all of them (Built::previewMore).

// The bodies the sets' picks are on, in the order of their first pick.
QStringList pickedBodies(const CommandState& state) {
  QStringList bodies;
  for (const SelectionItem& item : allItems(state)) {
    if (!item.owner.isEmpty() && !bodies.contains(item.owner)) {
      bodies.append(item.owner);
    }
  }
  return bodies;
}

// The panel's state with each set's picks on `body` only; a set with none
// there is no set of that body's feature (inFeature).
CommandState onBody(const CommandState& state, const QString& body) {
  CommandState one = state;
  for (int i = 0; i < state.rows(kSets); ++i) {
    if (allEdges(state.row(kSets, i))) {
      continue;
    }
    Selection items;
    for (const SelectionItem& item : state.items(rowKey(i, "edges"))) {
      if (item.owner == body) {
        items.append(item);
      }
    }
    one.setItems(rowKey(i, "edges"), items);
  }
  return one;
}

// Whether a set is one of the feature's: All Edges, or picks on its body.
bool inFeature(const CommandState& row) {
  return allEdges(row) || !row.items(QStringLiteral("edges")).isEmpty();
}

// The panel's sets that are the feature's (all of them on one body).
std::vector<int> featureRows(const CommandState& state) {
  std::vector<int> rows;
  for (int i = 0; i < state.rows(kSets); ++i) {
    if (inFeature(state.row(kSets, i))) {
      rows.push_back(i);
    }
  }
  return rows;
}

bool spansBodies(const Selection& items) {
  for (const SelectionItem& item : items) {
    if (item.owner != items.first().owner) {
      return true;
    }
  }
  return false;
}

// A body's feature built from the panel's state of its picks.
using BodyBuild = Built (*)(const CommandState& state, const QString& body);
// The input of a set's pick that belongs to one body and is in effect for
// the set's type (a Reference Face, a Start Vertex), or none.
using OwnPick = QString (*)(const CommandState& row);

// Fillet or Chamfer on the picks of the panel: one body as always, or a
// feature for each body of one component.
Built eachBody(const CommandState& state, const CommandContext& context, BodyBuild single, OwnPick ownPick) {
  const QStringList bodies = pickedBodies(state);
  if (bodies.size() <= 1) {
    // Nothing picked yet: no definition, as before.
    return bodies.isEmpty() ? Built() : single(state, bodies.first());
  }
  if (const std::optional<Built> alone = allEdgesAlone(state)) {
    return *alone;
  }
  // The bodies' names and components, read once.
  QHash<QString, QString> bodyNames;
  QHash<QString, QString> components;
  try {
    for (const QJsonValue& value : context.queryArray(QStringLiteral("bodies"))) {
      const QJsonObject body = value.toObject();
      const QString uid = body.value(QStringLiteral("uid")).toString();
      bodyNames.insert(uid, body.value(QStringLiteral("name")).toString(uid));
      components.insert(uid, body.value(QStringLiteral("component")).toString());
    }
  } catch (const std::exception&) {
    // Not read: the bodies are taken as of one component, the model
    // checks each feature as it adds it.
  }
  for (const QString& body : bodies) {
    if (components.value(body) != components.value(bodies.first())) {
      return Built::failure(QObject::tr("Select edges and faces of bodies in one component."), rowKey(0, "edges"));
    }
  }
  // A Reference Face or a Start Vertex is of one body: its set takes the
  // edges of that body only.
  for (int i = 0; i < state.rows(kSets); ++i) {
    const CommandState row = state.row(kSets, i);
    const QString own = ownPick(row);
    if (!own.isEmpty() && spansBodies(row.items(QStringLiteral("edges")))) {
      return Built::failure(own == QStringLiteral("start_vertex")
                                ? QObject::tr("A set with a start vertex takes the edges of one body: give each "
                                              "body a set of its own.")
                                : QObject::tr("A set with a reference face takes the edges of one body: give each "
                                              "body a set of its own."),
                            rowKey(i, own.toLatin1().constData()));
    }
  }
  Built result;
  result.previewMore = true;
  result.input = rowKey(0, "edges");
  for (const QString& body : bodies) {
    Built built = single(onBody(state, body), body);
    const QString name = bodyNames.value(body, body);
    if (!built.error.isEmpty()) {
      // Said of the body it is about.
      built.error = QObject::tr("%1: %2").arg(name, built.error);
      return built;
    }
    if (result.def.isEmpty()) {
      result.def = built.def;
    } else {
      result.more.append(built.def);
    }
    result.names.append(name);
  }
  return result;
}

// What OK adds when the picks are on several bodies.
QString eachBodyNote(const CommandState& state, const QString& feature) {
  const int bodies = static_cast<int>(pickedBodies(state).size());
  if (bodies <= 1) {
    return QString();
  }
  return feature == QStringLiteral("fillet")
             ? QObject::tr("OK adds a fillet to each of the %n bodies, a Timeline feature each.", nullptr, bodies)
             : QObject::tr("OK adds a chamfer to each of the %n bodies, a Timeline feature each.", nullptr, bodies);
}

// The end of the log's line of a feature on several bodies.
QString bodiesText(const CommandState& state) {
  const qsizetype bodies = pickedBodies(state).size();
  return bodies > 1 ? QStringLiteral(" of %1 bodies").arg(bodies) : QString();
}

// --- Setback Corners (mitcad#3952): rows of a vertex and its setback.

const QString kSetbacks = QStringLiteral("setbacks");
// The corners the last preview set back, each with its worked-out setback
// in mm (the report's `setback_corners`), by body and vertex
// (setbackCornerKey): {"F2.b0 V{…}": 4.5, …}. Every body's of a preview
// of a feature on each body (mitcad#4000).
const QString kSetbackCorners = QStringLiteral("setback_corners");

QString setbackKey(int row, const char* id) { return CommandState::rowKey(kSetbacks, row, QString::fromLatin1(id)); }

// A corner of kSetbackCorners: its body and vertex (a body's uid has no
// space).
QString setbackCornerKey(const QString& body, const QString& vertex) {
  return QStringLiteral("%1 %2").arg(body, vertex);
}

// Whether the preview listed corners on `body`.
bool knowsCornersOn(const QJsonObject& known, const QString& body) {
  const QString prefix = body + QLatin1Char(' ');
  for (auto it = known.constBegin(); it != known.constEnd(); ++it) {
    if (it.key().startsWith(prefix)) {
      return true;
    }
  }
  return false;
}

// Whether a fillet sets corners back: Corner Type Setback, or a set of
// Curvature (G2) roundings, whose corners are patches with either type.
bool filletSetsBack(const CommandState& state) {
  if (state.choice(QStringLiteral("corner")) == QStringLiteral("setback")) {
    return true;
  }
  for (int i = 0; i < state.rows(kSets); ++i) {
    const CommandState row = state.row(kSets, i);
    if (!fullRound(row) && row.choice(QStringLiteral("continuity")) == QStringLiteral("curvature")) {
      return true;
    }
  }
  return false;
}

// Whether a chamfer sets corners back: Corner Type Blend, of Type Edge (a
// vertex chamfer, mitcad#3943, has no corner type).
bool chamferSetsBack(const CommandState& state) {
  return state.choice(QStringLiteral("form")) != QStringLiteral("vertex") &&
         state.choice(QStringLiteral("corner")) == QStringLiteral("blend");
}

// The Setback Corners list: a vertex and the distance from it at which
// the roundings or bevels stop; shown while the feature sets corners back.
InputDef setbacksInput(const QString& vertexTip, const QString& distanceTip,
                       bool (*shown)(const CommandState&)) {
  return listInput(kSetbacks, QObject::tr("Setback Corners"),
                   {selectionInput(QStringLiteral("vertex"), QObject::tr("Vertex"), SelectKind::Vertex, 1, 1)
                        .withTooltip(vertexTip),
                    valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length, QString())
                        .withStepMinimum(0.0, true)
                        .withTooltip(distanceTip)},
                   QObject::tr("Add Corner"), QObject::tr("Corner %1"), 0)
      .withVisible(shown);
}

// A Setback Corners row's vertex on no body the panel's edges are on.
std::optional<Built> setbacksOffBodies(const CommandState& state, bool shown) {
  if (!shown) {
    return std::nullopt;
  }
  const QStringList bodies = pickedBodies(state);
  for (int k = 0; k < state.rows(kSetbacks); ++k) {
    const Selection& vertex = state.items(setbackKey(k, "vertex"));
    if (!vertex.isEmpty() && !bodies.isEmpty() && !bodies.contains(vertex.first().owner)) {
      return Built::failure(QObject::tr("Pick the setback corner on a body whose edges are picked."),
                            setbackKey(k, "vertex"));
    }
  }
  return std::nullopt;
}

// The Setback Corners on `body` into the definition (`setbacks`): each
// row with a distance; a row whose distance is still empty waits for the
// preview's worked-out setback (takeSetbackCorners), its corner worked out
// until then. Nothing while the list is hidden.
std::optional<Built> addSetbacks(QJsonObject& def, const CommandState& state, const QString& body, bool shown) {
  if (!shown) {
    return std::nullopt;
  }
  const QJsonObject known = state.object(kSetbackCorners);
  QJsonArray list;
  for (int k = 0; k < state.rows(kSetbacks); ++k) {
    const Selection& vertex = state.items(setbackKey(k, "vertex"));
    if (vertex.isEmpty() || vertex.first().owner != body) {
      continue;
    }
    const QString distance = state.expression(setbackKey(k, "distance"));
    if (distance.isEmpty()) {
      // The preview lists the corners of every body (mitcad#4000); a body
      // whose feature listed none is not judged.
      if (knowsCornersOn(known, body) && !known.contains(setbackCornerKey(body, vertex.first().name))) {
        return Built::failure(QObject::tr("Setback corner %1 is not a corner the feature sets back: pick a "
                                          "vertex where three or more of its edges meet.")
                                  .arg(k + 1),
                              setbackKey(k, "vertex"));
      }
      continue;
    }
    list.append(QJsonObject{{QStringLiteral("vertex"), vertex.first().name}, {QStringLiteral("distance"), distance}});
  }
  if (!list.isEmpty()) {
    def.insert(kSetbacks, list);
  }
  return std::nullopt;
}

// A preview's corners with their worked-out setbacks (mitcad#3952): kept
// for the rows, and each row whose distance is empty starts at its
// corner's, exactly; true when one did, so that the preview is computed
// with it (the same corner, so the same shape).
bool takeSetbackCorners(QJsonObject& report, CommandState& state) {
  if (!report.contains(kSetbackCorners)) {
    return false;
  }
  QJsonObject known;
  for (const QJsonValue& value : report.value(kSetbackCorners).toArray()) {
    const QJsonObject corner = value.toObject();
    known.insert(setbackCornerKey(corner.value(QStringLiteral("body")).toString(),
                                  corner.value(QStringLiteral("vertex")).toString()),
                 corner.value(QStringLiteral("distance")));
  }
  state.setObject(kSetbackCorners, known);
  bool filled = false;
  const CommandState& now = state;
  for (int k = 0; k < now.rows(kSetbacks); ++k) {
    const Selection vertex = now.items(setbackKey(k, "vertex"));
    const QString key = setbackKey(k, "distance");
    if (vertex.isEmpty() || !state.expression(key).isEmpty()) {
      continue;
    }
    // The row's corner on its own body (mitcad#4000: a row on any body of
    // the picks).
    const QString corner = setbackCornerKey(vertex.first().owner, vertex.first().name);
    if (!known.contains(corner)) {
      continue;
    }
    const double distance = known.value(corner).toDouble();
    const QString text =
        QStringLiteral("%1 mm").arg(QString::number(distance, 'g', QLocale::FloatingPointShortest));
    state.setText(key, text);
    state.setExpression(key, text);
    state.setValue(key, distance);
    filled = true;
  }
  return filled;
}

// The Setback Corners of a fillet or chamfer being edited.
void loadSetbacks(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QString body = str(feature, "body");
  const QJsonArray list = feature.value(kSetbacks).toArray();
  state.setRows(kSetbacks, static_cast<int>(list.size()));
  for (int k = 0; k < list.size(); ++k) {
    const QJsonObject setback = list[k].toObject();
    state.setItems(setbackKey(k, "vertex"),
                   {{SelectKind::Vertex, body, str(setback, "vertex"), QStringLiteral("point")}});
    loadValue(state, setbackKey(k, "distance"), setback.value(QStringLiteral("distance")), feature, context);
  }
}

} // namespace

// ---------------------------------------------------------------------------
// Fillet

CommandDef filletCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.fillet");
  def.name = QObject::tr("Fillet");
  def.icon = QStringLiteral("fillet");
  def.tooltip = QObject::tr("Rounds edges, each set of edges with its own radius");
  def.shortcut = QKeySequence(Qt::Key_F);
  def.keywords = {QStringLiteral("round"), QStringLiteral("blend")};
  def.featureType = QStringLiteral("fillet");
  def.describeBefore = true; // the edges are gone after it
  const auto sizeIs = [](const QString& size) {
    return [size](const CommandState& row) { return row.choice(QStringLiteral("size")) == size; };
  };
  // Up and Down stop above 0 (mitcad#1254), except a Variable set's start
  // and end radius, which may be 0 (mitcad#3798): they step down to 0
  // (mitcad#3850).
  const auto aboveZero = [](const CommandState& row) {
    return row.choice(QStringLiteral("size")) != QStringLiteral("variable");
  };
  def.inputs = {
      listInput(kSets, QObject::tr("Edge Sets"),
                {allEdgesInput(QObject::tr("Round every edge of a body, also the edges a later edit adds")),
                 selectionInput(QStringLiteral("edges"), QObject::tr("Edges"),
                                SelectKind::Edge | SelectKind::Face, 1, 0)
                     .withTooltip(QObject::tr("Edges or a face's edges; Full Round: the face's two edges; click "
                                              "an item to remove it"))
                     .withHoverChain(SelectKind::Edge, QStringLiteral("tangent_chain"))
                     // Full Round takes edges only (mitcad#2279).
                     .withPickRule(nullptr,
                                   [](const SelectionItem& item, const CommandState& row) {
                                     return !(fullRound(row) && item.kind == SelectKind::Face);
                                   })
                     .withRefusedHint([](const SelectionItem& item, const CommandState&) {
                       return item.kind == SelectKind::Face ? fullRoundTakesEdges() : QString();
                     })
                     .withVisible(pickedEdges),
                 allEdgesBody(),
                 choiceInput(QStringLiteral("topology"), QObject::tr("Topology"), filletTopologies(),
                             QStringLiteral("both"))
                     .withTooltip(QObject::tr("The picked faces' edges to round. Rounded: outside edges; Fillet: "
                                              "inside edges"))
                     .withVisible(pickedFaces),
                 choiceInput(QStringLiteral("size"), QObject::tr("Radius Type"), kFilletSizes,
                             QStringLiteral("constant"))
                     .withTooltip(QObject::tr("One radius, a chord length, radii along the chain or a distance "
                                              "per face; Full Round: worked out")),
                 valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length,
                            QStringLiteral("2 mm"))
                     .withStepMinimumAboveWhen(0.0, aboveZero) // a radius above 0 (mitcad#1254)
                     .withTooltip(QObject::tr("The radius, or the first size of the other radius types"))
                     // A new fillet starts with the radius of the last one (mitcad#1028).
                     .withRemembered()
                     // Full Round works its radius out (mitcad#2279).
                     .withVisible([](const CommandState& row) { return !fullRound(row); })
                     .withManipulator([](const CommandState& row,
                                         const CommandContext& model) -> std::optional<Manipulator> {
                       // A handle at the middle of the rounding of the set's
                       // first edge, for a constant radius; after a
                       // double-click that opened the edit, of the set's
                       // edge nearest it (setArrow, mitcad#4637).
                       if (row.choice(QStringLiteral("size")) != QStringLiteral("constant") || allEdges(row)) {
                         return std::nullopt;
                       }
                       const Selection& edges = row.items(QStringLiteral("edges"));
                       const std::optional<EdgeArrow> shown =
                           setArrow(edges, model, [](const SelectionItem& /*item*/, const EdgeAt& at) {
                             return filletArrow(at.sides);
                           });
                       if (!shown) {
                         return std::nullopt;
                       }
                       Manipulator handle = arrow(shown->origin, shown->direction);
                       handle.factor = shown->factor;
                       handle.scale = edgesScale(edges, model);
                       return handle;
                     }),
                 valueInput(QStringLiteral("end"), QObject::tr("End Radius"), ValueKind::Length,
                            QStringLiteral("4 mm")).withStepMinimumAboveWhen(0.0, aboveZero)
                     .withTooltip(QObject::tr("The radius at the end; a spline's last control radius"))
                     .withVisible([](const CommandState& row) {
                       const QString size = row.choice(QStringLiteral("size"));
                       return size == QStringLiteral("variable") || size == QStringLiteral("spline");
                     }),
                 textInput(QStringLiteral("knots"), QObject::tr("Knots"))
                     .withTooltip(QObject::tr("The spline's knots from 0 to 1; empty: evenly spaced"))
                     .withVisible(sizeIs(QStringLiteral("spline"))),
                 valueInput(QStringLiteral("distance2"), QObject::tr("Distance 2"), ValueKind::Length,
                            QStringLiteral("4 mm")).withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("The distance from the edge on the other face"))
                     .withVisible(sizeIs(QStringLiteral("asymmetric"))),
                 selectionInput(QStringLiteral("start_vertex"), QObject::tr("Start Vertex"),
                                SelectKind::Vertex, 0, 1)
                     .withTooltip(QObject::tr("Where the radius starts: an end of the chain or a corner of the picked "
                                              "face; none: automatic"))
                     .withVisible([](const CommandState& row) {
                       const QString size = row.choice(QStringLiteral("size"));
                       return size == QStringLiteral("variable") || size == QStringLiteral("spline");
                     }),
                 selectionInput(QStringLiteral("reference"), QObject::tr("Reference Face"),
                                SelectKind::Face, 0, 1)
                     .withTooltip(QObject::tr("The face the first distance is measured on; none: "
                                              "each edge's first face"))
                     .withVisible(sizeIs(QStringLiteral("asymmetric"))),
                 flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
                     .withTooltip(QObject::tr("Measure the first distance on the other face"))
                     .withVisible(sizeIs(QStringLiteral("asymmetric"))),
                 choiceInput(QStringLiteral("continuity"), QObject::tr("Continuity"),
                             {{QStringLiteral("tangent"), QStringLiteral("Tangent (G1)")},
                              {QStringLiteral("curvature"), QStringLiteral("Curvature (G2)")}},
                             QStringLiteral("tangent"))
                     .withTooltip(QObject::tr("Tangent: a circular rounding. Curvature: it also bends as little "
                                              "as the faces where it touches them"))
                     // A full round is a circle's arc (G1).
                     .withVisible([](const CommandState& row) { return !fullRound(row); }),
                 valueInput(QStringLiteral("weight"), QObject::tr("Tangency Weight"), ValueKind::Unitless,
                            QStringLiteral("1"))
                     .withTooltip(QObject::tr("0.1 to 2: how far the rounding keeps to the faces before it "
                                              "turns; tangent at 1: circular"))
                     // Also on a tangent set of a radius or chord length:
                     // a weight other than 1 makes it a conic (mitcad#4862).
                     .withVisible([](const CommandState& row) {
                       return !fullRound(row) &&
                              (row.choice(QStringLiteral("continuity")) == QStringLiteral("curvature") ||
                               weightedTangentSize(row));
                     })},
                QObject::tr("Add Set"), QObject::tr("Set %1")),
      listInput(kMid, QObject::tr("Mid Radii"),
                {valueInput(QStringLiteral("set"), QObject::tr("Set"), ValueKind::Unitless, QStringLiteral("1"))
                     .withTooltip(QObject::tr("The number of the variable set the radius is on")),
                 valueInput(QStringLiteral("position"), QObject::tr("Position"), ValueKind::Unitless,
                            QStringLiteral("0.5"))
                     .withTooltip(QObject::tr("Where along the chain, 0 at the start to 1 at the end")),
                 valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length,
                            QStringLiteral("3 mm")).withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("The rounding's radius at that position along the chain"))},
                QObject::tr("Add Mid Radius"), QObject::tr("Mid %1"), 0)
          .withVisible(anyVariable),
      // The control radii of spline sets between the first and the last
      // (mitcad#464), in order along the chain.
      listInput(kControl, QObject::tr("Control Radii"),
                {valueInput(QStringLiteral("set"), QObject::tr("Set"), ValueKind::Unitless, QStringLiteral("1"))
                     .withTooltip(QObject::tr("The number of the spline set the control radius is of")),
                 valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length,
                            QStringLiteral("3 mm")).withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("A control radius between the set's Radius and End Radius, in "
                                              "order along the chain"))},
                QObject::tr("Add Control Radius"), QObject::tr("Control %1"), 0)
          .withVisible(anySpline),
      checkInput(QStringLiteral("tangent_chain"), QObject::tr("Tangent Chain"), true)
          .withTooltip(QObject::tr("Also round the edges that continue the selected ones smoothly")),
      choiceInput(QStringLiteral("corner"), QObject::tr("Corner Type"),
                  {{QStringLiteral("rolling_ball"), QStringLiteral("Rolling Ball")},
                   {QStringLiteral("setback"), QStringLiteral("Setback")}},
                  QStringLiteral("rolling_ball"))
          .withTooltip(QObject::tr("How roundings meet at a corner: as a rolling ball, or stopped short and "
                                   "closed by a smooth patch"))
          // G2 roundings meet in a free-form patch with either corner type
          // (mitcad#2332).
          .withRowNote([](const CommandState& state, const CommandContext&) -> QString {
            for (int i = 0; i < state.rows(kSets); ++i) {
              const CommandState row = state.row(kSets, i);
              if (!fullRound(row) && row.choice(QStringLiteral("continuity")) == QStringLiteral("curvature")) {
                return QObject::tr("G2 roundings meet in a free-form patch, not a ball; Setback starts it "
                                   "1.5 times the radius from the corner");
              }
            }
            return QString();
          }),
      // The setback asked for at chosen corners (mitcad#3952).
      setbacksInput(QObject::tr("A corner the fillet sets back, where three or more rounded edges meet"),
                    QObject::tr("How far from the corner the roundings stop; starts at the worked-out distance"),
                    filletSetsBack),
  };
  def.enabled = [&context] { return hasBodies(context); };

  // A fillet of the sets on one body: the sets that reach it, with their
  // values (eachBody, mitcad#3829).
  const BodyBuild bodyBuild = [](const CommandState& state, const QString& body) -> Built {
    Built result;
    if (const std::optional<Built> alone = allEdgesAlone(state)) {
      return *alone;
    }
    const bool chain = state.checked(QStringLiteral("tangent_chain"));
    const bool rolling = state.choice(QStringLiteral("corner")) == QStringLiteral("rolling_ball");
    result.def = {{QStringLiteral("type"), QStringLiteral("fillet")}, {QStringLiteral("body"), body}};
    // The sets of this body's feature: all of them on one body.
    const std::vector<int> rows = featureRows(state);
    const int count = state.rows(kSets);
    const CommandState first = state.row(kSets, rows.empty() ? 0 : rows.front());
    if (rows.size() == 1 && chain && rolling && !allEdges(first) &&
        first.choice(QStringLiteral("size")) == QStringLiteral("constant") &&
        first.choice(QStringLiteral("continuity")) == QStringLiteral("tangent") &&
        names(first.items(QStringLiteral("edges")), SelectKind::Face).isEmpty()) {
      // The short form: one set of edges with a constant radius.
      result.def.insert(QStringLiteral("edges"), names(first.items(QStringLiteral("edges")), SelectKind::Edge));
      result.def.insert(QStringLiteral("radius"), first.expression(QStringLiteral("radius")));
      return result;
    }
    // The mid radii of each variable set, by position.
    std::vector<std::vector<std::pair<double, QJsonValue>>> mids(static_cast<std::size_t>(count));
    for (int k = 0; k < state.rows(kMid) && anyVariable(state); ++k) {
      const double set = state.value(midKey(k, "set"));
      const double position = state.value(midKey(k, "position"));
      const int index = static_cast<int>(std::lround(set)) - 1;
      if (!(std::abs(set - std::round(set)) < 1e-9) || index < 0 || index >= count ||
          state.row(kSets, index).choice(QStringLiteral("size")) != QStringLiteral("variable")) {
        return Built::failure(QObject::tr("Mid radius %1 is not on a variable set.").arg(k + 1), midKey(k, "set"));
      }
      if (!(position > 0.0 && position < 1.0)) {
        return Built::failure(QObject::tr("Mid radius %1: the position must be between 0 and 1.").arg(k + 1),
                              midKey(k, "position"));
      }
      mids[static_cast<std::size_t>(index)].emplace_back(position, state.expression(midKey(k, "radius")));
    }
    // The control radii of each spline set between its first and its last.
    std::vector<QJsonArray> controls(static_cast<std::size_t>(count));
    for (int k = 0; k < state.rows(kControl) && anySpline(state); ++k) {
      const double set = state.value(controlKey(k, "set"));
      const int index = static_cast<int>(std::lround(set)) - 1;
      if (!(std::abs(set - std::round(set)) < 1e-9) || index < 0 || index >= count ||
          state.row(kSets, index).choice(QStringLiteral("size")) != QStringLiteral("spline")) {
        return Built::failure(QObject::tr("Control radius %1 is not on a spline set.").arg(k + 1),
                              controlKey(k, "set"));
      }
      controls[static_cast<std::size_t>(index)].append(state.expression(controlKey(k, "radius")));
    }
    QJsonArray sets;
    for (const int i : rows) {
      const CommandState row = state.row(kSets, i);
      const QString size = row.choice(QStringLiteral("size"));
      QJsonObject sizeDef{{QStringLiteral("type"), size}};
      QJsonObject set;
      if (allEdges(row) && (size == QStringLiteral("variable") || size == QStringLiteral("spline")) &&
          !row.items(QStringLiteral("start_vertex")).isEmpty()) {
        return Built::failure(QObject::tr("All Edges has no start vertex: clear it."), rowKey(i, "start_vertex"));
      }
      if (size == QStringLiteral("full_round")) {
        // No values: the radius follows from the face (mitcad#2279).
        if (allEdges(row) || !names(row.items(QStringLiteral("edges")), SelectKind::Face).isEmpty()) {
          return Built::failure(fullRoundTakesEdges(), rowKey(i, "edges"));
        }
        // One edge picked: the panel waits for the face's other edge
        // instead of failing a preview of one (asks, not a failure).
        if (names(row.items(QStringLiteral("edges")), SelectKind::Edge).size() < 2) {
          return Built::asking(QObject::tr("Full Round: pick the face's edge on its other side too."),
                               rowKey(i, "edges"));
        }
      } else if (size == QStringLiteral("chord_length")) {
        sizeDef.insert(QStringLiteral("length"), row.expression(QStringLiteral("radius")));
      } else if (size == QStringLiteral("variable")) {
        sizeDef.insert(QStringLiteral("start"), row.expression(QStringLiteral("radius")));
        sizeDef.insert(QStringLiteral("end"), row.expression(QStringLiteral("end")));
        const Selection& vertex = row.items(QStringLiteral("start_vertex"));
        if (!vertex.isEmpty()) {
          if (vertex.first().owner != body) {
            return Built::failure(QObject::tr("The start vertex must be on the filleted body."),
                                  rowKey(i, "start_vertex"));
          }
          sizeDef.insert(QStringLiteral("start_vertex"), vertex.first().name);
        }
        auto& mid = mids[static_cast<std::size_t>(i)];
        std::sort(mid.begin(), mid.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
        QJsonArray radii;
        for (const auto& [position, radius] : mid) {
          radii.append(QJsonObject{{QStringLiteral("position"), position}, {QStringLiteral("radius"), radius}});
        }
        if (!radii.isEmpty()) {
          sizeDef.insert(QStringLiteral("mid"), radii);
        }
        // The law the set was loaded with (an imported fillet's natural
        // law, mitcad#3687): the panel has no input for it and keeps it.
        const QString law = row.text(QStringLiteral("law"));
        if (!law.isEmpty()) {
          sizeDef.insert(QStringLiteral("law"), law);
        }
      } else if (size == QStringLiteral("spline")) {
        QJsonArray radii{row.expression(QStringLiteral("radius"))};
        for (const QJsonValue& radius : controls[static_cast<std::size_t>(i)]) {
          radii.append(radius);
        }
        radii.append(row.expression(QStringLiteral("end")));
        const std::optional<QJsonArray> knots =
            splineKnots(row.text(QStringLiteral("knots")), static_cast<int>(radii.size()));
        if (!knots) {
          return Built::failure(QObject::tr("The knots must be numbers."), rowKey(i, "knots"));
        }
        sizeDef.insert(QStringLiteral("knots"), *knots);
        sizeDef.insert(QStringLiteral("radii"), radii);
        const Selection& vertex = row.items(QStringLiteral("start_vertex"));
        if (!vertex.isEmpty()) {
          if (vertex.first().owner != body) {
            return Built::failure(QObject::tr("The start vertex must be on the filleted body."),
                                  rowKey(i, "start_vertex"));
          }
          sizeDef.insert(QStringLiteral("start_vertex"), vertex.first().name);
        }
      } else if (size == QStringLiteral("asymmetric")) {
        sizeDef.insert(QStringLiteral("distance1"), row.expression(QStringLiteral("radius")));
        sizeDef.insert(QStringLiteral("distance2"), row.expression(QStringLiteral("distance2")));
        if (row.checked(QStringLiteral("flip"))) {
          sizeDef.insert(QStringLiteral("flip"), true);
        }
        const Selection& reference = row.items(QStringLiteral("reference"));
        if (!reference.isEmpty()) {
          if (reference.first().owner != body) {
            return Built::failure(QObject::tr("The reference face must be on the filleted body."),
                                  rowKey(i, "reference"));
          }
          set.insert(QStringLiteral("reference_face"), reference.first().name);
        }
      } else {
        sizeDef.insert(QStringLiteral("radius"), row.expression(QStringLiteral("radius")));
      }
      set.insert(QStringLiteral("size"), sizeDef);
      addEdges(set, row);
      if (pickedFaces(row) && row.choice(QStringLiteral("topology")) != QStringLiteral("both")) {
        set.insert(QStringLiteral("topology"), row.choice(QStringLiteral("topology")));
      }
      if (!chain) {
        set.insert(QStringLiteral("tangent_chain"), false);
      }
      if (!fullRound(row) && row.choice(QStringLiteral("continuity")) == QStringLiteral("curvature")) {
        set.insert(QStringLiteral("continuity"), QStringLiteral("curvature"));
        set.insert(QStringLiteral("tangency_weight"), row.expression(QStringLiteral("weight")));
        // The cross-section the set was loaded with (an imported G2
        // rounding's two quartic spans, mitcad#3878): the panel has no
        // input for it and keeps it.
        const QString section = row.text(QStringLiteral("section"));
        if (!section.isEmpty()) {
          set.insert(QStringLiteral("section"), section);
        }
      } else if (weightedTangentSize(row)) {
        // A tangent set's weight other than 1: its conic (mitcad#4862).
        const QString weight = row.expression(QStringLiteral("weight"));
        if (!weight.isEmpty() && weight != QStringLiteral("1")) {
          set.insert(QStringLiteral("tangency_weight"), weight);
        }
      }
      sets.append(set);
    }
    result.def.insert(kSets, sets);
    if (!rolling) {
      result.def.insert(QStringLiteral("rolling_ball_corners"), false);
    }
    // How two roundings wider than a narrow face meet, as the fillet was
    // loaded with (an imported fillet's contact line, mitcad#5622): the
    // panel has no input for it and keeps it.
    const QString ride = state.text(QStringLiteral("narrow_face_ride"));
    if (!ride.isEmpty()) {
      result.def.insert(QStringLiteral("narrow_face_ride"), ride);
    }
    if (const std::optional<Built> failed = addSetbacks(result.def, state, body, filletSetsBack(state))) {
      return *failed;
    }
    return result;
  };
  def.build = [bodyBuild](const CommandState& state, const CommandContext& context) {
    if (const std::optional<Built> failed = setbacksOffBodies(state, filletSetsBack(state))) {
      return *failed;
    }
    return eachBody(state, context, bodyBuild, [](const CommandState& row) -> QString {
      // A Start Vertex of a variable or spline radius, a Reference Face of
      // an asymmetric one.
      const QString size = row.choice(QStringLiteral("size"));
      if ((size == QStringLiteral("variable") || size == QStringLiteral("spline")) &&
          !row.items(QStringLiteral("start_vertex")).isEmpty()) {
        return QStringLiteral("start_vertex");
      }
      if (size == QStringLiteral("asymmetric") && !row.items(QStringLiteral("reference")).isEmpty()) {
        return QStringLiteral("reference");
      }
      return QString();
    });
  };
  // A fillet on each body of the picks (mitcad#3829).
  def.note = [](const CommandState& state, const CommandContext&) {
    return eachBodyNote(state, QStringLiteral("fillet"));
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    const QJsonArray sets = setsOf(feature);
    state.setRows(kSets, static_cast<int>(sets.size()));
    int mids = 0;
    int controls = 0;
    for (int i = 0; i < sets.size(); ++i) {
      const QJsonObject set = sets[i].toObject();
      loadEdges(state, i, set, body);
      if (!feature.contains(kSets)) {
        state.setChoice(rowKey(i, "size"), QStringLiteral("constant"));
        loadValue(state, rowKey(i, "radius"), feature.value(QStringLiteral("radius")), feature, context);
        continue;
      }
      const QJsonObject size = set.value(QStringLiteral("size")).toObject();
      const QString type = str(size, "type");
      state.setChoice(rowKey(i, "size"), type);
      state.setChoice(rowKey(i, "topology"),
                      set.value(QStringLiteral("topology")).toString(QStringLiteral("both")));
      loadValue(state, rowKey(i, "radius"),
                type == QStringLiteral("chord_length") ? size.value(QStringLiteral("length"))
                : type == QStringLiteral("variable")   ? size.value(QStringLiteral("start"))
                : type == QStringLiteral("asymmetric") ? size.value(QStringLiteral("distance1"))
                                                       : size.value(QStringLiteral("radius")),
                feature, context);
      loadValue(state, rowKey(i, "end"), size.value(QStringLiteral("end")), feature, context);
      loadValue(state, rowKey(i, "distance2"), size.value(QStringLiteral("distance2")), feature, context);
      if (type == QStringLiteral("spline")) {
        // The first control radius is the set's radius, the last its end
        // radius, the others control radii of the panel's list.
        const QJsonArray radii = size.value(QStringLiteral("radii")).toArray();
        QStringList knots;
        for (const QJsonValue& knot : size.value(QStringLiteral("knots")).toArray()) {
          knots.append(number(knot.toDouble()));
        }
        state.setText(rowKey(i, "knots"), knots.join(QStringLiteral(", ")));
        if (!radii.isEmpty()) {
          loadValue(state, rowKey(i, "radius"), radii.first(), feature, context);
          loadValue(state, rowKey(i, "end"), radii.last(), feature, context);
        }
        for (int k = 1; k + 1 < radii.size(); ++k) {
          state.setRows(kControl, controls + 1);
          state.setText(controlKey(controls, "set"), QString::number(i + 1));
          loadValue(state, controlKey(controls, "radius"), radii[k], feature, context);
          ++controls;
        }
      }
      state.setChecked(rowKey(i, "flip"), size.value(QStringLiteral("flip")).toBool());
      if (set.contains(QStringLiteral("reference_face"))) {
        state.setItems(rowKey(i, "reference"),
                       {itemOf(QJsonObject{{QStringLiteral("body"), body},
                                           {QStringLiteral("face"), set.value(QStringLiteral("reference_face"))}},
                               context)});
      }
      if (size.contains(QStringLiteral("start_vertex"))) {
        state.setItems(rowKey(i, "start_vertex"),
                       {{SelectKind::Vertex, body, str(size, "start_vertex"), QStringLiteral("point")}});
      }
      for (const QJsonValue& value : size.value(QStringLiteral("mid")).toArray()) {
        const QJsonObject mid = value.toObject();
        state.setRows(kMid, mids + 1);
        state.setText(midKey(mids, "set"), QString::number(i + 1));
        state.setText(midKey(mids, "position"), number(mid.value(QStringLiteral("position")).toDouble()));
        loadValue(state, midKey(mids, "radius"), mid.value(QStringLiteral("radius")), feature, context);
        ++mids;
      }
      if (size.contains(QStringLiteral("law"))) {
        state.setText(rowKey(i, "law"), str(size, "law"));
      }
      state.setChoice(rowKey(i, "continuity"),
                      set.value(QStringLiteral("continuity")).toString(QStringLiteral("tangent")));
      if (set.contains(QStringLiteral("tangency_weight"))) {
        loadCount(state, rowKey(i, "weight"), set.value(QStringLiteral("tangency_weight")), feature, context);
      }
      if (set.contains(QStringLiteral("section"))) {
        state.setText(rowKey(i, "section"), str(set, "section"));
      }
      state.setChecked(QStringLiteral("tangent_chain"), set.value(QStringLiteral("tangent_chain")).toBool(true));
    }
    state.setChoice(QStringLiteral("corner"),
                    feature.value(QStringLiteral("rolling_ball_corners")).toBool(true)
                        ? QStringLiteral("rolling_ball")
                        : QStringLiteral("setback"));
    // (Kept through the edit, mitcad#5622.)
    if (feature.contains(QStringLiteral("narrow_face_ride"))) {
      state.setText(QStringLiteral("narrow_face_ride"), str(feature, "narrow_face_ride"));
    }
    loadSetbacks(feature, state, context);
  };
  // The corners the preview sets back start the Setback Corners rows
  // (mitcad#3952).
  def.previewReported = takeSetbackCorners;

  // The tangent chain is one setting for all sets in the panel.
  def.canEdit = [](const QJsonObject& feature) { return sameChain(setsOf(feature)); };

  def.describe = [](const CommandState& state, const CommandContext& context) {
    if (firstAllEdges(state)) {
      return QStringLiteral("Added fillet on all edges");
    }
    const int count = state.rows(kSets);
    // A full round (mitcad#2279) is named so where every set is one.
    bool rounds = count > 0;
    for (int i = 0; i < count; ++i) {
      rounds = rounds && fullRound(state.row(kSets, i));
    }
    return QStringLiteral("Added %1 on %2 edge(s)%3%4")
        .arg(rounds ? QStringLiteral("full round fillet") : QStringLiteral("fillet"))
        .arg(context.edgeCount(allItems(state)))
        .arg(count > 1 ? QStringLiteral(" in %1 sets").arg(count) : QString())
        .arg(bodiesText(state));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Chamfer

// ---------------------------------------------------------------------------
// Chamfer's vertex form (mitcad#3943): Type Vertex cuts corners off. Each
// row picks a vertex and gives it an Equal Distance or Three Distances, D1,
// D2 and D3 along the vertex's edges in the order of the edges' names, each
// with its arrow and its label at its edge in the view.

namespace {

const QString kVertices = QStringLiteral("vertices");

QString vertexKey(int row, const char* id) {
  return CommandState::rowKey(kVertices, row, QString::fromLatin1(id));
}

const Choices kChamferForms = {{QStringLiteral("edge"), QStringLiteral("Edge")},
                               {QStringLiteral("vertex"), QStringLiteral("Vertex")}};
const Choices kVertexSizes = {{QStringLiteral("equal"), QStringLiteral("Equal Distance")},
                              {QStringLiteral("three"), QStringLiteral("Three Distances")}};

// The labels the lists above add, in the panel's context (lupdate reads
// them here; the panel translates every choice label in "Choice").
[[maybe_unused]] const char* const kVertexChoiceLabels[] = {
    QT_TRANSLATE_NOOP("Choice", "Edge"), QT_TRANSLATE_NOOP("Choice", "Vertex"),
    QT_TRANSLATE_NOOP("Choice", "Equal Distance"), QT_TRANSLATE_NOOP("Choice", "Three Distances")};

// The value inputs of Three Distances, D1 to D3.
const std::array<const char*, 3> kEdgeDistances = {"d1", "d2", "d3"};

bool vertexForm(const CommandState& state) {
  return state.choice(QStringLiteral("form")) == QStringLiteral("vertex");
}
bool edgeForm(const CommandState& state) { return !vertexForm(state); }
bool threeDistances(const CommandState& row) {
  return row.choice(QStringLiteral("distances")) == QStringLiteral("three");
}
bool equalDistance(const CommandState& row) { return !threeDistances(row); }

// An edge at a picked vertex: its name, the way it runs from the vertex
// (to its other end) and its length, placed as the view shows the body.
struct VertexEdge {
  QString name;
  gp_Pnt from;
  gp_Dir along;
  double length = 0.0;
};

// The edges at a picked vertex in the order D1, D2 and D3 take them (by
// name); none when the vertex is not found.
std::vector<VertexEdge> vertexEdges(const SelectionItem& item, const CommandContext& model) {
  std::vector<VertexEdge> edges;
  if (item.kind != SelectKind::Vertex) {
    return edges;
  }
  const auto body = model.bodyShape(item.owner);
  if (!body) {
    return edges;
  }
  const std::vector<int> found = body->find_vertices(item.name.toStdString());
  if (found.size() != 1) {
    return edges;
  }
  const TopoDS_Vertex& vertex = body->vertex(found.front());
  const gp_Pnt at = BRep_Tool::Pnt(vertex);
  const gp_Trsf placement = model.itemShape(item).Location().Transformation();
  for (int i = 0; i < body->edge_count(); ++i) {
    const TopoDS_Edge& edge = body->edge(i);
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    TopoDS_Vertex first;
    TopoDS_Vertex last;
    TopExp::Vertices(edge, first, last);
    const bool atFirst = !first.IsNull() && first.IsSame(vertex);
    const bool atLast = !last.IsNull() && last.IsSame(vertex);
    if (atFirst == atLast) {
      // Not at the vertex, or closed there.
      continue;
    }
    const gp_Pnt end = BRep_Tool::Pnt(atFirst ? last : first);
    const double length = at.Distance(end);
    if (!(length > 0.0)) {
      continue;
    }
    edges.push_back(VertexEdge{QString::fromStdString(body->edge_name(i)), at.Transformed(placement),
                               gp_Dir(gp_Vec(at, end)).Transformed(placement), length});
  }
  std::sort(edges.begin(), edges.end(), [](const VertexEdge& a, const VertexEdge& b) { return a.name < b.name; });
  return edges;
}

// The arrow of a row's distance along the vertex's edge `edge` (the Equal
// Distance's along the first), its knob where the cut meets the edge.
std::optional<Manipulator> vertexHandle(const CommandState& row, const CommandContext& model, std::size_t edge) {
  const Selection& picked = row.items(QStringLiteral("vertex"));
  if (picked.isEmpty()) {
    return std::nullopt;
  }
  const std::vector<VertexEdge> edges = vertexEdges(picked.first(), model);
  if (edge >= edges.size()) {
    return std::nullopt;
  }
  Manipulator handle = arrow(edges[edge].from, edges[edge].along);
  handle.minimum = 0.0;
  handle.maximum = edges[edge].length;
  handle.scale = edges[edge].length;
  return handle;
}

// A value input of a vertex row: a distance along an edge from the vertex.
InputDef vertexDistance(const char* id, const QString& label, const QString& tip, std::size_t edge,
                        bool (*shown)(const CommandState&)) {
  return valueInput(QString::fromLatin1(id), label, ValueKind::Length, QStringLiteral("1 mm"))
      .withStepMinimum(0.0, true)
      .withTooltip(tip)
      .withRemembered()
      .withDefaultDistance()
      .withVisible(shown)
      .withManipulator([edge](const CommandState& row, const CommandContext& model) {
        return vertexHandle(row, model, edge);
      });
}

// The vertex form's definition: the rows' vertices, all of one body.
Built vertexBuild(const CommandState& state, const CommandContext& context) {
  QString body;
  QJsonArray vertices;
  for (int i = 0; i < state.rows(kVertices); ++i) {
    const CommandState row = state.row(kVertices, i);
    const Selection& picked = row.items(QStringLiteral("vertex"));
    if (picked.isEmpty()) {
      continue;
    }
    const SelectionItem& item = picked.first();
    if (body.isEmpty()) {
      body = item.owner;
    } else if (item.owner != body) {
      return Built::failure(QObject::tr("The vertices must be on one body."), vertexKey(i, "vertex"));
    }
    QJsonObject corner{{QStringLiteral("vertex"), item.name}};
    if (threeDistances(row)) {
      const std::vector<VertexEdge> edges = vertexEdges(item, context);
      if (edges.size() != 3) {
        return Built::failure(QObject::tr("Three Distances needs a corner where three edges meet."),
                              vertexKey(i, "distances"));
      }
      QJsonArray distances;
      for (std::size_t k = 0; k < edges.size(); ++k) {
        distances.append(QJsonObject{{QStringLiteral("edge"), edges[k].name},
                                     {QStringLiteral("distance"),
                                      row.expression(QString::fromLatin1(kEdgeDistances[k]))}});
      }
      corner.insert(QStringLiteral("distances"), distances);
    } else {
      corner.insert(QStringLiteral("distance"), row.expression(QStringLiteral("distance")));
    }
    vertices.append(corner);
  }
  if (vertices.isEmpty()) {
    // Nothing picked yet: no definition.
    return Built();
  }
  return Built::of({{QStringLiteral("type"), QStringLiteral("chamfer")},
                    {QStringLiteral("body"), body},
                    {kVertices, vertices}});
}

// The view's labels of Three Distances: D1, D2 and D3 where each row's cut
// meets its edges (a third of the way along while a distance is not set).
std::vector<PreviewMarker> vertexMarkers(const CommandState& state, const CommandContext& model) {
  std::vector<PreviewMarker> markers;
  if (!vertexForm(state)) {
    return markers;
  }
  for (int i = 0; i < state.rows(kVertices); ++i) {
    const CommandState row = state.row(kVertices, i);
    const Selection& picked = row.items(QStringLiteral("vertex"));
    if (!threeDistances(row) || picked.isEmpty()) {
      continue;
    }
    const std::vector<VertexEdge> edges = vertexEdges(picked.first(), model);
    for (std::size_t k = 0; k < edges.size() && k < kEdgeDistances.size(); ++k) {
      const double value = row.value(QString::fromLatin1(kEdgeDistances[k]));
      const double along =
          std::isfinite(value) && value > 0.0 ? std::min(value, edges[k].length) : edges[k].length / 3.0;
      markers.push_back(PreviewMarker{QObject::tr("D%1").arg(static_cast<int>(k + 1)),
                                      edges[k].from.Translated(gp_Vec(edges[k].along) * along)});
    }
  }
  return markers;
}

// Fills the vertex rows from a definition of the vertex form.
void loadVertices(const QJsonObject& feature, CommandState& state, const CommandContext& context) {
  const QString body = str(feature, "body");
  const QJsonArray vertices = feature.value(kVertices).toArray();
  state.setChoice(QStringLiteral("form"), QStringLiteral("vertex"));
  state.setRows(kVertices, static_cast<int>(vertices.size()));
  for (int i = 0; i < vertices.size(); ++i) {
    const QJsonObject corner = vertices[i].toObject();
    const SelectionItem item =
        itemOf(QJsonObject{{QStringLiteral("body"), body}, {QStringLiteral("vertex"), corner.value(QStringLiteral("vertex"))}},
               context);
    state.setItems(vertexKey(i, "vertex"), {item});
    if (!corner.contains(QStringLiteral("distances"))) {
      state.setChoice(vertexKey(i, "distances"), QStringLiteral("equal"));
      loadValue(state, vertexKey(i, "distance"), corner.value(QStringLiteral("distance")), feature, context);
      continue;
    }
    state.setChoice(vertexKey(i, "distances"), QStringLiteral("three"));
    // Each stored distance into the field of its edge (D1 to D3 by name).
    const std::vector<VertexEdge> edges = vertexEdges(item, context);
    const QJsonArray distances = corner.value(QStringLiteral("distances")).toArray();
    for (int k = 0; k < distances.size(); ++k) {
      const QJsonObject distance = distances[k].toObject();
      std::size_t field = static_cast<std::size_t>(k);
      for (std::size_t e = 0; e < edges.size(); ++e) {
        if (edges[e].name == str(distance, "edge")) {
          field = e;
        }
      }
      if (field < kEdgeDistances.size()) {
        loadValue(state, vertexKey(i, kEdgeDistances[field]), distance.value(QStringLiteral("distance")), feature,
                  context);
      }
    }
  }
}

} // namespace

CommandDef chamferCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.chamfer");
  def.name = QObject::tr("Chamfer");
  def.icon = QStringLiteral("chamfer");
  def.tooltip = QObject::tr("Bevels edges, each set of edges with its own size");
  def.keywords = {QStringLiteral("bevel"), QStringLiteral("corner"), QStringLiteral("vertex")};
  def.featureType = QStringLiteral("chamfer");
  def.describeBefore = true;
  const auto typeIs = [](const char* type) {
    return [value = QString::fromLatin1(type)](const CommandState& row) {
      return row.choice(QStringLiteral("type")) == value;
    };
  };
  const auto notEqual = [](const CommandState& row) {
    return row.choice(QStringLiteral("type")) != QStringLiteral("equal_distance");
  };
  def.inputs = {
      // Edge bevels edge sets, Vertex cuts corners off (mitcad#3943); an
      // edit keeps the feature's type.
      choiceInput(QStringLiteral("form"), QObject::tr("Type"), kChamferForms, QStringLiteral("edge"))
          .withTooltip(QObject::tr("Edge bevels edges; Vertex cuts off corners where three edges meet"))
          .withEnabled([](const CommandState& state) { return state.startsNewFeature(); }),
      listInput(kSets, QObject::tr("Edge Sets"),
                {allEdgesInput(QObject::tr("Bevel every edge of a body, also the edges a later edit adds")),
                 selectionInput(QStringLiteral("edges"), QObject::tr("Edges"),
                                SelectKind::Edge | SelectKind::Face, 1, 0)
                     .withTooltip(QObject::tr("Bevel edges or a face's edges; click a selected item to remove it; ✕ clears the input"))
                     .withHoverChain(SelectKind::Edge, QStringLiteral("tangent_chain"))
                     .withVisible(pickedEdges),
                 allEdgesBody(),
                 choiceInput(QStringLiteral("type"), QObject::tr("Chamfer Type"), kChamferTypes,
                             QStringLiteral("equal_distance"))
                     .withTooltip(QObject::tr("The bevel's size: one distance on both faces, a distance on each, "
                                              "or a distance and an angle")),
                 // Each distance has an arrow in the view (mitcad#534); the
                 // angle is typed only.
                 valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length,
                            QStringLiteral("1 mm")).withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("From the edge on each face, or on the reference face; "
                                              "its arrow drags it"))
                     // A new chamfer starts with the sizes of the last one (mitcad#1028),
                     // or with Preferences › General › Default distance when one is
                     // set (mitcad#3245).
                     .withRemembered()
                     .withDefaultDistance()
                     .withManipulator([](const CommandState& row, const CommandContext& model) {
                       return chamferHandle(row, model, false);
                     }),
                 valueInput(QStringLiteral("distance2"), QObject::tr("Distance 2"), ValueKind::Length,
                            QStringLiteral("1 mm")).withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("From the edge on the other face; its arrow along that "
                                              "face drags it"))
                     .withRemembered()
                     .withDefaultDistance()
                     .withVisible(typeIs("two_distances"))
                     .withManipulator([](const CommandState& row, const CommandContext& model) {
                       return chamferHandle(row, model, true);
                     }),
                 valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle,
                            QStringLiteral("45 deg")).withStepMinimum(0.0, true)
                     .withTooltip(QObject::tr("The bevel's angle from the reference face"))
                     .withRemembered()
                     .withVisible(typeIs("distance_angle")),
                 selectionInput(QStringLiteral("reference"), QObject::tr("Reference Face"),
                                SelectKind::Face, 0, 1)
                     .withTooltip(QObject::tr("The face the first distance and the angle are "
                                              "measured on; none: each edge's first face"))
                     .withVisible(notEqual),
                 flipInput(QStringLiteral("flip"), QObject::tr("Flip"))
                     .withTooltip(QObject::tr("Measure the first distance on the other face"))
                     .withVisible(notEqual)},
                QObject::tr("Add Set"), QObject::tr("Set %1"))
          .withVisible(edgeForm),
      checkInput(QStringLiteral("tangent_chain"), QObject::tr("Tangent Chain"), true)
          .withTooltip(QObject::tr("Also bevel the edges that continue the selected ones smoothly"))
          .withVisible(edgeForm),
      choiceInput(QStringLiteral("corner"), QObject::tr("Corner Type"),
                  {{QStringLiteral("chamfer"), QStringLiteral("Chamfer")},
                   {QStringLiteral("miter"), QStringLiteral("Miter")},
                   {QStringLiteral("blend"), QStringLiteral("Blend")}},
                  QStringLiteral("chamfer"))
          .withTooltip(QObject::tr("How three beveled edges meet: a corner face, a miter or a smooth blend"))
          .withVisible(edgeForm),
      // The setback asked for at chosen blend corners (mitcad#3952).
      setbacksInput(QObject::tr("A blend corner of the chamfer, where three or more beveled edges meet"),
                    QObject::tr("How far from the corner the bevels stop; starts at the worked-out distance"),
                    chamferSetsBack),
      // After the edge form's inputs (hidden in Vertex, so the panel shows
      // Type and then Vertices): the first selection stays Edge Sets'
      // Edges, which a selection made before the command fills and the
      // view's context menu offers Chamfer for (primarySelection).
      listInput(kVertices, QObject::tr("Vertices"),
                {selectionInput(QStringLiteral("vertex"), QObject::tr("Vertex"), SelectKind::Vertex, 1, 1)
                     .withTooltip(QObject::tr("A corner of three straight edges and three flat faces")),
                 choiceInput(QStringLiteral("distances"), QObject::tr("Distances"), kVertexSizes,
                             QStringLiteral("equal"))
                     .withTooltip(QObject::tr("One distance along all three edges of the corner, or one along "
                                              "each edge")),
                 vertexDistance("distance", QObject::tr("Distance"),
                                QObject::tr("Along each of the vertex's three edges; its arrow drags it"), 0,
                                equalDistance),
                 vertexDistance("d1", QObject::tr("D1"), QObject::tr("Along the edge labeled D1 in the view"), 0,
                                threeDistances),
                 vertexDistance("d2", QObject::tr("D2"), QObject::tr("Along the edge labeled D2 in the view"), 1,
                                threeDistances),
                 vertexDistance("d3", QObject::tr("D3"), QObject::tr("Along the edge labeled D3 in the view"), 2,
                                threeDistances)},
                QObject::tr("Add Vertex"), QObject::tr("Vertex %1"))
          .withVisible(vertexForm),
  };
  def.pickMarkers = vertexMarkers;
  def.enabled = [&context] { return hasBodies(context); };

  // A chamfer of the sets on one body: the sets that reach it, with their
  // values (eachBody, mitcad#3829).
  const BodyBuild bodyBuild = [](const CommandState& state, const QString& body) -> Built {
    Built result;
    if (const std::optional<Built> alone = allEdgesAlone(state)) {
      return *alone;
    }
    const bool chain = state.checked(QStringLiteral("tangent_chain"));
    const QString corner = state.choice(QStringLiteral("corner"));
    result.def = {{QStringLiteral("type"), QStringLiteral("chamfer")}, {QStringLiteral("body"), body}};
    // The sets of this body's feature: all of them on one body.
    const std::vector<int> rows = featureRows(state);
    const qsizetype count = static_cast<qsizetype>(rows.size());
    QJsonArray sets;
    for (const int i : rows) {
      const CommandState row = state.row(kSets, i);
      const QString type = row.choice(QStringLiteral("type"));
      QJsonObject size{{QStringLiteral("type"), type}};
      if (type == QStringLiteral("two_distances")) {
        size.insert(QStringLiteral("distance1"), row.expression(QStringLiteral("distance")));
        size.insert(QStringLiteral("distance2"), row.expression(QStringLiteral("distance2")));
      } else {
        size.insert(QStringLiteral("distance"), row.expression(QStringLiteral("distance")));
        if (type == QStringLiteral("distance_angle")) {
          size.insert(QStringLiteral("angle"), row.expression(QStringLiteral("angle")));
        }
      }
      const bool equal = type == QStringLiteral("equal_distance");
      QJsonObject set{{QStringLiteral("size"), size}};
      addEdges(set, row);
      const Selection& reference = row.items(QStringLiteral("reference"));
      if (!equal && !reference.isEmpty()) {
        if (reference.first().owner != body) {
          return Built::failure(QObject::tr("The reference face must be on the chamfered body."),
                                rowKey(i, "reference"));
        }
        set.insert(QStringLiteral("reference_face"), reference.first().name);
      }
      if (!equal && row.checked(QStringLiteral("flip"))) {
        set.insert(QStringLiteral("flip"), true);
      }
      if (!chain) {
        set.insert(QStringLiteral("tangent_chain"), false);
      }
      sets.append(set);
    }
    const QJsonObject only = sets.isEmpty() ? QJsonObject() : sets.first().toObject();
    if (count == 1 && chain && corner == QStringLiteral("chamfer") && !only.contains(QStringLiteral("faces")) &&
        !only.contains(QStringLiteral("reference_face")) && !only.contains(QStringLiteral("all_edges"))) {
      // The short form: one set of edges.
      result.def.insert(QStringLiteral("edges"), only.value(QStringLiteral("edges")));
      result.def.insert(QStringLiteral("size"), only.value(QStringLiteral("size")));
      if (only.value(QStringLiteral("flip")).toBool()) {
        result.def.insert(QStringLiteral("flip"), true);
      }
      return result;
    }
    result.def.insert(kSets, sets);
    if (corner != QStringLiteral("chamfer")) {
      result.def.insert(QStringLiteral("corner"), corner);
    }
    if (const std::optional<Built> failed = addSetbacks(result.def, state, body, chamferSetsBack(state))) {
      return *failed;
    }
    return result;
  };
  def.build = [bodyBuild](const CommandState& state, const CommandContext& context) {
    if (vertexForm(state)) {
      return vertexBuild(state, context);
    }
    if (const std::optional<Built> failed = setbacksOffBodies(state, chamferSetsBack(state))) {
      return *failed;
    }
    return eachBody(state, context, bodyBuild, [](const CommandState& row) -> QString {
      // A Reference Face of two distances or a distance and an angle.
      return row.choice(QStringLiteral("type")) != QStringLiteral("equal_distance") &&
                     !row.items(QStringLiteral("reference")).isEmpty()
                 ? QStringLiteral("reference")
                 : QString();
    });
  };
  // A chamfer on each body of the picks (mitcad#3829).
  def.note = [](const CommandState& state, const CommandContext&) {
    return vertexForm(state) ? QString() : eachBodyNote(state, QStringLiteral("chamfer"));
  };

  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    if (feature.contains(kVertices)) {
      loadVertices(feature, state, context);
      return;
    }
    state.setChoice(QStringLiteral("form"), QStringLiteral("edge"));
    const QString body = str(feature, "body");
    const QJsonArray sets = setsOf(feature);
    state.setRows(kSets, static_cast<int>(sets.size()));
    for (int i = 0; i < sets.size(); ++i) {
      const QJsonObject set = sets[i].toObject();
      loadEdges(state, i, set, body);
      const QJsonObject size = set.value(QStringLiteral("size")).toObject();
      state.setChoice(rowKey(i, "type"), str(size, "type"));
      loadValue(state, rowKey(i, "distance"),
                size.contains(QStringLiteral("distance1")) ? size.value(QStringLiteral("distance1"))
                                                          : size.value(QStringLiteral("distance")),
                feature, context);
      loadValue(state, rowKey(i, "distance2"), size.value(QStringLiteral("distance2")), feature, context);
      loadValue(state, rowKey(i, "angle"), size.value(QStringLiteral("angle")), feature, context);
      state.setChecked(rowKey(i, "flip"), set.value(QStringLiteral("flip")).toBool());
      if (set.contains(QStringLiteral("reference_face"))) {
        state.setItems(rowKey(i, "reference"),
                       {itemOf(QJsonObject{{QStringLiteral("body"), body},
                                           {QStringLiteral("face"), set.value(QStringLiteral("reference_face"))}},
                               context)});
      }
      state.setChecked(QStringLiteral("tangent_chain"), set.value(QStringLiteral("tangent_chain")).toBool(true));
    }
    state.setChoice(QStringLiteral("corner"), feature.value(QStringLiteral("corner")).toString(QStringLiteral("chamfer")));
    loadSetbacks(feature, state, context);
  };
  // The blend corners the preview sets back start the Setback Corners
  // rows (mitcad#3952).
  def.previewReported = takeSetbackCorners;

  def.canEdit = [](const QJsonObject& feature) { return sameChain(setsOf(feature)); };

  def.describe = [](const CommandState& state, const CommandContext& context) {
    if (vertexForm(state)) {
      return QStringLiteral("Added vertex chamfer on %1 vertex(es)").arg(state.rows(kVertices));
    }
    if (firstAllEdges(state)) {
      return QStringLiteral("Added chamfer (%1) on all edges")
          .arg(label(kChamferTypes, state.choice(rowKey(0, "type"))));
    }
    const int count = state.rows(kSets);
    return QStringLiteral("Added chamfer (%1) on %2 edge(s)%3%4")
        .arg(label(kChamferTypes, state.choice(rowKey(0, "type"))))
        .arg(context.edgeCount(allItems(state)))
        .arg(count > 1 ? QStringLiteral(" in %1 sets").arg(count) : QString())
        .arg(bodiesText(state));
  };
  return def;
}

// ---------------------------------------------------------------------------
// Press Pull

namespace {

const QString kTarget = QStringLiteral("target");
const QString kContinue = QStringLiteral("continue");
const QString kTaperType = QStringLiteral("taper_type");
// The face_run answer for the first picked face (mitcad#1850), kept in the
// state: how its walls continue and the feature whose end it is.
const QString kRun = QStringLiteral("run");
// Set while a press_pull feature is edited: Offset and a feature's own
// edit are other features, not offered then.
const QString kEditingContinued = QStringLiteral("editing_continued");

// How Press Pull continues a face (mitcad#1850): Offset is offset_face,
// Straight and Along the Walls are press_pull; "feature" (offered where the
// face is a feature's moving end) opens that feature's edit instead.
const Choices kContinueTypes = {{QStringLiteral("offset"), QStringLiteral("Offset")},
                                {QStringLiteral("straight"), QStringLiteral("Straight")},
                                {QStringLiteral("along"), QStringLiteral("Along the Walls (Face Turns)")}};
const Choices kPullTapers = {{QStringLiteral("none"), QStringLiteral("None")},
                             {QStringLiteral("draft"), QStringLiteral("Draft")},
                             {QStringLiteral("scale"), QStringLiteral("Scale")}};

bool onFaces(const CommandState& state) {
  const Selection& items = state.items(kTarget);
  return !items.isEmpty() && items.first().kind == SelectKind::Face;
}

// Faces continued by Offset, an offset_face, take Tangent Chain
// (mitcad#2438); shown before the first pick too, as the hover follows it.
bool offsetsFaces(const CommandState& state) {
  return (state.items(kTarget).isEmpty() || onFaces(state)) && state.choice(kContinue) == QStringLiteral("offset");
}

// Straight or Along the Walls: a press_pull, which takes a taper.
bool continued(const CommandState& state) {
  const QString how = state.choice(kContinue);
  return onFaces(state) && (how == QStringLiteral("straight") || how == QStringLiteral("along"));
}

// What the model answered last for a profile's tool, kept in the state: the
// operation and the bodies it works on, as Extrude's automatic operation
// (mitcad#289).
const QString kProfileOperation = QStringLiteral("profile_operation");

// A new body until the model has answered: that works wherever the profile
// lies, while a Join that touches no body fails.
QJsonObject profileOperation(const CommandState& state) {
  const QJsonObject answered = state.object(kProfileOperation);
  return !answered.isEmpty() ? answered
                             : QJsonObject{{QStringLiteral("operation"), QStringLiteral("new_body")},
                                           {QStringLiteral("objects"), QJsonArray()}};
}

// Takes the operation that a preview's report suggests; true when it is
// another one, so that the preview is computed with it.
bool takeProfileOperation(QJsonObject& report, CommandState& state) {
  const QJsonObject suggested = report.value(QStringLiteral("auto_operation")).toObject();
  if (suggested.isEmpty() || suggested == profileOperation(state)) {
    return false;
  }
  state.setObject(kProfileOperation, suggested);
  qDebug().noquote() << QStringLiteral("Press Pull: automatic operation %1")
                            .arg(suggested.value(QStringLiteral("operation")).toString());
  return true;
}

QJsonObject faceRun(const SelectionItem& face, const CommandContext& context) {
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("face_run")},
                                {QStringLiteral("body"), face.owner},
                                {QStringLiteral("face"), face.name}});
  } catch (const std::exception&) {
    return {}; // not flat, or not a face of this document: no run
  }
}

// Reads the run of the first picked face into the state; a feature's
// edit that no longer applies goes back to Offset.
void readRun(CommandState& state, const CommandContext& context) {
  const Selection& items = state.items(kTarget);
  const QJsonObject run =
      !items.isEmpty() && items.first().kind == SelectKind::Face ? faceRun(items.first(), context) : QJsonObject();
  state.setObject(kRun, run);
  if (state.choice(kContinue) == QStringLiteral("feature") &&
      run.value(QStringLiteral("feature_end")).toObject().isEmpty()) {
    state.setChoice(kContinue, QStringLiteral("offset"));
  }
}

// The handle of Along the Walls (mitcad#1850): a ring about the walls'
// axis through the face's area centre, its value the arc length, for a
// turn; an arrow along the walls for a straight run. None for the others.
std::optional<Manipulator> runHandle(const CommandState& state, const CommandContext& model) {
  const Selection& items = state.items(kTarget);
  if (state.choice(kContinue) != QStringLiteral("along") || items.isEmpty()) {
    return std::nullopt;
  }
  const QJsonObject run = state.object(kRun);
  const QJsonObject along = run.value(QStringLiteral("along")).toObject();
  const QString kind = along.value(QStringLiteral("kind")).toString();
  if (run.isEmpty() || (kind != QStringLiteral("turn") && kind != QStringLiteral("straight"))) {
    return std::nullopt;
  }
  // The query answers in the body's coordinates; the view places it.
  const TopoDS_Shape placed = model.itemShape(items.first());
  const gp_Trsf place = placed.IsNull() ? gp_Trsf() : placed.Location().Transformation();
  const gp_Pnt centre = pointOf(run.value(QStringLiteral("center")));
  if (kind == QStringLiteral("straight")) {
    Manipulator handle = arrow(centre.Transformed(place),
                               gp_Dir(vectorOf(along.value(QStringLiteral("direction")))).Transformed(place));
    handle.scale = itemsScale({items.first()}, model);
    handle.clearOfOrigin = true; // as Offset's
    return handle;
  }
  const gp_Pnt origin = pointOf(along.value(QStringLiteral("origin")));
  const gp_Dir axis(vectorOf(along.value(QStringLiteral("axis"))));
  const double radius = along.value(QStringLiteral("radius")).toDouble();
  if (!(radius > 1e-9)) {
    return std::nullopt;
  }
  const gp_Pnt foot = origin.Translated(gp_Vec(axis) * gp_Vec(origin, centre).Dot(gp_Vec(axis)));
  Manipulator handle = ring(foot.Transformed(place), axis.Transformed(place));
  handle.reference = gp_Dir(gp_Vec(foot, centre)).Transformed(place);
  handle.radius = radius;
  handle.factor = 1.0 / radius;
  return handle;
}

} // namespace

CommandDef pressPullCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("solid.press_pull");
  def.name = QObject::tr("Press Pull");
  // Its whole name under its button, translated where a language's is long
  // (mitcad#2791).
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "Press Pull");
  def.icon = QStringLiteral("press-pull");
  def.tooltip = QObject::tr("Offsets faces, rounds edges or extrudes profiles");
  def.shortcut = QKeySequence(Qt::Key_Q);
  def.keywords = {QStringLiteral("push"), QStringLiteral("pull"), QStringLiteral("offset face")};
  // A face continued Straight or Along the walls is a press_pull of its
  // own, edited here (mitcad#1850).
  def.editsAlso = {QStringLiteral("press_pull")};
  InputDef endScale =
      valueInput(QStringLiteral("end_scale"), QObject::tr("End Scale"), ValueKind::Unitless, QStringLiteral("1"))
          .withTooltip(QObject::tr("The end's size to the face's: 1.1 is 110 %"))
          .withVisible([](const CommandState& state) {
            return continued(state) && state.choice(kTaperType) == QStringLiteral("scale");
          });
  // The angle the scale makes at the outline's farthest point.
  endScale.rowNote = [](const CommandState& state, const CommandContext&) {
    const double reach = state.object(kRun).value(QStringLiteral("reach")).toDouble();
    const double scale = state.value(QStringLiteral("end_scale"));
    const double distance = std::abs(state.value(QStringLiteral("distance")));
    if (!(reach > 0.0) || !std::isfinite(scale) || !(distance > 0.0)) {
      return QString();
    }
    return QObject::tr("Angle at the outline's farthest point: %1°")
        .arg(degrees(std::atan(reach * (scale - 1.0) / distance)));
  };
  def.inputs = {
      selectionInput(kTarget, QObject::tr("Faces, Edges or Profiles"),
                     SelectKind::Face | SelectKind::Edge | SelectKind::Profile, 1, 0)
          .withTooltip(QObject::tr("Faces to offset, edges to fillet or profiles to extrude, one "
                                   "kind at a time"))
          .withHoverChain(SelectKind::Face, QStringLiteral("tangent_chain"),
                          [](const CommandState& state) {
                            return state.choice(kContinue) == QStringLiteral("offset");
                          })
          .withOnPick([](const SelectionItem&, CommandState& state, const CommandContext& model) {
            readRun(state, model);
          }),
      choiceInput(kContinue, QObject::tr("Continue"), kContinueTypes, QStringLiteral("offset"))
          .withTooltip(QObject::tr("Offset moves the face; Straight runs it out unturned; Along the Walls "
                                   "turns it with them"))
          .withChoices([](const CommandState& state) {
            // Editing a press_pull: Straight or Along the Walls only.
            // The labels in the interface language: the panel shows this
            // list as it is (mitcad#3938).
            if (state.checked(kEditingContinued)) {
              return shownChoices(Choices{kContinueTypes[1], kContinueTypes[2]});
            }
            Choices options = shownChoices(kContinueTypes);
            const QJsonObject end = state.object(kRun).value(QStringLiteral("feature_end")).toObject();
            if (!end.isEmpty()) {
              options.append({QStringLiteral("feature"), QObject::tr("Edit %1 Instead").arg(str(end, "name"))});
            }
            return options;
          })
          .withVisible(onFaces),
      // At zero, whatever is picked (mitcad#8109): the build waits for the
      // first distance typed or dragged.
      valueInput(QStringLiteral("distance"), QObject::tr("Distance"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Out of the material for faces, the radius for edges, the "
                                   "height for profiles"))
          // Preferences › General › Default distance when one is set (mitcad#3245).
          .withDefaultDistance()
          .withManipulator([](const CommandState& state,
                              const CommandContext& model) -> std::optional<Manipulator> {
            const Selection& items = state.items(kTarget);
            if (items.isEmpty()) {
              return std::nullopt;
            }
            // Stepped by the profiles' or the face's size (mitcad#1431).
            if (items.first().kind == SelectKind::Profile) {
              const auto base = profileNormal(items, model);
              if (!base) {
                return std::nullopt;
              }
              Manipulator handle = arrow(base->first, base->second);
              handle.scale = itemsScale(items, model);
              // At zero off what it starts from, as Extrude's (mitcad#2481):
              // a click there still takes the pick away.
              handle.clearOfOrigin = true;
              return handle;
            }
            if (items.first().kind == SelectKind::Face) {
              // Along the walls the handle follows the run (mitcad#1850).
              if (std::optional<Manipulator> along = runHandle(state, model)) {
                return along;
              }
              // Offset: along the face's normal, on a curved face (a
              // taper's side) from a point on it (mitcad#2478).
              if (const auto at = faceNormal(items.first(), model)) {
                Manipulator handle = arrow(at->first, at->second);
                handle.scale = itemsScale({items.first()}, model);
                handle.clearOfOrigin = true;
                return handle;
              }
            }
            return std::nullopt;
          }),
      // As Offset Face's (mitcad#2438).
      checkInput(QStringLiteral("tangent_chain"), QObject::tr("Tangent Chain"), true)
          .withTooltip(QObject::tr("Also move the faces that continue the selected ones smoothly"))
          .withVisible(offsetsFaces),
      choiceInput(kTaperType, QObject::tr("Taper Type"), kPullTapers, QStringLiteral("none"))
          .withTooltip(QObject::tr("Draft leans each new wall; Scale grows or shrinks the whole outline"))
          .withVisible(continued),
      valueInput(QStringLiteral("taper_angle"), QObject::tr("Taper Angle"), ValueKind::Angle,
                 QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("How far each new wall leans from its edge on the face, outward positive"))
          .withVisible([](const CommandState& state) {
            return continued(state) && state.choice(kTaperType) == QStringLiteral("draft");
          }),
      endScale,
  };
  def.enabled = [&context] { return hasBodies(context) || hasProfiles(context); };
  def.preselected = [](const Selection&, CommandState& state, const CommandContext& model) {
    readRun(state, model);
  };
  def.rolledBack = [](CommandState& state, const CommandContext& model) { readRun(state, model); };

  def.build = [](const CommandState& state, const CommandContext& context) {
    Built result;
    const Selection& items = state.items(kTarget);
    const SelectKind kind = items.first().kind;
    if (items.size() == 1 && kind == SelectKind::Face && items.first().name.contains(QStringLiteral(":fillet("))) {
      // A fillet's face: the fillet opens for its radius,
      // on the set that rounds the face's edge.
      const QString uid = items.first().creatingFeature();
      try {
        const QJsonObject feature = context.queryObject(
            {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}});
        const QJsonObject fillet = feature.value(QStringLiteral("def")).toObject();
        if (str(fillet, "type") == QStringLiteral("fillet")) {
          const QString name = items.first().name;
          const int open = name.indexOf(QStringLiteral(":fillet(")) + 8;
          const QString edge = name.mid(open, name.lastIndexOf(QLatin1Char(')')) - open);
          const QJsonArray sets = setsOf(fillet);
          int set = 0;
          for (int i = 0; i < sets.size(); ++i) {
            if (sets[i].toObject().value(QStringLiteral("edges")).toArray().contains(edge)) {
              set = i;
            }
          }
          return Built::editing(uid, rowKey(set, "radius"));
        }
      } catch (const std::exception&) {
        // not a feature of this document: as any face
      }
    }
    for (const SelectionItem& item : items) {
      if (item.kind != kind) {
        return Built::failure(QObject::tr("Select faces, edges or profiles: one kind at a time."),
                              QStringLiteral("target"));
      }
    }
    const QString distance = state.expression(QStringLiteral("distance"));
    if (kind == SelectKind::Profile) {
      if (oneSketch(items, result, QStringLiteral("target"), context).isEmpty()) {
        return result;
      }
      if (distanceIsZero(state)) {
        return askDistance(true);
      }
      // Joined to the bodies it touches, cut from those it goes into, else a
      // new body, as Extrude's automatic operation; the panel has no row for it.
      const QJsonObject chosen = profileOperation(state);
      result.def = {{QStringLiteral("type"), QStringLiteral("extrude")},
                    {QStringLiteral("profiles"), refsOf(items)},
                    {QStringLiteral("extent"), QJsonObject{{QStringLiteral("type"), QStringLiteral("distance")},
                                                           {QStringLiteral("distance"), distance}}},
                    {QStringLiteral("operation"), chosen.value(QStringLiteral("operation"))}};
      if (const QJsonArray objects = chosen.value(QStringLiteral("objects")).toArray(); !objects.isEmpty()) {
        result.def.insert(QStringLiteral("participants"), objects);
      }
      return result;
    }
    const QString how = state.choice(kContinue);
    if (kind == SelectKind::Face && how == QStringLiteral("feature")) {
      // The face is a feature's moving end (mitcad#1850): that feature's
      // own edit at the value that moves it.
      const QJsonObject end = faceRun(items.first(), context).value(QStringLiteral("feature_end")).toObject();
      if (items.size() != 1 || end.isEmpty()) {
        return Built::failure(QObject::tr("Pick one face that ends a feature to edit that feature."),
                              QStringLiteral("target"));
      }
      return Built::editing(str(end, "uid"), str(end, "input"));
    }
    const QString body = oneBody(items, result, QStringLiteral("target"));
    if (body.isEmpty()) {
      return result;
    }
    // Zero, as a new Press Pull starts (mitcad#8109): after the two ways to
    // an existing feature's own edit above, which need no distance.
    if (distanceIsZero(state)) {
      if (kind == SelectKind::Edge) {
        return Built::asking(QObject::tr("Type a distance: the radius of the fillet."), QStringLiteral("distance"));
      }
      return askDistance(true);
    }
    if (kind == SelectKind::Face && (how == QStringLiteral("straight") || how == QStringLiteral("along"))) {
      // Straight or Along the walls, tapered (mitcad#1850).
      result.def = {{QStringLiteral("type"), QStringLiteral("press_pull")},
                    {QStringLiteral("body"), body},
                    {QStringLiteral("faces"), names(items, SelectKind::Face)},
                    {QStringLiteral("continue"), how},
                    {QStringLiteral("distance"), distance}};
      const QString taper = state.choice(kTaperType);
      if (taper == QStringLiteral("draft")) {
        result.def.insert(QStringLiteral("taper_type"), taper);
        result.def.insert(QStringLiteral("taper_angle"), state.expression(QStringLiteral("taper_angle")));
      } else if (taper == QStringLiteral("scale")) {
        result.def.insert(QStringLiteral("taper_type"), taper);
        result.def.insert(QStringLiteral("end_scale"), state.expression(QStringLiteral("end_scale")));
      }
    } else if (kind == SelectKind::Face) {
      result.def = {{QStringLiteral("type"), QStringLiteral("offset_face")},
                    {QStringLiteral("body"), body},
                    {QStringLiteral("faces"), names(items, SelectKind::Face)},
                    {QStringLiteral("distance"), distance}};
      if (state.checked(QStringLiteral("tangent_chain"))) {
        result.def.insert(QStringLiteral("tangent_chain"), true);
      }
    } else {
      result.def = {{QStringLiteral("type"), QStringLiteral("fillet")},
                    {QStringLiteral("body"), body},
                    {QStringLiteral("edges"), names(items, SelectKind::Edge)},
                    {QStringLiteral("radius"), distance}};
    }
    return result;
  };

  // A profile's operation follows its tool with each preview.
  def.asksOperation = [](const CommandState& state) {
    const Selection& items = state.items(kTarget);
    return !items.isEmpty() && items.first().kind == SelectKind::Profile;
  };
  def.previewReported = takeProfileOperation;

  // A press_pull's panel (mitcad#1850): its faces, how it continues, its
  // distance and taper.
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& model) {
    Selection items;
    for (const QJsonValue& face : feature.value(QStringLiteral("faces")).toArray()) {
      items.append(itemOf(QJsonObject{{QStringLiteral("body"), feature.value(QStringLiteral("body"))},
                                      {QStringLiteral("face"), face}},
                          model));
    }
    state.setItems(kTarget, items);
    state.setChecked(kEditingContinued, true);
    state.setChoice(kContinue, feature.value(kContinue).toString(QStringLiteral("straight")));
    loadValue(state, QStringLiteral("distance"), feature.value(QStringLiteral("distance")), feature, model);
    state.setChoice(kTaperType, feature.value(kTaperType).toString(QStringLiteral("none")));
    if (feature.contains(QStringLiteral("taper_angle"))) {
      loadValue(state, QStringLiteral("taper_angle"), feature.value(QStringLiteral("taper_angle")), feature, model);
    }
    if (feature.contains(QStringLiteral("end_scale"))) {
      loadValue(state, QStringLiteral("end_scale"), feature.value(QStringLiteral("end_scale")), feature, model);
    }
  };

  def.describe = [](const CommandState& state, const CommandContext&) {
    const Selection& items = state.items(kTarget);
    const QString how = state.choice(kContinue);
    const QString what = items.first().kind == SelectKind::Face
                             ? (how == QStringLiteral("straight") ? QStringLiteral("press pull straight")
                                : how == QStringLiteral("along")  ? QStringLiteral("press pull along the walls")
                                                                  : QStringLiteral("offset face"))
                         : items.first().kind == SelectKind::Edge ? QStringLiteral("fillet")
                                                                  : QStringLiteral("extrude");
    return QStringLiteral("Press Pull made %1, distance %2")
        .arg(what, number(state.value(QStringLiteral("distance"))));
  };
  return def;
}

} // namespace mitcad::cmd
