// SPDX-License-Identifier: MIT
// Forms (mitcad#1757, commands/FormCage.hpp): a `form_cage` answer read,
// the picks kept as text and changed by clicks, the vertices they move,
// their middle, normal and size, the commands Edit Form sends (none for an
// edit that does nothing) and why an edit is refused, the lines drawn of a
// cage and of a limit mesh's outline, and (mitcad#7440) the loops, strips
// and boxes picked and Slide Edge's arrow.
#include "UnitTests.hpp"
#include "commands/FormCage.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "form_cage.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::forms;

// A unit cube's cage as the model's `form_cage` query gives it: vertices
// 1-8, faces 1 (bottom, -z) to 6 (top, +z), its top edges creased.
QJsonObject cubeAnswer() {
  const char* json = R"({
    "uid": "F1", "name": "Form1", "closed": true, "symmetry": null,
    "vertices": [
      {"id": 1, "at": [0, 0, 0], "mirror": false, "corner": false},
      {"id": 2, "at": [10, 0, 0], "mirror": false, "corner": false},
      {"id": 3, "at": [10, 10, 0], "mirror": false, "corner": false},
      {"id": 4, "at": [0, 10, 0], "mirror": false, "corner": false},
      {"id": 5, "at": [0, 0, 10], "mirror": false, "corner": true},
      {"id": 6, "at": [10, 0, 10], "mirror": false, "corner": false},
      {"id": 7, "at": [10, 10, 10], "mirror": false, "corner": false},
      {"id": 8, "at": [0, 10, 10], "mirror": false, "corner": false}],
    "edges": [
      {"vertices": [1, 2], "boundary": false, "creased": false},
      {"vertices": [5, 6], "boundary": false, "creased": true},
      {"vertices": [6, 7], "boundary": false, "creased": true}],
    "faces": [
      {"id": 1, "vertices": [1, 4, 3, 2], "center": [5, 5, 0], "normal": [0, 0, -1], "mirror": false},
      {"id": 2, "vertices": [1, 2, 6, 5], "center": [5, 0, 5], "normal": [0, -1, 0], "mirror": false},
      {"id": 6, "vertices": [5, 6, 7, 8], "center": [5, 5, 10], "normal": [0, 0, 1], "mirror": false}]
  })";
  return QJsonDocument::fromJson(QByteArray(json)).object();
}

void readTests() {
  const Cage cage = cageOf(cubeAnswer());
  CHECK(cage.uid == QStringLiteral("F1"));
  CHECK(cage.name == QStringLiteral("Form1"));
  CHECK(cage.vertices.size() == 8);
  CHECK(cage.edges.size() == 3);
  CHECK(cage.faces.size() == 3);
  CHECK(cage.closed);
  CHECK(!cage.symmetric);
  CHECK(cage.vertex(5) != nullptr && cage.vertex(5)->corner);
  CHECK(cage.vertex(9) == nullptr);
  CHECK(cage.face(6) != nullptr && cage.face(6)->normal[2] == 1.0);
  CHECK(cage.edge({6, 5}) != nullptr && cage.edge({6, 5})->creased); // either way round
  CHECK(cage.edge({1, 2}) != nullptr && !cage.edge({1, 2})->creased);
  // A symmetric cage.
  QJsonObject symmetric = cubeAnswer();
  symmetric.insert(QStringLiteral("symmetry"),
                   QJsonObject{{QStringLiteral("origin"), QJsonArray{5, 0, 0}},
                               {QStringLiteral("normal"), QJsonArray{1, 0, 0}}});
  const Cage mirrored = cageOf(symmetric);
  CHECK(mirrored.symmetric);
  CHECK(mirrored.symmetryOrigin[0] == 5.0 && mirrored.symmetryNormal[0] == 1.0);
  CHECK(cageOf(QJsonObject()).isEmpty());
}

