// SPDX-License-Identifier: MIT
// Forms (mitcad#1757): the cage read from the model's answer, the picks,
// the edits' commands and the lines drawn (FormCage.hpp).
#include "FormCage.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>
#include <limits>
#include <map>
#include <set>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QObject>
#include <QStringList>

namespace mitcad::forms {
namespace {

Point pointOf(const QJsonValue& value) {
  const QJsonArray xyz = value.toArray();
  return {xyz.at(0).toDouble(), xyz.at(1).toDouble(), xyz.at(2).toDouble()};
}

qint64 idOf(const QJsonValue& value) { return static_cast<qint64>(std::llround(value.toDouble())); }

QJsonArray idsJson(const QVector<qint64>& ids) {
  QJsonArray array;
  for (const qint64 id : ids) {
    array.append(static_cast<double>(id));
  }
  return array;
}

QJsonArray edgesJson(const QVector<EdgeIds>& edges) {
  QJsonArray array;
  for (const EdgeIds& edge : edges) {
    array.append(QJsonArray{static_cast<double>(edge[0]), static_cast<double>(edge[1])});
  }
  return array;
}

QJsonArray pointJson(const Point& p) { return QJsonArray{p[0], p[1], p[2]}; }

// The picks of one kind as a command's selection fields.
void addSelection(QJsonObject& command, const Picked& picked) {
  if (!picked.vertices.isEmpty()) {
    command.insert(QStringLiteral("vertices"), idsJson(picked.vertices));
  }
  if (!picked.edges.isEmpty()) {
    command.insert(QStringLiteral("edges"), edgesJson(picked.edges));
  }
  if (!picked.faces.isEmpty()) {
    command.insert(QStringLiteral("faces"), idsJson(picked.faces));
  }
}

// The cage's connections for a loop or a strip (mitcad#7440): the edges at
// each vertex and the faces along each edge.
struct Connections {
  std::map<qint64, std::vector<qint64>> around;
  std::map<std::pair<qint64, qint64>, std::vector<const Face*>> along;

  static std::pair<qint64, qint64> key(qint64 a, qint64 b) { return {std::min(a, b), std::max(a, b)}; }

  explicit Connections(const Cage& cage) {
    for (const Edge& edge : cage.edges) {
      around[edge.vertices[0]].push_back(edge.vertices[1]);
      around[edge.vertices[1]].push_back(edge.vertices[0]);
    }
    for (const Face& face : cage.faces) {
      const auto n = face.vertices.size();
      for (qsizetype k = 0; k < n; ++k) {
        along[key(face.vertices.at(k), face.vertices.at((k + 1) % n))].push_back(&face);
      }
    }
  }

  std::vector<const Face*> facesOf(qint64 a, qint64 b) const {
    const auto found = along.find(key(a, b));
    return found == along.end() ? std::vector<const Face*>() : found->second;
  }

