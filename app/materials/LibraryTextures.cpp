// SPDX-License-Identifier: MIT
#include "LibraryTextures.hpp"

#include <utility>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QMetaObject>
#include <QSaveFile>
#include <QSizeF>
#include <QTimer>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "TextureUse.hpp"

namespace mitcad {
namespace {

// How long a look set waits while a command panel or a sketch is open.
constexpr int kRetryMs = 500;

QString cacheNote(const LibraryTextureSet& set) {
  const QString folder = textureAssetFolder(set.source, set.asset, set.resolution);
  return folder.isEmpty() ? QString() : folder + QStringLiteral("/library-set.json");
}

} // namespace

LibraryTextureSet libraryTextureSetOf(const QJsonObject& appearance) {
  LibraryTextureSet set;
  const QJsonObject o = appearance.value(QStringLiteral("online_texture")).toObject();
  if (o.isEmpty() || !appearance.value(QStringLiteral("library")).toBool()) {
    return set;
  }
  set.look = appearance.value(QStringLiteral("id")).toString();
  set.lookName = appearance.value(QStringLiteral("name")).toString();
  set.source = o.value(QStringLiteral("source")).toString();
  set.sourceName = o.value(QStringLiteral("source_name")).toString();
  set.asset = o.value(QStringLiteral("asset")).toString();
  set.url = o.value(QStringLiteral("url")).toString();
  set.license = o.value(QStringLiteral("license")).toString();
  set.resolution = o.value(QStringLiteral("resolution")).toString();
  set.projection = o.value(QStringLiteral("projection")).toString();
  set.size = o.value(QStringLiteral("size")).toArray().at(0).toDouble();
  set.rotation = o.value(QStringLiteral("rotation")).toDouble();
  set.bytes = static_cast<qint64>(o.value(QStringLiteral("bytes")).toDouble(-1.0));
  set.embedded = o.value(QStringLiteral("embedded")).toBool();
  set.amount = o.value(QStringLiteral("amount")).toDouble();
  set.heightImage = o.value(QStringLiteral("height_image")).toBool();
  if (set.source.isEmpty() || set.asset.isEmpty() || set.resolution.isEmpty()) {
    return LibraryTextureSet();
  }
  return set;
}

QJsonObject libraryTextureJson(const LibraryTextureSet& set, const TextureFiles& files, QString* error) {
  TextureAsset asset;
  asset.id = set.asset;
  asset.name = set.lookName;
  if (set.size > 0.0) {
    asset.size = QSizeF(set.size, set.size);
  }
  asset.license = set.license;
  asset.url = set.url;
  // Every image as data: the model shares one the design has already.
  const TextureUse use = textureUseCommand(set.source, asset, files, set.lookName, QSet<QString>());
  if (!use.error.isEmpty()) {
    *error = use.error;
    return QJsonObject();
  }
  QJsonObject texture = use.command.value(QStringLiteral("texture")).toObject();
  texture.insert(QStringLiteral("rotation"), set.rotation);
  if (!set.projection.isEmpty()) {
    texture.insert(QStringLiteral("projection"), set.projection);
  }
  // How deep the height image's relief is (mitcad#6169).
  const QString height = QStringLiteral("displacement");
  if (texture.contains(height)) {
    QJsonObject map = texture.value(height).toObject();
    map.insert(QStringLiteral("amount"), set.amount);
    texture.insert(height, map);
  }
  return texture;
}

void writeLibraryCache(const LibraryTextureSet& set, const TextureFiles& files) {
  const QString note = cacheNote(set);
  if (note.isEmpty() || !QDir().mkpath(QFileInfo(note).absolutePath())) {
    return;
  }
  QJsonObject maps;
  for (auto it = files.maps.cbegin(); it != files.maps.cend(); ++it) {
    // By the file's name in the set's folder, where both sources keep it.
    if (QFileInfo(it.value()).absolutePath() == QFileInfo(note).absolutePath()) {
      maps.insert(it.key(), QFileInfo(it.value()).fileName());
    }
  }
  if (!maps.contains(QStringLiteral("base_color"))) {
    return;
  }
  QSaveFile file(note);
  const QByteArray text = QJsonDocument(QJsonObject{{QStringLiteral("maps"), maps}}).toJson();
  if (!file.open(QIODevice::WriteOnly) || file.write(text) != text.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("Library texture note not written: %1").arg(file.errorString());
  }
}

TextureFiles readLibraryCache(const LibraryTextureSet& set) {
  TextureFiles files;
  files.resolution = set.resolution;
  const QString note = cacheNote(set);
  QFile file(note);
  if (note.isEmpty() || !file.open(QIODevice::ReadOnly)) {
    return files;
  }
  const QDir folder = QFileInfo(note).absoluteDir();
  const QJsonObject maps = QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("maps")).toObject();
  for (const QString& map : textureSetMapNames()) {
    const QString name = maps.value(map).toString();
    if (name.isEmpty()) {
      continue;
    }
    const QFileInfo image(folder.filePath(QFileInfo(name).fileName()));
    if (!image.isFile() || image.size() <= 0) {
      files.maps.clear(); // a file gone: fetched again
      return files;
    }
    files.maps.insert(map, image.absoluteFilePath());
  }
  if (!files.maps.contains(QStringLiteral("base_color"))) {
    files.maps.clear();
  }
  return files;
}

