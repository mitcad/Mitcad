// SPDX-License-Identifier: MIT
#include "web/ComponentView.hpp"

#include <array>
#include <exception>

#include <QFile>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>

#include "framework/Json.hpp"
#include "mitcad_bridge/lib.h"
#include "rust/cxx.h"
#include "web/DocumentContext.hpp"

namespace mitcad::web {

namespace {

// How finely the bodies are meshed, the first as Export's Medium.
struct Deflection {
  double linear;  // mm
  double angular; // radians
};
constexpr std::array<Deflection, 5> kDeflections{{{0.1, 0.5}, {0.25, 0.7}, {0.6, 0.9}, {1.5, 1.1}, {4.0, 1.3}}};

// The row a component is inserted in when none is asked for: the table's
// default, else its first; "" for a design without rows.
QString defaultRow(const QJsonObject& table) {
  const QString wanted = table.value(QStringLiteral("default")).toString();
  const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
  for (const QJsonValue& row : rows) {
    if (!wanted.isEmpty() && row.toObject().value(QStringLiteral("name")).toString() == wanted) {
      return wanted;
    }
  }
  return rows.isEmpty() ? QString() : rows.first().toObject().value(QStringLiteral("name")).toString();
}

// The design in its default size; why it is not, "" when it is.
QString takeDefaultSize(Document& document) {
  const QString row = defaultRow(DocumentContext(document)
                                     .queryObject({{QStringLiteral("query"), QStringLiteral("configurations")}})
                                     .value(QStringLiteral("configurations"))
                                     .toObject());
  if (row.isEmpty()) {
    return QString();
  }
  const QList<QJsonObject> commands{
      {{QStringLiteral("cmd"), QStringLiteral("apply_configuration")}, {QStringLiteral("name"), row}},
      {{QStringLiteral("cmd"), QStringLiteral("recompute")}}};
  for (const QJsonObject& command : commands) {
    const QJsonObject answer = parseObject(document.command(rustStr(compactJson(command))));
    const QString error = answer.value(QStringLiteral("error")).toString();
    if (!error.isEmpty()) {
      return error;
    }
  }
  return QString();
}

} // namespace

GltfResult writeComponentView(Document& document, const QString& path, const ComponentViewOptions& options) {
  GltfResult result;
  try {
    const QString error = takeDefaultSize(document);
    if (!error.isEmpty()) {
      result.error = QObject::tr("its default size cannot be made: %1").arg(error);
      return result;
    }
  } catch (const std::exception& e) {
    result.error = QObject::tr("its default size cannot be made: %1").arg(errorText(e));
    return result;
  }
  const DocumentContext model(document);
  for (const Deflection& deflection : kDeflections) {
    if (options.cancelled && options.cancelled()) {
      QFile::remove(path);
      result = GltfResult();
      result.cancelled = true;
      return result;
    }
    GltfOptions gltf;
    gltf.linearDeflection = deflection.linear;
    gltf.angularDeflection = deflection.angular;
    gltf.binary = true;
    gltf.title = options.title;
    gltf.designFolder = options.designFolder;
    gltf.whole = true;
    result = writeGltf(model, path, gltf);
    if (!result.ok || result.bytes <= options.maxBytes) {
      return result;
    }
  }
  QFile::remove(path);
  result = GltfResult();
  result.error = QObject::tr("its 3D view is too large for MitCad Cloud, also with the coarsest mesh");
  return result;
}

} // namespace mitcad::web
