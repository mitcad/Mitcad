// SPDX-License-Identifier: MIT
// 2D drafting snaps on a drawing's sheet (mitcad#4738): how the view reads
// the model's drafting_snap answer (the point, the snap or guide, its
// lines and the acquired points), the marker and the hint each snap
// shows, the drafting snaps' own markers, and how DraftSnapper asks while
// a command asks for a point: each move with the aperture in sheet mm and
// the clock, a left press giving the snapped point, nothing asked or
// taken while no point is asked. The model's side is a stand-in (the
// query is tested in core: core/drafting/src/snap/tests.rs and the model
// tests' drafting_snap_4738_tests.rs).
#include "UnitTests.hpp"
#include "drawings/DraftSnap.hpp"

#include <QImage>
#include <QJsonArray>
#include <QList>
#include <QPair>
#include <QPainter>
#include <QPainterPath>

#include <cmath>
#include <cstdio>
#include <cstring>
#include <optional>

namespace {

// The model's polar hint: its length, " < " and its angle in degrees.
QString polarHint() { return QStringLiteral("Polar: 150.0000 < 0") + QChar(0x00B0); }

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

QJsonObject polarAnswer() {
  return QJsonObject{
      {QStringLiteral("point"), xy(150.0, 200.0)},
      {QStringLiteral("guide"), QStringLiteral("polar")},
      {QStringLiteral("lines"),
       QJsonArray{QJsonObject{{QStringLiteral("from"), xy(0.0, 200.0)}, {QStringLiteral("to"), xy(150.0, 200.0)}}}},
      {QStringLiteral("distance"), 150.0},
      {QStringLiteral("angle"), 0.0},
      {QStringLiteral("hint"), polarHint()},
      {QStringLiteral("acquired"), QJsonArray{QJsonObject{{QStringLiteral("at"), xy(100.0, 300.0)}}}},
      {QStringLiteral("drawing"), QStringLiteral("D1")},
      {QStringLiteral("looked_at"), 2},
  };
}

} // namespace