  // Where the loop goes on at `v`, having come from `prev`: the one edge
  // that shares no face with the one it came by (as the model's Delete Edge
  // Loop goes), at a vertex of four edges; along an opening's edge the
  // opening's next one, at a vertex of three.
  std::optional<qint64> onward(qint64 prev, qint64 v) const {
    const auto found = around.find(v);
    const std::vector<const Face*> came = facesOf(prev, v);
    if (found == around.end() || came.empty() || came.size() > 2 ||
        found->second.size() != (came.size() == 2 ? 4U : 3U)) {
      return std::nullopt;
    }
    std::optional<qint64> next;
    for (const qint64 w : found->second) {
      const std::vector<const Face*> faces = facesOf(v, w);
      const bool regular = w != prev && faces.size() == came.size() &&
                           std::all_of(faces.begin(), faces.end(), [&came](const Face* face) {
                             return face->vertices.size() == 4 &&
                                    std::find(came.begin(), came.end(), face) == came.end();
                           });
      if (!regular) {
        continue;
      }
      if (next) {
        return std::nullopt; // no one way on
      }
      next = w;
    }
    return next;
  }
};

// The edge of a quad across from its edge a, b; none in another face.
std::optional<EdgeIds> acrossQuad(const Face& face, const EdgeIds& edge) {
  if (face.vertices.size() != 4) {
    return std::nullopt;
  }
  for (int k = 0; k < 4; ++k) {
    if (sameEdge({face.vertices.at(k), face.vertices.at((k + 1) % 4)}, edge)) {
      return EdgeIds{face.vertices.at((k + 2) % 4), face.vertices.at((k + 3) % 4)};
    }
  }
  return std::nullopt;
}

// Whether a point lies in a box, its outline counted (QRectF::contains
// takes no box without a width or a height).
bool inBox(const QRectF& box, const QPointF& p) {
  return p.x() >= box.left() && p.x() <= box.right() && p.y() >= box.top() && p.y() <= box.bottom();
}

// Whether a line from a to b touches a box: the part of it between the
// box's sides left over.
bool meetsBox(const QRectF& box, const QPointF& a, const QPointF& b) {
  double from = 0.0;
  double to = 1.0;
  const auto cut = [&from, &to](double start, double step, double low, double high) {
    if (step == 0.0) {
      return start >= low && start <= high;
    }
    const double one = (low - start) / step;
    const double other = (high - start) / step;
    from = std::max(from, std::min(one, other));
    to = std::min(to, std::max(one, other));
    return from <= to;
  };
  return cut(a.x(), b.x() - a.x(), box.left(), box.right()) && cut(a.y(), b.y() - a.y(), box.top(), box.bottom());
}

// Whether a point lies in a polygon (even-odd, as a click on a face reads
// it).
bool inPolygon(const std::vector<QPointF>& polygon, const QPointF& p) {
  bool inside = false;
  for (std::size_t i = 0, j = polygon.size() - 1; i < polygon.size(); j = i++) {
    const QPointF& a = polygon[i];
    const QPointF& b = polygon[j];
    if ((a.y() > p.y()) != (b.y() > p.y()) && p.x() < (b.x() - a.x()) * (p.y() - a.y()) / (b.y() - a.y()) + a.x()) {
      inside = !inside;
    }
  }
  return inside;
}

// Whether the box catches what these places outline: a point, a line or a
// closed polygon.
bool caughtBy(const QRectF& box, bool crossing, const std::vector<QPointF>& places) {
  const auto in = [&box](const QPointF& p) { return inBox(box, p); };
  if (!crossing || places.size() == 1) {
    return std::all_of(places.begin(), places.end(), in);
  }
  const std::size_t lines = places.size() == 2 ? 1 : places.size();
  for (std::size_t k = 0; k < lines; ++k) {
    if (meetsBox(box, places[k], places[(k + 1) % places.size()])) {
      return true;
    }
  }
  return places.size() > 2 && inPolygon(places, box.center()); // the whole box in the face
}

void addVertex(QVector<qint64>& out, qint64 id) {
  if (!out.contains(id)) {
    out.append(id);
  }
}

} // namespace

const Vertex* Cage::vertex(qint64 id) const {
  for (const Vertex& v : vertices) {
    if (v.id == id) {
      return &v;
    }
  }
  return nullptr;
}

const Face* Cage::face(qint64 id) const {
  for (const Face& f : faces) {
    if (f.id == id) {
      return &f;
    }
  }
  return nullptr;
}

const Edge* Cage::edge(const EdgeIds& ids) const {
  for (const Edge& e : edges) {
    if (sameEdge(e.vertices, ids)) {
      return &e;
    }
  }
  return nullptr;
}

Cage cageOf(const QJsonObject& answer) {
  Cage cage;
  cage.uid = answer.value(QStringLiteral("uid")).toString();
  cage.name = answer.value(QStringLiteral("name")).toString();
  for (const QJsonValue& value : answer.value(QStringLiteral("vertices")).toArray()) {
    const QJsonObject v = value.toObject();
    Vertex vertex;
    vertex.id = idOf(v.value(QStringLiteral("id")));
    vertex.at = pointOf(v.value(QStringLiteral("at")));
    vertex.mirror = v.value(QStringLiteral("mirror")).toBool();
    vertex.corner = v.value(QStringLiteral("corner")).toBool();
    cage.vertices.push_back(vertex);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("edges")).toArray()) {
    const QJsonObject e = value.toObject();
    const QJsonArray ends = e.value(QStringLiteral("vertices")).toArray();
    Edge edge;
    edge.vertices = {idOf(ends.at(0)), idOf(ends.at(1))};
    edge.boundary = e.value(QStringLiteral("boundary")).toBool();
    edge.creased = e.value(QStringLiteral("creased")).toBool();
    if (edge.creased && e.value(QStringLiteral("sharpness")).isDouble()) {
      edge.sharpness = e.value(QStringLiteral("sharpness")).toDouble();
    }
    cage.edges.push_back(edge);
  }
  for (const QJsonValue& value : answer.value(QStringLiteral("faces")).toArray()) {
    const QJsonObject f = value.toObject();
    Face face;
    face.id = idOf(f.value(QStringLiteral("id")));
    for (const QJsonValue& id : f.value(QStringLiteral("vertices")).toArray()) {
      face.vertices.append(idOf(id));
    }
    face.center = pointOf(f.value(QStringLiteral("center")));
    face.normal = pointOf(f.value(QStringLiteral("normal")));
    face.mirror = f.value(QStringLiteral("mirror")).toBool();
    cage.faces.push_back(face);
  }
  cage.closed = answer.value(QStringLiteral("closed")).toBool();
  const QJsonObject symmetry = answer.value(QStringLiteral("symmetry")).toObject();
  if (!symmetry.isEmpty()) {
    cage.symmetric = true;
    cage.symmetryOrigin = pointOf(symmetry.value(QStringLiteral("origin")));
    cage.symmetryNormal = pointOf(symmetry.value(QStringLiteral("normal")));
  }
  return cage;
}

QString kindKey(Kind kind) {
  switch (kind) {
  case Kind::Faces:
    return QStringLiteral("faces");
  case Kind::Edges:
    return QStringLiteral("edges");
  case Kind::Vertices:
    return QStringLiteral("vertices");
  }
  return QStringLiteral("faces");
}

Kind kindOf(const QString& key) {
  if (key == QStringLiteral("edges")) {
    return Kind::Edges;
  }
  if (key == QStringLiteral("vertices")) {
    return Kind::Vertices;
  }
  return Kind::Faces;
}

bool sameEdge(const EdgeIds& a, const EdgeIds& b) {
  return (a[0] == b[0] && a[1] == b[1]) || (a[0] == b[1] && a[1] == b[0]);
}

