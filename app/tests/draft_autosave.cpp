// SPDX-License-Identifier: MIT
// The autosave keeps a drawing's 2D drafting (mitcad#5229): a design whose
// drawing holds 1000 entities read from a DXF file, one of them edited
// after the last save, is autosaved as the app does it (the idle document's
// to_json published by publishAutosave), its snapshot found after the app
// stopped through the session's metadata, as Recovery's findRecoverable
// finds it (the design file it names, its size and digest), and read back
// as MainWindow::restoreRecovered reads it (load_document): the drawing has
// every entity, the edit made after the save and its constraint. The
// model's side, with the reported size of 100 000 entities, is tested in
// core/model-tests/api/src/drafting_recover_5229_tests.rs.
#include "bundled_test.hpp"
#include "files/Autosave.hpp"
#include "framework/Json.hpp"
#include "mitcad_bridge/lib.h"

#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryDir>
#include <QUuid>

#include <cstdio>
#include <exception>

namespace {

constexpr int kEntities = 1000;

int failures = 0;

void check(bool ok, const char* message) {
  if (!ok) {
    std::fprintf(stderr, "draft_autosave: %s\n", message);
    ++failures;
  }
}

// An ASCII DXF drawing of `count` lines in millimetres, rows of 100 lines,
// each row 10 mm above the one before.
QByteArray linesDrawing(int count) {
  QByteArray out;
  out.reserve(static_cast<qsizetype>(count) * 64 + 256);
  out += "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n";
  for (int i = 0; i < count; ++i) {
    const QByteArray x = QByteArray::number((i % 100) * 20);
    const QByteArray y = QByteArray::number((i / 100) * 10);
    const QByteArray end = QByteArray::number((i % 100) * 20 + 15);
    out += "0\nLINE\n8\n0\n10\n" + x + "\n20\n" + y + "\n11\n" + end + "\n21\n" + y + "\n";
  }
  out += "0\nENDSEC\n0\nEOF\n";
  return out;
}

QByteArray readFile(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

QJsonObject run(mitcad::Document& document, const QJsonObject& command) {
  return mitcad::parseObject(document.command(mitcad::rustStr(mitcad::compactJson(command))));
}

QJsonObject ask(const mitcad::Document& document, const QJsonObject& query) {
  return mitcad::parseObject(document.query(mitcad::rustStr(mitcad::compactJson(query))));
}

// The first page of the model space of D1, one entity long, with its total.
QJsonObject firstEntity(const mitcad::Document& document) {
  return ask(document,
             QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_query")},
                         {QStringLiteral("drawing"), QStringLiteral("D1")},
                         {QStringLiteral("window"), QJsonArray{QJsonArray{-1.0e7, -1.0e7}, QJsonArray{1.0e7, 1.0e7}}},
                         {QStringLiteral("crossing"), true},
                         {QStringLiteral("limit"), 1}});
}

QJsonValue colorOf(const mitcad::Document& document, const QJsonValue& handle) {
  return ask(document, QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_properties")},
                                   {QStringLiteral("drawing"), QStringLiteral("D1")},
                                   {QStringLiteral("handles"), QJsonArray{handle}}})
      .value(QStringLiteral("color"));
}

void autosaveKeepsDrafting() {
  QTemporaryDir folder;
  check(folder.isValid(), "temporary folder");
  const QDir dir(folder.path());
  const QString dxf = dir.filePath(QStringLiteral("plan.dxf"));
  {
    QFile file(dxf);
    check(file.open(QIODevice::WriteOnly) && file.write(linesDrawing(kEntities)) > 0, "the DXF file written");
  }
  rust::Box<mitcad::Document> document = mitcad::new_document();
  run(*document, QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_import_dxf")},
                             {QStringLiteral("path"), dxf}});
  const QJsonObject page = firstEntity(*document);
  check(page.value(QStringLiteral("total")).toInt() == kEntities, "every entity read");
  const QJsonValue handle =
      page.value(QStringLiteral("entities")).toArray().at(0).toObject().value(QStringLiteral("handle"));
  run(*document, QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_add_constraint")},
                             {QStringLiteral("drawing"), QStringLiteral("D1")},
                             {QStringLiteral("kind"), QStringLiteral("horizontal")},
                             {QStringLiteral("refs"), QJsonArray{QJsonObject{{QStringLiteral("entity"), handle}}}}});
  // The last save, then an edit after it.
  const rust::String saved = document->to_json();
  run(*document, QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_set_properties")},
                             {QStringLiteral("drawing"), QStringLiteral("D1")},
                             {QStringLiteral("handles"), QJsonArray{handle}},
                             {QStringLiteral("color"), 1}});
  const QJsonValue edited = colorOf(*document, handle);

  // The autosave as MainWindowAutosave.cpp writes it.
  const rust::String json = document->to_json();
  const QByteArray data(json.data(), static_cast<qsizetype>(json.size()));
  const QString session = QUuid::createUuid().toString(QUuid::WithoutBraces);
  const QJsonObject about{{QStringLiteral("format"), QStringLiteral("mitcad-autosave")},
                          {QStringLiteral("session"), session},
                          {QStringLiteral("document"), QStringLiteral("plan")}};
  QString error;
  check(mitcad::publishAutosave(folder.path(), session, data, about, error), "the autosave published");

  // The app stopped: the snapshot the session's metadata names, whole.
  const QJsonObject metadata =
      QJsonDocument::fromJson(readFile(dir.filePath(session + QStringLiteral(".json")))).object();
  const QString design = metadata.value(QStringLiteral("project")).toString();
  check(mitcad::validAutosaveDesign(session, design, metadata.value(QStringLiteral("version")).toInt()),
        "the metadata names the session's snapshot");
  const QByteArray text = readFile(dir.filePath(design));
  check(text == data, "the autosaved bytes are the snapshot's");
  check(text.size() == metadata.value(QStringLiteral("size")).toInteger() &&
            mitcad::fileDigest(text) == metadata.value(QStringLiteral("digest")).toString(),
        "the snapshot is as it was written");

  // Read back as restoreRecovered reads it.
  rust::Box<mitcad::Document> recovered = mitcad::load_document(mitcad::rustStr(text));
  check(firstEntity(*recovered).value(QStringLiteral("total")).toInt() == kEntities,
        "the recovered drawing has every entity");
  check(colorOf(*recovered, handle) == edited, "the edit after the last save is recovered");
  const QJsonObject constraints =
      ask(*recovered, QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_constraints")},
                                  {QStringLiteral("drawing"), QStringLiteral("D1")}});
  check(constraints.value(QStringLiteral("constraints")).toArray().size() == 1,
        "the drawing's constraint is recovered");
  rust::Box<mitcad::Document> last = mitcad::load_document(rust::Str(saved.data(), saved.size()));
  check(colorOf(*last, handle) != edited, "the last save has no edit: the autosave is newer");
  mitcad::removeSessionFiles(folder.path(), session);
}

} // namespace

MITCAD_BUNDLED_TEST(draft_autosave) {
  try {
    autosaveKeepsDrafting();
  } catch (const std::exception& e) {
    std::fprintf(stderr, "draft_autosave: %s\n", e.what());
    ++failures;
  }
  return failures == 0 ? 0 : 1;
}
