// SPDX-License-Identifier: MIT
// Manufacturing Check's Cancel (mitcad#7292) as the window's job has it: a
// block with 200 holes is checked on another thread by each method, the job
// cancelled soon after it began, a little later and later still. The check
// ends within a second of the request, rejected, and the design is asked
// again as before.
#include <chrono>
#include <cstdio>
#include <exception>
#include <string>
#include <thread>

#include <QByteArray>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

#include "bundled_test.hpp"
#include "framework/Json.hpp"
#include "framework/ModelWorker.hpp"
#include "mitcad/io/mesh.hpp"
#include "test_time_scale.hpp"

namespace {

using namespace mitcad;
using Clock = std::chrono::steady_clock;

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "manufacturing_check_cancel: %s\n", qUtf8Printable(what));
    ++failures;
  }
}

QJsonObject add(Document& document, const char* definition) {
  const QByteArray command = QByteArrayLiteral(R"({"cmd": "add_feature", "def": )") + definition + '}';
  const rust::String answer = document.command(rustStr(command));
  return parseObject(answer);
}

// A block of 200 x 100 x 12 with 20 x 10 holes of 3 mm.
void build(Document& document) {
  add(document, R"({"type": "box", "plane": "xy", "corner": [0, 0], "length": 200, "width": 100, "height": 12,
                    "operation": "new_body"})");
  add(document, R"({"type": "cylinder", "plane": "xy", "center": [5, 5], "diameter": 3, "height": 12,
                    "operation": "cut"})");
  add(document, R"({"type": "rectangular_pattern", "objects": {"type": "features", "features": ["F2"]},
                    "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 20, "distance": 10},
                    "direction2": {"axis": {"type": "origin", "axis": "y"}, "quantity": 10, "distance": 10},
                    "distance_type": "spacing", "compute": "identical"})");
}

QByteArray query(const char* method, const char* limit) {
  return QByteArrayLiteral(R"({"query": "manufacturing_check", "method": ")") + method +
         QByteArrayLiteral(R"(", "limits": )") + limit + '}';
}

// The check of a method cancelled `after` its beginning; false when it was
// done before.
bool cancelled(Document& document, const char* method, const char* limit, std::chrono::milliseconds after) {
  ModelJob job;
  bool rejected = false;
  Clock::time_point ended;
  const QByteArray asked = query(method, limit);
  std::thread work([&] {
    const AttachedJob attached(document, job);
    try {
      const rust::String answer = document.query(rustStr(asked));
      (void)answer;
    } catch (const std::exception&) {
      rejected = true;
    }
    ended = Clock::now();
  });
  std::this_thread::sleep_for(after);
  const Clock::time_point asking = Clock::now();
  job.control().cancel();
  work.join();
  if (!rejected) {
    return false;
  }
  const double took = std::chrono::duration<double>(ended - asking).count();
  check(test_time::within(took, 1.0, "the check's end after Cancel"),
        QStringLiteral("%1 cancelled after %2 ms").arg(QString::fromLatin1(method)).arg(after.count()));
  return true;
}

void run() {
  rust::Box<Document> document = new_document();
  build(*document);
  struct Method {
    const char* name;
    const char* limit; // one of its own, so that no answer is a kept one
  };
  for (const Method& method : {Method{"Milling", R"({"hole_depth_ratio": 9})"},
                               Method{"3D Printing", R"({"bed_height_ratio": 7})"},
                               Method{"Injection Molding", R"({"sink_ratio": 1.4})"}}) {
    int stopped = 0;
    for (const int after : {5, 150, 500}) {
      stopped += cancelled(*document, method.name, method.limit, std::chrono::milliseconds(after)) ? 1 : 0;
    }
    check(stopped > 0, QStringLiteral("%1 was never stopped").arg(QString::fromLatin1(method.name)));
    // Asked again without a cancel: the whole answer.
    const QByteArray asked = query(method.name, method.limit);
    const QJsonObject answer = parseObject(document->query(rustStr(asked)));
    const QJsonObject part = answer.value(QStringLiteral("components")).toArray().at(0).toObject();
    const QString status = part.value(QStringLiteral("status")).toString();
    check(status == QStringLiteral("no_problems") || status == QStringLiteral("findings"),
          QStringLiteral("%1 afterwards: %2").arg(QString::fromLatin1(method.name), status));
  }
}

} // namespace

MITCAD_BUNDLED_TEST(manufacturing_check_cancel) {
  try {
    run();
  } catch (const std::exception& e) {
    std::fprintf(stderr, "manufacturing_check_cancel: refused: %s\n", e.what());
    ++failures;
  }
  // The faces a cancelled meshing gave up end before the process does.
  for (int i = 0; i < 4000 && mitcad::io::abandoned_faces() > 0; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("manufacturing check cancelled: all checks passed\n");
  return 0;
}