bool Picked::contains(Kind kind, qint64 id, const EdgeIds& edge) const {
  switch (kind) {
  case Kind::Faces:
    return faces.contains(id);
  case Kind::Vertices:
    return vertices.contains(id);
  case Kind::Edges:
    return std::any_of(edges.begin(), edges.end(), [&edge](const EdgeIds& e) { return sameEdge(e, edge); });
  }
  return false;
}

bool Picked::operator==(const Picked& other) const {
  if (faces != other.faces || vertices != other.vertices || edges.size() != other.edges.size()) {
    return false;
  }
  for (int i = 0; i < edges.size(); ++i) {
    if (!sameEdge(edges.at(i), other.edges.at(i))) {
      return false;
    }
  }
  return true;
}

QString pickedText(const Picked& picked) {
  const QJsonObject object{{QStringLiteral("faces"), idsJson(picked.faces)},
                           {QStringLiteral("edges"), edgesJson(picked.edges)},
                           {QStringLiteral("vertices"), idsJson(picked.vertices)}};
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

Picked pickedOf(const QString& text) {
  Picked picked;
  const QJsonDocument document = QJsonDocument::fromJson(text.toUtf8());
  if (!document.isObject()) {
    return picked;
  }
  const QJsonObject object = document.object();
  for (const QJsonValue& id : object.value(QStringLiteral("faces")).toArray()) {
    picked.faces.append(idOf(id));
  }
  for (const QJsonValue& edge : object.value(QStringLiteral("edges")).toArray()) {
    const QJsonArray ends = edge.toArray();
    if (ends.size() == 2) {
      picked.edges.append({idOf(ends.at(0)), idOf(ends.at(1))});
    }
  }
  for (const QJsonValue& id : object.value(QStringLiteral("vertices")).toArray()) {
    picked.vertices.append(idOf(id));
  }
  return picked;
}

Picked clicked(const Picked& now, Kind kind, qint64 id, const EdgeIds& edge, bool add) {
  Picked next;
  if (add) {
    // Only picks of the clicked kind stay.
    switch (kind) {
    case Kind::Faces:
      next.faces = now.faces;
      break;
    case Kind::Edges:
      next.edges = now.edges;
      break;
    case Kind::Vertices:
      next.vertices = now.vertices;
      break;
    }
    if (next.contains(kind, id, edge)) {
      switch (kind) {
      case Kind::Faces:
        next.faces.removeAll(id);
        break;
      case Kind::Vertices:
        next.vertices.removeAll(id);
        break;
      case Kind::Edges:
        next.edges.erase(std::remove_if(next.edges.begin(), next.edges.end(),
                                        [&edge](const EdgeIds& e) { return sameEdge(e, edge); }),
                         next.edges.end());
        break;
      }
      return next;
    }
  }
  switch (kind) {
  case Kind::Faces:
    next.faces.append(id);
    break;
  case Kind::Edges:
    next.edges.append(edge);
    break;
  case Kind::Vertices:
    next.vertices.append(id);
    break;
  }
  return next;
}

QVector<EdgeIds> edgeLoop(const Cage& cage, const EdgeIds& edge) {
  if (cage.edge(edge) == nullptr) {
    return {};
  }
  const Connections connections(cage);
  QVector<EdgeIds> loop{edge};
  std::set<qint64> met{edge[0], edge[1]};
  qint64 prev = edge[0];
  qint64 at = edge[1];
  while (const std::optional<qint64> next = connections.onward(prev, at)) {
    if (*next == edge[0] && connections.onward(at, *next) == edge[1]) {
      loop.append({at, *next}); // closed
      return loop;
    }
    if (!met.insert(*next).second) {
      break; // it meets itself crosswise
    }
    loop.append({at, *next});
    prev = at;
    at = *next;
  }
  prev = edge[1];
  at = edge[0];
  while (const std::optional<qint64> next = connections.onward(prev, at)) {
    if (!met.insert(*next).second) {
      break;
    }
    loop.append({*next, at});
    prev = at;
    at = *next;
  }
  return loop;
}

QVector<qint64> faceStrip(const Cage& cage, qint64 from, qint64 to) {
  const Face* first = cage.face(from);
  const Face* second = cage.face(to);
  if (first == nullptr || second == nullptr || first == second || second->vertices.size() != 4) {
    return {};
  }
  const Connections connections(cage);
  std::optional<EdgeIds> shared;
  for (int k = 0; k < 4; ++k) {
    const EdgeIds edge{second->vertices.at(k), second->vertices.at((k + 1) % 4)};
    const std::vector<const Face*> beside = connections.facesOf(edge[0], edge[1]);
    if (std::find(beside.begin(), beside.end(), first) != beside.end()) {
      if (shared) {
        return {}; // two ways from the one to the other
      }
      shared = edge;
    }
  }
  if (!shared) {
    return {};
  }
  QVector<qint64> strip{from, to};
  // Where a strip that closes comes back into its first face.
  const std::optional<EdgeIds> back = acrossQuad(*first, *shared);
  // On from `face`, entered by `entry`, across the quads; true when it comes
  // round to the start.
  const auto follow = [&connections, &strip, &back, first](const Face* face, EdgeIds entry) {
    while (const std::optional<EdgeIds> way = acrossQuad(*face, entry)) {
      const std::vector<const Face*> beside = connections.facesOf((*way)[0], (*way)[1]);
      if (beside.size() != 2) {
        return false; // the boundary
      }
      const Face* next = beside[0] == face ? beside[1] : beside[0];
      if (next->vertices.size() != 4 || strip.contains(next->id)) {
        return next == first && back && sameEdge(*back, *way);
      }
      strip.append(next->id);
      face = next;
      entry = *way;
    }
    return false;
  };
  if (!follow(second, *shared)) {
    follow(first, *shared);
  }
  return strip;
}

Picked doubleClicked(const Cage& cage, const Picked& before, Kind kind, qint64 id, const EdgeIds& edge, bool add) {
  if (kind == Kind::Edges) {
    const QVector<EdgeIds> loop = edgeLoop(cage, edge);
    if (!loop.isEmpty()) {
      Picked next;
      if (add) {
        next.edges = before.edges;
        const auto picked = [&next](const EdgeIds& e) { return next.contains(Kind::Edges, 0, e); };
        if (std::all_of(loop.begin(), loop.end(), picked)) {
          Picked caught;
          caught.edges = loop;
          return boxPicked(next, caught, kind, true); // taken out
        }
      }
      for (const EdgeIds& e : loop) {
        if (!next.contains(Kind::Edges, 0, e)) {
          next.edges.append(e);
        }
      }
      return next;
    }
  }
  if (kind == Kind::Faces && add && before.faces.size() == 1) {
    Picked strip;
    strip.faces = faceStrip(cage, before.faces.first(), id);
    if (!strip.isEmpty()) {
      return strip;
    }
  }
  return clicked(before, kind, id, edge, add);
}

Picked boxed(const Cage& cage, Kind kind, const QRectF& box, bool crossing, const ViewPlace& place,
             const ViewSeen& seen) {
  Picked caught;
  const auto catches = [&](const auto& vertices) {
    std::vector<QPointF> places;
    for (const qint64 v : vertices) {
      places.push_back(place(v));
      if (!std::isfinite(places.back().x()) || !std::isfinite(places.back().y())) {
        return false;
      }
    }
    return !places.empty() && caughtBy(box, crossing, places);
  };
  switch (kind) {
  case Kind::Vertices:
    for (const Vertex& v : cage.vertices) {
      if (seen(kind, v.id, {}) && catches(std::array<qint64, 1>{v.id})) {
        caught.vertices.append(v.id);
      }
    }
    break;
  case Kind::Edges:
    for (const Edge& e : cage.edges) {
      if (seen(kind, 0, e.vertices) && catches(e.vertices)) {
        caught.edges.append(e.vertices);
      }
    }
    break;
  case Kind::Faces:
    for (const Face& f : cage.faces) {
      if (seen(kind, f.id, {}) && catches(f.vertices)) {
        caught.faces.append(f.id);
      }
    }
    break;
  }
  return caught;
}

Picked boxPicked(const Picked& now, const Picked& caught, Kind kind, bool toggle) {
  if (!toggle) {
    return caught;
  }
  // As one Ctrl+click on each: only picks of the kind stay.
  Picked next;
  switch (kind) {
  case Kind::Faces:
    next.faces = now.faces;
    for (const qint64 id : caught.faces) {
      next = clicked(next, kind, id, {}, true);
    }
    break;
  case Kind::Edges:
    next.edges = now.edges;
    for (const EdgeIds& edge : caught.edges) {
      next = clicked(next, kind, 0, edge, true);
    }
    break;
  case Kind::Vertices:
    next.vertices = now.vertices;
    for (const qint64 id : caught.vertices) {
      next = clicked(next, kind, id, {}, true);
    }
    break;
  }
  return next;
}

Picked keptIn(const Picked& picked, const Cage& cage) {
  Picked kept;
  for (const qint64 id : picked.faces) {
    if (cage.face(id) != nullptr) {
      kept.faces.append(id);
    }
  }
  for (const EdgeIds& edge : picked.edges) {
    if (cage.edge(edge) != nullptr) {
      kept.edges.append(edge);
    }
  }
  for (const qint64 id : picked.vertices) {
    if (cage.vertex(id) != nullptr) {
      kept.vertices.append(id);
    }
  }
  return kept;
}

QVector<qint64> movedVertices(const Cage& cage, const Picked& picked) {
  QVector<qint64> moved;
  for (const qint64 id : picked.faces) {
    if (const Face* face = cage.face(id)) {
      for (const qint64 v : face->vertices) {
        addVertex(moved, v);
      }
    }
  }
  for (const EdgeIds& edge : picked.edges) {
    addVertex(moved, edge[0]);
    addVertex(moved, edge[1]);
  }
  for (const qint64 id : picked.vertices) {
    addVertex(moved, id);
  }
  return moved;
}

std::optional<Point> centerOf(const Cage& cage, const Picked& picked) {
  Point sum{};
  int count = 0;
  for (const qint64 id : movedVertices(cage, picked)) {
    if (const Vertex* v = cage.vertex(id)) {
      for (std::size_t k = 0; k < 3; ++k) {
        sum[k] += v->at[k];
      }
      ++count;
    }
  }
  if (count == 0) {
    return std::nullopt;
  }
  return Point{sum[0] / count, sum[1] / count, sum[2] / count};
}

std::optional<Point> normalOf(const Cage& cage, const Picked& picked) {
  Point sum{};
  for (const qint64 id : picked.faces) {
    if (const Face* face = cage.face(id)) {
      for (std::size_t k = 0; k < 3; ++k) {
        sum[k] += face->normal[k];
      }
    }
  }
  const double length = std::sqrt(sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]);
  if (!(length > 1e-9)) {
    return std::nullopt;
  }
  return Point{sum[0] / length, sum[1] / length, sum[2] / length};
}

