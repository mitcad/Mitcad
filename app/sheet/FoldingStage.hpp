// SPDX-License-Identifier: MIT
#pragma once

// A sheet part between its flat pattern and its finished shape (mitcad#6759,
// app/command-notes/folding.md): the `sheet_folding` query's answer as the
// Folding panel (FoldingDock) and the 3D view (view/SheetStageOverlay.cpp)
// use it. Nothing here needs a window (the unit test sheet_folding_stage).

#include <QJsonArray>
#include <QJsonObject>
#include <QLocale>
#include <QString>
#include <QStringList>

#include <cstdint>
#include <vector>

namespace mitcad::sheet {

// The stage as triangles in the body's component, mm: three numbers per
// vertex, three vertices per triangle, two per line.
struct StageMesh {
  // How a panel or bend is drawn: as the body, as one the fold under way
  // turns, or as one that runs into another.
  enum class Look : std::uint8_t { Plain, Turning, Met };

  std::vector<float> points;
  std::vector<float> normals;
  std::vector<std::uint32_t> triangles;
  std::vector<std::uint32_t> owners; // each triangle's panel or bend
  std::vector<std::uint32_t> lines;
  std::vector<Look> looks; // of each panel and bend; Plain past its end

  bool empty() const { return triangles.empty(); }
  std::size_t vertices() const { return points.size() / 3; }
  Look lookOf(std::size_t triangle) const;
  // "Sheet stage: 240 triangles, 1 turning, 0 meeting" for UI tests.
  QString log() const;
};

// The numbers of a packed list (base64 of 32-bit little-endian numbers);
// what is no whole number of them is left out.
std::vector<float> unpackedFloats(const QString& base64);
std::vector<std::uint32_t> unpackedNumbers(const QString& base64);

// The answer's `mesh` into `mesh`: all of it (`"mesh": "packed"`), or only
// the points and normals (`"moved"`). False, with `mesh` as it was, when
// the numbers do not fit each other.
bool readStageMesh(const QJsonObject& answer, StageMesh& mesh);

// The fold under way, or the one a collision was found at.
struct FoldUnderWay {
  std::vector<int> numbers; // in the Bend Order; none for a rolled or formed face
  bool angled = false;      // it has an angle
  double degrees = 0.0;     // now
  double of = 0.0;          // in the finished part
  std::vector<int> walls;   // the panels and bends that turn

  static FoldUnderWay fromJson(const QJsonObject& fold);
};

struct FoldingState {
  double percent = 0.0; // 0 the flat pattern, 100 the finished part
  bool together = false;
  int steps = 0;
  int folds = 0; // that have a number
  bool turning = false;
  FoldUnderWay fold; // while `turning`
  QStringList notes; // what is not shown, in the model's words
  // Where each fold starts and the last one ends, in percent.
  std::vector<double> stops;

  static FoldingState fromJson(const QJsonObject& answer);
  // The fold under way in words: "Fold 2 of 4: 45.0° of 90.0°", or of folds
  // that turn together "Folds 2 and 3 of 4: 45.0° of 90.0°".
  QString words() const;
  // The stop before and after a percentage: 0 and 100 at the ends. With
  // every fold at once there are only the ends.
  double previousStop(double at) const;
  double nextStop(double at) const;
};

// Fold numbers joined as a language lists them (mitcad#7144): "2",
// "2 and 3", "2, 3, and 4".
QString foldNumbersText(const std::vector<int>& numbers, const QLocale& language);

// A percentage and an angle as the panel writes them: "45 %", "22.5°".
QString percentText(double percent);
QString degreesText(double degrees);

// The sheet's first collision with itself.
struct FoldingCollision {
  bool found = false;
  double percent = 0.0;
  bool stepped = false;
  FoldUnderWay fold;
  std::vector<int> walls; // the two that meet, as StageMesh::owners has them
  QStringList names;      // their features
  QStringList notes;      // what was not looked at, in the model's words

  static FoldingCollision fromJson(const QJsonObject& answer);
  // What it found, without the notes.
  QString words() const;
};

// How long Play takes from the flat pattern to the finished part (s).
double playSeconds(int steps, bool together);

} // namespace mitcad::sheet
