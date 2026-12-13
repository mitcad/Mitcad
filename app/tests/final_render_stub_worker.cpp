// SPDX-License-Identifier: MIT
// A stand-in for the render worker's batch mode (mitcad-render --batch
// <job> --control) for tests/final_render_exit.cpp (mitcad#4556): it says
// "hello" in the worker's protocol version and "done" at once, then stays
// for the job's `stub.linger_ms` before it exits with `stub.exit`, as a
// worker that has written its image and is still ending. It keeps the job
// file open all the while, as the worker did before mitcad#4556: on Windows
// nothing can replace that file until this process is gone. Like the
// worker on Linux, whose stdin reader holds its teardown, it does not end
// before its stdin ends. It writes "started", "stdin ended" and, just
// before it exits, "exiting" to the `stub.log` file.
#include <algorithm>
#include <cstddef>
#include <cstdio>

#include <QByteArray>
#include <QCoreApplication>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>
#include <QThread>

#include "render/RenderProtocol.hpp"

namespace {

void emitEvent(const QJsonObject& event) {
  const QByteArray line = QJsonDocument(event).toJson(QJsonDocument::Compact);
  std::fwrite(line.constData(), 1, static_cast<std::size_t>(line.size()), stdout);
  std::fputc('\n', stdout);
  std::fflush(stdout);
}

void note(const QString& path, const char* text) {
  QFile log(path);
  if (log.open(QIODevice::WriteOnly | QIODevice::Append)) {
    log.write(text);
    log.write("\n");
  }
}

} // namespace

int main(int argc, char* argv[]) {
  QCoreApplication app(argc, argv);
  const QStringList arguments = QCoreApplication::arguments();
  const qsizetype at = arguments.indexOf(QStringLiteral("--batch"));
  emitEvent({{QStringLiteral("event"), QStringLiteral("hello")},
             {QStringLiteral("protocol"), static_cast<int>(mitcad::render::kProtocolVersion)},
             {QStringLiteral("mode"), QStringLiteral("batch")}});
  QFile job(at >= 0 && at + 1 < arguments.size() ? arguments.at(at + 1) : QString());
  if (!job.open(QIODevice::ReadOnly)) {
    emitEvent({{QStringLiteral("event"), QStringLiteral("error")},
               {QStringLiteral("message"), QStringLiteral("cannot read the render job")}});
    return 2;
  }
  // Read, and left open until the end on purpose.
  const QJsonObject spec = QJsonDocument::fromJson(job.readAll()).object();
  const QJsonObject stub = spec.value(QStringLiteral("stub")).toObject();
  const QString log = stub.value(QStringLiteral("log")).toString();
  note(log, "started");
  emitEvent({{QStringLiteral("event"), QStringLiteral("done")},
             {QStringLiteral("path"),
              spec.value(QStringLiteral("output")).toObject().value(QStringLiteral("path")).toString()},
             {QStringLiteral("size"), QJsonArray{4, 3}},
             {QStringLiteral("samples"), 1},
             {QStringLiteral("seconds"), 0.01}});
  // As the worker on Linux, it cannot end before its stdin ends: the
  // application closes it at "done".
  while (std::fgetc(stdin) != EOF) {
  }
  note(log, "stdin ended");
  QThread::msleep(static_cast<unsigned long>(std::max(0, stub.value(QStringLiteral("linger_ms")).toInt())));
  note(log, "exiting");
  return stub.value(QStringLiteral("exit")).toInt();
}