void pickTests() {
  Picked picked;
  CHECK(picked.isEmpty());
  CHECK(pickedWords(picked).isEmpty());
  // A face alone, then another added, then the first taken out.
  picked = clicked(picked, Kind::Faces, 6, {}, false);
  CHECK(picked.faces == QVector<qint64>{6});
  picked = clicked(picked, Kind::Faces, 2, {}, true);
  CHECK((picked.faces == QVector<qint64>{6, 2}));
  picked = clicked(picked, Kind::Faces, 6, {}, true);
  CHECK(picked.faces == QVector<qint64>{2});
  // A click without Ctrl replaces; an edge's other kind goes.
  picked = clicked(picked, Kind::Edges, 0, {5, 6}, false);
  CHECK(picked.faces.isEmpty() && picked.edges.size() == 1);
  CHECK(picked.contains(Kind::Edges, 0, {6, 5}));
  picked = clicked(picked, Kind::Edges, 0, {6, 5}, true); // the same edge the other way round
  CHECK(picked.isEmpty());
  // Kept as text and read back; a mirrored id stays negative.
  Picked several;
  several.faces = {1, -1};
  several.edges = {{1, 2}};
  several.vertices = {5};
  CHECK(pickedOf(pickedText(several)) == several);
  CHECK(pickedOf(QStringLiteral("not json")).isEmpty());
  CHECK(several.count() == 4);
  // Only what the cage still has.
  const Cage cage = cageOf(cubeAnswer());
  Picked gone;
  gone.faces = {6, 9};
  gone.edges = {{2, 1}, {7, 8}};
  gone.vertices = {3, 12};
  const Picked kept = keptIn(gone, cage);
  CHECK(kept.faces == QVector<qint64>{6});
  CHECK(kept.edges.size() == 1);
  CHECK(kept.vertices == QVector<qint64>{3});
}

// A tube's cage as `form_cage` gives it: `rows` rows of `around` quads
// about z, without caps, vertex 1 + ring * around + k; `mirrored`: the
// vertices, and the faces between two of them, from half way round on have
// negative ids, as the mirrored half's.
QJsonObject tubeAnswer(int around, int rows, bool mirrored) {
  const auto id = [&](int ring, int k) {
    const int at = 1 + ring * around + k % around;
    return mirrored && k % around > around / 2 ? -at : at;
  };
  QJsonArray vertices;
  QJsonArray edges;
  QJsonArray faces;
  for (int ring = 0; ring <= rows; ++ring) {
    for (int k = 0; k < around; ++k) {
      const double angle = 2.0 * std::acos(-1.0) * k / around;
      vertices.append(QJsonObject{{QStringLiteral("id"), id(ring, k)},
                                  {QStringLiteral("at"), QJsonArray{10 * std::cos(angle), 10 * std::sin(angle), 5 * ring}}});
      edges.append(QJsonObject{{QStringLiteral("vertices"), QJsonArray{id(ring, k), id(ring, k + 1)}},
                               {QStringLiteral("boundary"), ring == 0 || ring == rows}});
      if (ring == rows) {
        continue;
      }
      edges.append(QJsonObject{{QStringLiteral("vertices"), QJsonArray{id(ring, k), id(ring + 1, k)}}});
      const int face = 1 + ring * around + k;
      faces.append(QJsonObject{{QStringLiteral("id"), mirrored && k >= around / 2 ? -face : face},
                               {QStringLiteral("vertices"), QJsonArray{id(ring, k), id(ring, k + 1), id(ring + 1, k + 1),
                                                                       id(ring + 1, k)}}});
    }
  }
  return QJsonObject{{QStringLiteral("vertices"), vertices}, {QStringLiteral("edges"), edges},
                     {QStringLiteral("faces"), faces}};
}

