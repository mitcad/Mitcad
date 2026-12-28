// SPDX-License-Identifier: MIT
#include "TilePictures.hpp"

#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QStringList>

#include "PartGridLook.hpp"

namespace mitcad {
namespace {

// The pictures of one library version: their places in the list given.
struct Version {
  QJsonObject command;
  QList<qsizetype> at;
};

QList<Version> versionsOf(const QList<TilePicture>& wanted) {
  QList<Version> versions;
  QHash<QString, qsizetype> known;
  for (qsizetype i = 0; i < wanted.size(); ++i) {
    const TilePicture& picture = wanted.at(i);
    if (!picture.file.isEmpty()) {
      continue;
    }
    const QString key = QStringList{picture.url, picture.library, picture.rev}.join(QLatin1Char('\n'));
    if (!known.contains(key)) {
      known.insert(key, versions.size());
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("library_preview")}};
      if (!picture.url.isEmpty()) {
        command.insert(QStringLiteral("url"), picture.url);
      }
      if (!picture.library.isEmpty()) {
        command.insert(QStringLiteral("id"), picture.library);
      }
      if (!picture.rev.isEmpty()) {
        command.insert(QStringLiteral("rev"), picture.rev);
      }
      versions.append(Version{command, {}});
    }
    versions[known.value(key)].at.append(i);
  }
  return versions;
}

} // namespace

QList<TilePictureRead> readTilePictures(const QList<TilePicture>& wanted,
                                        const std::function<QJsonObject(const QJsonObject& command)>& run) {
  QList<QImage> images(wanted.size());
  for (qsizetype i = 0; i < wanted.size(); ++i) {
    if (!wanted.at(i).file.isEmpty()) {
      images[i] = QImage(wanted.at(i).file);
    }
  }
  for (const Version& version : versionsOf(wanted)) {
    QJsonArray pictures;
    for (const qsizetype i : version.at) {
      QJsonObject picture{{QStringLiteral("component"), wanted.at(i).component}};
      if (!wanted.at(i).config.isEmpty()) {
        picture.insert(QStringLiteral("config"), wanted.at(i).config);
      }
      pictures.append(picture);
    }
    QJsonObject command = version.command;
    command.insert(QStringLiteral("pictures"), pictures);
    // In the order asked; none of them when the version is not there.
    const QJsonArray read = run(command).value(QStringLiteral("pictures")).toArray();
    for (qsizetype n = 0; n < version.at.size() && n < read.size(); ++n) {
      const QJsonValue png = read.at(n).toObject().value(QStringLiteral("png"));
      if (png.isString()) {
        images[version.at.at(n)] = QImage::fromData(QByteArray::fromBase64(png.toString().toLatin1()), "PNG");
      }
    }
  }
  QList<TilePictureRead> out;
  for (qsizetype i = 0; i < wanted.size(); ++i) {
    const TilePicture& picture = wanted.at(i);
    const QImage& image = images.at(i);
    TilePictureRead read;
    read.key = picture.key;
    read.fromFile = !picture.file.isEmpty();
    // Said with its size for the UI tests: a changed one read anew
    // (mitcad#4684), a row's own with its row (mitcad#484).
    read.line = QStringLiteral("Part picker picture of %1: %2%3")
                    .arg(picture.label,
                         image.isNull() ? QStringLiteral("none")
                                        : QStringLiteral("%1x%2").arg(image.width()).arg(image.height()),
                         read.fromFile ? QStringLiteral(" from the kept file") : QString());
    // Its stored light background see-through, so that the design sits on
    // the tile on the dark theme too (mitcad#5851).
    read.image = pictureOnTile(image);
    out.append(read);
  }
  return out;
}

} // namespace mitcad