LibraryTextures::LibraryTextures(Host host, QObject* parent) : QObject(parent), m_host(std::move(host)) {}

LibraryTextures::~LibraryTextures() = default;

bool LibraryTextures::automaticQuestionsAllowed() {
  if (qEnvironmentVariableIntValue("MITCAD_TEST_LIBRARY_TEXTURES") == 1) {
    return true;
  }
  return qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") && qEnvironmentVariableIntValue("MITCAD_TEST_SYNC") != 1 &&
         qEnvironmentVariableIntValue("MITCAD_TEST_LOG_URLS") != 1;
}

TextureSettings LibraryTextures::settings() const {
  return m_host.loadSettings ? m_host.loadSettings() : TextureSettings::load();
}

void LibraryTextures::save(const TextureSettings& settings) const {
  if (m_host.saveSettings) {
    m_host.saveSettings(settings);
  } else {
    settings.save();
  }
}

TextureSource* LibraryTextures::source(const QString& id) {
  for (const auto& known : m_sources) {
    if (known->id() == id) {
      return known.get();
    }
  }
  std::unique_ptr<TextureSource> made = m_host.makeSource ? m_host.makeSource(id) : nullptr;
  if (made == nullptr) {
    return nullptr;
  }
  m_sources.push_back(std::move(made));
  return m_sources.back().get();
}

void LibraryTextures::designShown(const QJsonArray& appearances, const QSet<QString>& used) {
  const QString design = m_host.design ? m_host.design() : QString();
  if (design != m_design) {
    // A design opened or made: what it uses is as it was saved.
    m_design = design;
    m_used = used;
    return;
  }
  QSet<QString> fresh = used;
  fresh.subtract(m_used);
  m_used = used;
  if (fresh.isEmpty()) {
    return;
  }
  for (const QJsonValue& value : appearances) {
    const QJsonObject appearance = value.toObject();
    if (!fresh.contains(appearance.value(QStringLiteral("id")).toString())) {
      continue;
    }
    const LibraryTextureSet set = libraryTextureSetOf(appearance);
    if (!set.valid() || set.embedded) {
      continue;
    }
    qDebug().noquote() << QStringLiteral("Library texture: %1 set, names %2 %3").arg(set.look, set.source, set.asset);
    // Later: never within the refresh that saw it.
    QMetaObject::invokeMethod(
        this, [this, set, design] { requestIfUsed(set, design); }, Qt::QueuedConnection);
  }
}

void LibraryTextures::requestIfUsed(const LibraryTextureSet& set, const QString& design) {
  // A preview taken back, another design: nothing to do.
  if (m_design != design || !m_used.contains(set.look)) {
    return;
  }
  if (m_host.ready && !m_host.ready()) {
    // A command panel or a sketch is open: when it is over.
    QTimer::singleShot(kRetryMs, this, [this, set, design] { requestIfUsed(set, design); });
    return;
  }
  request(set, false);
}

void LibraryTextures::fetchNow(const LibraryTextureSet& set) {
  if (set.valid()) {
    request(set, true);
  }
}

void LibraryTextures::fetchHeightImage(const LibraryTextureSet& set, bool byUser) {
  if (set.valid() && !set.heightImage && !fetching(set.look)) {
    request(set, byUser, true);
  }
}

bool LibraryTextures::fetching(const QString& look) const {
  for (auto it = m_fetches.cbegin(); it != m_fetches.cend(); ++it) {
    for (const Waiting& waiting : it.value()) {
      if (waiting.set.look == look) {
        return true;
      }
    }
  }
  return false;
}

QString LibraryTextures::failure(const QString& look) const { return m_failures.value(look); }

