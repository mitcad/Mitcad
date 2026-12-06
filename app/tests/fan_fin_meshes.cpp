// SPDX-License-Identifier: MIT
// The view's meshes at a compressor fan's fin roots (mitcad#3522, the
// follow-up of mitcad#3490, MitCad Cloud report #1190): the reporter saw
// gaps where the fins meet the base, a render and the exported mesh solid.
// mitcad#3490 traced them to faces kept with a triangulation whose polygon
// along an edge was not the edge's points as a later meshing cut them
// (io::torn_edges). This checks the whole display path on the reported
// case: every shown body's faces meet along every edge, as torn_edges
// counts it, in every state the window shows it.
//
// The case is rebuilt with the model's commands from the report's command
// log, as the window runs them: a base revolved from a sketch of lines and
// a concave arc (a hub of 5 to 30 mm radius, 20 mm high, its outside a
// concave round of 20 mm), a fin revolved from a rectangle by 4 degrees
// about the same axis and joined to it (8 to 45 mm out, 2 to 18 mm up: its
// root lies on the round), and a Circular Pattern of the fin, 12 over a
// full turn, joined as the fin is. Each command is run as the command job
// runs it (the shown bodies before it give the faces it leaves as they
// were, DocumentSession::command), the Circular Pattern previewed first
// (the interactive tier, then refined in the final tier as after a drag).
// The design is saved (fan-fins-rebuilt.mitcad in the given folder) and
// then opened as the window opens a file (the recompute with the meshing
// beside it and the result store, meshOpenedForDisplay):
//
//   1. after each command and the preview (stand-ins and refined bodies);
//   2. after a fresh open (nothing in the result store);
//   3. after Recompute All;
//   4. after commits of an edited Circular Pattern (two more, and back);
//   5. after reopening with the display cache (every face from the result
//      store, none meshed), then Recompute All and a commit of the pattern
//      again.
//
//   test_app_view fan_fin_meshes [folder] [--design file]
//
// `--design` opens that design instead of the rebuilt one (the reporter's
// file, once it is among the test files) and starts at step 2; its first
// Circular Pattern is the one committed again.
#include <cmath>
#include <cstdio>
#include <cstring>
#include <exception>
#include <memory>
#include <string>
#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QTemporaryDir>

#include <NCollection_IndexedMap.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS_Shape.hxx>

#include "framework/DisplayMeshes.hpp"
#include "framework/Json.hpp"
#include "framework/ModelWorker.hpp"
#include "mitcad/io/mesh.hpp"
#include "bundled_test.hpp"

namespace {

int failures = 0;

void expect(bool condition, const QString& state, const char* what) {
  if (!condition) {
    std::fprintf(stderr, "fan_fin_meshes: %s: check failed: %s\n", state.toUtf8().constData(), what);
    ++failures;
  }
}

using mitcad::Document;
using mitcad::DisplayShapes;
using mitcad::compactJson;
using mitcad::parseObject;
using mitcad::rustStr;
using ShapePtr = std::shared_ptr<mitcad::geometry::Shape>;

constexpr double kPi = 3.14159265358979323846;
const QByteArray kBuildId = QByteArrayLiteral("fan fin meshes test");
const QByteArray kLabel = QByteArrayLiteral("fan-fins-rebuilt.mitcad");

QJsonObject run(Document& document, const QJsonObject& command) {
  return parseObject(document.command(rustStr(compactJson(command))));
}

QJsonObject query(const Document& document, const QJsonObject& request) {
  return parseObject(document.query(rustStr(compactJson(request))));
}

int countOf(const TopoDS_Shape& shape, TopAbs_ShapeEnum type) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> distinct;
  TopExp::MapShapes(shape, type, distinct);
  return distinct.Extent();
}

