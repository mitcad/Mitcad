// SPDX-License-Identifier: MIT
// The mount frames of library parts as the app reads them (mitcad#525):
// a manifest's `mounts` block (each name once, the kind and joint
// defaults), their labels and the cells of a grid placement's answer
// (core/model-tests/joints/src/mount_tests.rs checks the model's side).
#include "UnitTests.hpp"
#include "library/MountFrames.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "mount_frames.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonArray parse(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).array(); }

// A frame's name in words (mitcad#6920).
void frameNamesInWords() {
  CHECK(mountFrameWords(QStringLiteral("end_a")) == QStringLiteral("End A"));
  CHECK(mountFrameWords(QStringLiteral("end_b")) == QStringLiteral("End B"));
  CHECK(mountFrameWords(QStringLiteral("seat")) == QStringLiteral("Seat"));
  CHECK(mountFrameWords(QStringLiteral("BottomEdge")) == QStringLiteral("BottomEdge"));
  CHECK(mountFrameWords(QStringLiteral("upper-left_hole")) == QStringLiteral("Upper Left Hole"));
  CHECK(mountFrameWords(QStringLiteral("_")) == QStringLiteral("_"));
  CHECK(mountFrameWords(QString()).isEmpty());
  // A joint origin named after its frame; any other name stays.
  CHECK(mountOriginWords(QStringLiteral("mount:end_a")) == QStringLiteral("End A"));
  CHECK(mountOriginWords(QStringLiteral("left_pivot")) == QStringLiteral("left_pivot"));
  CHECK(mountOriginWords(QStringLiteral("mount:")) == QStringLiteral("mount:"));
}

// The size follows the hole until a person sets one of the options that set
// it (mitcad#6920).
void sizeFollowsTheHole() {
  const QJsonObject sizes = QJsonDocument::fromJson(R"({
      "seat": {"by": "thread", "options": ["Size"]},
      "end_a": {"by": "thread", "options": []}})")
                                .object();
  const QString seat = QStringLiteral("seat");
  const QString end = QStringLiteral("end_a");
  CHECK(mountSizeFollows(sizes, seat, {}));
  CHECK(mountSizeFollows(sizes, seat, {QStringLiteral("Length"), QString::fromLatin1(kRowByName)}));
  CHECK(!mountSizeFollows(sizes, seat, {QStringLiteral("Length"), QStringLiteral("Size")}));
  CHECK(mountSizeByHand(sizes, seat, {QStringLiteral("Size")}));
  // Only its rows set the size: a row chosen by its name.
  CHECK(mountSizeFollows(sizes, end, {QStringLiteral("Length")}));
  CHECK(!mountSizeFollows(sizes, end, {QString::fromLatin1(kRowByName)}));
  // A frame no hole gives a size.
  CHECK(!mountSizeFollows(sizes, QStringLiteral("base"), {}));
  // Of all its frames (mitcad#7310): those a person's option sets.
  CHECK(mountSizesKept(sizes, {QStringLiteral("Length")}).isEmpty());
  CHECK(mountSizesKept(sizes, {QStringLiteral("Size")}) == QStringList{seat});
  CHECK(mountSizesKept(sizes, {QStringLiteral("Size"), QString::fromLatin1(kRowByName)}) == QStringList({end, seat}));
}

} // namespace