void LibraryTextures::request(const LibraryTextureSet& set, bool byUser, bool height) {
  if (m_asking) {
    // One question at a time: asked again after the answer.
    m_deferred.push_back({set, byUser, height});
    return;
  }
  // Fetched before on this machine: embedded at once, nothing asked.
  const TextureFiles cached = readLibraryCache(set);
  if (!cached.maps.isEmpty() && (!height || cached.maps.contains(QStringLiteral("displacement")))) {
    qDebug().noquote() << QStringLiteral("Library texture: %1 from the cache (%2)").arg(set.look, set.key());
    m_failures.remove(set.look);
    embed(set, cached);
    emit changed();
    return;
  }
  if (!byUser && m_failures.contains(set.look)) {
    return; // failed before: Edit Appearances' Fetch tries again
  }
  TextureSettings settings = this->settings();
  if (!settings.allowNetwork) {
    const bool mayAsk = m_host.mayAsk ? m_host.mayAsk() : automaticQuestionsAllowed();
    if (!byUser && (settings.libraryAsked || !mayAsk)) {
      qDebug().noquote() << QStringLiteral("Library texture: %1 not fetched (%2)")
                                .arg(set.look, settings.libraryAsked ? QStringLiteral("not allowed")
                                                                     : QStringLiteral("not asked in a test run"));
      return;
    }
    m_asking = true;
    const bool yes = m_host.ask && m_host.ask(set.lookName, set.sourceName, set.bytes);
    m_asking = false;
    settings = this->settings(); // as they are after the question
    settings.libraryAsked = true;
    settings.allowNetwork = settings.allowNetwork || yes;
    save(settings);
    qDebug().noquote() << QStringLiteral("Library texture: %1 asked, %2").arg(set.look, yes ? QStringLiteral("yes")
                                                                                              : QStringLiteral("no"));
    if (yes) {
      fetch(set, height);
    } else {
      emit changed();
    }
    std::vector<Deferred> deferred = std::move(m_deferred);
    m_deferred.clear();
    for (const Deferred& next : deferred) {
      request(next.set, next.byUser, next.height);
    }
    return;
  }
  fetch(set, height);
}

void LibraryTextures::fetch(const LibraryTextureSet& set, bool height) {
  std::vector<Waiting>& waiting = m_fetches[set.key()];
  const bool started = !waiting.empty();
  const QString design = m_host.design ? m_host.design() : QString();
  for (const Waiting& known : waiting) {
    if (known.set.look == set.look && known.design == design) {
      return;
    }
  }
  waiting.push_back({set, design, height});
  m_failures.remove(set.look);
  emit changed();
  if (started) {
    return;
  }
  TextureSource* from = source(set.source);
  if (from == nullptr) {
    arrived(set, TextureFiles(), tr("MitCad has no texture source %1.").arg(set.sourceName));
    return;
  }
  TextureAsset asset;
  asset.id = set.asset;
  asset.name = set.lookName;
  asset.resolutions = QStringList{set.resolution};
  asset.bytes.insert(set.resolution, set.bytes);
  if (m_host.status) {
    m_host.status(tr("Fetching the texture of %1 from %2 (%3)…")
                      .arg(set.lookName, set.sourceName, textureBytesText(set.bytes)));
  }
  qDebug().noquote() << QStringLiteral("Library texture: fetching %1 for %2").arg(set.key(), set.look);
  from->fetch(asset, set.resolution, this, {}, [this, set](const TextureFiles& files, const QString& error) {
    arrived(set, files, error);
  });
}

void LibraryTextures::arrived(const LibraryTextureSet& set, const TextureFiles& files, const QString& error) {
  const std::vector<Waiting> waiting = m_fetches.take(set.key());
  if (!error.isEmpty() || files.maps.isEmpty()) {
    const QString why = error.isEmpty() ? tr("no images came") : error;
    for (const Waiting& w : waiting) {
      m_failures.insert(w.set.look, why);
    }
    qWarning().noquote() << QStringLiteral("Library texture: %1 not fetched: %2").arg(set.key(), logname::text(why));
    if (m_host.status) {
      m_host.status(tr("The texture of %1 was not fetched: %2").arg(set.lookName, why));
    }
    emit changed();
    return;
  }
  writeLibraryCache(set, files);
  const QString design = m_host.design ? m_host.design() : QString();
  for (const Waiting& w : waiting) {
    if (w.design == design) {
      embed(w.set, files);
      if (w.height && !files.maps.contains(QStringLiteral("displacement")) && !m_failures.contains(w.set.look)) {
        m_failures.insert(w.set.look, tr("no height image came"));
      }
    } else {
      // Another design is open now: the set waits in the cache.
      qDebug().noquote() << QStringLiteral("Library texture: %1 kept in the cache, its design is closed").arg(w.set.look);
    }
  }
  emit changed();
}

void LibraryTextures::embed(const LibraryTextureSet& set, const TextureFiles& files) {
  QString error;
  const QJsonObject texture = libraryTextureJson(set, files, &error);
  if (error.isEmpty() && m_host.embed) {
    error = m_host.embed(set.look, texture);
  }
  if (!error.isEmpty()) {
    m_failures.insert(set.look, error);
    qWarning().noquote() << QStringLiteral("Library texture: %1 not embedded: %2").arg(set.look, logname::text(error));
    if (m_host.status) {
      m_host.status(tr("The texture of %1 could not be added to the design: %2").arg(set.lookName, error));
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Library texture: %1 embedded (%2, %3 maps)")
                           .arg(set.look, set.key())
                           .arg(files.maps.size());
  if (m_host.status) {
    m_host.status(tr("%1 shows its texture from %2.").arg(set.lookName, set.sourceName));
  }
}

} // namespace mitcad
