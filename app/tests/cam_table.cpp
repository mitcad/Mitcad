// SPDX-License-Identifier: MIT
// The machine's table (FX1): the cam_table query's table as a solid with
// its holes' rings (cam/CamTable.hpp), and Edit Machine's Table page
// (cam/CamMachineTable.hpp) giving back the table it was shown.
#include "UnitTests.hpp"
#include "cam/CamMachineTable.hpp"
#include "cam/CamTable.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QCheckBox>
#include <QComboBox>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_table.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject json(const char* text) { return QJsonDocument::fromJson(text).object(); }

void solidTests() {
  mitcad::cam::WorkFrame frame;
  frame.origin = {100.0, 0.0, 0.0};
  CHECK(mitcad::cam::tableSolid(json(R"({"setup": 1, "table": null})"), frame).empty());
  const mitcad::cam::TableSolid solid = mitcad::cam::tableSolid(
      json(R"({"setup": 1, "table": {"kind": "grid_plate", "origin": [-10, -20, -5], "placed": "under_stock",
               "boxes": [{"min": [-10, -20, -55], "max": [90, 80, -5]}],
               "holes": [{"name": "A1", "at": [0, 0]}, {"name": "B1", "at": [50, 0]}],
               "hole_diameter": 12, "counterbore": [14, 5]}})"),
      frame);
  CHECK(solid.part.triangleCount() == 12);
  CHECK(solid.log == QStringLiteral("CAM table: grid_plate, under_stock, 2 hole(s), 12 triangles"));
  // Two rings to a hole, sixteen segments each, just over the top.
  CHECK(solid.lines.size() == 2u * 2u * 16u * 2u * 3u);
  CHECK(solid.lines[2] > -5.0f && solid.lines[2] < -4.9f);
  CHECK(std::abs(solid.lines[0] - 106.0f) < 1e-4f);
  // Each triangle turns the way its normal points.
  const auto& p = solid.part;
  for (std::size_t t = 0; t + 2 < p.triangles.size(); t += 3) {
    const auto at = [&p, t](std::size_t corner, std::size_t axis) {
      return p.points[static_cast<std::size_t>(p.triangles[t + corner]) * 3 + axis];
    };
    float dot = 0.0f;
    for (std::size_t a = 0; a < 3; ++a) {
      const std::size_t b = (a + 1) % 3;
      const std::size_t c = (a + 2) % 3;
      const float cross =
          (at(1, b) - at(0, b)) * (at(2, c) - at(0, c)) - (at(1, c) - at(0, c)) * (at(2, b) - at(0, b));
      dot += cross * p.normals[static_cast<std::size_t>(p.triangles[t]) * 3 + a];
    }
    CHECK(dot > 0.0f);
  }
}

void partTableTests() {
  // A part file's shape in the work coordinates, into the design's.
  mitcad::cam::WorkFrame frame;
  frame.origin = {100.0, 0.0, 0.0};
  const mitcad::cam::TableSolid solid = mitcad::cam::tableSolid(
      json(R"({"setup": 1, "table": {"kind": "part", "origin": [0, 0, 0], "placed": "position", "boxes": [],
               "holes": [], "hole_diameter": null, "counterbore": null,
               "mesh": {"vertices": [0, 0, 0, 10, 0, 0, 0, 10, 0], "triangles": [0, 1, 2]}}})"),
      frame);
  CHECK(solid.part.triangleCount() == 1 && solid.lines.empty());
  CHECK(solid.part.points[0] == 100.0f && solid.part.points[3] == 110.0f);
  CHECK(solid.part.normals[2] == 1.0f);
  CHECK(solid.log == QStringLiteral("CAM table: part, position, 0 hole(s), 1 triangles"));
}

void fixtureTests() {
  CHECK(mitcad::cam::fixturesSolid(json(R"({"setup": 1, "fixtures": []})")).empty());
  // One triangle read, one with a vertex that is not there left out.
  const mitcad::cam::TableSolid solid = mitcad::cam::fixturesSolid(
      json(R"({"setup": 1, "fixtures": [{"body": "F2.b0", "name": "Vise:1",
               "mesh": {"vertices": [0, 0, 5, 10, 0, 5, 0, 10, 5], "triangles": [0, 1, 2, 0, 1, 7]}}]})"));
  CHECK(solid.part.triangleCount() == 1 && solid.part.vertices() == 3);
  CHECK(solid.part.normals[2] == 1.0f);
  CHECK(solid.log == QStringLiteral("CAM fixtures: Vise:1; 1 triangles"));
}

