// SPDX-License-Identifier: MIT
// The cutters a milling operation's panel offers and starts with
// (mitcad#2590, GitHub mitcad/Mitcad#748; cam/CamToolFit.hpp): a ball end
// mill before a flat one leaves Pocket, Contour and Facing on the flat
// one, Adaptive Clearing, Rest Machining and 3D Roughing offer only flat
// and bull nose end mills, the finishing starts with a ball and offers the
// end mills too, Contour on the line takes engraving cutters and chamfer
// mills, a tapered mill is offered with a ball tip only and only by the
// finishing and 3D Roughing, a saved choice that does not fit stays offered, a machine without
// a fitting cutter gives no default, and Drill keeps every tool. Rest
// Machining's Bigger Tool (mitcad#2822) offers only tools larger than the
// cutter, as the rest engine needs.
#include "UnitTests.hpp"
#include "cam/CamToolFit.hpp"

#include <cstdio>
#include <initializer_list>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_tool_fit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject tool(int number, const char* kind) {
  return {{QStringLiteral("number"), number},
          {QStringLiteral("name"), QString::fromLatin1(kind)},
          {QStringLiteral("shape"), QJsonObject{{QStringLiteral("kind"), QString::fromLatin1(kind)}}}};
}

// A tool with its cutting diameter in millimetres.
QJsonObject sized(int number, const char* kind, double diameter) {
  QJsonObject out = tool(number, kind);
  out.insert(QStringLiteral("diameter"), diameter);
  return out;
}

// The numbers of the tools offered, as text.
QStringList numbers(const QJsonArray& tools) {
  QStringList out;
  for (const QJsonValue& value : tools) {
    out << QString::number(value.toObject().value(QStringLiteral("number")).toInt());
  }
  return out;
}

QStringList texts(std::initializer_list<const char*> items) {
  QStringList out;
  for (const char* item : items) {
    out << QString::fromLatin1(item);
  }
  return out;
}

} // namespace

