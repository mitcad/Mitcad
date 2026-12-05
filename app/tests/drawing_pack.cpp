// SPDX-License-Identifier: MIT
// File › Project › Export Drawing Pack… (mitcad#3493) without the model: the
// dialog with a window of the test's own (DrawingPackHost) that answers two
// designs' pack_items, names the files as pack_file_names does (a name
// taken twice in the pack or already in the folder waits for a choice) and
// writes them, failing a Flat Pattern the first time. A design checked is
// read once, with its own STEP, drawings and Flat Patterns checked; a
// drawing the sheet does not have offers no box; Export waits for the
// taken name's choice; one design's failure does not stop the other's
// files; Retry Failed writes the failed file alone, never a written one;
// the choices made stay with their files. The item rules of
// files/DrawingPackItems: the faces picked on a body, a component and the
// design, the stems they take, the files' extensions.
#include "UnitTests.hpp"
#include "files/DrawingPackDialog.hpp"
#include "files/DrawingPackItems.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSet>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_pack.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

QJsonObject json(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

// The plate (part number PL-100, one body, one drawing) and the sheet (a
// sheet-metal body, no drawing), as pack_items answers them.
const char* kPlate = R"json({"name": "plate", "stem": "PL-100", "units": "mm", "rows": [
  {"row": "design", "name": "plate", "stem": "PL-100", "component": "C0",
   "step": {"kind": "step", "stem": "PL-100"}, "3mf": {"kind": "3mf", "stem": "PL-100"},
   "drawings": [{"kind": "drawing", "drawing": "D1", "name": "Drawing1", "stem": "PL-100"}],
   "flat_patterns": [], "notes": {"flat_patterns": "the design has no sheet-metal body"}},
  {"row": "body", "body": "F2.b0", "name": "Body1", "stem": "PL-100", "component": "C0",
   "step": {"kind": "step", "bodies": ["F2.b0"], "stem": "PL-100"},
   "3mf": {"kind": "3mf", "bodies": ["F2.b0"], "stem": "PL-100"}, "drawings": [], "flat_patterns": [],
   "face_stem": "PL-100 face", "notes": {"flat_patterns": "the body is not sheet metal"}}]})json";

const char* kSheet = R"json({"name": "sheet", "stem": "sheet", "units": "mm", "rows": [
  {"row": "design", "name": "sheet", "stem": "sheet", "component": "C0",
   "step": {"kind": "step", "stem": "sheet"}, "3mf": {"kind": "3mf", "stem": "sheet"}, "drawings": [],
   "flat_patterns": [{"kind": "flat_dxf", "body": "F3.b0", "name": "Body1", "stem": "sheet"}],
   "notes": {"drawings": "the design has no drawings"}}]})json";

// The window of the test: what it was asked, and how it names and writes.
struct Window {
  QStringList read;
  QStringList written; // the names each write was given
  int writes = 0;
  bool failFlat = true;
  QSet<QString> inFolder{QStringLiteral("PL-100.pdf")};

  mitcad::DrawingPackHost host() {
    mitcad::DrawingPackHost host;
    host.versions = [](const QString&) { return QVector<mitcad::DrawingPackVersion>(); };
    host.read = [this](const QString& path, const QString& version, QJsonObject& survey, QString&) {
      read << QStringLiteral("%1@%2").arg(path, version);
      survey = json(path == QStringLiteral("plate.mitcad") ? kPlate : kSheet);
      return true;
    };
    // pack_file_names without the prefix: <stem>.<extension>.
    host.name = [this](QVector<mitcad::pack::Output>& outputs, const QString&, const QString&, const QString&) {
      QSet<QString> claimed;
      int unresolved = 0;
      for (mitcad::pack::Output& output : outputs) {
        if (output.state == mitcad::pack::Output::State::Written) {
          continue;
        }
        const QString stem = output.item.value(QStringLiteral("stem")).toString();
        const QString extension = mitcad::pack::extensionOf(output.item);
        output.name = stem + QLatin1Char('.') + extension;
        output.conflict = claimed.contains(output.name)  ? QStringLiteral("duplicate")
                          : inFolder.contains(output.name) ? QStringLiteral("exists")
                                                           : QString();
        output.write = output.conflict.isEmpty();
        if (!output.conflict.isEmpty()) {
          if (output.resolution == QStringLiteral("number")) {
            output.name = QStringLiteral("%1 (2).%2").arg(stem, extension);
            output.write = true;
          } else if (output.resolution != QStringLiteral("skip")) {
            ++unresolved;
          }
        }
        if (output.write) {
          claimed.insert(output.name);
        }
      }
      return unresolved;
    };
    host.write = [this](const QString&, const QString&, QVector<mitcad::pack::Output*>& outputs, const QString&,
                        const mitcad::pack::Options&) {
      ++writes;
      for (mitcad::pack::Output* output : outputs) {
        if (!output->write) {
          output->state = mitcad::pack::Output::State::Skipped;
          continue;
        }
        written << output->name;
        if (failFlat && output->item.value(QStringLiteral("kind")).toString() == QStringLiteral("flat_dxf")) {
          output->state = mitcad::pack::Output::State::Failed;
          output->error = QStringLiteral("the Flat Pattern of Body1 is invalid");
        } else {
          output->state = mitcad::pack::Output::State::Written;
        }
      }
      return true;
    };
    return host;
  }
};