int draftSnapTests() {
  using namespace mitcad::drawings;
  using mitcad::sketch::SnapMarker;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_snap: %s\n", message);
      ++failures;
    }
  };

  // The answer read.
  const DraftSnap polar = DraftSnap::fromAnswer(polarAnswer());
  check(polar.valid && polar.snapped(), "a polar answer is a snap");
  check(polar.point == QPointF(150.0, 200.0), "the point read");
  check(polar.snap.isEmpty() && polar.guide == QStringLiteral("polar"), "the guide read, no object snap");
  check(polar.lines.size() == 1 && polar.lines.front() == QLineF(0.0, 200.0, 150.0, 200.0), "the guide's line read");
  check(polar.acquired.size() == 1 && polar.acquired.front() == QPointF(100.0, 300.0), "the acquired point read");
  check(draftSnapMarker(polar) == SnapMarker::OnCurve, "one guide: the on-curve marker");
  check(draftSnapHint(polar) == polarHint(), "a guide's hint keeps its length and angle");
  check(draftSnapLog(polar) == QStringLiteral("polar at 150,200 (1 acquired)"), "the log line of a guide");

  // Two guides crossing: the intersection's marker.
  QJsonObject crossing = polarAnswer();
  crossing.insert(QStringLiteral("guide"), QStringLiteral("tracking"));
  crossing.insert(
      QStringLiteral("lines"),
      QJsonArray{QJsonObject{{QStringLiteral("from"), xy(0.0, 200.0)}, {QStringLiteral("to"), xy(100.0, 200.0)}},
                 QJsonObject{{QStringLiteral("from"), xy(100.0, 300.0)}, {QStringLiteral("to"), xy(100.0, 200.0)}}});
  crossing.insert(QStringLiteral("hint"), QStringLiteral("Tracking"));
  const DraftSnap tracking = DraftSnap::fromAnswer(crossing);
  check(draftSnapMarker(tracking) == SnapMarker::Intersection, "two guides crossing: the intersection marker");
  check(draftSnapHint(tracking) == QStringLiteral("Tracking"), "a tracking crossing's hint");

  // Object snaps: each kind's marker and name.
  struct Kind {
    const char* kind;
    SnapMarker marker;
    const char* hint;
  };
  const Kind kinds[] = {
      {"endpoint", SnapMarker::Point, "Endpoint"},
      {"midpoint", SnapMarker::Midpoint, "Midpoint"},
      {"center", SnapMarker::Center, "Center"},
      {"quadrant", SnapMarker::Quadrant, "Quadrant"},
      {"intersection", SnapMarker::Intersection, "Intersection"},
      {"apparent_intersection", SnapMarker::Intersection, "Apparent intersection"},
      {"extension", SnapMarker::OnCurve, "Extension"},
      {"tangent", SnapMarker::Tangent, "Tangent"},
      {"perpendicular", SnapMarker::Perpendicular, "Perpendicular"},
      {"node", SnapMarker::Node, "Node"},
      {"insertion", SnapMarker::Insertion, "Insertion"},
      {"nearest", SnapMarker::Nearest, "Nearest"},
      {"parallel", SnapMarker::Parallel, "Parallel"},
      {"origin", SnapMarker::Point, "Origin"},
  };
  for (const Kind& k : kinds) {
    const DraftSnap s = DraftSnap::fromAnswer(QJsonObject{{QStringLiteral("point"), xy(10.0, 0.0)},
                                                          {QStringLiteral("snap"), QString::fromLatin1(k.kind)},
                                                          {QStringLiteral("hint"), QString::fromLatin1(k.hint)}});
    if (draftSnapMarker(s) != k.marker) {
      std::fprintf(stderr, "draft_snap: %s's marker\n", k.kind);
      ++failures;
    }
    if (draftSnapHint(s) != QString::fromLatin1(k.hint)) {
      std::fprintf(stderr, "draft_snap: %s's hint\n", k.kind);
      ++failures;
    }
  }
  const DraftSnap end = DraftSnap::fromAnswer(
      QJsonObject{{QStringLiteral("point"), xy(10.0, 0.0)}, {QStringLiteral("snap"), QStringLiteral("endpoint")}});
  check(draftSnapLog(end) == QStringLiteral("endpoint at 10,0"), "the log line of an object snap");

  // The grid: no marker, its name as the hint. A free point: neither.
  const DraftSnap grid = DraftSnap::fromAnswer(
      QJsonObject{{QStringLiteral("point"), xy(10.0, 10.0)}, {QStringLiteral("guide"), QStringLiteral("grid")}});
  check(draftSnapMarker(grid) == SnapMarker::None, "the grid: no marker");
  check(draftSnapHint(grid) == QStringLiteral("Grid"), "the grid: its name as the hint");
  const DraftSnap loose = DraftSnap::fromAnswer(QJsonObject{{QStringLiteral("point"), xy(12.5, 3.0)}});
  check(loose.valid && !loose.snapped() && draftSnapMarker(loose) == SnapMarker::None, "a free point: no snap");
  check(draftSnapHint(loose).isEmpty() && draftSnapLog(loose) == QStringLiteral("none"), "a free point: no hint");
  check(!DraftSnap::fromAnswer(QJsonObject{}).valid, "a refused query: no answer");

  // The drafting snaps' own markers: a name each and a shape within the
  // marker's square.
  for (const SnapMarker marker : {SnapMarker::Tangent, SnapMarker::Perpendicular, SnapMarker::Node,
                                  SnapMarker::Insertion, SnapMarker::Nearest, SnapMarker::Parallel}) {
    const char* name = mitcad::sketch::snapMarkerName(marker);
    if (std::strcmp(name, "none") == 0) {
      std::fprintf(stderr, "draft_snap: a drafting marker without its name\n");
      ++failures;
    }
    const QPainterPath path = mitcad::sketch::snapMarkerPath(marker, QPointF(50.0, 50.0));
    const QRectF box = path.boundingRect();
    if (path.isEmpty() || box.width() > 20.0 || box.height() > 20.0 ||
        !box.contains(mitcad::sketch::snapMarkerCentre(QPointF(50.0, 50.0)))) {
      std::fprintf(stderr, "draft_snap: %s's marker is not a small shape at the point\n", name);
      ++failures;
    }
  }

  // DraftSnapper: asks while a point is asked, with the aperture in sheet
  // mm (10 px at 2 px per mm: 5 mm) and the clock.
  bool asking = false;
  QList<QPointF> asked;
  QList<double> apertures;
  QList<std::optional<double>> times;
  QList<QPointF> given;
  std::optional<QPointF> pointer;
  QJsonObject answer = polarAnswer();
  DraftSnapper snapper;
  snapper.setActive([&] { return asking; });
  snapper.setQuery([&](const QPointF& at, double aperture, std::optional<double> time) {
    asked.append(at);
    apertures.append(aperture);
    times.append(time);
    return answer;
  });
  snapper.setGive([&](const QPointF& at) { given.append(at); });
  snapper.setPointer([&](std::optional<QPointF> at) { pointer = at; });

  check(!snapper.move(QPointF(150.0, 201.0), 0.5), "no point asked: the move is the sheet's");
  check(!snapper.press(QPointF(150.0, 201.0), 0.5), "no point asked: the press is the sheet's");
  check(asked.isEmpty() && given.isEmpty(), "no point asked: nothing asked of the model");

  asking = true;
  check(snapper.move(QPointF(150.0, 201.0), 0.5), "a point asked: the move is the snap's");
  check(asked.size() == 1 && asked.front() == QPointF(150.0, 201.0), "the pointer asked");
  check(apertures.size() == 1 && std::abs(apertures.front() - 5.0) < 1e-9, "the aperture in sheet mm");
  check(times.size() == 1 && times.front().has_value(), "a move sends the clock");
  check(pointer && *pointer == QPointF(150.0, 201.0), "the pointer given to the command line");
  check(snapper.current().guide == QStringLiteral("polar"), "the answer kept for painting");

  // Painting draws over the sheet without a failure.
  QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    snapper.paint(painter, [](const QPointF& p) { return QPointF(p.x() * 0.5, 200.0 - p.y() * 0.5); });
  }
  // The marker at the point (75,100 on the image): some pixel near it is
  // no longer white.
  bool marked = false;
  for (int y = 88; y <= 112 && !marked; ++y) {
    for (int x = 63; x <= 87 && !marked; ++x) {
      marked = image.pixel(x, y) != qRgb(255, 255, 255);
    }
  }
  check(marked, "the marker painted at the point");

  // A press gives the snapped point, asked again where the press is.
  answer = QJsonObject{{QStringLiteral("point"), xy(100.0, 200.0)}, {QStringLiteral("snap"), QStringLiteral("endpoint")}};
  check(snapper.press(QPointF(100.4, 199.8), 0.5), "a point asked: the press is the snap's");
  check(asked.size() == 2 && asked.back() == QPointF(100.4, 199.8), "the press asked again");
  check(given.size() == 1 && given.front() == QPointF(100.0, 200.0), "the snapped point given");

  // A refused query: the press gives the pointer as it is.
  answer = QJsonObject{};
  check(snapper.press(QPointF(7.0, 8.0), 0.5), "a refused query: the press is still the command's");
  check(given.size() == 2 && given.back() == QPointF(7.0, 8.0), "a refused query: the point as pressed");

  // An object a click takes at a point step that takes one too
  // (mitcad#5562): read, logged, given as a pick where the press is;
  // Shift held gives the point and names no object.
  QList<QPair<QString, QPointF>> picks;
  bool shift = false;
  snapper.setGivePick([&](const QString& handle, const QPointF& at) { picks.append(qMakePair(handle, at)); });
  snapper.setPlainPoint([&] { return shift; });
  answer = QJsonObject{{QStringLiteral("point"), xy(40.0, 7.0)}, {QStringLiteral("object"), QStringLiteral("2A")}};
  const DraftSnap object = DraftSnap::fromAnswer(answer);
  check(object.object == QStringLiteral("2A") && !object.snapped(), "the object read, no snap");
  check(draftSnapLog(object) == QStringLiteral("object 2A at 40,7"), "the log line of an object");
  check(draftSnapMarker(object) == SnapMarker::None && draftSnapHint(object).isEmpty(), "an object: no marker");
  snapper.move(QPointF(40.0, 7.0), 0.5);
  check(snapper.object() == QStringLiteral("2A"), "the object a click would take");
  check(snapper.press(QPointF(40.1, 7.0), 0.5), "an object: the press is the command's");
  check(picks.size() == 1 && picks.front().first == QStringLiteral("2A") &&
            picks.front().second == QPointF(40.1, 7.0),
        "the object picked where the press is");
  check(given.size() == 2, "no point given for an object");
  shift = true;
  check(snapper.object().isEmpty(), "Shift held: no object");
  check(snapper.press(QPointF(40.1, 7.0), 0.5), "Shift held: the press is still the command's");
  check(picks.size() == 1 && given.size() == 3 && given.back() == QPointF(40.0, 7.0), "Shift held: the point given");
  shift = false;

  // Leaving clears the snap and the command line's pointer.
  answer = polarAnswer();
  snapper.move(QPointF(150.0, 201.0), 0.5);
  snapper.leave();
  check(!snapper.current().valid && !pointer, "leaving clears the snap and the pointer");

  // The command ending: refresh clears the snap.
  snapper.move(QPointF(150.0, 201.0), 0.5);
  asking = false;
  snapper.refresh();
  check(!snapper.current().valid, "no point asked any more: the snap cleared");
  return failures;
}
MITCAD_UNIT_TEST(draftSnapTests);
