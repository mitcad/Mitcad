// SPDX-License-Identifier: MIT
// The bridge's zip reader for ambientCG's texture sets (mitcad#4092,
// AmbientCgTextureSource.hpp): the same reader the web browser
// component's packages are unpacked with, which leaves out names that
// would leave the folder and refuses entries over its limits; a set's zip
// is opened once for all its maps (mitcad#6302). And the library looks'
// real texture sources (LibraryTextures.hpp).
#include <exception>
#include <memory>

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
    return std::make_unique<AmbientCgTextureSource>(openTextureZip);
  }
  return nullptr;
}

TextureZip openTextureZip(const QString& zip, QString* error) {
  TextureZip opened;
  try {
    const QByteArray path = zip.toUtf8();
    // Shared: a std::function is copyable, a rust::Box is not.
    const auto archive = std::make_shared<rust::Box<OpenZip>>(zip_open(rustStr(path)));
    const QJsonArray entries = parseJson((*archive)->list()).array();
    for (const QJsonValue& entry : entries) {
      opened.names << entry.toObject().value(QStringLiteral("name")).toString();
    }
    opened.extract = [archive](const QString& name, const QString& target) {
      try {
        const QByteArray entry = name.toUtf8();
        const QByteArray to = target.toUtf8();
        (*archive)->extract(rustStr(entry), rustStr(to));
      } catch (const std::exception& e) {
        return errorText(e);
      }
      return QString();
    };
  } catch (const std::exception& e) {
    *error = errorText(e);
    return TextureZip();
  }
  return opened;
}

} // namespace mitcad
