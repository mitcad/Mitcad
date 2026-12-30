// SPDX-License-Identifier: MIT
// Wing Parts (files/WingPartsDialog.hpp, mitcad#7785) with a window of the
// test's own: what its lists say of the model's answer in the design's unit,
// Export into a folder that is empty, that has such files already and that
// the model refuses, the hint without a folder (mitcad#7926), and Nest….
#include "UnitTests.hpp"
#include "files/WingPartsDialog.hpp"
#include "framework/NoticeLevel.hpp"

#include <cstdio>

#include <QByteArray>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QString>
#include <QStringList>
#include <QTableWidget>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wing_parts_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QString q(const char* text) { return QString::fromUtf8(text); }

// A rib without a material, a tube cut at an angle and a skin.
const char* const kAnswer = R"json({
  "structure": "Wing Structure1",
  "parts": [
    {"mark": "R1-ROOT-L", "name": "Rib 1", "kind": "rib", "side": "left", "quantity": 1, "material": null,
     "material_name": null, "form": "sheet", "size": "2 mm", "thickness": 2.0, "length": null, "end_angles": null,
     "grain": "chord", "volume": 9000.0, "mass": null, "output": "dxf", "reason": null},
    {"mark": "S1-L", "name": "Tube", "kind": "spar", "side": "left", "quantity": 2, "material": "carbon_fiber",
     "material_name": "Carbon Fiber", "form": "tube", "size": "12.7 x 1 mm", "thickness": null,
     "length": 600.0041, "end_angles": [0.0610865, 0.0], "grain": null, "volume": 20000.0, "mass": 0.032,
     "output": "3d", "reason": "It is cut to length from its stock."},
    {"mark": "K1-P1-UPPER-L", "name": "Skin", "kind": "skin", "side": "left", "quantity": 1,
     "material": "wood_balsa", "material_name": "Balsa", "form": "sheet", "size": "1.5 mm", "thickness": 1.5,
     "length": 600.0, "end_angles": null, "grain": "span", "volume": 90000.0, "mass": 0.014, "output": "3d",
     "reason": "It is bent round the wing: its surface has no flat outline."}],
  "groups": [{"material": null, "material_name": null, "thickness": 2.0, "grain": "chord", "marks": ["R1-ROOT-L"],
              "quantity": 1}],
  "stock": [{"material": "carbon_fiber", "form": "tube", "size": "12.7 x 1 mm", "marks": ["S1-L"],
             "lengths": [600.0041, 600.0041], "total_length": 1200.0082}],
  "totals": {"parts": 4, "volume": 139000.0, "mass": 0.078, "without_material": ["R1-ROOT-L"]},
  "left_out": [{"body": "F1.b0", "name": "Wing1", "reason": "a later feature uses it up"}]})json";

struct Window {
  QStringList log;
  bool allowed = false;   // the answer to the warning Replace Files
  bool folderGone = false;

  mitcad::WingPartsHost host() {
    mitcad::WingPartsHost host;
    host.unit = q("mm");
    host.mass = [](double kilograms) { return q("%1 g").arg(kilograms * 1000.0); };
    host.read = [this](const QString& structure, QJsonObject& answer, QString& error) {
      log << q("read ") + structure;
      if (structure == q("F9")) {
        error = q("Not computed.");
        return false;
      }
      answer = QJsonDocument::fromJson(QByteArray(kAnswer)).object();
      return true;
    };
    host.write = [this](const QString&, const QString& folder, bool replace, QJsonObject& answer, QString& error) {
      log << (replace ? q("replace") : q("write"));
      if (folderGone || (!replace && QFile::exists(folder + q("/Wing Structure1 R1-ROOT-L.dxf")))) {
        error = q("Refused.");
        return false;
      }
      answer = QJsonDocument::fromJson(R"json({"files": [{"name": "a"}, {"name": "b"}, {"name": "c"}, {"name": "d"}],
                                                "stale": ["old.dxf"], "warnings": ["Old files are there."]})json")
                   .object();
      return true;
    };
    host.mayReplace = [this](const QStringList& files) {
      log << q("ask ") + files.join(QLatin1Char('|'));
      return allowed;
    };
    host.chooseFolder = [](const QString& start) { return start; };
    host.nest = [this](const QString& structure, QString& done, QString&) {
      log << q("nest ") + structure;
      done = q("1 nest");
      return true;
    };
    return host;
  }
};

QStringList cells(const mitcad::WingPartsDialog& dialog, const char* table, int row) {
  QStringList texts;
  const auto* list = dialog.findChild<QTableWidget*>(q(table));
  CHECK(list != nullptr && row < list->rowCount());
  for (int column = 0; list != nullptr && row < list->rowCount() && column < list->columnCount(); ++column) {
    texts << list->item(row, column)->text().replace(QChar(0x00A0), QLatin1Char(' '));
  }
  return texts;
}

void write(const QString& path) {
  QFile file(path);
  CHECK(file.open(QIODevice::WriteOnly));
  file.write("x");
}