// The shapes' faces meet along every edge (io::torn_edges), each shape
// with a triangulation on every face; prints the counts.
void expectMeeting(const DisplayShapes& shapes, const QString& state, bool final) {
  std::size_t torn = 0;
  std::size_t triangles = 0;
  std::size_t faces = 0;
  bool whole = !shapes.empty();
  for (const ShapePtr& shape : shapes) {
    if (!shape) {
      whole = false;
      continue;
    }
    torn += mitcad::io::torn_edges(shape->occt());
    triangles += mitcad::io::mesh_stats(shape->occt()).triangles;
    faces += static_cast<std::size_t>(countOf(shape->occt(), TopAbs_FACE));
    whole = whole && mitcad::io::has_triangulation(shape->occt()) && (!final || shape->display_meshed());
  }
  std::printf("%s: %zu shapes, %zu faces, %zu triangles, %zu torn edges\n", state.toUtf8().constData(), shapes.size(),
              faces, triangles, torn);
  expect(whole, state, "every face of every shape meshed");
  expect(torn == 0, state, "no torn edges");
}

// The shown bodies: one body, a single solid, its faces meeting.
void expectShownMeeting(const Document& document, const QString& state) {
  const DisplayShapes shown = mitcad::shownBodyShapes(document);
  expect(shown.size() == 1, state, "one body shown");
  for (const ShapePtr& body : shown) {
    expect(body && countOf(body->occt(), TopAbs_SOLID) == 1, state, "the body is one solid");
  }
  expectMeeting(shown, state, true);
}

// A model command as the command job runs it (DocumentSession::command):
// the shown bodies before it give the faces it leaves as they were.
QJsonObject command(Document& document, const QJsonObject& request, const QString& state) {
  mitcad::ModelJob job;
  const DisplayShapes before = mitcad::shownBodyShapes(document);
  QJsonObject answer;
  {
    const mitcad::AttachedJob attached(document, job);
    answer = run(document, request);
  }
  const mitcad::DisplayMeshing meshing =
      mitcad::meshForDisplay(mitcad::shownBodyShapes(document), job, mitcad::DisplayTier::Final, before);
  mitcad::logDisplayMeshing(meshing, state);
  return answer;
}

// A preview as the preview job makes it (DocumentSession::preview): the
// interactive tier in stand-ins, the changed bodies as shown for donors;
// then refined in the final tier, as once a drag ends (refineDisplay).
void preview(Document& document, const QJsonObject& request, const QString& state) {
  mitcad::ModelJob job;
  QJsonObject report;
  {
    const mitcad::AttachedJob attached(document, job);
    report = parseObject(document.preview(rustStr(compactJson(request))));
  }
  expect(report.value(QStringLiteral("status")).toString() == QStringLiteral("ok"), state, "the preview is ok");
  const DisplayShapes shapes = mitcad::previewShapes(document, report);
  const mitcad::DisplayMeshing meshing = mitcad::meshForDisplay(shapes, job, mitcad::DisplayTier::Interactive,
                                                                mitcad::previewDonors(document, report));
  mitcad::logDisplayMeshing(meshing, state);
  DisplayShapes drawn;
  for (const ShapePtr& shape : shapes) {
    drawn.push_back(mitcad::displayShape(shape));
  }
  expectMeeting(drawn, state + QStringLiteral(" (interactive)"), false);
  const DisplayShapes refinable = mitcad::refinableShapes(drawn);
  if (refinable.empty()) {
    // Bodies shown already (a preview of what is there): nothing to refine.
    std::printf("%s: no stand-ins to refine\n", state.toUtf8().constData());
    return;
  }
  mitcad::ModelJob refine;
  const mitcad::DisplayMeshing refined = mitcad::meshForDisplay(refinable, refine, mitcad::DisplayTier::Final);
  mitcad::logDisplayMeshing(refined, state + QStringLiteral(" refined"));
  expectMeeting(refinable, state + QStringLiteral(" (refined)"), true);
}