double sizeOf(const Cage& cage, const Picked& picked) {
  QVector<qint64> ids = movedVertices(cage, picked);
  if (ids.isEmpty()) {
    for (const Vertex& v : cage.vertices) {
      ids.append(v.id);
    }
  }
  Point low{std::numeric_limits<double>::infinity(), std::numeric_limits<double>::infinity(),
            std::numeric_limits<double>::infinity()};
  Point high{-low[0], -low[1], -low[2]};
  for (const qint64 id : ids) {
    if (const Vertex* v = cage.vertex(id)) {
      for (std::size_t k = 0; k < 3; ++k) {
        low[k] = std::min(low[k], v->at[k]);
        high[k] = std::max(high[k], v->at[k]);
      }
    }
  }
  if (!(high[0] >= low[0])) {
    return 1.0;
  }
  const double dx = high[0] - low[0];
  const double dy = high[1] - low[1];
  const double dz = high[2] - low[2];
  return std::max(1.0, std::sqrt(dx * dx + dy * dy + dz * dz) / 2.0);
}

Point extentOf(const Cage& cage, const Picked& picked) {
  Point low{};
  Point high{};
  bool first = true;
  for (const qint64 id : movedVertices(cage, picked)) {
    if (const Vertex* v = cage.vertex(id)) {
      for (std::size_t k = 0; k < 3; ++k) {
        low[k] = first ? v->at[k] : std::min(low[k], v->at[k]);
        high[k] = first ? v->at[k] : std::max(high[k], v->at[k]);
      }
      first = false;
    }
  }
  return {high[0] - low[0], high[1] - low[1], high[2] - low[2]};
}

