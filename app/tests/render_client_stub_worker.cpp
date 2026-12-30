// SPDX-License-Identifier: MIT
// A stand-in for the render worker (mitcad-render) for
// tests/render_client_stop.cpp (mitcad#7903): "hello" in the worker's
// protocol version, "ready" once the first command (the device) came, and
// after "stop" everything a worker can say, "ready" first, as one that was
// stopped while it started. It ends then, or at the end of its stdin.
#include <cstddef>
#include <cstdio>
#include <iostream>
#include <string>

#include <QByteArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>

#include "render/RenderProtocol.hpp"

namespace {

void emitEvent(const char* name, QJsonObject event = {}) {
  event.insert(QStringLiteral("event"), QString::fromLatin1(name));
  const QByteArray line = QJsonDocument(event).toJson(QJsonDocument::Compact);
  std::fwrite(line.constData(), 1, static_cast<std::size_t>(line.size()), stdout);
  std::fputc('\n', stdout);
  std::fflush(stdout);
}

} // namespace

int main() {
  const QJsonObject renderer{{QStringLiteral("renderer"), QStringLiteral("stand-in")}};
  const QJsonObject text{{QStringLiteral("message"), QStringLiteral("said by the stand-in")}};
  emitEvent("hello", {{QStringLiteral("protocol"), static_cast<int>(mitcad::render::kProtocolVersion)}});
  std::string line;
  while (std::getline(std::cin, line)) {
    const QJsonObject command = QJsonDocument::fromJson(QByteArray::fromStdString(line)).object();
    const QString name = command.value(QStringLiteral("cmd")).toString();
    if (name == QLatin1String("device")) {
      emitEvent("ready", renderer);
    } else if (name == QLatin1String("stop")) {
      emitEvent("ready", renderer);
      emitEvent("scene");
      emitEvent("frame");
      emitEvent("done");
      emitEvent("device", text);
      emitEvent("warning", text);
      emitEvent("error", text);
      return 0;
    }
  }
  return 0;
}