void pageTests() {
  const auto noFile = [](const QString&, const QString&, QString*) { return QJsonObject(); };
  const auto length = [](const QString& typed, double* value) {
    bool ok = false;
    *value = QString(typed).remove(QStringLiteral("mm")).trimmed().toDouble(&ok);
    return ok;
  };
  QString problem;
  for (const char* text :
       {"{}", R"({"kind": "bed", "size": [1300, 2500, 30]})",
        R"({"kind": "t_slot", "size": [900, 400, 60], "slots": 5, "pitch": 80, "width": 18})",
        R"({"kind": "grid_plate", "size": [1400, 500, 50], "pitch": 50, "first": [25, 30], "hole_diameter": 12,
            "counterbore": [14, 5], "position": [-700, -450, -380.5]})",
        R"({"kind": "part", "file": "Table.step", "size": [900, 400, 60.25],
            "mesh": {"vertices": "AAAA", "triangles": "AAAA"}, "position": [-700, -450, -380.5]})"}) {
    const QJsonObject table = json(text);
    QJsonObject read;
    CHECK(mitcad::CamMachineTablePage(table, QStringLiteral("mm"), noFile).read(length, &read, &problem));
    CHECK(read == table);
    // In inches the fields left as shown give the same millimetres back.
    CHECK(mitcad::CamMachineTablePage(table, QStringLiteral("in"), noFile).read(length, &read, &problem));
    CHECK(read == table);
  }
  mitcad::CamMachineTablePage page(json("{}"), QStringLiteral("mm"), noFile);
  auto* kind = page.findChild<QComboBox*>(QStringLiteral("camMachineTableKind"));
  kind->setCurrentIndex(kind->findData(QStringLiteral("bed")));
  page.findChild<QLineEdit*>(QStringLiteral("camMachineTableX"))->setText(QStringLiteral("0"));
  QJsonObject read;
  CHECK(!page.read(length, &read, &problem));
  CHECK(problem == QStringLiteral("Length X: a length above zero."));
  kind->setCurrentIndex(kind->findData(QStringLiteral("part")));
  CHECK(!page.read(length, &read, &problem));
  CHECK(problem == QStringLiteral("Choose the table's part file."));
}

// The page in a design in inches (mitcad#6456).
void inchPageTests() {
  const auto noFile = [](const QString&, const QString&, QString*) { return QJsonObject(); };
  // A bare number is in inches, as the model reads it there.
  const auto length = [](const QString& typed, double* value) {
    bool ok = false;
    *value = QString(typed).remove(QStringLiteral("in")).trimmed().toDouble(&ok) * 25.4;
    return ok;
  };
  const QString in = QStringLiteral("in");
  mitcad::CamMachineTablePage page(json(R"({"kind": "bed", "size": [1300, 2500, 30]})"), in, noFile);
  auto* x = page.findChild<QLineEdit*>(QStringLiteral("camMachineTableX"));
  CHECK(x->text() == QStringLiteral("51.1811 in"));
  x->setText(QStringLiteral("50"));
  QJsonObject read;
  QString problem;
  CHECK(page.read(length, &read, &problem));
  const QJsonArray size = read.value(QStringLiteral("size")).toArray();
  CHECK(std::abs(size.at(0).toDouble() - 1270.0) < 1e-9);
  CHECK(size.at(1).toDouble() == 2500.0 && size.at(2).toDouble() == 30.0);
  // A part file's table in words.
  const QJsonObject part = json(R"({"kind": "part", "file": "Table.step", "size": [900, 400, 60.25]})");
  const mitcad::CamMachineTablePage made(part, in, noFile);
  CHECK(made.findChild<QLabel*>(QStringLiteral("camMachineTablePart"))->text() ==
        QStringLiteral("Table.step: top 35.433\u00a0×\u00a015.748\u00a0in, 2.372\u00a0in thick"));
}

} // namespace

int camTableTests() {
  failures = 0;
  solidTests();
  partTableTests();
  fixtureTests();
  pageTests();
  inchPageTests();
  return failures;
}
MITCAD_UNIT_TEST(camTableTests);