// The only region key of a sketch.
QString onlyRegion(const Document& document, const QString& sketch) {
  const QJsonArray regions =
      query(document, QJsonObject{{"query", "sketch"}, {"uid", sketch}}).value(QStringLiteral("regions")).toArray();
  expect(regions.size() == 1, QStringLiteral("base sketch"), "one region");
  return regions.isEmpty() ? QString() : regions.first().toObject().value(QStringLiteral("key")).toString();
}

QString addPoint(Document& document, const QString& sketch, double x, double y) {
  const QJsonObject made = command(document,
                                   QJsonObject{{"cmd", "sketch.add_point"},
                                               {"sketch", sketch},
                                               {"at", QJsonArray{x, y}},
                                               {"fixed", true}},
                                   QStringLiteral("sketch.add_point"));
  return made.value(QStringLiteral("entities")).toArray().first().toString();
}

QJsonObject circularPattern(const QString& fin, int quantity) {
  return QJsonObject{{"type", "circular_pattern"},
                     {"objects", QJsonObject{{"type", "features"}, {"features", QJsonArray{fin}}}},
                     {"axis", QJsonObject{{"type", "origin"}, {"axis", "y"}}},
                     {"quantity", quantity},
                     {"angle", 2.0 * kPi}};
}

// The rebuilt case, each command as the window runs it; the shown body's
// faces meet after each feature and the pattern's preview.
void buildFan(Document& document) {
  // The base: lines and a concave arc (the round about (30, 20), 20 mm),
  // revolved a full turn about the Y axis.
  const QString base =
      command(document, QJsonObject{{"cmd", "sketch.create"}}, QStringLiteral("sketch.create")).value("uid").toString();
  const QString p1 = addPoint(document, base, 5, 0);
  const QString p2 = addPoint(document, base, 30, 0);
  const QString p3 = addPoint(document, base, 10, 20);
  const QString p4 = addPoint(document, base, 5, 20);
  const auto line = [&document, &base](const QString& from, const QString& to) {
    command(document, QJsonObject{{"cmd", "sketch.add_line"}, {"sketch", base}, {"start", from}, {"end", to}},
            QStringLiteral("sketch.add_line"));
  };
  line(p1, p2);
  const double through = 20.0 - 20.0 / std::sqrt(2.0); // the arc's middle, 225 degrees about (30, 20)
  command(document,
          QJsonObject{{"cmd", "sketch.arc"},
                      {"sketch", base},
                      {"mode", "three_point"},
                      {"start", p2},
                      {"through", QJsonArray{10.0 + through, through}},
                      {"end", p3}},
          QStringLiteral("sketch.arc"));
  line(p3, p4);
  line(p4, p1);
  const QString baseRegion = onlyRegion(document, base);
  command(document,
          QJsonObject{{"cmd", "add_feature"},
                      {"def", QJsonObject{{"type", "revolve"},
                                          {"profiles", QJsonArray{QJsonObject{{"sketch", base}, {"region", baseRegion}}}},
                                          {"axis", "y"},
                                          {"extent", QJsonObject{{"type", "full"}}},
                                          {"operation", "new_body"}}}},
          QStringLiteral("base revolve"));
  expectShownMeeting(document, QStringLiteral("after the base's Revolve"));

  // The fin: a rectangle revolved by 4 degrees, joined.
  const QString finSketch =
      command(document, QJsonObject{{"cmd", "sketch.create"}}, QStringLiteral("sketch.create")).value("uid").toString();
  const QJsonObject rectangle = command(document,
                                        QJsonObject{{"cmd", "sketch.add_rectangle"},
                                                    {"sketch", finSketch},
                                                    {"corner", QJsonArray{8, 2}},
                                                    {"width", 37},
                                                    {"height", 16}},
                                        QStringLiteral("sketch.add_rectangle"));
  const QJsonObject finDef{
      {"type", "revolve"},
      {"profiles",
       QJsonArray{QJsonObject{{"sketch", finSketch}, {"region", rectangle.value(QStringLiteral("region")).toString()}}}},
      {"axis", "y"},
      {"extent", QJsonObject{{"type", "angle"}, {"angle", 4.0 * kPi / 180.0}}},
      {"operation", "join"}};
  const QString fin = command(document, QJsonObject{{"cmd", "add_feature"}, {"def", finDef}},
                              QStringLiteral("fin revolve"))
                          .value("uid")
                          .toString();
  expectShownMeeting(document, QStringLiteral("after the fin's Revolve"));

  // The Circular Pattern of the fin: previewed, then committed.
  const QJsonObject pattern{{"cmd", "add_feature"}, {"def", circularPattern(fin, 12)}};
  preview(document, pattern, QStringLiteral("Circular Pattern preview"));
  const QString patternUid = command(document, pattern, QStringLiteral("Circular Pattern")).value("uid").toString();
  const QJsonObject feature = query(document, QJsonObject{{"query", "feature"}, {"uid", patternUid}});
  expect(feature.value(QStringLiteral("status")).toString() == QStringLiteral("ok"),
         QStringLiteral("Circular Pattern"), "the pattern is ok");
  expectShownMeeting(document, QStringLiteral("after the Circular Pattern"));
}

