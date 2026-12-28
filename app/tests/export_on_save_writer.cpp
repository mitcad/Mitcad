// SPDX-License-Identifier: MIT
// Export on Save's files in the background (mitcad#7241,
// files/ExportOnSaveWriter) with the real kernel: a save returns while its
// file is held back on the writer's thread, the design is edited meanwhile,
// and the file has the state that was saved. Two quick saves: the one that
// runs ends, and the newest state is written once after it, known as this
// design's. A save that changed nothing starts nothing. A run given up
// leaves the older file, and a writer let go goes by itself.
//
// The writer's thread is held at a gate, not for a time: the test goes on
// when it is there, however slow the machine is.
#include "bundled_test.hpp"
#include "files/ExportOnSaveWriter.hpp"
#include "framework/Json.hpp"
#include "mitcad_bridge/lib.h"

#include <cstdio>
#include <exception>
#include <functional>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QEventLoop>
#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QSemaphore>
#include <QString>
#include <QTemporaryDir>
#include <QTimer>

namespace {

int failures = 0;

void check(bool ok, const char* message) {
  if (!ok) {
    std::fprintf(stderr, "export_on_save_writer: %s\n", message);
    ++failures;
  }
}

QString text(const char* words) { return QString::fromUtf8(words); }

QJsonObject run(mitcad::Document& document, const QJsonObject& command) {
  return mitcad::parseObject(document.command(mitcad::rustStr(mitcad::compactJson(command))));
}

void addBox(mitcad::Document& document, double x) {
  run(document,
      QJsonObject{{text("cmd"), text("add_feature")},
                  {text("def"), QJsonObject{{text("type"), text("box")},
                                            {text("plane"), text("xy")},
                                            {text("corner"), QJsonArray{x, 0.0}},
                                            {text("length"), 10},
                                            {text("width"), 10},
                                            {text("height"), 10},
                                            {text("operation"), text("new_body")}}}});
}

// The triangles of a binary STL file: 12 for each box.
int triangles(const QString& path) {
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    return -1;
  }
  const QByteArray data = file.readAll();
  if (data.size() < 84) {
    return -1;
  }
  const auto byte = [&data](qsizetype at) { return static_cast<int>(static_cast<unsigned char>(data.at(at))); };
  return byte(80) | (byte(81) << 8) | (byte(82) << 16);
}

