// SPDX-License-Identifier: MIT
#include "AmbientCgTextureSource.hpp"

#include <algorithm>
#include <utility>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPointer>
#include <QRegularExpression>
#include <QSaveFile>
#include <QTemporaryDir>
#include <QTemporaryFile>
#include <QUrl>
#include <QtLogging>

#include "TextureUse.hpp"

namespace mitcad {
namespace {

// A zip whose size is not known in advance.
constexpr qint64 kMaxZipBytes = qint64(512) << 20;

// Ids as ambientCG has them (`Metal009`, `Wood090A`): anything else is not
// put into an address or a file name.
bool plainId(const QString& id) {
  static const QRegularExpression plain(QStringLiteral("^[A-Za-z0-9_-]{1,128}$"));
  return plain.match(id).hasMatch();
}

// `2k` as ambientCG writes it, `2K`.
QString resolutionText(const QString& resolution) { return resolution.toUpper(); }

// The note in a set's folder that it was unpacked whole: its maps' file
// names (mitcad#6307), and that a height image was looked for in its zip
// (mitcad#6169; a set may have none). Written after the last map is in place.
QString wholeNote(const QString& folder) { return folder + QStringLiteral("/unpacked-set.json"); }

const QString kHeightSought = QStringLiteral("height_sought");

void writeWholeNote(const QString& folder, const QMap<QString, QString>& maps) {
  QJsonObject names;
  for (auto it = maps.cbegin(); it != maps.cend(); ++it) {
    names.insert(it.key(), QFileInfo(it.value()).fileName());
  }
  const QByteArray text =
      QJsonDocument(QJsonObject{{QStringLiteral("maps"), names}, {kHeightSought, true}}).toJson();
  QSaveFile file(wholeNote(folder));
  if (!file.open(QIODevice::WriteOnly) || file.write(text) != text.size() || !file.commit()) {
    // The set is whole all the same; without the note it is fetched again.
    qWarning().noquote()
        << QStringLiteral("ambientCG: note of an unpacked set not written: %1").arg(file.errorString());
  }
}

// Moves the unpacked images `maps` (by map) into `folder`, over older ones,
// and gives their new paths; all or none: when one cannot be moved, those
// moved before it are removed again and `error` says why.
QMap<QString, QString> movedInto(const QString& folder, const QMap<QString, QString>& maps, QString* error) {
  QMap<QString, QString> moved;
  // No note while the folder's maps change.
  QFile::remove(wholeNote(folder));
  for (auto it = maps.cbegin(); it != maps.cend(); ++it) {
    const QString target = folder + QLatin1Char('/') + QFileInfo(it.value()).fileName();
    QFile::remove(target);
    QFile image(it.value());
    if (!image.rename(target)) {
      *error = AmbientCgTextureSource::tr("Could not write %1: %2")
                   .arg(QDir::toNativeSeparators(target), image.errorString());
      for (const QString& path : std::as_const(moved)) {
        QFile::remove(path);
      }
      return QMap<QString, QString>();
    }
    moved.insert(it.key(), target);
  }
  return moved;
}

} // namespace

QString ambientCgMapOf(const QString& entry) {
  const QFileInfo info(entry);
  const QString suffix = info.suffix().toLower();
  if (suffix != QLatin1String("jpg") && suffix != QLatin1String("jpeg") && suffix != QLatin1String("png")) {
    return QString();
  }
  const QString base = info.completeBaseName().toLower();
  static const std::pair<const char*, const char*> endings[] = {
      {"_color", "base_color"},     {"_normalgl", "normal"},
      {"_roughness", "roughness"},  {"_metalness", "metalness"},
      {"_ambientocclusion", "occlusion"},
      {"_displacement", "displacement"}, // the height image (mitcad#6169)
  };
  for (const auto& [ending, map] : endings) {
    if (base.endsWith(QLatin1String(ending))) {
      return QLatin1String(map);
    }
  }
  return QString();
}

AmbientCgTextureSource::AmbientCgTextureSource(TextureZipOpener openZip, std::unique_ptr<TextureFetcher> fetcher,
                                               QObject* parent)
    : TextureSource(parent), m_openZip(std::move(openZip)),
      m_fetcher(fetcher != nullptr ? std::move(fetcher) : makeTextureFetcher()) {}

AmbientCgTextureSource::~AmbientCgTextureSource() = default;

QString AmbientCgTextureSource::attribution() const {
  return tr("Textures from <a href=\"https://ambientcg.com\">ambientCG</a>: CC0 textures, free for any use.");
}

QString AmbientCgTextureSource::zipUrl(const QString& asset, const QString& resolution) {
  return QStringLiteral("https://ambientcg.com/get?file=%1_%2-JPG.zip").arg(asset, resolutionText(resolution));
}

QString AmbientCgTextureSource::errorText(const TextureReply& reply) {
  switch (reply.error) {
  case TextureReply::Error::None:
    return QString();
  case TextureReply::Error::Refused:
    return reply.detail;
  case TextureReply::Error::Offline:
    return tr("ambientCG could not be reached (%1). Check the internet connection.")
        .arg(reply.detail.isEmpty() ? tr("no answer") : reply.detail);
  case TextureReply::Error::Timeout:
    return tr("ambientCG did not answer in time. Try again later.");
  case TextureReply::Error::Http:
    return tr("ambientCG answered with an error (HTTP %1). Try again later.").arg(reply.status);
  case TextureReply::Error::TooLarge:
    return tr("ambientCG sent more data than expected.");
  }
  return QString();
}

void AmbientCgTextureSource::categories(QObject* context, CategoriesDone done) {
  deliver(context, [done = std::move(done)] { done(QStringList(), QString()); });
}

void AmbientCgTextureSource::search(const QString&, const QString&, QObject* context, SearchDone done) {
  deliver(context, [done = std::move(done)] { done(QVector<TextureAsset>(), QString()); });
}

void AmbientCgTextureSource::thumbnail(const TextureAsset&, int, QObject* context, ThumbnailDone done) {
  deliver(context, [done = std::move(done)] { done(QImage()); });
}

QMap<QString, QString> AmbientCgTextureSource::unpacked(const QString& folder, bool* heightSought) {
  *heightSought = false;
  QMap<QString, QString> maps;
  QFile note(wholeNote(folder));
  if (!note.open(QIODevice::ReadOnly)) {
    return maps; // not known to be whole, whatever images are there
  }
  const QJsonObject whole = QJsonDocument::fromJson(note.readAll()).object();
  *heightSought = whole.value(kHeightSought).toBool();
  const QJsonObject names = whole.value(QStringLiteral("maps")).toObject();
  for (auto it = names.constBegin(); it != names.constEnd(); ++it) {
    const QFileInfo image(folder + QLatin1Char('/') + QFileInfo(it.value().toString()).fileName());
    if (!image.isFile() || image.size() <= 0) {
      return QMap<QString, QString>(); // a map gone: fetched again
    }
    maps.insert(it.key(), image.filePath());
  }
  if (!maps.contains(QStringLiteral("base_color"))) {
    maps.clear();
  }
  return maps;
}

void AmbientCgTextureSource::fetch(const TextureAsset& asset, const QString& resolution, QObject* context,
                                   FetchProgress progress, FetchDone done) {
  const QPointer<QObject> guard(context);
  const auto fail = [guard, done](const QString& error) {
    deliver(guard, [done, error] { done(TextureFiles(), error); });
  };
  if (!plainId(asset.id) || !QRegularExpression(QStringLiteral("^[0-9]{1,2}k$")).match(resolution).hasMatch()) {
    fail(tr("ambientCG has no texture %1 in %2.").arg(asset.id, resolution));
    return;
  }
  const QString folder = textureAssetFolder(id(), asset.id, resolution);
  if (folder.isEmpty() || !QDir().mkpath(folder)) {
    fail(tr("There is no folder for the texture cache."));
    return;
  }
  // Fetched before: the cache's maps, no request. Maps from before the
  // height image was taken (mitcad#6169) are fetched again for it, and
  // stay when that fails.
  TextureFiles files;
  files.resolution = resolution;
  bool heightSought = false;
  files.maps = unpacked(folder, &heightSought);
  if (!files.maps.isEmpty() && heightSought) {
    deliver(guard, [done, files] { done(files, QString()); });
    return;
  }
  const TextureFiles before = files;
  const qint64 known = asset.bytes.value(resolution, -1);
  const qint64 limit = known > 0 ? known + known / 4 : kMaxZipBytes;
  const QString name = QStringLiteral("%1_%2-JPG").arg(asset.id, resolutionText(resolution));
  m_fetcher->get(
      QUrl(zipUrl(asset.id, resolution)), limit, context,
      [progress](qint64 received, qint64 total) {
        if (progress) {
          progress(received, total);
        }
      },
      [self = QPointer<AmbientCgTextureSource>(this), done, fail, folder, name, assetId = asset.id,
       resolution, guard, before](const TextureReply& reply) {
        if (self.isNull()) {
          return; // the source is gone
        }
        QString error = errorText(reply);
        if (!error.isEmpty() && !before.maps.isEmpty()) {
          deliver(guard, [done, before] { done(before, QString()); });
          return;
        }
        // The zip, kept only while it is unpacked.
        QTemporaryFile zip(folder + QStringLiteral("/download-XXXXXX.zip"));
        if (error.isEmpty() &&
            (!zip.open() || zip.write(reply.data) != reply.data.size() || !zip.flush())) {
          error = tr("Could not write %1: %2").arg(QDir::toNativeSeparators(zip.fileName()), zip.errorString());
        }
        // Opened once: every map is unpacked from it (mitcad#6302).
        TextureZip opened;
        if (error.isEmpty()) {
          zip.close();
          if (self->m_openZip) {
            opened = self->m_openZip(zip.fileName(), &error);
          } else {
            error = tr("ambientCG's textures cannot be unpacked here.");
          }
        }
        if (!error.isEmpty()) {
          fail(error);
          return;
        }
        // Unpacked beside the set's maps and moved there once all are sound:
        // a set that fails leaves none of them in the cache (mitcad#6307).
        // The folder goes with this scope.
        const QTemporaryDir unpacking(folder + QStringLiteral("/unpacking-XXXXXX"));
        if (!unpacking.isValid()) {
          fail(tr("Could not write %1: %2").arg(QDir::toNativeSeparators(folder), unpacking.errorString()));
          return;
        }
        TextureFiles files;
        files.resolution = resolution;
        for (const QString& entry : std::as_const(opened.names)) {
          const QString map = ambientCgMapOf(entry);
          const QString file = QFileInfo(entry).fileName();
          if (map.isEmpty() || files.maps.contains(map) || !file.startsWith(name + QLatin1Char('_'), Qt::CaseInsensitive) ||
              !plainId(QFileInfo(file).completeBaseName())) {
            continue;
          }
          const QString target = unpacking.filePath(file);
          error = opened.extract(entry, target);
          if (!error.isEmpty()) {
            fail(tr("The %1 image of ambientCG's %2 could not be unpacked: %3").arg(map, assetId, error));
            return;
          }
          if (QFileInfo(target).size() > kMaxEmbeddedImage) {
            fail(tr("The %1 image of ambientCG's %2 is larger than a design embeds (%3).")
                     .arg(map, assetId, textureBytesText(kMaxEmbeddedImage)));
            return;
          }
          files.maps.insert(map, target);
        }
        if (!files.maps.contains(QStringLiteral("base_color"))) {
          fail(tr("ambientCG sent no base color image of %1.").arg(assetId));
          return;
        }
        files.maps = movedInto(folder, files.maps, &error);
        if (!error.isEmpty()) {
          fail(error);
          return;
        }
        writeWholeNote(folder, files.maps);
        qDebug().noquote() << QStringLiteral("ambientCG: %1 %2 in the cache (%3 maps)")
                                  .arg(assetId, resolution)
                                  .arg(files.maps.size());
        deliver(guard, [done, files] { done(files, QString()); });
      });
}

} // namespace mitcad
