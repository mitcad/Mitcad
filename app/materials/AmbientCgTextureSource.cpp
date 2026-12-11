// SPDX-License-Identifier: MIT
#include "AmbientCgTextureSource.hpp"

#include <algorithm>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QImage>
#include <QPointer>
#include <QRegularExpression>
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
  };
  for (const auto& [ending, map] : endings) {
    if (base.endsWith(QLatin1String(ending))) {
      return QLatin1String(map);
    }
  }
  return QString();
}

AmbientCgTextureSource::AmbientCgTextureSource(TextureZip zip, std::unique_ptr<TextureFetcher> fetcher,
                                               QObject* parent)
    : TextureSource(parent), m_zip(std::move(zip)),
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

QMap<QString, QString> AmbientCgTextureSource::unpacked(const QString& folder, const QString& asset,
                                                        const QString& resolution) {
  QMap<QString, QString> maps;
  const QString prefix = QStringLiteral("%1_%2-JPG_").arg(asset, resolutionText(resolution));
  const QDir dir(folder);
  for (const QString& name : dir.entryList(QDir::Files, QDir::Name)) {
    const QString map = ambientCgMapOf(name);
    if (!map.isEmpty() && name.startsWith(prefix, Qt::CaseInsensitive) && QFileInfo(dir.filePath(name)).size() > 0) {
      maps.insert(map, dir.filePath(name));
    }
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
  // Fetched before: the cache's maps, no request.
  TextureFiles files;
  files.resolution = resolution;
  files.maps = unpacked(folder, asset.id, resolution);
  if (!files.maps.isEmpty()) {
    deliver(guard, [done, files] { done(files, QString()); });
    return;
  }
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
       resolution, guard](const TextureReply& reply) {
        if (self.isNull()) {
          return; // the source is gone
        }
        const TextureZip& unzip = self->m_zip;
        QString error = errorText(reply);
        // The zip, kept only while it is unpacked.
        QTemporaryFile zip(folder + QStringLiteral("/download-XXXXXX.zip"));
        if (error.isEmpty() &&
            (!zip.open() || zip.write(reply.data) != reply.data.size() || !zip.flush())) {
          error = tr("Could not write %1: %2").arg(QDir::toNativeSeparators(zip.fileName()), zip.errorString());
        }
        QStringList entries;
        if (error.isEmpty()) {
          zip.close();
          entries = unzip.list && unzip.extract ? unzip.list(zip.fileName(), &error) : QStringList();
          if (error.isEmpty() && !(unzip.list && unzip.extract)) {
            error = tr("ambientCG's textures cannot be unpacked here.");
          }
        }
        if (!error.isEmpty()) {
          fail(error);
          return;
        }
        TextureFiles files;
        files.resolution = resolution;
        for (const QString& entry : std::as_const(entries)) {
          const QString map = ambientCgMapOf(entry);
          const QString file = QFileInfo(entry).fileName();
          if (map.isEmpty() || files.maps.contains(map) || !file.startsWith(name + QLatin1Char('_'), Qt::CaseInsensitive) ||
              !plainId(QFileInfo(file).completeBaseName())) {
            continue;
          }
          const QString target = folder + QLatin1Char('/') + file;
          error = unzip.extract(zip.fileName(), entry, target);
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
        qDebug().noquote() << QStringLiteral("ambientCG: %1 %2 in the cache (%3 maps)")
                                  .arg(assetId, resolution)
                                  .arg(files.maps.size());
        deliver(guard, [done, files] { done(files, QString()); });
      });
}

} // namespace mitcad
