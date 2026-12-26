// SPDX-License-Identifier: MIT
// Live previews of the 2D drafting commands (mitcad#5542): how the view
// reads the model's drafting_preview answer (what is added, changed and
// removed, the groups drawn and hidden, a refusal), the log line the UI
// tests read, and how DraftPreviewer asks: the rubber band from the step's
// base point at once, the model asked once per frame however many moves
// came, a new step dropping what was previewed, nothing asked while no
// command runs. The model's side is a stand-in (the query is tested in
// core: core/drafting/src/command/preview_tests.rs).
#include "UnitTests.hpp"
#include "drawings/DraftPreview.hpp"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEventLoop>
#include <QImage>
#include <QJsonArray>
#include <QList>
#include <QPainter>

#include <cstdio>
#include <optional>

namespace {

QJsonArray xy(double x, double y) { return QJsonArray{x, y}; }

// A pen group of one polyline from a to b (appended: a braced array of one
// array would copy it, not hold it).
QJsonObject oneLine(double ax, double ay, double bx, double by) {
  QJsonArray lines;
  lines.append(QJsonArray{ax, ay, bx, by});
  return QJsonObject{{QStringLiteral("lines"), lines}};
}

// A Line step from 0,0 previewed with the pointer at 50,20: one line added.
QJsonObject lineAnswer() {
  return QJsonObject{
      {QStringLiteral("drawing"), QStringLiteral("D1")},
      {QStringLiteral("command"), QStringLiteral("line")},
      {QStringLiteral("ask"), QStringLiteral("point")},
      {QStringLiteral("base"), xy(0.0, 0.0)},
      {QStringLiteral("previewed"), true},
      {QStringLiteral("added"), QJsonArray{QStringLiteral("+1")}},
      {QStringLiteral("changed"), QJsonArray{}},
      {QStringLiteral("removed"), QJsonArray{}},
      {QStringLiteral("draw"), oneLine(0.0, 0.0, 50.0, 20.0)},
      {QStringLiteral("hide"), QJsonObject{}},
      {QStringLiteral("drawn"), 1},
      {QStringLiteral("more"), false},
  };
}

// Move's second point: the line 10,10 20,10 moved by 30,0.
QJsonObject moveAnswer() {
  return QJsonObject{
      {QStringLiteral("command"), QStringLiteral("move")},
      {QStringLiteral("ask"), QStringLiteral("point")},
      {QStringLiteral("base"), xy(10.0, 10.0)},
      {QStringLiteral("previewed"), true},
      {QStringLiteral("added"), QJsonArray{}},
      {QStringLiteral("changed"), QJsonArray{QStringLiteral("2A")}},
      {QStringLiteral("removed"), QJsonArray{}},
      {QStringLiteral("draw"), oneLine(40.0, 10.0, 50.0, 10.0)},
      {QStringLiteral("hide"), oneLine(10.0, 10.0, 20.0, 10.0)},
      {QStringLiteral("drawn"), 2},
  };
}

QJsonObject response(const QString& command, std::optional<QPointF> base) {
  QJsonObject prompt{{QStringLiteral("ask"), QStringLiteral("point")},
                     {QStringLiteral("prompt"), QStringLiteral("Next point")}};
  if (base) {
    prompt.insert(QStringLiteral("base"), xy(base->x(), base->y()));
  }
  QJsonObject r{{QStringLiteral("prompt"), prompt}};
  if (!command.isEmpty()) {
    r.insert(QStringLiteral("command"), command);
  }
  return r;
}

// Runs the event loop until `done` or `limitMs` have gone.
template <typename Done> bool waitFor(Done done, qint64 limitMs = 1000) {
  QElapsedTimer clock;
  clock.start();
  while (!done() && clock.elapsed() < limitMs) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  return done();
}

// Whether a pixel within `r` of `at` on the image is not white.
bool paintedNear(const QImage& image, QPoint at, int r) {
  for (int y = at.y() - r; y <= at.y() + r; ++y) {
    for (int x = at.x() - r; x <= at.x() + r; ++x) {
      if (image.rect().contains(x, y) && image.pixel(x, y) != qRgb(255, 255, 255)) {
        return true;
      }
    }
  }
  return false;
}

} // namespace