void listTests() {
  Window window;
  const mitcad::WingPartsDialog dialog({{q("F2"), q("Wing Structure1")}}, QString(), QString(), window.host());
  CHECK(window.log == QStringList({q("read F2")}));
  CHECK(cells(dialog, "wingPartsList", 0) ==
        QStringList({q("R1-ROOT-L"), q("Rib 1"), q("Left"), q("1"), q("No material"), q("Sheet 2 mm"), QString(),
                     QString(), q("Along the Chord"), QString(), q("DXF")}));
  CHECK(cells(dialog, "wingPartsList", 1) ==
        QStringList({q("S1-L"), q("Tube"), q("Left"), q("2"), q("Carbon Fiber"), q("Tube 12.7 \xc3\x97 1 mm"),
                     q("600 mm"), q("3.5\xc2\xb0, 0\xc2\xb0"), QString(), q("32 g"), q("STEP")}));
  CHECK(cells(dialog, "wingPartsStock", 0) == QStringList({q("No material"), q("Sheet 2 mm"), q("Along the Chord"),
                                                           q("1"), QString(), q("R1-ROOT-L")}));
  CHECK(cells(dialog, "wingPartsStock", 1) == QStringList({q("Carbon Fiber"), q("Tube 12.7 \xc3\x97 1 mm"), QString(),
                                                           q("2"), q("1200.01 mm"), q("S1-L")}));
  CHECK(dialog.findChild<QLabel*>(q("wingPartsTotal"))->text().contains(q("78 g")));
  CHECK(dialog.findChild<QLabel*>(q("wingPartsLeftOut"))->text().contains(q("Wing1")));
  // Opened without a folder: its hint and nothing else, and Export waits for
  // it. Nest… needs no folder.
  CHECK(dialog.message() == q("Choose the folder for the files."));
  CHECK(!dialog.findChild<QPushButton*>(q("wingPartsExport"))->isEnabled());
  CHECK(dialog.findChild<QPushButton*>(q("wingPartsNest"))->isEnabled());

  // In inches; a structure that cannot be read says why and writes nothing.
  mitcad::WingPartsHost inches = window.host();
  inches.unit = q("in");
  inches.nest = nullptr;
  inches.nestRefusal = q("Read-only.");
  const mitcad::WingPartsDialog other({{q("F9"), q("Broken")}, {q("F2"), q("Wing Structure1")}}, q("F2"), QString(),
                                      inches);
  CHECK(cells(other, "wingPartsList", 1).at(5).startsWith(q("Tube 0.5 \xc3\x97 ")));
  const auto* nest = other.findChild<QPushButton*>(q("wingPartsNest"));
  CHECK(!nest->isEnabled() && nest->toolTip() == q("Read-only."));
  const mitcad::WingPartsDialog broken({{q("F9"), q("Broken")}}, q("F9"), QString(), window.host());
  CHECK(broken.message() == q("Not computed.") && !broken.findChild<QPushButton*>(q("wingPartsExport"))->isEnabled());
}

void exportTests() {
  QTemporaryDir folder;
  Window window;
  mitcad::WingPartsDialog dialog({{q("F2"), q("Wing Structure1")}}, q("F2"), folder.path(), window.host());
  // With a folder nothing is asked: a part without a material and a body left
  // out are told in their own places.
  CHECK(dialog.message().isEmpty() && dialog.findChild<QPushButton*>(q("wingPartsExport"))->isEnabled());
  window.log.clear();
  dialog.exportParts();
  CHECK(window.log == QStringList({q("write")}) && dialog.exportedFolder() == folder.path());
  CHECK(dialog.message().startsWith(q("4 ")) && dialog.message().contains(q("Old files are there.")));

  // Files that are there: asked first, and only about those written over, not
  // another structure's.
  write(folder.filePath(q("Wing Structure1 R1-ROOT-L.dxf")));
  write(folder.filePath(q("Wing Structure1 Parts.csv")));
  write(folder.filePath(q("Wing Structure2 R1-ROOT-L.dxf")));
  write(folder.filePath(q("Notes.txt")));
  window.log.clear();
  dialog.exportParts();
  const QString asked = q("ask Wing Structure1 Parts.csv|Wing Structure1 R1-ROOT-L.dxf");
  CHECK(window.log == QStringList({q("write"), asked}) && dialog.message().isEmpty());
  window.allowed = true;
  window.log.clear();
  dialog.exportParts();
  CHECK(window.log == QStringList({q("write"), asked, q("replace")}) && dialog.message().startsWith(q("4 ")));

  // A refusal of another kind is told as an error.
  QTemporaryDir empty;
  auto* field = dialog.findChild<QLineEdit*>(q("wingPartsFolder"));
  field->setText(empty.path());
  window.folderGone = true;
  window.log.clear();
  dialog.exportParts();
  CHECK(window.log == QStringList({q("write")}) && dialog.message() == q("Refused."));
  const auto* message = dialog.findChild<QLabel*>(q("wingPartsMessage"));
  const QString error = mitcad::noticeColor(mitcad::NoticeLevel::Error, dialog.palette()).name();
  CHECK(message->styleSheet().contains(error));

  // Without a folder: a hint, no error, and Export off with the reason, until
  // there is one again.
  const auto* exports = dialog.findChild<QPushButton*>(q("wingPartsExport"));
  const QString does = exports->toolTip();
  field->setText(q("  "));
  window.log.clear();
  dialog.exportParts();
  CHECK(window.log.isEmpty() && !exports->isEnabled() && exports->toolTip() != does);
  CHECK(!dialog.message().isEmpty() && dialog.message() != q("Refused.") && !message->styleSheet().contains(error));
  field->setText(empty.path());
  CHECK(exports->isEnabled() && exports->toolTip() == does && dialog.message().isEmpty());

  dialog.nestParts();
  CHECK(window.log == QStringList({q("nest F2")}) && dialog.message() == q("1 nest"));

  CHECK(mitcad::WingPartsDialog::filesText({q("a"), q("b")}) == q("a, b"));
  CHECK(mitcad::WingPartsDialog::filesText({q("a"), q("b"), q("c"), q("d"), q("e"), q("f"), q("g")})
            .startsWith(q("a, b, c, d, e and 2")));
}

} // namespace

int wingPartsDialogTests() {
  failures = 0;
  listTests();
  exportTests();
  if (failures == 0) {
    std::printf("wing parts dialog tests passed\n");
  }
  return failures;
}
MITCAD_UNIT_TEST(wingPartsDialogTests);