struct Opened {
  rust::Box<Document> document;
  mitcad::DisplayMeshing meshing;
};

// The design file opened as the window opens it (MainWindow's open): the
// result store set, the recompute with the meshing beside it, its results
// stored, the shown bodies meshed with the store.
Opened openDesign(const QString& path, const QString& store, const QString& state) {
  rust::Box<Document> document = mitcad::load_design(rustStr(path.toUtf8()));
  document->set_result_store(rustStr(store.toUtf8()), rustStr(kBuildId), rustStr(kLabel));
  mitcad::ModelJob job;
  const std::unique_ptr<mitcad::RecomputeMeshing> during = mitcad::RecomputeMeshing::start(*document, job);
  {
    const mitcad::AttachedJob attached(*document, job);
    run(*document, QJsonObject{{"cmd", "recompute"}});
  }
  document->persist_results(0.0);
  const mitcad::DisplayMeshing meshing =
      mitcad::meshOpenedForDisplay(*document, job, true, nullptr, state, during.get());
  mitcad::logDisplayMeshing(meshing, state);
  std::printf("%s: %zu bodies from the result store (%zu faces), %zu meshed, %zu meshed during the recompute\n",
              state.toUtf8().constData(), meshing.restored, meshing.restoredFaces, meshing.bodies, meshing.during);
  return Opened{std::move(document), meshing};
}

// The design's first Circular Pattern: its uid and definition (empty
// when it has none).
QJsonObject firstCircularPattern(const Document& document) {
  const QJsonArray features =
      query(document, QJsonObject{{"query", "timeline"}}).value(QStringLiteral("features")).toArray();
  for (const QJsonValue& value : features) {
    const QJsonObject item = value.toObject();
    if (item.value(QStringLiteral("type")).toString() == QStringLiteral("circular_pattern")) {
      return query(document, QJsonObject{{"query", "feature"}, {"uid", item.value(QStringLiteral("uid"))}});
    }
  }
  return QJsonObject();
}

// A definition's value as a number: a number, or the value of the
// parameter it names (the `feature` query gives a value kept as a
// parameter by its name, `d4`). 0 when it is neither.
int valueOf(const Document& document, const QJsonValue& value) {
  if (value.isDouble()) {
    return value.toInt();
  }
  const QString name = value.toString();
  const QJsonArray parameters =
      mitcad::parseJson(document.query(rustStr(compactJson(QJsonObject{{"query", "parameters"}})))).array();
  for (const QJsonValue& parameter : parameters) {
    const QJsonObject item = parameter.toObject();
    if (!name.isEmpty() && item.value(QStringLiteral("name")).toString() == name) {
      return static_cast<int>(std::lround(item.value(QStringLiteral("value")).toDouble()));
    }
  }
  return 0;
}