QStringList names(const QVector<mitcad::pack::Output>& outputs) {
  QStringList shown;
  for (const mitcad::pack::Output& output : outputs) {
    shown << output.name;
  }
  return shown;
}

int indexOf(const QVector<mitcad::pack::Output>& outputs, const QString& name) {
  for (int i = 0; i < static_cast<int>(outputs.size()); ++i) {
    if (outputs.at(i).name == name) {
      return i;
    }
  }
  return -1;
}

void aPackIsChosenNamedWrittenAndRetried() {
  QTemporaryDir folder;
  Window window;
  mitcad::DrawingPackDialog dialog(QStringLiteral("Workshop"),
                                   {{QStringLiteral("plate.mitcad"), false}, {QStringLiteral("sheet.mitcad"), true}},
                                   {}, folder.path(), QStringLiteral("20261205-1430"), window.host());
  CHECK(!dialog.exportEnabled());
  CHECK(window.read.isEmpty());

  // The plate checked: read once; its STEP and its drawing to start with;
  // the drawing's name is in the folder, so Export waits.
  dialog.includeDesign(QStringLiteral("plate.mitcad"), true);
  CHECK(window.read == QStringList({QStringLiteral("plate.mitcad@")}));
  CHECK(names(dialog.outputs()) == QStringList({QStringLiteral("PL-100.step"), QStringLiteral("PL-100.pdf")}));
  CHECK(!dialog.exportEnabled());
  CHECK(dialog.message().contains(QStringLiteral("taken")));
  // Its body's STEP too: the same name twice.
  CHECK(dialog.checkKind(QStringLiteral("plate.mitcad"), QStringLiteral("F2.b0"), mitcad::pack::Kind::Step, true));
  CHECK(dialog.outputs().size() == 3);
  CHECK(dialog.outputs().at(2).conflict == QStringLiteral("duplicate"));
  // Faces: none picked, no box to check.
  CHECK(!dialog.checkKind(QStringLiteral("plate.mitcad"), QStringLiteral("design"), mitcad::pack::Kind::Faces, true));
  dialog.resolve(1, QStringLiteral("number"));
  dialog.resolve(2, QStringLiteral("skip"));
  QCoreApplication::processEvents();
  CHECK(dialog.outputs().at(1).name == QStringLiteral("PL-100 (2).pdf"));
  CHECK(!dialog.outputs().at(2).write);
  CHECK(dialog.exportEnabled());

  // The sheet: its Flat Pattern; it has no drawing to check.
  dialog.includeDesign(QStringLiteral("sheet.mitcad"), true);
  CHECK(!dialog.checkKind(QStringLiteral("sheet.mitcad"), QStringLiteral("design"), mitcad::pack::Kind::Drawings,
                          true));
  CHECK(indexOf(dialog.outputs(), QStringLiteral("sheet.dxf")) >= 0);
  // The choices made stay with their files.
  CHECK(dialog.outputs().at(1).resolution == QStringLiteral("number"));
  // Open with unsaved changes: said.
  CHECK(dialog.message().contains(QStringLiteral("sheet.mitcad")));

  // Export: the plate's files, then the sheet's, whose Flat Pattern fails.
  dialog.exportPack();
  CHECK(window.writes == 2);
  const int flat = indexOf(dialog.outputs(), QStringLiteral("sheet.dxf"));
  CHECK(flat >= 0 && dialog.outputs().at(flat).state == mitcad::pack::Output::State::Failed);
  CHECK(dialog.outputs().at(0).state == mitcad::pack::Output::State::Written);
  CHECK(dialog.outputs().at(2).state == mitcad::pack::Output::State::Skipped);
  CHECK(!dialog.exportEnabled());
  CHECK(dialog.message().contains(QStringLiteral("failed")));

  // Retry Failed: the Flat Pattern alone.
  window.failFlat = false;
  window.written.clear();
  dialog.retryFailed();
  CHECK(window.writes == 3);
  CHECK(window.written == QStringList({QStringLiteral("sheet.dxf")}));
  CHECK(flat >= 0 && dialog.outputs().at(flat).state == mitcad::pack::Output::State::Written);
  CHECK(window.read.size() == 2);
}

