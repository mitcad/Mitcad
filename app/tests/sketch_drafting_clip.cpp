// SPDX-License-Identifier: MIT
// What the clipboard holds of sketch and drafting geometry (mitcad#4754,
// sketch/SketchClipboardData.cpp): a sketch's copy and a drawing's copy go
// on it each under its own type and the latest of either wins, also where
// the application keeps it for a clipboard that cannot be written; a
// sketch copy's `clip` is the drafting clip a drawing's PasteClip is given,
// none when the copy has no drafting entities; another application's copy
// is never replaced by a kept one. A Paste preview draws a drawing's copy
// with what comes as construction geometry apart (mitcad#5190).
#include "UnitTests.hpp"
#include "sketch/SketchClipboard.hpp"

#include <cstdio>
#include <vector>

#include <QByteArray>
#include <QClipboard>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_drafting_clip.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::sketch;

// A `sketch_fragment` answer with its clip, and a drawing's clip.
const char* const kFragment = R"({"sketch":"F1","sketch_name":"Sketch1","base":[10,10],"fragment":{"version":1},)"
                              R"("clip":{"version":1,"source":"sketch","base":[10,10],)"
                              R"("entities":[{"type":"LINE","start":[10,10],"end":[40,10]}]}})";
const char* const kClip = R"({"version":1,"base":[0,0],"entities":[{"type":"CIRCLE","center":[5,5],"radius":2}]})";

void latestCopyWinsTests() {
  QString source;
  putSketchFragment(QByteArray(kFragment));
  CHECK(sketchFragmentOnClipboard(&source) == QByteArray(kFragment));
  CHECK(!source.isEmpty());
  CHECK(draftingClipOnClipboard().isEmpty());

  putDraftingClip(QByteArray(kClip));
  CHECK(draftingClipOnClipboard(&source) == QByteArray(kClip));
  CHECK(sketchFragmentOnClipboard().isEmpty());

  putSketchFragment(QByteArray(kFragment));
  CHECK(draftingClipOnClipboard().isEmpty());
  CHECK(sketchFragmentOnClipboard() == QByteArray(kFragment));
}

void fragmentClipTests() {
  const QJsonObject clip = QJsonDocument::fromJson(draftingClipOfFragment(QByteArray(kFragment))).object();
  CHECK(clip.value(QStringLiteral("source")).toString() == QStringLiteral("sketch"));
  CHECK(clip.value(QStringLiteral("entities")).isArray());
  // A copy without drafting entities (a 3D sketch's, or an older answer):
  // none.
  CHECK(draftingClipOfFragment(QByteArrayLiteral(R"({"sketch":"F1","fragment":{}})")).isEmpty());
  CHECK(draftingClipOfFragment(QByteArrayLiteral(R"({"clip":null})")).isEmpty());
  CHECK(draftingClipOfFragment(QByteArray()).isEmpty());
}

// A `drafting_clip_outline` answer: a profile line, a construction line, a
// polyline of one point (left out), a profile point and a construction one.
const char* const kOutline = R"({"base":[0,0],"outline":[[[0,0],[30,0]],[[1,1]]],"points":[[60,50]],)"
                             R"("construction":[[[0,10],[30,10]]],"construction_points":[[50,50]],)"
                             R"("entities":4,"left_out":0})";

void pastePreviewTests() {
  const QJsonObject answer = QJsonDocument::fromJson(QByteArray(kOutline)).object();
  const std::vector<PastePath> paths = pastePaths(answer);
  CHECK(paths.size() == 2);
  if (paths.size() == 2) {
    CHECK(!paths[0].construction);
    CHECK(paths[0].points.size() == 2);
    CHECK(paths[1].construction);
    CHECK(paths[1].points.size() == 2 && paths[1].points[1].x == 30.0 && paths[1].points[1].y == 10.0);
  }
  const std::vector<V2> points = pastePoints(answer);
  CHECK(points.size() == 2);
  // A sketch fragment's answer has no construction part: all of it drawn.
  const QJsonObject fragment =
      QJsonDocument::fromJson(QByteArrayLiteral(R"({"outline":[[[0,0],[1,0]]],"points":[]})")).object();
  const std::vector<PastePath> plain = pastePaths(fragment);
  CHECK(plain.size() == 1 && !plain[0].construction);
  CHECK(pastePoints(fragment).empty());
}

void anotherApplicationsCopyTests() {
  QClipboard* clipboard = QGuiApplication::clipboard();
  if (clipboard == nullptr) {
    std::printf("sketch_drafting_clip: no clipboard, another application's copy is left out\n");
    return;
  }
  putDraftingClip(QByteArray(kClip));
  clipboard->setText(QStringLiteral("text of another application"));
  if (clipboard->text() != QStringLiteral("text of another application")) {
    // latestCopyWinsTests has read the kept copy then.
    std::printf("sketch_drafting_clip: the clipboard cannot be written, another application's copy is left out\n");
    return;
  }
  // The kept copy is used only while the clipboard holds nothing at all.
  CHECK(draftingClipOnClipboard().isEmpty());
  CHECK(sketchFragmentOnClipboard().isEmpty());
  clipboard->clear();
  QString source;
  CHECK(draftingClipOnClipboard(&source) == QByteArray(kClip));
  CHECK(source.startsWith(QStringLiteral("the application")));
  CHECK(sketchFragmentOnClipboard().isEmpty());
}

} // namespace

int sketchDraftingClipTests() {
  latestCopyWinsTests();
  fragmentClipTests();
  pastePreviewTests();
  anotherApplicationsCopyTests();
  return failures;
}

MITCAD_UNIT_TEST(sketchDraftingClipTests);