// mitcad#7440: the loop a double-click on an edge picks and the strip of
// quads one with Shift on a face picks.
void loopTests() {
  const Cage tube = cageOf(tubeAnswer(6, 3, false));
  // A ring closes, the edge clicked first and every edge its way.
  const QVector<EdgeIds> ring = edgeLoop(tube, {9, 8});
  CHECK(ring.size() == 6);
  CHECK((ring.first() == EdgeIds{9, 8}));
  for (int i = 0; i < ring.size(); ++i) {
    CHECK(ring.at(i)[1] == ring.at((i + 1) % ring.size())[0]);
  }
  // An upright runs from one opening to the other; an opening's own edge
  // goes round the opening.
  CHECK(edgeLoop(tube, {8, 14}).size() == 3);
  CHECK(edgeLoop(tube, {1, 2}).size() == 6);
  CHECK(edgeLoop(tube, {1, 9}).isEmpty()); // no edge
  // A pole (three edges at each corner of the cube) ends the loop at once.
  QJsonObject cube = cubeAnswer();
  cube.insert(QStringLiteral("edges"),
              QJsonArray{QJsonObject{{QStringLiteral("vertices"), QJsonArray{5, 6}}},
                         QJsonObject{{QStringLiteral("vertices"), QJsonArray{6, 7}}},
                         QJsonObject{{QStringLiteral("vertices"), QJsonArray{2, 6}}}});
  CHECK(edgeLoop(cageOf(cube), {5, 6}).size() == 1);
  // Through both halves of a mirrored cage.
  const Cage mirrored = cageOf(tubeAnswer(6, 3, true));
  const QVector<EdgeIds> both = edgeLoop(mirrored, {7, 8});
  CHECK(both.size() == 6);
  CHECK(std::any_of(both.begin(), both.end(), [](const EdgeIds& e) { return e[0] < 0 && e[1] < 0; }));

  // The strip's direction is the one from the picked face to the clicked
  // one: round the tube, or along it to both openings.
  const QVector<qint64> round = faceStrip(tube, 7, 8);
  CHECK(round.size() == 6 && round.at(0) == 7 && round.at(1) == 8);
  QVector<qint64> along = faceStrip(tube, 7, 13);
  std::sort(along.begin(), along.end());
  CHECK((along == QVector<qint64>{1, 7, 13}));
  CHECK(faceStrip(tube, 7, 14).isEmpty()); // they share a corner only
  CHECK(faceStrip(mirrored, 9, -10).size() == 6);

  // The double-click's picks, from those before its first click.
  Picked before;
  before.edges = {{8, 14}};
  CHECK(doubleClicked(tube, before, Kind::Edges, 0, {8, 9}, false).edges.size() == 6);
  const Picked added = doubleClicked(tube, before, Kind::Edges, 0, {8, 9}, true);
  CHECK(added.edges.size() == 7);
  CHECK(doubleClicked(tube, added, Kind::Edges, 0, {9, 10}, true) == before); // the whole loop out again
  Picked face;
  face.faces = {7};
  CHECK(doubleClicked(tube, face, Kind::Faces, 8, {}, true).faces.size() == 6);
  CHECK((doubleClicked(tube, face, Kind::Faces, 14, {}, true).faces == QVector<qint64>{7, 14}));
  CHECK((doubleClicked(tube, face, Kind::Faces, 8, {}, false).faces == QVector<qint64>{8}));
}

// mitcad#7440: a box over the cube seen from the top (x to the right, y
// down), the bottom out of sight.
void boxTests() {
  const Cage cage = cageOf(cubeAnswer());
  const auto place = [&cage](qint64 v) { return QPointF(cage.vertex(v)->at[0], cage.vertex(v)->at[1]); };
  const auto seen = [](Kind kind, qint64 id, const EdgeIds& edge) {
    return kind == Kind::Faces ? id == 6 : kind == Kind::Edges ? edge[0] >= 5 && edge[1] >= 5 : id >= 5;
  };
  const auto caught = [&](Kind kind, const QRectF& box, bool crossing) {
    return boxed(cage, kind, box, crossing, place, seen);
  };
  // The right half: both corners there and the edge between them whole;
  // the edge along the top and the face only crossed.
  const QRectF right(QPointF(5, -1), QPointF(11, 11));
  CHECK((caught(Kind::Vertices, right, false).vertices == QVector<qint64>{6, 7}));
  CHECK((caught(Kind::Vertices, right, true).vertices == QVector<qint64>{6, 7}));
  CHECK(caught(Kind::Edges, right, false).edges.size() == 1);
  CHECK(caught(Kind::Edges, right, true).edges.size() == 2);
  CHECK(caught(Kind::Faces, right, false).isEmpty());
  CHECK((caught(Kind::Faces, right, true).faces == QVector<qint64>{6}));
  CHECK(caught(Kind::Faces, QRectF(QPointF(-1, -1), QPointF(11, 11)), false).count() == 1);
  // Inside the face, and a flat one across an edge's middle; beside all.
  CHECK(caught(Kind::Faces, QRectF(QPointF(4, 4), QPointF(6, 6)), true).count() == 1);
  CHECK(caught(Kind::Edges, QRectF(QPointF(9, 5), QPointF(11, 5)), true).count() == 1);
  CHECK(caught(Kind::Edges, QRectF(QPointF(12, 0), QPointF(14, 9)), true).isEmpty());

  // Alone it replaces the picks, with Shift or Ctrl it turns each over.
  Picked now;
  now.vertices = {5, 6};
  const Picked box = caught(Kind::Vertices, right, false);
  CHECK((boxPicked(now, box, Kind::Vertices, false).vertices == QVector<qint64>{6, 7}));
  CHECK((boxPicked(now, box, Kind::Vertices, true).vertices == QVector<qint64>{5, 7}));
  CHECK(boxPicked(now, Picked(), Kind::Vertices, false).isEmpty());
  CHECK(boxPicked(now, Picked(), Kind::Vertices, true) == now);
}