int camToolFitTests() {
  failures = 0;
  using mitcad::cam::Cutters;
  using mitcad::cam::cuttersOf;
  using mitcad::cam::defaultTool;
  using mitcad::cam::offeredTools;
  using mitcad::cam::toolFits;
  const QString outside = QStringLiteral("outside");
  const QString on = QStringLiteral("on");

  // The reproduction: a ball end mill as tool 1, a flat end mill as tool 2.
  const QJsonArray ballFirst{tool(1, "ball"), tool(2, "flat")};
  for (const char* type : {"pocket", "contour", "facing", "adaptive", "rest", "roughing_3d", "horizontal_finish",
                           "helical_bore"}) {
    CHECK(defaultTool(ballFirst, QString::fromLatin1(type), outside) == QStringLiteral("2"));
    CHECK(numbers(offeredTools(ballFirst, cuttersOf(QString::fromLatin1(type), outside), -1)) == texts({"2"}));
  }

  // A machine with every kind of tool.
  const QJsonArray every{tool(1, "ball"), tool(2, "drill"), tool(3, "chamfer"), tool(4, "engraver"),
                         tool(5, "bull"),  tool(6, "flat"),  tool(7, "turning")};
  // The roughing operations and Horizontal Finishing: flat and bull nose
  // end mills only.
  for (const char* type : {"pocket", "adaptive", "rest", "horizontal_finish", "helical_bore"}) {
    CHECK(cuttersOf(QString::fromLatin1(type), on) == Cutters::EndMill);
    CHECK(numbers(offeredTools(every, Cutters::EndMill, -1)) == texts({"5", "6"}));
    CHECK(defaultTool(every, QString::fromLatin1(type), outside) == QStringLiteral("5"));
  }
  // Contour beside the outlines likewise; on the line also the V-bits.
  CHECK(cuttersOf(QStringLiteral("contour"), outside) == Cutters::EndMill);
  CHECK(cuttersOf(QStringLiteral("contour"), QStringLiteral("inside")) == Cutters::EndMill);
  CHECK(cuttersOf(QStringLiteral("contour"), on) == Cutters::EndMillOrVBit);
  CHECK(numbers(offeredTools(every, Cutters::EndMillOrVBit, -1)) == texts({"3", "4", "5", "6"}));
  // The finishing: a ball first, the end mills offered too.
  for (const char* type : {"raster_finish", "waterline_finish", "round_finish", "slope_finish"}) {
    CHECK(numbers(offeredTools(every, cuttersOf(QString::fromLatin1(type), outside), -1)) == texts({"1", "5", "6"}));
    CHECK(defaultTool(every, QString::fromLatin1(type), outside) == QStringLiteral("1"));
  }
  CHECK(numbers(offeredTools(every, Cutters::Finishing, -1)) == texts({"1", "5", "6"}));
  const QJsonArray endMills{tool(1, "flat"), tool(2, "bull")};
  CHECK(defaultTool(endMills, QStringLiteral("raster_finish"), outside) == QStringLiteral("1"));
  // A tapered mill with a ball tip (mitcad#8012): where the engine cuts with
  // it, never before an end mill; a flat-tipped one nowhere here.
  CHECK(defaultTool(every, QStringLiteral("roughing_3d"), outside) == QStringLiteral("5"));
  QJsonObject round = tool(1, "tapered");
  round.insert(QStringLiteral("shape"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("tapered")},
                                                    {QStringLiteral("tip"), QStringLiteral("ball")}});
  const QJsonArray tapered{round, tool(2, "tapered"), tool(3, "flat")};
  for (const char* type : {"raster_finish", "waterline_finish", "round_finish", "roughing_3d"}) {
    const QString kind = QString::fromLatin1(type);
    CHECK(numbers(offeredTools(tapered, cuttersOf(kind, outside), -1)) == texts({"1", "3"}));
    CHECK(defaultTool(tapered, kind, outside) == QStringLiteral("3"));
  }
  for (const char* type : {"pocket", "horizontal_finish", "slope_finish"}) {
    CHECK(numbers(offeredTools(tapered, cuttersOf(QString::fromLatin1(type), outside), -1)) == texts({"3"}));
  }
  // Facing: a face mill too (GitHub mitcad/Mitcad#2116), never before an end
  // mill; nothing else cuts with it but Drill, which lists every tool.
  const QJsonArray faceFirst{tool(1, "face_mill"), tool(2, "ball"), tool(3, "flat")};
  CHECK(numbers(offeredTools(faceFirst, cuttersOf(QStringLiteral("facing"), outside), -1)) == texts({"1", "3"}));
  CHECK(defaultTool(faceFirst, QStringLiteral("facing"), outside) == QStringLiteral("3"));
  const QJsonArray faceOnly{tool(1, "ball"), tool(2, "face_mill")};
  CHECK(defaultTool(faceOnly, QStringLiteral("facing"), outside) == QStringLiteral("2"));
  for (const char* type : {"pocket", "contour", "adaptive", "rest", "roughing_3d", "horizontal_finish", "helical_bore",
                           "raster_finish", "trace", "chamfer_2d", "deburr"}) {
    CHECK(!toolFits(tool(1, "face_mill"), cuttersOf(QString::fromLatin1(type), outside)));
  }
  // Drill: every tool, a drill first.
  CHECK(cuttersOf(QStringLiteral("drill"), outside) == Cutters::Any);
  CHECK(numbers(offeredTools(every, Cutters::Any, -1)).size() == 7);
  CHECK(defaultTool(every, QStringLiteral("drill"), outside) == QStringLiteral("2"));
  CHECK(defaultTool(ballFirst, QStringLiteral("drill"), outside) == QStringLiteral("1"));

  // A saved operation's ball end mill stays offered, in its place.
  CHECK(numbers(offeredTools(ballFirst, Cutters::EndMill, 1)) == texts({"1", "2"}));
  CHECK(!toolFits(tool(1, "ball"), Cutters::EndMill));
  CHECK(toolFits(tool(1, "ball"), Cutters::Finishing));
  CHECK(!toolFits(tool(1, "engraver"), Cutters::EndMill));
  CHECK(toolFits(tool(1, "engraver"), Cutters::EndMillOrVBit));
  CHECK(toolFits(tool(1, "countersink"), Cutters::VBit));
  // V-Carve (mitcad#5828): an engraving cutter first, a chamfer mill too,
  // never a countersink.
  CHECK(cuttersOf(QStringLiteral("v_carve"), outside) == Cutters::Engraver);
  CHECK(numbers(offeredTools(every, Cutters::Engraver, -1)) == texts({"3", "4"}));
  CHECK(defaultTool(every, QStringLiteral("v_carve"), outside) == QStringLiteral("4"));
  CHECK(defaultTool(QJsonArray{tool(1, "flat"), tool(2, "chamfer")}, QStringLiteral("v_carve"), outside) ==
        QStringLiteral("2"));
  CHECK(!toolFits(tool(1, "countersink"), Cutters::Engraver));
  // An Inlay's by its walls (mitcad#8015): a V-bit's, or a flat end mill's.
  CHECK(defaultTool(every, QStringLiteral("inlay"), QStringLiteral("sloping")) == QStringLiteral("4"));
  CHECK(cuttersOf(QStringLiteral("inlay"), QStringLiteral("straight")) == Cutters::FlatEndMill);
  // A Deburr: a 2D Chamfer's tools and a ball, a chamfer mill first.
  CHECK(cuttersOf(QStringLiteral("deburr"), outside) == Cutters::Deburring);
  for (const QJsonValue& value : every) {
    const QJsonObject one = value.toObject();
    const bool ball = one.value(QStringLiteral("number")).toInt() == 1;
    CHECK(toolFits(one, Cutters::Deburring) == (ball || toolFits(one, Cutters::VBit)));
  }
  CHECK(defaultTool(every, QStringLiteral("deburr"), outside) ==
        defaultTool(every, QStringLiteral("chamfer_2d"), outside));
  CHECK(toolFits(tool(1, "ball"), Cutters::Deburring));
  CHECK(defaultTool(QJsonArray{tool(1, "flat"), tool(2, "ball")}, QStringLiteral("deburr"), outside) ==
        QStringLiteral("2"));
  // And from below a lollipop and a dovetail mill, which nothing else takes.
  for (const char* kind : {"lollipop", "dovetail_mill"}) {
    const QJsonObject under = tool(3, kind);
    CHECK(toolFits(under, Cutters::Deburring));
    for (const Cutters other : {Cutters::EndMill, Cutters::EndMillOrVBit, Cutters::Finishing, Cutters::VBit,
                                Cutters::Engraver, Cutters::FlatEndMill, Cutters::ThreadMill, Cutters::Tracing}) {
      CHECK(!toolFits(under, other));
    }
    CHECK(defaultTool(QJsonArray{under, tool(4, "chamfer")}, QStringLiteral("deburr"), outside) ==
          QStringLiteral("4"));
    CHECK(defaultTool(QJsonArray{tool(1, "flat"), under}, QStringLiteral("deburr"), outside) == QStringLiteral("3"));
  }
  // Thread Milling: a thread mill, whatever else is there; none, no tool.
  QJsonArray threads = every;
  threads.append(tool(8, "thread_mill"));
  CHECK(cuttersOf(QStringLiteral("thread_mill"), outside) == Cutters::ThreadMill);
  CHECK(numbers(offeredTools(threads, Cutters::ThreadMill, -1)) == texts({"8"}));
  CHECK(defaultTool(threads, QStringLiteral("thread_mill"), outside) == QStringLiteral("8"));
  CHECK(defaultTool(every, QStringLiteral("thread_mill"), outside).isEmpty());
  // Trace: every end mill, an engraving cutter first and a chamfer mill too;
  // no drill, countersink or face mill.
  CHECK(cuttersOf(QStringLiteral("trace"), outside) == Cutters::Tracing);
  CHECK(numbers(offeredTools(every, Cutters::Tracing, -1)) == texts({"1", "3", "4", "5", "6"}));
  CHECK(defaultTool(every, QStringLiteral("trace"), outside) == QStringLiteral("4"));
  CHECK(defaultTool(ballFirst, QStringLiteral("trace"), outside) == QStringLiteral("1"));
  CHECK(!toolFits(tool(1, "countersink"), Cutters::Tracing));
  // Texture (GitHub #2036): a ball first, else a V-bit; no flat end mill and
  // no countersink.
  CHECK(numbers(offeredTools(every, cuttersOf(QStringLiteral("texture"), outside), -1)) == texts({"1", "3", "4"}));
  CHECK(defaultTool(every, QStringLiteral("texture"), outside) == QStringLiteral("1"));
  CHECK(defaultTool(QJsonArray{tool(1, "countersink"), tool(2, "flat"), tool(3, "chamfer")}, QStringLiteral("texture"),
                    outside) == QStringLiteral("3"));
  CHECK(!toolFits(tool(1, "drill"), Cutters::Tracing));
  CHECK(!toolFits(tool(1, "face_mill"), Cutters::EndMill));
  CHECK(!toolFits(tool(1, "tap"), Cutters::Finishing));
  CHECK(!toolFits(tool(1, "drill"), Cutters::Finishing));
  CHECK(!toolFits(QJsonObject(), Cutters::EndMill));

  // Only cutters the operation cannot use: no default, nothing offered.
  const QJsonArray unfit{tool(1, "ball"), tool(2, "drill"), tool(3, "engraver")};
  CHECK(defaultTool(unfit, QStringLiteral("pocket"), outside).isEmpty());
  CHECK(offeredTools(unfit, Cutters::EndMill, -1).isEmpty());
  // On the line the engraving cutter is the default when no end mill is.
  CHECK(defaultTool(unfit, QStringLiteral("contour"), on) == QStringLiteral("3"));
  CHECK(defaultTool(QJsonArray{tool(1, "drill")}, QStringLiteral("raster_finish"), outside).isEmpty());
  CHECK(defaultTool(QJsonArray(), QStringLiteral("drill"), outside).isEmpty());

  CHECK(mitcad::cam::toolOf(every, 4).value(QStringLiteral("name")).toString() == QStringLiteral("engraver"));
  CHECK(mitcad::cam::toolOf(every, 9).isEmpty());

  // Rest Machining's Bigger Tool (mitcad#2822, GitHub mitcad/Mitcad#881):
  // the reported setup, a 20 mm end mill before the 6 mm one the rest cuts
  // with, beside an equal 6 mm bull nose end mill and a smaller 3 mm one.
  using mitcad::cam::biggerTools;
  using mitcad::cam::cutsBefore;
  const QJsonArray sizes{sized(1, "flat", 20.0), sized(2, "flat", 6.0), sized(3, "bull", 6.0), sized(4, "flat", 3.0)};
  // Only the 20 mm cutter for the 6 mm one; not itself, not the equal one,
  // not the smaller one.
  CHECK(numbers(biggerTools(sizes, 2, -1)) == texts({"1"}));
  CHECK(numbers(biggerTools(sizes, 3, -1)) == texts({"1"}));
  CHECK(cutsBefore(sized(1, "flat", 20.0), sized(2, "flat", 6.0)));
  CHECK(!cutsBefore(sized(3, "bull", 6.0), sized(2, "flat", 6.0)));
  CHECK(!cutsBefore(sized(4, "flat", 3.0), sized(2, "flat", 6.0)));
  CHECK(!cutsBefore(sized(2, "flat", 6.0), sized(2, "flat", 6.0)));
  // Within the engine's 1e-9 mm it is no larger.
  CHECK(!cutsBefore(sized(5, "flat", 6.0 + 1e-12), sized(2, "flat", 6.0)));
  CHECK(cutsBefore(sized(5, "flat", 6.001), sized(2, "flat", 6.0)));
  // The 3 mm cutter follows any of the others; the 20 mm one none.
  CHECK(numbers(biggerTools(sizes, 4, -1)) == texts({"1", "2", "3"}));
  CHECK(biggerTools(sizes, 1, -1).isEmpty());
  // A saved choice that is not larger stays offered, in its place, to be
  // flagged; a valid one is offered once.
  CHECK(numbers(biggerTools(sizes, 2, 4)) == texts({"1", "4"}));
  CHECK(numbers(biggerTools(sizes, 2, 1)) == texts({"1"}));
  // No Tool, or one not on the machine: nothing larger.
  CHECK(biggerTools(sizes, -1, -1).isEmpty());
  CHECK(numbers(biggerTools(sizes, 9, 3)) == texts({"3"}));
  // Tools without a diameter are never larger, nor smaller.
  CHECK(!cutsBefore(tool(1, "flat"), sized(2, "flat", 6.0)));
  CHECK(!cutsBefore(sized(1, "flat", 20.0), tool(2, "flat")));
  CHECK(!cutsBefore(QJsonObject(), sized(2, "flat", 6.0)));
  return failures;
}
MITCAD_UNIT_TEST(camToolFitTests);
