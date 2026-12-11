// SPDX-License-Identifier: MIT
// The bridge's zip reader for ambientCG's texture sets (mitcad#4092,
// AmbientCgTextureSource.hpp): the same reader the web browser
// component's packages are unpacked with, which leaves out names that
// would leave the folder and refuses entries over its limits. And the
// library looks' real texture sources (LibraryTextures.hpp).
#include <exception>

#include <QJsonArray>
#include <QJsonObject>

#include "AmbientCgTextureSource.hpp"
#include "LibraryTextures.hpp"
#include "PolyHavenTextureSource.hpp"
#include "framework/Json.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {

std::unique_ptr<TextureSource> makeLibraryTextureSource(const QString& id) {
  if (id == QLatin1String("polyhaven")) {
    return std::make_unique<PolyHavenTextureSource>();
  }
  if (id == QLatin1String("ambientcg")) {
    return std::make_unique<AmbientCgTextureSource>(bridgeTextureZip());
  }
  return nullptr;
}

TextureZip bridgeTextureZip() {
  TextureZip zip;
  zip.list = [](const QString& file, QString* error) {
    QStringList names;
    try {
      const QByteArray path = file.toUtf8();
      for (const QJsonValue& entry : parseJson(zip_list(rustStr(path))).array()) {
        names << entry.toObject().value(QStringLiteral("name")).toString();
      }
    } catch (const std::exception& e) {
      *error = errorText(e);
    }
    return names;
  };
  zip.extract = [](const QString& file, const QString& name, const QString& target) {
    try {
      const QByteArray path = file.toUtf8();
      const QByteArray entry = name.toUtf8();
      const QByteArray to = target.toUtf8();
      zip_extract(rustStr(path), rustStr(entry), rustStr(to));
    } catch (const std::exception& e) {
      return errorText(e);
    }
    return QString();
  };
  return zip;
}

} // namespace mitcad
