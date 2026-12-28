// SPDX-License-Identifier: MIT
// The Folding panel's reading of the sheet_folding query (mitcad#6759,
// sheet/FoldingStage.hpp): the stage's triangles unpacked and moved, a
// drawing that does not fit itself refused, the collision in words and how
// long Play takes.
#include "UnitTests.hpp"

#include <cstdint>
#include <cstring>
#include <iostream>
#include <vector>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QString>
#include <QtEndian>

#include "../sheet/FoldingStage.hpp"

namespace {

using mitcad::sheet::FoldingCollision;
using mitcad::sheet::StageMesh;

int s_failures = 0;

void check(bool ok, const char* what, int line) {
  if (!ok) {
    ++s_failures;
    std::cerr << "sheet_folding_stage.cpp:" << line << ": check failed: " << what << "\n";
  }
}
#define CHECK(condition) check((condition), #condition, __LINE__)

QString packed(const std::vector<std::uint32_t>& numbers) {
  QByteArray bytes(static_cast<qsizetype>(numbers.size() * 4), '\0');
  for (std::size_t i = 0; i < numbers.size(); ++i) {
    qToLittleEndian<quint32>(numbers[i], bytes.data() + i * 4);
  }
  return QString::fromLatin1(bytes.toBase64());
}

QString packed(const std::vector<float>& numbers) {
  std::vector<std::uint32_t> bits(numbers.size());
  if (!numbers.empty()) {
    std::memcpy(bits.data(), numbers.data(), numbers.size() * sizeof(float));
  }
  return packed(bits);
}

// Two triangles of two walls, moved up by `z`.
QJsonObject answer(float z, bool whole) {
  QJsonObject mesh{
      {QStringLiteral("points"), packed(std::vector<float>{0, 0, z, 1, 0, z, 0, 1, z, 1, 1, z})},
      {QStringLiteral("normals"), packed(std::vector<float>{0, 0, 1, 0, 0, 1, 0, 0, 1, 0, 0, 1})}};
  if (whole) {
    mesh.insert(QStringLiteral("triangles"), packed(std::vector<std::uint32_t>{0, 1, 2, 1, 3, 2}));
    mesh.insert(QStringLiteral("owners"), packed(std::vector<std::uint32_t>{0, 1}));
    mesh.insert(QStringLiteral("lines"), packed(std::vector<std::uint32_t>{0, 1}));
    mesh.insert(QStringLiteral("walls"), QJsonArray{QJsonObject(), QJsonObject()});
  }
  return {{QStringLiteral("mesh"), mesh}};
}

QJsonObject parsed(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

void drawing() {
  StageMesh mesh;
  // Only points, with nothing drawn yet: refused.
  CHECK(!mitcad::sheet::readStageMesh(answer(0.0F, false), mesh));
  CHECK(mesh.empty());
  CHECK(mitcad::sheet::readStageMesh(answer(0.0F, true), mesh));
  CHECK(mesh.vertices() == 4 && mesh.triangles.size() == 6 && mesh.owners.size() == 2);
  CHECK(mesh.looks.size() == 2);
  mesh.looks[1] = StageMesh::Look::Turning;
  CHECK(mesh.lookOf(0) == StageMesh::Look::Plain && mesh.lookOf(1) == StageMesh::Look::Turning);
  CHECK(mesh.lookOf(7) == StageMesh::Look::Plain);
  CHECK(mesh.log() == QStringLiteral("Sheet stage: 2 triangles, 1 turning, 0 meeting"));
  // Moved: the same triangles and looks.
  CHECK(mitcad::sheet::readStageMesh(answer(2.5F, false), mesh));
  CHECK(mesh.points[2] == 2.5F && mesh.triangles.size() == 6 && mesh.looks[1] == StageMesh::Look::Turning);
  // A triangle of a point there is not: refused, the drawing as it was.
  QJsonObject wrong = answer(0.0F, true);
  QJsonObject inner = wrong.value(QStringLiteral("mesh")).toObject();
  inner.insert(QStringLiteral("triangles"), packed(std::vector<std::uint32_t>{0, 1, 2, 1, 9, 2}));
  wrong.insert(QStringLiteral("mesh"), inner);
  CHECK(!mitcad::sheet::readStageMesh(wrong, mesh));
  CHECK(mesh.points[2] == 2.5F);
}

void collisions() {
  const FoldingCollision none = FoldingCollision::fromJson(parsed(R"({"collision": null, "collision_notes": ["n"]})"));
  CHECK(!none.found && none.notes.size() == 1);
  CHECK(none.words() == QStringLiteral("The sheet does not run into itself on its way."));
  const FoldingCollision found = FoldingCollision::fromJson(parsed(R"({"collision": {"percent": 94.0,
    "fold": {"numbers": [4], "degrees": 77.3, "of": 90.0, "walls": [2]},
    "walls": [{"owner": 5, "name": "Lip"}, {"owner": 7, "name": "Cover"}]}})"));
  CHECK(found.found && found.percent == 94.0 && (found.walls == std::vector<int>{5, 7}));
  CHECK(found.words() == QStringLiteral("The sheet runs into itself at fold 4, at 77.3°: Lip meets Cover."));
  const FoldingCollision together = FoldingCollision::fromJson(parsed(R"({"collision": {"percent": 40.0, "fold": null,
    "walls": [{"owner": 0, "name": "Lip"}, {"owner": 1, "name": "Cover"}]}})"));
  CHECK(together.words() == QStringLiteral("The sheet runs into itself at 40.0\u00a0% of the way: Lip meets Cover."));
}

void playing() {
  CHECK(mitcad::sheet::playSeconds(1, false) == 2.0);
  CHECK(mitcad::sheet::playSeconds(4, false) == 5.0);
  CHECK(mitcad::sheet::playSeconds(50, false) == 30.0);
  CHECK(mitcad::sheet::playSeconds(50, true) == 3.0);
}

} // namespace

int sheetFoldingStageTests() {
  s_failures = 0;
  const QLocale before;
  QLocale::setDefault(QLocale::c());
  drawing();
  collisions();
  playing();
  QLocale::setDefault(before);
  return s_failures;
}

MITCAD_UNIT_TEST(sheetFoldingStageTests);