QString pickedWords(const Picked& picked) {
  QStringList words;
  if (!picked.faces.isEmpty()) {
    words << QObject::tr("%n face(s)", nullptr, static_cast<int>(picked.faces.size()));
  }
  if (!picked.edges.isEmpty()) {
    words << QObject::tr("%n edge(s)", nullptr, static_cast<int>(picked.edges.size()));
  }
  if (!picked.vertices.isEmpty()) {
    words << QObject::tr("%n vertex(es)", nullptr, static_cast<int>(picked.vertices.size()));
  }
  return words.join(QStringLiteral(", "));
}

QString actionKey(Action action) {
  switch (action) {
  case Action::Move:
    return QStringLiteral("move");
  case Action::Rotate:
    return QStringLiteral("rotate");
  case Action::Scale:
    return QStringLiteral("scale");
  case Action::Extrude:
    return QStringLiteral("extrude");
  case Action::InsertLoop:
    return QStringLiteral("insert_loop");
  case Action::DeleteLoop:
    return QStringLiteral("delete_loop");
  case Action::Crease:
    return QStringLiteral("crease");
  case Action::Uncrease:
    return QStringLiteral("uncrease");
  case Action::DeleteFaces:
    return QStringLiteral("delete_faces");
  case Action::Symmetry:
    return QStringLiteral("symmetry");
  case Action::FillHole:
    return QStringLiteral("fill_hole");
  case Action::Bridge:
    return QStringLiteral("bridge");
  case Action::Transform:
    return QStringLiteral("transform");
  case Action::Slide:
    return QStringLiteral("slide");
  }
  return QStringLiteral("move");
}

std::optional<Action> actionOf(const QString& key) {
  for (const Action action : {Action::Transform, Action::Move, Action::Rotate, Action::Scale, Action::Extrude,
                              Action::Slide, Action::InsertLoop, Action::DeleteLoop, Action::Crease, Action::Uncrease,
                              Action::DeleteFaces, Action::Symmetry, Action::FillHole, Action::Bridge}) {
    if (actionKey(action) == key) {
      return action;
    }
  }
  return std::nullopt;
}

std::optional<Kind> onlyKind(Action action) {
  switch (action) {
  case Action::Extrude:
  case Action::DeleteFaces:
    return Kind::Faces;
  case Action::InsertLoop:
  case Action::DeleteLoop:
  case Action::FillHole:
  case Action::Bridge:
  case Action::Slide:
    return Kind::Edges;
  default:
    return std::nullopt;
  }
}

bool takesOneEdge(Action action) {
  return action == Action::InsertLoop || action == Action::DeleteLoop || action == Action::FillHole;
}

bool takesKind(Action action, Kind kind) {
  if (const std::optional<Kind> only = onlyKind(action)) {
    return *only == kind;
  }
  switch (action) {
  case Action::Transform:
  case Action::Move:
  case Action::Rotate:
  case Action::Scale:
    return true;
  case Action::Crease:
  case Action::Uncrease:
    return kind == Kind::Edges || kind == Kind::Vertices;
  default:
    return false; // Symmetry takes no picks
  }
}