int mountFramesTests() {
  const QVector<MountFrameInfo> frames = mountFramesOf(parse(
      R"([{"name": "foot", "kind": "foot", "joint": "rigid", "footprint": [2, 1], "pitch": [42, 42]},
          {"name": "base"},
          {"name": "foot", "kind": "face"},
          {"kind": "face"},
          {"name": "head", "kind": "shaft", "joint": "cylindrical"}])"));
  CHECK(frames.size() == 3);
  CHECK(frames.value(0).name == QStringLiteral("foot"));
  CHECK(frames.value(0).kind == QStringLiteral("foot"));
  CHECK(frames.value(0).raw.value(QStringLiteral("footprint")).toArray().size() == 2);
  // Defaults: a face frame, fixed.
  CHECK(frames.value(1).kind == QStringLiteral("face"));
  CHECK(frames.value(1).joint == QStringLiteral("rigid"));
  // In words for people, as it is for the log (mitcad#6920).
  CHECK(mountFrameLabel(frames.value(1)) == QStringLiteral("Base (on a face, fixed)"));
  CHECK(mountFrameLabel(frames.value(2)) == QStringLiteral("Head (into a hole, turns and slides)"));
  CHECK(mountFrameLog(frames.value(1)) == QStringLiteral("base (on a face, fixed)"));
  CHECK(mountFrameLog(frames.value(2)) == QStringLiteral("head (into a hole, turns and slides)"));
  frameNamesInWords();
  sizeFollowsTheHole();
  CHECK(mountTakesAxes(QStringLiteral("shaft")));
  CHECK(mountTakesAxes(QStringLiteral("hole")));
  CHECK(!mountTakesAxes(QStringLiteral("foot")));
  CHECK(mountJointText(QStringLiteral("planar")) == QStringLiteral("free on the face"));
  CHECK(mountKindText(QStringLiteral("grid")) == QStringLiteral("a grid"));
  // Nothing listed, or no block at all.
  CHECK(mountFramesOf(QJsonValue()).isEmpty());
  CHECK(mountFramesOf(parse("[]")).isEmpty());
  // The cells of a grid placement's answer.
  CHECK(mountCellsText(parse("[[1, 0]]")) == QStringLiteral("(1, 0)"));
  CHECK(mountCellsText(parse("[[0, 0], [0, 1]]")) == QStringLiteral("(0, 0) and (0, 1)"));
  CHECK(mountCellsText(parse("[[0, 0], [1, 0], [2, 0]]")) == QStringLiteral("(0, 0), (1, 0) and (2, 0)"));
  CHECK(mountCellsText(QJsonArray()).isEmpty());
  // The parts of a design of several parts (mitcad#2947): each id once,
  // with its own frames; Place Part offers a part alone its own frames.
  const QVector<DesignPartInfo> parts = designPartsOf(parse(
      R"([{"id": "shell", "name": "Shell", "bodies": ["Shell"], "frames": ["foot"]},
          {"id": "lid", "name": " Lid ", "bodies": ["Lid"], "mounts": ["handle"], "frames": ["hinge", "handle"]},
          {"id": "lid", "name": "Lid again"},
          {"name": "No id"},
          {"id": "base"}])"));
  CHECK(parts.size() == 3);
  CHECK(parts.value(0).id == QStringLiteral("shell"));
  CHECK(parts.value(1).name == QStringLiteral("Lid"));
  CHECK(parts.value(1).frames == (QStringList{QStringLiteral("hinge"), QStringLiteral("handle")}));
  CHECK(parts.value(2).name == QStringLiteral("base"));
  CHECK(parts.value(2).frames.isEmpty());
  const QJsonArray block = parse(R"([{"name": "foot", "kind": "face"}, {"name": "handle", "kind": "face"},
                                     {"name": "hinge", "kind": "shaft", "joint": "revolute"}])");
  const QJsonArray lid = partMounts(block, parts.value(1));
  CHECK(lid.size() == 2);
  CHECK(lid[0].toObject().value(QStringLiteral("name")).toString() == QStringLiteral("handle"));
  CHECK(lid[1].toObject().value(QStringLiteral("name")).toString() == QStringLiteral("hinge"));
  CHECK(mountFramesOf(partMounts(block, parts.value(0))).size() == 1);
  CHECK(partMounts(block, parts.value(2)).isEmpty());
  CHECK(designPartsOf(QJsonValue()).isEmpty());
  return failures;
}
MITCAD_UNIT_TEST(mountFramesTests);