QByteArray content(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

// The event loop until `done`; the ctest's own limit ends one that never is.
void waitUntil(const std::function<bool()>& done) {
  QEventLoop loop;
  QTimer timer;
  QObject::connect(&timer, &QTimer::timeout, &loop, [&] {
    if (done()) {
      loop.quit();
    }
  });
  timer.start(5);
  loop.exec();
}

QString statusOf(const QJsonObject& answer) {
  return answer.value(text("files")).toArray().at(0).toObject().value(text("status")).toString();
}

void savesInTheBackground() {
  QTemporaryDir folder;
  check(folder.isValid(), "temporary folder");
  const QString design = QDir(folder.path()).filePath(text("Bracket.mitcad"));
  const QString stl = QDir(folder.path()).filePath(text("Bracket.stl"));
  rust::Box<mitcad::Document> document = mitcad::new_document();
  addBox(*document, 0.0);
  check(!document->exports_on_save(), "off in a new design");
  run(*document, QJsonObject{{text("cmd"), text("set_export_on_save")},
                             {text("formats"), QJsonObject{{text("stl"), QJsonObject()}}}});
  check(document->exports_on_save(), "on once a format is ticked");

  // What the window keeps in its settings.
  QJsonObject written;
  std::vector<QJsonObject> answers;
  mitcad::ExportOnSaveWriter writer([&written](const QString&) { return written; });
  QObject::connect(&writer, &mitcad::ExportOnSaveWriter::finished, &writer,
                   [&](const QString& saved, const QJsonObject& answer) {
                     check(saved == design, "the answer names its design");
                     answers.push_back(answer);
                     const QJsonObject file = answer.value(text("files")).toArray().at(0).toObject();
                     if (statusOf(answer) == text("written")) {
                       written.insert(text("stl"),
                                      QJsonObject{{text("path"), file.value(text("path"))},
                                                  {text("sha256"), file.value(text("sha256"))},
                                                  {text("signature"), file.value(text("signature"))}});
                     }
                   });
  QSemaphore gate;
  writer.setBeforeRun([&gate] { gate.acquire(); });

  // 1. The save is over while its file is held back; the design is edited.
  writer.write(*document, design, {});
  check(writer.running() && answers.empty() && !QFile::exists(stl), "the save does not wait for its file");
  addBox(*document, 20.0);
  // 2. Saved again, twice: the newest state waits, once.
  writer.write(*document, design, {});
  addBox(*document, 40.0);
  writer.write(*document, design, {});
  check(answers.empty(), "the later saves wait for the first");
  gate.release();
  waitUntil([&answers] { return answers.size() == 1; });
  check(statusOf(answers[0]) == text("written"), "the first save's file written");
  check(triangles(stl) == 12, "the file has the state that was saved, not the edit after it");
  check(writer.running(), "the newest state's turn");
  gate.release();
  waitUntil([&writer] { return !writer.running(); });
  check(answers.size() == 2, "the state between was not written");
  check(statusOf(answers.back()) == text("written"), "the file of the save before is this design's own");
  check(triangles(stl) == 36, "the newest saved state");

  // 3. Nothing changed: nothing runs, so nothing waits at the gate.
  const QByteArray last = content(stl);
  writer.write(*document, design, {});
  check(!writer.running() && answers.size() == 2, "a save that changed nothing");

  // 4. Given up: the older file stays, whole.
  addBox(*document, 60.0);
  writer.write(*document, design, {});
  addBox(*document, 80.0);
  writer.write(*document, design, {});
  writer.stop();
  gate.release();
  waitUntil([&writer] { return !writer.running(); });
  check(answers.size() == 3 && statusOf(answers.back()) == text("stopped"), "the run given up says so");
  check(content(stl) == last, "the older file stays");
  check(QDir(folder.path()).entryList(QDir::AllEntries | QDir::Hidden | QDir::NoDotAndDotDot) ==
            QStringList{text("Bracket.stl")},
        "nothing else is left in the folder");

  // 5. A file of somebody else waits for the user's word, and has then the
  // state that was saved.
  written = QJsonObject();
  writer.write(*document, design, {});
  addBox(*document, 100.0);
  gate.release();
  waitUntil([&writer] { return !writer.running(); });
  check(statusOf(answers.back()) == text("foreign") && content(stl) == last, "a file of somebody else stays");
  check(!writer.replaceForeign(text("another design")), "the word is for its own design");
  check(writer.replaceForeign(design), "the saved state is still there");
  gate.release();
  waitUntil([&writer] { return !writer.running(); });
  check(statusOf(answers.back()) == text("written") && triangles(stl) == 60, "replaced with the saved state");
}

void letGoWithoutWaiting() {
  QTemporaryDir folder;
  check(folder.isValid(), "temporary folder");
  const QString design = QDir(folder.path()).filePath(text("Bracket.mitcad"));
  rust::Box<mitcad::Document> document = mitcad::new_document();
  addBox(*document, 0.0);
  run(*document, QJsonObject{{text("cmd"), text("set_export_on_save")},
                             {text("formats"), QJsonObject{{text("stl"), QJsonObject()}}}});
  QSemaphore gate;
  int told = 0;
  QPointer<mitcad::ExportOnSaveWriter> writer = new mitcad::ExportOnSaveWriter(mitcad::ExportOnSaveWriter::Written());
  QObject::connect(writer, &mitcad::ExportOnSaveWriter::finished, writer, [&told] { ++told; });
  writer->setBeforeRun([&gate] { gate.acquire(); });
  writer->write(*document, design, {});
  // Returns though the thread is still held.
  writer->letGo();
  check(writer != nullptr, "the writer stays while its thread runs");
  gate.release();
  waitUntil([&writer] { return writer.isNull(); });
  check(told == 0, "nothing is told after the window went");
  check(!QFile::exists(QDir(folder.path()).filePath(text("Bracket.stl"))), "nothing was written");
}

} // namespace

MITCAD_BUNDLED_TEST(export_on_save_writer) {
  static int argc = 1;
  static char name[] = "export_on_save_writer";
  static char* argv[] = {name, nullptr};
  const QCoreApplication application(argc, argv);
  try {
    savesInTheBackground();
    letGoWithoutWaiting();
  } catch (const std::exception& e) {
    std::fprintf(stderr, "export_on_save_writer: %s\n", e.what());
    ++failures;
  }
  return failures == 0 ? 0 : 1;
}