// The Circular Pattern committed again, two copies more and then back to
// its quantity, each previewed first. The shown body meets after each.
void commitPattern(Document& document, const QString& state) {
  const QJsonObject feature = firstCircularPattern(document);
  expect(!feature.isEmpty(), state, "a Circular Pattern");
  if (feature.isEmpty()) {
    return;
  }
  QJsonObject def = feature.value(QStringLiteral("def")).toObject();
  if (!def.contains(QStringLiteral("type"))) {
    def.insert(QStringLiteral("type"), feature.value(QStringLiteral("type")));
  }
  const int quantity = valueOf(document, def.value(QStringLiteral("quantity")));
  expect(quantity >= 2, state, "the pattern's quantity read");
  if (quantity < 2) {
    return;
  }
  for (const int copies : {quantity + 2, quantity}) {
    QJsonObject next = def;
    next.insert(QStringLiteral("quantity"), copies);
    const QJsonObject edit{{"cmd", "edit_feature"}, {"uid", feature.value(QStringLiteral("uid"))}, {"def", next}};
    const QString label = state + QStringLiteral(", %1 copies").arg(copies);
    preview(document, edit, label + QStringLiteral(" preview"));
    command(document, edit, label);
    expectShownMeeting(document, label);
  }
}

int runChecks(const QString& folder, const QString& design) {
  QString path = design;
  if (path.isEmpty()) {
    rust::Box<Document> built = mitcad::new_document();
    buildFan(*built);
    path = QDir(folder).filePath(QString::fromLatin1(kLabel));
    built->save_design(rustStr(path.toUtf8()), "auto");
    std::printf("Rebuilt case saved as %s\n", QDir::toNativeSeparators(path).toUtf8().constData());
  }
  // A store of this run's own: the first open finds nothing in it.
  QTemporaryDir store(QDir(folder).filePath(QStringLiteral("store-XXXXXX")));
  expect(store.isValid(), QStringLiteral("result store"), "a folder for it");
  {
    Opened fresh = openDesign(path, store.path(), QStringLiteral("fresh open"));
    expect(fresh.meshing.restored == 0, QStringLiteral("fresh open"), "nothing from the result store");
    expect(fresh.meshing.stored == 1, QStringLiteral("fresh open"), "the body's meshes stored");
    expectShownMeeting(*fresh.document, QStringLiteral("fresh open"));
    command(*fresh.document, QJsonObject{{"cmd", "recompute"}}, QStringLiteral("Recompute All"));
    expectShownMeeting(*fresh.document, QStringLiteral("Recompute All"));
    commitPattern(*fresh.document, QStringLiteral("Circular Pattern committed"));
  }
  {
    Opened cached = openDesign(path, store.path(), QStringLiteral("cached reopen"));
    expect(cached.meshing.restored == 1 && cached.meshing.report.meshed == 0, QStringLiteral("cached reopen"),
           "every face from the result store, none meshed");
    expectShownMeeting(*cached.document, QStringLiteral("cached reopen"));
    command(*cached.document, QJsonObject{{"cmd", "recompute"}}, QStringLiteral("Recompute All after the reopen"));
    expectShownMeeting(*cached.document, QStringLiteral("Recompute All after the reopen"));
    commitPattern(*cached.document, QStringLiteral("Circular Pattern committed after the reopen"));
  }
  return failures;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(fan_fin_meshes) {
  QCoreApplication app(argc, argv);
  QString folder;
  QString design;
  for (int i = 1; i < argc; ++i) {
    if (std::strcmp(argv[i], "--design") == 0 && i + 1 < argc) {
      design = QString::fromLocal8Bit(argv[++i]);
    } else {
      folder = QString::fromLocal8Bit(argv[i]);
    }
  }
  QTemporaryDir temporary;
  if (folder.isEmpty()) {
    folder = temporary.path();
  }
  QDir().mkpath(folder);
  try {
    runChecks(folder, design);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "fan_fin_meshes: refused: %s\n", e.what());
    ++failures;
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("fan fin meshes: all checks passed\n");
  return 0;
}