// mitcad#7440: Slide Edge's command, its range and its arrow.
void slideTests() {
  const Cage tube = cageOf(tubeAnswer(6, 3, false));
  Picked ring;
  ring.edges = edgeLoop(tube, {7, 8});
  Edit edit;
  edit.action = Action::Slide;
  CHECK(editCommand(QStringLiteral("F1"), edit, ring, false).isEmpty()); // 0: nothing
  edit.slide = -0.25;
  const QJsonObject slide = editCommand(QStringLiteral("F1"), edit, ring, true);
  CHECK(slide.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.slide"));
  CHECK(slide.value(QStringLiteral("edges")).toArray().size() == 6);
  CHECK(slide.value(QStringLiteral("by")).toDouble() == -0.25);
  CHECK(slide.value(QStringLiteral("preview")).toBool());
  CHECK(editRefusal(edit, ring).isEmpty());
  edit.slide = 1.0; // the next edge itself
  CHECK(editCommand(QStringLiteral("F1"), edit, ring, false).isEmpty());
  CHECK(!editRefusal(edit, ring).isEmpty());
  // The arrow goes up to the next ring, the left of 7 to 8 seen from
  // outside, and down for the edge the other way round; at the upper
  // opening, away from the only row there is.
  const std::optional<SlideWay> up = slideWay(tube, ring);
  CHECK(up && std::abs(up->direction[2] - 1.0) < 1e-9 && std::abs(up->length - 5.0) < 1e-9 && up->from[2] == 5.0);
  Picked other;
  other.edges = {{8, 7}};
  const std::optional<SlideWay> down = slideWay(tube, other);
  CHECK(down && std::abs(down->direction[2] + 1.0) < 1e-9);
  other.edges = {{19, 20}};
  const std::optional<SlideWay> away = slideWay(tube, other);
  CHECK(away && std::abs(away->direction[2] - 1.0) < 1e-9);
}

void geometryTests() {
  const Cage cage = cageOf(cubeAnswer());
  Picked top;
  top.faces = {6};
  CHECK((movedVertices(cage, top) == QVector<qint64>{5, 6, 7, 8}));
  const std::optional<Point> middle = centerOf(cage, top);
  CHECK(middle && (*middle)[0] == 5.0 && (*middle)[1] == 5.0 && (*middle)[2] == 10.0);
  const std::optional<Point> up = normalOf(cage, top);
  CHECK(up && (*up)[2] == 1.0);
  // The top's half diagonal: 10 x 10 x 0.
  CHECK(std::abs(sizeOf(cage, top) - std::sqrt(200.0) / 2.0) < 1e-6);
  // Faces that face apart cancel out: no normal.
  Picked apart;
  apart.faces = {1, 6};
  CHECK(!normalOf(cage, apart));
  // An edge and a vertex move their vertices once each.
  Picked mixed;
  mixed.edges = {{5, 6}};
  mixed.vertices = {6, 1};
  CHECK((movedVertices(cage, mixed) == QVector<qint64>{5, 6, 1}));
  CHECK(!centerOf(cage, Picked()));
  // Nothing picked: the whole cage's size.
  CHECK(std::abs(sizeOf(cage, Picked()) - std::sqrt(300.0) / 2.0) < 1e-6);
}

void commandTests() {
  Picked top;
  top.faces = {6};
  Edit edit;
  // A move of nothing does nothing.
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).isEmpty());
  edit.move = {0, 0, 5};
  const QJsonObject move = editCommand(QStringLiteral("F1"), edit, top, true);
  CHECK(move.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.move"));
  CHECK(move.value(QStringLiteral("form")).toString() == QStringLiteral("F1"));
  CHECK(move.value(QStringLiteral("preview")).toBool());
  CHECK(move.value(QStringLiteral("faces")).toArray() == QJsonArray{6});
  CHECK(move.value(QStringLiteral("by")).toArray() == (QJsonArray{0, 0, 5}));
  CHECK(!editCommand(QStringLiteral("F1"), edit, top, false).contains(QStringLiteral("preview")));
  CHECK(editCommand(QStringLiteral("F1"), edit, Picked(), false).isEmpty());
  // Rotate about z through the middle.
  edit.action = Action::Rotate;
  edit.angle = 0.5;
  const QJsonObject rotate = editCommand(QStringLiteral("F1"), edit, top, false);
  CHECK(rotate.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.rotate"));
  CHECK(rotate.value(QStringLiteral("axis")).toArray() == (QJsonArray{0, 0, 1}));
  CHECK(rotate.value(QStringLiteral("angle")).toDouble() == 0.5);
  // Scale: 1 does nothing, 0 is refused.
  edit.action = Action::Scale;
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).isEmpty());
  edit.factor = 0.0;
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).isEmpty());
  edit.factor = 1.5;
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).value(QStringLiteral("factor")).toDouble() == 1.5);
  // Extrude the faces.
  edit.action = Action::Extrude;
  edit.distance = 4.0;
  const QJsonObject extrude = editCommand(QStringLiteral("F1"), edit, top, false);
  CHECK(extrude.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.extrude"));
  CHECK(extrude.value(QStringLiteral("distance")).toDouble() == 4.0);
  // Edge loops take one edge.
  Picked edge;
  edge.edges = {{5, 6}};
  edit.action = Action::InsertLoop;
  edit.at = 0.25;
  const QJsonObject loop = editCommand(QStringLiteral("F1"), edit, edge, false);
  CHECK(loop.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.insert_loop"));
  CHECK(loop.value(QStringLiteral("edge")).toArray() == (QJsonArray{5, 6}));
  CHECK(loop.value(QStringLiteral("at")).toDouble() == 0.25);
  edit.action = Action::DeleteLoop;
  CHECK(editCommand(QStringLiteral("F1"), edit, edge, false).value(QStringLiteral("cmd")).toString() ==
        QStringLiteral("form.delete_loop"));
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).isEmpty());
  // Crease for good, uncrease with sharpness 0; a vertex made a corner.
  edit.action = Action::Crease;
  Picked crease = edge;
  crease.vertices = {7};
  const QJsonObject sharp = editCommand(QStringLiteral("F1"), edit, crease, false);
  CHECK(sharp.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.crease"));
  CHECK(!sharp.contains(QStringLiteral("sharpness")));
  CHECK(sharp.value(QStringLiteral("vertices")).toArray() == QJsonArray{7});
  edit.action = Action::Uncrease;
  CHECK(editCommand(QStringLiteral("F1"), edit, crease, false).value(QStringLiteral("sharpness")).toDouble() == 0.0);
  // Symmetry: a plane by its axis, or none (null).
  edit.action = Action::Symmetry;
  edit.plane = QStringLiteral("x");
  const QJsonObject symmetry = editCommand(QStringLiteral("F1"), edit, Picked(), false);
  CHECK(symmetry.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.symmetry"));
  CHECK(symmetry.value(QStringLiteral("plane")).toString() == QStringLiteral("x"));
  edit.plane = QStringLiteral("none");
  CHECK(editCommand(QStringLiteral("F1"), edit, Picked(), false).value(QStringLiteral("plane")).isNull());
  // Why an edit is refused, in words.
  Edit none;
  CHECK(!editRefusal(none, Picked()).isEmpty());
  CHECK(editRefusal(none, top).isEmpty());
  none.action = Action::Extrude;
  CHECK(!editRefusal(none, edge).isEmpty());
  none.action = Action::Symmetry;
  CHECK(editRefusal(none, Picked()).isEmpty());
  // The edits and their kinds.
  CHECK(actionOf(QStringLiteral("insert_loop")) == Action::InsertLoop);
  CHECK(!actionOf(QStringLiteral("nothing")));
  CHECK(onlyKind(Action::Extrude) == Kind::Faces);
  CHECK(!onlyKind(Action::Move));
  CHECK(takesKind(Action::Crease, Kind::Vertices));
  CHECK(!takesKind(Action::Crease, Kind::Faces));
  CHECK(!takesKind(Action::Symmetry, Kind::Faces));
  CHECK(kindOf(kindKey(Kind::Edges)) == Kind::Edges);
  CHECK(stepName(Action::InsertLoop) == QStringLiteral("Insert Edge Loop"));
}

void lineTests() {
  const Cage cage = cageOf(cubeAnswer());
  const Lines edges = cageLines(cage);
  CHECK(edges.size() == 3);
  CHECK(edges[1].size() == 2 && edges[1][0][2] == 10.0);
  // Two triangles of cage face 1 and one of face 2 sharing nodes: the
  // diagonal inside face 1 is left out, the edge between the faces and
  // the boundary are drawn.
  //   nodes 0 (0,0), 1 (1,0), 2 (1,1), 3 (0,1), 4 (2,0)
  const QJsonObject limit{
      {QStringLiteral("positions"), QJsonArray{0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 2, 0, 0}},
      {QStringLiteral("triangles"), QJsonArray{0, 1, 2, 0, 2, 3, 1, 4, 2}},
      {QStringLiteral("faces"), QJsonArray{1, 1, 2}}};
  const Lines outline = limitOutline(limit);
  // Edges: 0-1, 1-2 (between 1 and 2), 0-2 (inside: left out), 2-3, 0-3,
  // 1-4, 2-4: six drawn.
  CHECK(outline.size() == 6);
  const auto drawn = [&outline](const Point& a, const Point& b) {
    return std::find(outline.begin(), outline.end(), std::vector<Point>{a, b}) != outline.end();
  };
  CHECK(drawn(Point{1, 0, 0}, Point{1, 1, 0}));  // 1-2
  CHECK(!drawn(Point{0, 0, 0}, Point{1, 1, 0})); // 0-2
  CHECK(limitOutline(QJsonObject()).empty());
}

// mitcad#1810: a semi-sharp crease read and sent with its sharpness, a
// mirror plane picked, and a vertex's drag kept as text and sent as
// `form.set_positions`.
void followUpTests() {
  // A semi-sharp edge in the answer.
  QJsonObject answer = cubeAnswer();
  QJsonArray edges = answer.value(QStringLiteral("edges")).toArray();
  QJsonObject semi = edges.at(1).toObject();
  semi.insert(QStringLiteral("sharpness"), 1.5);
  edges.replace(1, semi);
  answer.insert(QStringLiteral("edges"), edges);
  const Cage cage = cageOf(answer);
  CHECK(cage.edge({5, 6}) != nullptr && cage.edge({5, 6})->sharpness == 1.5);
  CHECK(cage.edge({6, 7}) != nullptr && !cage.edge({6, 7})->sharpness); // sharp for good
  CHECK(cage.edge({1, 2}) != nullptr && !cage.edge({1, 2})->sharpness);

  // Crease semi-sharp: the sharpness sent; none or less than zero refused.
  Picked edge;
  edge.edges = {{5, 6}};
  Edit crease;
  crease.action = Action::Crease;
  crease.sharpness = 1.5;
  const QJsonObject semiCommand = editCommand(QStringLiteral("F1"), crease, edge, false);
  CHECK(semiCommand.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.crease"));
  CHECK(semiCommand.value(QStringLiteral("sharpness")).toDouble() == 1.5);
  CHECK(editRefusal(crease, edge).isEmpty());
  crease.sharpness = 0.0;
  CHECK(editCommand(QStringLiteral("F1"), crease, edge, false).isEmpty());
  CHECK(!editRefusal(crease, edge).isEmpty());
  crease.sharpness = std::nan("");
  CHECK(editCommand(QStringLiteral("F1"), crease, edge, false).isEmpty());
  CHECK(!editRefusal(crease, edge).isEmpty());
  // Uncrease takes no sharpness of its own.
  crease.action = Action::Uncrease;
  CHECK(editCommand(QStringLiteral("F1"), crease, edge, false).value(QStringLiteral("sharpness")).toDouble() == 0.0);

  // Symmetry about a picked plane: refused until one is picked, then its
  // origin and unit normal.
  Edit mirror;
  mirror.action = Action::Symmetry;
  mirror.plane = QStringLiteral("picked");
  CHECK(editCommand(QStringLiteral("F1"), mirror, Picked(), false).isEmpty());
  CHECK(!editRefusal(mirror, Picked()).isEmpty());
  mirror.planePicked = true;
  mirror.planeOrigin = {5, 0, 0};
  mirror.planeNormal = {2, 0, 0};
  const QJsonObject picked = editCommand(QStringLiteral("F1"), mirror, Picked(), true);
  CHECK(picked.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.symmetry"));
  CHECK(picked.value(QStringLiteral("preview")).toBool());
  const QJsonObject plane = picked.value(QStringLiteral("plane")).toObject();
  CHECK(plane.value(QStringLiteral("origin")).toArray() == (QJsonArray{5, 0, 0}));
  CHECK(plane.value(QStringLiteral("normal")).toArray() == (QJsonArray{1, 0, 0}));
  CHECK(editRefusal(mirror, Picked()).isEmpty());
  mirror.planeNormal = {0, 0, 0};
  CHECK(editCommand(QStringLiteral("F1"), mirror, Picked(), false).isEmpty());

  // A vertex's drag: as text and back, and its command.
  Drag drag;
  drag.vertex = -3; // a mirrored vertex
  drag.at = {1.5, -2, 7};
  const std::optional<Drag> back = dragOf(dragText(drag));
  CHECK(back && back->vertex == -3 && back->at[0] == 1.5 && back->at[1] == -2.0 && back->at[2] == 7.0);
  CHECK(!dragOf(QString()));
  CHECK(!dragOf(QStringLiteral("{\"vertex\": 3}")));
  CHECK(!dragOf(QStringLiteral("{\"vertex\": 0, \"at\": [0, 0, 0]}")));
  const QJsonObject set = dragCommand(QStringLiteral("F1"), drag, false);
  CHECK(set.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.set_positions"));
  CHECK(set.value(QStringLiteral("form")).toString() == QStringLiteral("F1"));
  CHECK(!set.contains(QStringLiteral("preview")));
  const QJsonObject position = set.value(QStringLiteral("positions")).toArray().at(0).toObject();
  CHECK(position.value(QStringLiteral("vertex")).toInt() == -3);
  CHECK(position.value(QStringLiteral("at")).toArray() == (QJsonArray{1.5, -2, 7}));
  CHECK(dragCommand(QStringLiteral("F1"), drag, true).value(QStringLiteral("preview")).toBool());
}

// mitcad#1941: Fill Hole on one edge of an opening, with quads when asked;
// Bridge on the edges of two sides, whole openings and segments.
void openingTests() {
  Picked one;
  one.edges = {{5, 6}};
  Picked two;
  two.edges = {{5, 6}, {-5, -6}};
  Edit edit;
  edit.action = Action::FillHole;
  const QJsonObject fill = editCommand(QStringLiteral("F1"), edit, one, false);
  CHECK(fill.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.fill_hole"));
  CHECK(fill.value(QStringLiteral("edge")).toArray() == (QJsonArray{5, 6}));
  CHECK(!fill.contains(QStringLiteral("quads")));
  edit.quads = true;
  CHECK(editCommand(QStringLiteral("F1"), edit, one, true).value(QStringLiteral("quads")).toBool());
  CHECK(editCommand(QStringLiteral("F1"), edit, one, true).value(QStringLiteral("preview")).toBool());
  // One edge only, said in words.
  CHECK(editCommand(QStringLiteral("F1"), edit, two, false).isEmpty());
  CHECK(!editRefusal(edit, two).isEmpty());
  CHECK(!editRefusal(edit, Picked()).isEmpty());
  CHECK(editRefusal(edit, one).isEmpty());

  edit.action = Action::Bridge;
  CHECK(editCommand(QStringLiteral("F1"), edit, one, false).isEmpty());
  CHECK(!editRefusal(edit, one).isEmpty());
  const QJsonObject bridge = editCommand(QStringLiteral("F1"), edit, two, false);
  CHECK(bridge.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.bridge"));
  CHECK(bridge.value(QStringLiteral("edges")).toArray().size() == 2);
  CHECK(bridge.value(QStringLiteral("loops")).toBool());
  CHECK(!bridge.contains(QStringLiteral("segments")));
  edit.loops = false;
  edit.segments = 3;
  const QJsonObject runs = editCommand(QStringLiteral("F1"), edit, two, false);
  CHECK(!runs.contains(QStringLiteral("loops")));
  CHECK(runs.value(QStringLiteral("segments")).toInt() == 3);
  CHECK(editRefusal(edit, two).isEmpty());
  edit.segments = 0;
  CHECK(editCommand(QStringLiteral("F1"), edit, two, false).isEmpty());
  CHECK(!editRefusal(edit, two).isEmpty());
  edit.segments = 1.5;
  CHECK(!editRefusal(edit, two).isEmpty());

  CHECK(actionOf(QStringLiteral("fill_hole")) == Action::FillHole);
  CHECK(actionOf(QStringLiteral("bridge")) == Action::Bridge);
  CHECK(actionKey(Action::Bridge) == QStringLiteral("bridge"));
  CHECK(onlyKind(Action::FillHole) == Kind::Edges);
  CHECK(onlyKind(Action::Bridge) == Kind::Edges);
  CHECK(stepName(Action::FillHole) == QStringLiteral("Fill Hole"));
  CHECK(stepName(Action::Bridge) == QStringLiteral("Bridge"));
}

// mitcad#5529: Transform, turned about the picks' middle (X, then Y, then
// Z) and moved as one `form.transform`; nothing while every value is 0 or
// one is no number; any kind of pick, refused in words without picks.
void transformTests() {
  Picked top;
  top.faces = {6};
  Edit edit;
  edit.action = Action::Transform;
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).isEmpty());
  edit.turn = {0, 0, 0.5};
  const QJsonObject turned = editCommand(QStringLiteral("F1"), edit, top, true);
  CHECK(turned.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.transform"));
  CHECK(turned.value(QStringLiteral("form")).toString() == QStringLiteral("F1"));
  CHECK(turned.value(QStringLiteral("preview")).toBool());
  CHECK(turned.value(QStringLiteral("faces")).toArray() == QJsonArray{6});
  CHECK(turned.value(QStringLiteral("angles")).toArray() == (QJsonArray{0, 0, 0.5}));
  CHECK(turned.value(QStringLiteral("by")).toArray() == (QJsonArray{0, 0, 0}));
  edit.move = {1, 2, 3};
  const QJsonObject both = editCommand(QStringLiteral("F1"), edit, top, false);
  CHECK(!both.contains(QStringLiteral("preview")));
  CHECK(both.value(QStringLiteral("by")).toArray() == (QJsonArray{1, 2, 3}));
  edit.turn = {0, 0, 0};
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).value(QStringLiteral("by")).toArray() ==
        (QJsonArray{1, 2, 3}));
  // A value that is no number yet (a minus sign typed alone): nothing.
  edit.turn = {std::nan(""), 0, 0};
  CHECK(editCommand(QStringLiteral("F1"), edit, top, false).isEmpty());
  edit.turn = {0, 0, 0};
  // Edges and vertices as Move takes them; nothing picked: refused.
  Picked edge;
  edge.edges = {{5, 6}};
  edge.vertices = {7};
  const QJsonObject edges = editCommand(QStringLiteral("F1"), edit, edge, false);
  CHECK(edges.value(QStringLiteral("edges")).toArray().size() == 1);
  CHECK(edges.value(QStringLiteral("vertices")).toArray() == QJsonArray{7});
  CHECK(editCommand(QStringLiteral("F1"), edit, Picked(), false).isEmpty());
  CHECK(!editRefusal(edit, Picked()).isEmpty());
  CHECK(editRefusal(edit, top).isEmpty());
  // The scales (mitcad#8224), before the turn and the move; all 1 with every
  // other value 0 is nothing; one of 0 or less is refused in words.
  Edit wider;
  wider.action = Action::Transform;
  wider.scale = {2, 1, 1};
  const QJsonObject scaled = editCommand(QStringLiteral("F1"), wider, top, false);
  CHECK(scaled.value(QStringLiteral("cmd")).toString() == QStringLiteral("form.transform"));
  CHECK(scaled.value(QStringLiteral("factors")).toArray() == (QJsonArray{2, 1, 1}));
  CHECK(editRefusal(wider, top).isEmpty());
  wider.scale = {1, 1, 1};
  CHECK(editCommand(QStringLiteral("F1"), wider, top, false).isEmpty());
  wider.scale = {1, 0, 1};
  wider.move = {1, 0, 0};
  CHECK(editCommand(QStringLiteral("F1"), wider, top, false).isEmpty());
  CHECK(!editRefusal(wider, top).isEmpty());
  // The choice and its undo step; every kind of pick.
  CHECK(actionOf(QStringLiteral("transform")) == Action::Transform);
  CHECK(actionKey(Action::Transform) == QStringLiteral("transform"));
  CHECK(stepName(Action::Transform) == QStringLiteral("Transform"));
  CHECK(!onlyKind(Action::Transform));
  CHECK(takesKind(Action::Transform, Kind::Faces));
  CHECK(takesKind(Action::Transform, Kind::Edges));
  CHECK(takesKind(Action::Transform, Kind::Vertices));
}

} // namespace

int formCageTests() {
  readTests();
  pickTests();
  loopTests();
  boxTests();
  slideTests();
  geometryTests();
  commandTests();
  lineTests();
  followUpTests();
  openingTests();
  transformTests();
  return failures;
}
MITCAD_UNIT_TEST(formCageTests);