QString stepName(Action action) {
  switch (action) {
  case Action::Move:
    return QStringLiteral("Move");
  case Action::Rotate:
    return QStringLiteral("Rotate");
  case Action::Scale:
    return QStringLiteral("Scale");
  case Action::Extrude:
    return QStringLiteral("Extrude");
  case Action::InsertLoop:
    return QStringLiteral("Insert Edge Loop");
  case Action::DeleteLoop:
    return QStringLiteral("Delete Edge Loop");
  case Action::Crease:
  case Action::Uncrease:
    return QStringLiteral("Crease");
  case Action::DeleteFaces:
    return QStringLiteral("Delete Faces");
  case Action::Symmetry:
    return QStringLiteral("Symmetry");
  case Action::FillHole:
    return QStringLiteral("Fill Hole");
  case Action::Bridge:
    return QStringLiteral("Bridge");
  case Action::Transform:
    return QStringLiteral("Transform");
  case Action::Slide:
    return QStringLiteral("Slide Edge");
  }
  return QString();
}

QJsonObject editCommand(const QString& form, const Edit& edit, const Picked& picked, bool preview) {
  QJsonObject command{{QStringLiteral("form"), form}};
  if (preview) {
    command.insert(QStringLiteral("preview"), true);
  }
  const bool none = picked.isEmpty();
  switch (edit.action) {
  case Action::Move: {
    if (none || (edit.move[0] == 0.0 && edit.move[1] == 0.0 && edit.move[2] == 0.0) ||
        !std::isfinite(edit.move[0] + edit.move[1] + edit.move[2])) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.move"));
    addSelection(command, picked);
    command.insert(QStringLiteral("by"), pointJson(edit.move));
    return command;
  }
  case Action::Transform: {
    // Scaled about the picks' middle (mitcad#8224), turned about it (x, then
    // y, then z), then moved, as one edit (mitcad#5529): nothing while every
    // distance and angle is 0 and every scale 1.
    const Point& t = edit.move;
    const Point& r = edit.turn;
    const Point& s = edit.scale;
    if (none || !std::isfinite(t[0] + t[1] + t[2] + r[0] + r[1] + r[2] + s[0] + s[1] + s[2]) ||
        !(s[0] > 0.0 && s[1] > 0.0 && s[2] > 0.0) ||
        (t == Point{} && r == Point{} && s == Point{1, 1, 1})) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.transform"));
    addSelection(command, picked);
    command.insert(QStringLiteral("factors"), pointJson(s));
    command.insert(QStringLiteral("angles"), pointJson(r));
    command.insert(QStringLiteral("by"), pointJson(t));
    return command;
  }
  case Action::Rotate: {
    if (none || edit.angle == 0.0 || !std::isfinite(edit.angle)) {
      return {};
    }
    Point axis{};
    axis[static_cast<std::size_t>(std::clamp(edit.axis, 0, 2))] = 1.0;
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.rotate"));
    addSelection(command, picked);
    command.insert(QStringLiteral("axis"), pointJson(axis));
    command.insert(QStringLiteral("angle"), edit.angle);
    return command;
  }
  case Action::Scale: {
    if (none || edit.factor == 1.0 || !(edit.factor > 0.0) || !std::isfinite(edit.factor)) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.scale"));
    addSelection(command, picked);
    command.insert(QStringLiteral("factor"), edit.factor);
    return command;
  }
  case Action::Extrude: {
    if (picked.faces.isEmpty() || edit.distance == 0.0 || !std::isfinite(edit.distance)) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.extrude"));
    command.insert(QStringLiteral("faces"), idsJson(picked.faces));
    command.insert(QStringLiteral("distance"), edit.distance);
    return command;
  }
  case Action::InsertLoop:
  case Action::DeleteLoop: {
    if (picked.edges.size() != 1) {
      return {};
    }
    const EdgeIds& edge = picked.edges.first();
    command.insert(QStringLiteral("cmd"), edit.action == Action::InsertLoop ? QStringLiteral("form.insert_loop")
                                                                            : QStringLiteral("form.delete_loop"));
    command.insert(QStringLiteral("edge"),
                   QJsonArray{static_cast<double>(edge[0]), static_cast<double>(edge[1])});
    if (edit.action == Action::InsertLoop) {
      if (!(edit.at > 0.0 && edit.at < 1.0)) {
        return {};
      }
      command.insert(QStringLiteral("at"), edit.at);
    }
    return command;
  }
  case Action::Crease:
  case Action::Uncrease: {
    if (picked.edges.isEmpty() && picked.vertices.isEmpty()) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.crease"));
    if (!picked.edges.isEmpty()) {
      command.insert(QStringLiteral("edges"), edgesJson(picked.edges));
    }
    if (!picked.vertices.isEmpty()) {
      command.insert(QStringLiteral("vertices"), idsJson(picked.vertices));
    }
    if (edit.action == Action::Uncrease) {
      command.insert(QStringLiteral("sharpness"), 0.0);
    } else if (edit.sharpness) {
      // Semi-sharp (mitcad#1810): sharp for that many subdivision steps.
      if (!std::isfinite(*edit.sharpness) || !(*edit.sharpness > 0.0)) {
        return {};
      }
      command.insert(QStringLiteral("sharpness"), *edit.sharpness);
    }
    return command;
  }
  case Action::DeleteFaces: {
    if (picked.faces.isEmpty()) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.delete_faces"));
    command.insert(QStringLiteral("faces"), idsJson(picked.faces));
    return command;
  }
  case Action::FillHole: {
    // The opening the picked edge lies on (mitcad#1941).
    if (picked.edges.size() != 1) {
      return {};
    }
    const EdgeIds& edge = picked.edges.first();
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.fill_hole"));
    command.insert(QStringLiteral("edge"),
                   QJsonArray{static_cast<double>(edge[0]), static_cast<double>(edge[1])});
    if (edit.quads) {
      command.insert(QStringLiteral("quads"), true);
    }
    return command;
  }
  case Action::Bridge: {
    const double segments = std::round(edit.segments);
    if (picked.edges.size() < 2 || !(segments >= 1.0 && segments <= 100.0)) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.bridge"));
    command.insert(QStringLiteral("edges"), edgesJson(picked.edges));
    if (edit.loops) {
      command.insert(QStringLiteral("loops"), true);
    }
    if (segments > 1.0) {
      command.insert(QStringLiteral("segments"), static_cast<int>(segments));
    }
    return command;
  }
  case Action::Slide: {
    if (picked.edges.isEmpty() || edit.slide == 0.0 || !(std::abs(edit.slide) <= kSlideMost)) {
      return {};
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.slide"));
    command.insert(QStringLiteral("edges"), edgesJson(picked.edges));
    command.insert(QStringLiteral("by"), edit.slide);
    return command;
  }
  case Action::Symmetry: {
    command.insert(QStringLiteral("cmd"), QStringLiteral("form.symmetry"));
    const QString plane = edit.plane;
    if (plane == QStringLiteral("x") || plane == QStringLiteral("y") || plane == QStringLiteral("z")) {
      command.insert(QStringLiteral("plane"), plane);
    } else if (plane == QStringLiteral("picked")) {
      // A picked plane or planar face (mitcad#1810): the half on the side
      // its normal points to is kept.
      const Point& n = edit.planeNormal;
      const double length = std::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
      if (!edit.planePicked || !(length > 1e-9) ||
          !std::isfinite(edit.planeOrigin[0] + edit.planeOrigin[1] + edit.planeOrigin[2] + length)) {
        return {};
      }
      command.insert(QStringLiteral("plane"),
                     QJsonObject{{QStringLiteral("origin"), pointJson(edit.planeOrigin)},
                                 {QStringLiteral("normal"), pointJson(Point{n[0] / length, n[1] / length, n[2] / length})}});
    } else {
      command.insert(QStringLiteral("plane"), QJsonValue::Null);
    }
    return command;
  }
  }
  return {};
}

QString editRefusal(const Edit& edit, const Picked& picked) {
  switch (edit.action) {
  case Action::Transform:
    // A scale that is no number yet says so at its field.
    if (!picked.isEmpty() && std::any_of(edit.scale.begin(), edit.scale.end(), [](double s) { return s <= 0.0; })) {
      return QObject::tr("X, Y and Z Scale must be more than zero.");
    }
    [[fallthrough]];
  case Action::Move:
  case Action::Rotate:
  case Action::Scale:
    return picked.isEmpty() ? QObject::tr("Pick faces, edges or vertices of the cage to move them.") : QString();
  case Action::Extrude:
    return picked.faces.isEmpty() ? QObject::tr("Pick faces of the cage to extrude.") : QString();
  case Action::InsertLoop:
    return picked.edges.size() != 1 ? QObject::tr("Pick one edge of the cage: the new loop runs across it.")
                                    : QString();
  case Action::DeleteLoop:
    return picked.edges.size() != 1 ? QObject::tr("Pick one edge of the loop to delete.") : QString();
  case Action::Slide:
    if (picked.edges.isEmpty()) {
      return QObject::tr("Pick an edge or an edge loop of the cage to slide.");
    }
    if (!(std::abs(edit.slide) <= kSlideMost)) {
      return QObject::tr("Slide goes from -0.99 to 0.99: short of the next edge on either side.");
    }
    return QString();
  case Action::Crease:
  case Action::Uncrease:
    if (picked.edges.isEmpty() && picked.vertices.isEmpty()) {
      return QObject::tr("Pick edges or vertices of the cage.");
    }
    if (edit.action == Action::Crease && edit.sharpness &&
        !(std::isfinite(*edit.sharpness) && *edit.sharpness > 0.0)) {
      return QObject::tr("Sharpness must be more than zero; Uncrease makes edges smooth again.");
    }
    return QString();
  case Action::DeleteFaces:
    return picked.faces.isEmpty() ? QObject::tr("Pick faces of the cage to delete.") : QString();
  case Action::Symmetry:
    return edit.plane == QStringLiteral("picked") && !edit.planePicked
               ? QObject::tr("Pick a plane or a planar face for the mirror plane.")
               : QString();
  case Action::FillHole:
    return picked.edges.size() != 1 ? QObject::tr("Pick one edge of the opening to fill.") : QString();
  case Action::Bridge:
    if (picked.edges.size() < 2) {
      return edit.loops ? QObject::tr("Pick an edge of each of the two openings to join.")
                        : QObject::tr("Pick the edges of the two sides to join.");
    }
    if (!(std::isfinite(edit.segments) && std::abs(edit.segments - std::round(edit.segments)) < 1e-9 &&
          edit.segments >= 1.0 && edit.segments <= 100.0)) {
      return QObject::tr("Segments must be a whole number from 1 to 100.");
    }
    return QString();
  }
  return QString();
}

std::optional<SlideWay> slideWay(const Cage& cage, const Picked& picked) {
  if (picked.edges.isEmpty()) {
    return std::nullopt;
  }
  const EdgeIds& edge = picked.edges.first();
  const Vertex* a = cage.vertex(edge[0]);
  const Vertex* b = cage.vertex(edge[1]);
  if (a == nullptr || b == nullptr) {
    return std::nullopt;
  }
  // The face on the edge's left runs along it from a to b, the one on its
  // right from b to a; its next edges lead away from both ends.
  std::optional<Point> left;
  std::optional<Point> right;
  for (const Face& face : cage.faces) {
    const auto n = face.vertices.size();
    for (qsizetype k = 0; k < n; ++k) {
      const EdgeIds side{face.vertices.at(k), face.vertices.at((k + 1) % n)};
      if (!sameEdge(side, edge)) {
        continue;
      }
      const Vertex* before = cage.vertex(face.vertices.at((k + n - 1) % n));
      const Vertex* after = cage.vertex(face.vertices.at((k + 2) % n));
      const Vertex* from = cage.vertex(side[0]);
      const Vertex* to = cage.vertex(side[1]);
      if (before == nullptr || after == nullptr || from == nullptr || to == nullptr) {
        continue;
      }
      Point way{};
      for (std::size_t i = 0; i < 3; ++i) {
        way[i] = (before->at[i] - from->at[i] + after->at[i] - to->at[i]) / 2.0;
      }
      (side[0] == edge[0] ? left : right) = way;
    }
  }
  if (!left && !right) {
    return std::nullopt;
  }
  SlideWay slide;
  const Point way = left ? *left : Point{-(*right)[0], -(*right)[1], -(*right)[2]};
  slide.length = std::sqrt(way[0] * way[0] + way[1] * way[1] + way[2] * way[2]);
  if (!(slide.length > 1e-9)) {
    return std::nullopt;
  }
  for (std::size_t i = 0; i < 3; ++i) {
    slide.from[i] = (a->at[i] + b->at[i]) / 2.0;
    slide.direction[i] = way[i] / slide.length;
  }
  return slide;
}

QString dragText(const Drag& drag) {
  const QJsonObject object{{QStringLiteral("vertex"), static_cast<double>(drag.vertex)},
                           {QStringLiteral("at"), pointJson(drag.at)}};
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

std::optional<Drag> dragOf(const QString& text) {
  const QJsonDocument document = QJsonDocument::fromJson(text.toUtf8());
  if (!document.isObject()) {
    return std::nullopt;
  }
  const QJsonObject object = document.object();
  const QJsonArray at = object.value(QStringLiteral("at")).toArray();
  if (!object.value(QStringLiteral("vertex")).isDouble() || at.size() != 3) {
    return std::nullopt;
  }
  Drag drag;
  drag.vertex = idOf(object.value(QStringLiteral("vertex")));
  drag.at = pointOf(at);
  if (drag.vertex == 0 || !std::isfinite(drag.at[0] + drag.at[1] + drag.at[2])) {
    return std::nullopt;
  }
  return drag;
}

QJsonObject dragCommand(const QString& form, const Drag& drag, bool preview) {
  QJsonObject command{
      {QStringLiteral("cmd"), QStringLiteral("form.set_positions")},
      {QStringLiteral("form"), form},
      {QStringLiteral("positions"),
       QJsonArray{QJsonObject{{QStringLiteral("vertex"), static_cast<double>(drag.vertex)},
                              {QStringLiteral("at"), pointJson(drag.at)}}}}};
  if (preview) {
    command.insert(QStringLiteral("preview"), true);
  }
  return command;
}

Lines cageLines(const Cage& cage) {
  Lines lines;
  for (const Edge& edge : cage.edges) {
    const Vertex* a = cage.vertex(edge.vertices[0]);
    const Vertex* b = cage.vertex(edge.vertices[1]);
    if (a != nullptr && b != nullptr) {
      lines.push_back({a->at, b->at});
    }
  }
  return lines;
}

Lines limitOutline(const QJsonObject& limit) {
  const QJsonArray positions = limit.value(QStringLiteral("positions")).toArray();
  const QJsonArray triangles = limit.value(QStringLiteral("triangles")).toArray();
  const QJsonArray faces = limit.value(QStringLiteral("faces")).toArray();
  const int nodes = static_cast<int>(positions.size() / 3);
  const auto node = [&positions](int i) {
    return Point{positions.at(3 * i).toDouble(), positions.at(3 * i + 1).toDouble(),
                 positions.at(3 * i + 2).toDouble()};
  };
  // Each edge of the mesh with the cage faces of the triangles along it.
  std::map<std::pair<int, int>, std::vector<qint64>> along;
  const int count = static_cast<int>(triangles.size() / 3);
  for (int t = 0; t < count; ++t) {
    const qint64 face = t < faces.size() ? idOf(faces.at(t)) : 0;
    for (int k = 0; k < 3; ++k) {
      const int a = triangles.at(3 * t + k).toInt();
      const int b = triangles.at(3 * t + (k + 1) % 3).toInt();
      if (a < 0 || b < 0 || a >= nodes || b >= nodes) {
        continue;
      }
      along[{std::min(a, b), std::max(a, b)}].push_back(face);
    }
  }
  Lines lines;
  for (const auto& [ends, of] : along) {
    if (of.size() == 1 || (of.size() == 2 && of[0] != of[1])) {
      lines.push_back({node(ends.first), node(ends.second)});
    }
  }
  return lines;
}

} // namespace mitcad::forms