int draftPreviewTests() {
  using namespace mitcad::drawings;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_preview: %s\n", message);
      ++failures;
    }
  };

  // The answer read.
  const DraftPreviewShapes line = DraftPreviewShapes::fromAnswer(lineAnswer());
  check(line.previewed && line.command == QStringLiteral("line"), "a previewed step read");
  check(line.added == 1 && line.changed == 0 && line.removed == 0, "the added, changed and removed counted");
  check(line.base && *line.base == QPointF(0.0, 0.0), "the base point read");
  check(line.draw.pens.size() == 1 && line.draw.pens.front().lineCount == 1, "the drawn group read as a pen");
  check(line.drawBox() && *line.drawBox() == QRectF(QPointF(0.0, 0.0), QPointF(50.0, 20.0)), "the drawn box");
  check(draftPreviewLog(QPointF(50.0, 20.0), QPointF(0.0, 0.0), line) ==
            QStringLiteral("line at 50,20 from 0,0: 1 added, 0 changed, 0 removed, draws 1 within 0,0 50,20"),
        "the log line of a line's step");
  check(draftPreviewLog(std::nullopt, std::nullopt, line) == QStringLiteral("none"), "no pointer: none");

  const DraftPreviewShapes moved = DraftPreviewShapes::fromAnswer(moveAnswer());
  check(moved.changed == 1 && moved.hide.pens.size() == 1, "a changed entity's present form read to hide");
  check(draftPreviewLog(QPointF(40.0, 10.0), QPointF(10.0, 10.0), moved) ==
            QStringLiteral("move at 40,10 from 10,10: 0 added, 1 changed, 0 removed, draws 2 within 40,10 50,10"),
        "the log line of a move");

  QJsonObject refused{{QStringLiteral("command"), QStringLiteral("trim")},
                      {QStringLiteral("previewed"), false},
                      {QStringLiteral("message"), QStringLiteral("The line does not cross a cutting edge.")}};
  const DraftPreviewShapes no = DraftPreviewShapes::fromAnswer(refused);
  check(!no.previewed && no.draw.pens.isEmpty(), "a refused step draws nothing");
  check(draftPreviewLog(QPointF(1.0, 2.0), std::nullopt, no) ==
            QStringLiteral("trim at 1,2: not previewed: The line does not cross a cutting edge."),
        "the log line of a refusal");

  // The object a click would pick (mitcad#5562): read, logged after the
  // counts, also where the step refuses.
  QJsonObject picking{{QStringLiteral("command"), QStringLiteral("dim_linear")},
                      {QStringLiteral("ask"), QStringLiteral("point")},
                      {QStringLiteral("previewed"), true},
                      {QStringLiteral("added"), QJsonArray{}},
                      {QStringLiteral("changed"), QJsonArray{}},
                      {QStringLiteral("removed"), QJsonArray{}},
                      {QStringLiteral("draw"), QJsonObject{}},
                      {QStringLiteral("hide"), QJsonObject{}},
                      {QStringLiteral("drawn"), 0},
                      {QStringLiteral("picked"), QStringLiteral("2A")},
                      {QStringLiteral("picked_draw"), oneLine(40.0, 0.0, 40.0, 20.0)}};
  const DraftPreviewShapes picked = DraftPreviewShapes::fromAnswer(picking);
  check(picked.picked == QStringLiteral("2A") && picked.pickedDraw.pens.size() == 1, "the picked object read");
  check(draftPreviewLog(QPointF(40.0, 7.0), std::nullopt, picked) ==
            QStringLiteral("dim_linear at 40,7: 0 added, 0 changed, 0 removed, picks 2A"),
        "the log line of an object picked");
  picking.insert(QStringLiteral("previewed"), false);
  picking.insert(QStringLiteral("message"), QStringLiteral("Pick a line, an arc or a polyline's segment."));
  check(draftPreviewLog(QPointF(40.0, 7.0), std::nullopt, DraftPreviewShapes::fromAnswer(picking)) ==
            QStringLiteral("dim_linear at 40,7: not previewed: Pick a line, an arc or a polyline's segment., picks 2A"),
        "the log line of an object refused");

  // The previewer against a stand-in of the query.
  QList<QPointF> asked;
  QJsonObject answer = lineAnswer();
  bool active = true;
  DraftPreviewer previewer;
  previewer.setActive([&] { return active; });
  previewer.setBackground([] { return QColor(Qt::white); });
  previewer.setQuery([&](const QPointF& at, double) {
    asked.append(at);
    return answer;
  });
  const auto toWidget = [](const QPointF& p) { return QPointF(p.x() * 2.0 + 10.0, 190.0 - p.y() * 2.0); };

  // No command running: nothing asked, nothing drawn.
  previewer.takeResponse(response(QString(), std::nullopt));
  previewer.pointAt(QPointF(50.0, 20.0), 0.5, true);
  QCoreApplication::processEvents();
  check(asked.isEmpty() && !previewer.pointer(), "no command: nothing asked");

  // A step with a base point: the band at once, the model asked once for
  // many moves within a frame, for the last of them.
  previewer.takeResponse(response(QStringLiteral("line"), QPointF(0.0, 0.0)));
  check(previewer.base() && *previewer.base() == QPointF(0.0, 0.0), "the prompt's base point taken");
  previewer.pointAt(QPointF(10.0, 5.0), 0.5, true);
  previewer.pointAt(QPointF(30.0, 10.0), 0.5, true);
  previewer.pointAt(QPointF(50.0, 20.0), 0.5, true);
  check(asked.isEmpty(), "never asked from the move itself");
  check(waitFor([&] { return !asked.isEmpty(); }), "asked after the moves");
  check(asked.size() == 1 && asked.front() == QPointF(50.0, 20.0), "once, for the last pointer");
  check(previewer.shapes().previewed && previewer.shapes().added == 1, "the answer kept for painting");

  QImage image(200, 200, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    previewer.paint(painter, toWidget);
  }
  // The added line's middle (25,10 → 60,170) painted.
  check(paintedNear(image, QPoint(60, 170), 2), "the added line painted");

  // The same pointer again: nothing asked, a few frames later either.
  previewer.pointAt(QPointF(50.0, 20.0), 0.5, true);
  check(!waitFor([&] { return asked.size() > 1; }, 4 * DraftPreviewer::kFrameMs),
        "the same pointer is not asked again");

  // A new step drops the preview until the pointer is given again.
  previewer.takeResponse(response(QStringLiteral("line"), QPointF(50.0, 20.0)));
  check(!previewer.shapes().previewed && !previewer.pointer(), "a new step drops the preview");
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    previewer.paint(painter, toWidget);
  }
  check(!paintedNear(image, QPoint(60, 170), 2), "nothing of the step before painted");

  // The band alone (the model refuses the query): dashed from the base.
  answer = QJsonObject{};
  previewer.pointAt(QPointF(90.0, 20.0), 0.5, true);
  check(waitFor([&] { return asked.size() == 2; }), "the new step asked");
  check(!previewer.shapes().previewed, "a refused query previews no entities");
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    previewer.paint(painter, toWidget);
  }
  // The band's middle (70,20 → 150,150) painted.
  check(paintedNear(image, QPoint(150, 150), 2), "the rubber band painted from the base point");

  // The area not shown: nothing painted.
  active = false;
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    previewer.paint(painter, toWidget);
  }
  check(!paintedNear(image, QPoint(150, 150), 2), "an area not shown paints no preview");
  active = true;

  // The object a click would pick painted in the pick color (mitcad#5562).
  previewer.setPickColor([] { return QColor(Qt::red); });
  previewer.takeResponse(response(QStringLiteral("dim_linear"), std::nullopt));
  picking.insert(QStringLiteral("previewed"), true);
  picking.remove(QStringLiteral("message"));
  answer = picking;
  previewer.pointAt(QPointF(40.0, 7.0), 0.5, true);
  check(waitFor([&] { return previewer.shapes().picked == QStringLiteral("2A"); }), "the picked object asked");
  image.fill(Qt::white);
  {
    QPainter painter(&image);
    previewer.paint(painter, toWidget);
  }
  // The side's middle (40,10 → 90,170) in the pick color.
  const QColor at = image.pixelColor(90, 170);
  check(at.red() > 200 && at.green() < 100 && at.blue() < 100, "the picked object painted in the pick color");

  // The pointer leaving clears it; the command ending too.
  previewer.pointAt(std::nullopt, 0.5, false);
  check(!previewer.pointer(), "the pointer leaving clears the preview");
  previewer.pointAt(QPointF(1.0, 1.0), 0.5, true);
  previewer.takeResponse(response(QString(), std::nullopt));
  check(!previewer.pointer() && !previewer.base(), "the command ending clears the preview");
  return failures;
}
MITCAD_UNIT_TEST(draftPreviewTests);