void theItemsOfARowAndTheirFiles() {
  using mitcad::pack::Kind;
  const QJsonObject plate = json(kPlate);
  const QJsonArray rows = plate.value(QStringLiteral("rows")).toArray();
  const QJsonObject design = rows.at(0).toObject();
  const QJsonObject body = rows.at(1).toObject();
  const QVector<mitcad::pack::PickedFace> faces{
      {QStringLiteral("plate.mitcad"), QStringLiteral("F2.b0"), QStringLiteral("F2:top"), QString()},
      {QStringLiteral("plate.mitcad"), QStringLiteral("F9.b0"), QStringLiteral("F9:top"), QStringLiteral("O1")}};
  // The design's faces: all; a body's: its own, named after its row.
  CHECK(mitcad::pack::itemsOf(design, Kind::Faces, rows, faces).size() == 2);
  const QJsonArray own = mitcad::pack::itemsOf(body, Kind::Faces, rows, faces);
  CHECK(own.size() == 1);
  CHECK(own.at(0).toObject().value(QStringLiteral("stem")).toString() == QStringLiteral("PL-100 face"));
  CHECK(own.at(0).toObject().value(QStringLiteral("kind")).toString() == QStringLiteral("face_dxf"));
  CHECK(mitcad::pack::extensionOf(own.at(0).toObject()) == QStringLiteral("dxf"));
  CHECK(mitcad::pack::extensionOf(design.value(QStringLiteral("drawings")).toArray().at(0).toObject()) ==
        QStringLiteral("pdf"));
  // What a row does not offer, and why.
  CHECK(mitcad::pack::itemsOf(design, Kind::FlatPatterns, rows, faces).isEmpty());
  CHECK(mitcad::pack::noteOf(design, Kind::FlatPatterns) == QStringLiteral("the design has no sheet-metal body"));
  CHECK(mitcad::pack::noteOf(design, Kind::Step).isEmpty());
  // A plan's picks (mitcad-cli pack): the design's STEP and its body's 3MF.
  const QJsonArray picks{QJsonObject{{QStringLiteral("row"), QStringLiteral("design")},
                                     {QStringLiteral("items"), QJsonArray{QStringLiteral("step")}}},
                         QJsonObject{{QStringLiteral("row"), QStringLiteral("F2.b0")},
                                     {QStringLiteral("items"), QJsonArray{QStringLiteral("3mf")}}}};
  const QVector<mitcad::pack::Output> outputs =
      mitcad::pack::outputsOf(QStringLiteral("parts/plate.mitcad"), QString(), plate, picks, faces);
  CHECK(outputs.size() == 2);
  CHECK(outputs.at(0).from == QStringLiteral("plate.mitcad: plate (step)"));
  CHECK(outputs.at(1).item.value(QStringLiteral("bodies")).toArray().size() == 1);
  CHECK(mitcad::pack::stamp(QDateTime(QDate(2026, 12, 5), QTime(14, 30))) == QStringLiteral("20261205-1430"));
}

} // namespace

int drawingPackTests() {
  failures = 0;
  aPackIsChosenNamedWrittenAndRetried();
  theItemsOfARowAndTheirFiles();
  return failures;
}

MITCAD_UNIT_TEST(drawingPackTests);
