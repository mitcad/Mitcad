// SPDX-License-Identifier: MIT
// ambientCG as the source of the library looks' textures (mitcad#4092),
// without the network or the bridge: the zip of a set answered by a fake
// fetcher and read by a fake zip reader, the maps taken by their names'
// endings (the OpenGL normal map, not the DirectX one; no previews
// or material files), the zip opened once for all of them
// (mitcad#6302; with the bridge's reader in ambientcg_zip.cpp), the cache
// that makes a second fetch ask nothing, and the errors as sentences. A
// set that fails on the way leaves no map in the cache, and images there
// without the note of a whole set are not taken for one (mitcad#6307).
#include "UnitTests.hpp"
#include <cstdio>
#include <functional>
#include <memory>

#include <QBuffer>
#include <QByteArray>
#include <QColor>
#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>
#include <QObject>
#include <QTemporaryDir>
#include <QThread>
#include <QUrl>

#include "materials/AmbientCgTextureSource.hpp"
#include "materials/TextureFetcher.hpp"
#include "materials/TextureSource.hpp"
#include "materials/TextureUse.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "ambientcg_source.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

void waitFor(const std::function<bool()>& done) {
  QElapsedTimer timer;
  timer.start();
  while (!done() && timer.elapsed() < 10000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
    QThread::msleep(2);
  }
}

// Answers by the whole address; the others are HTTP 404. Every request is
// kept.
class ZipFetcher : public TextureFetcher {
public:
  QHash<QString, QByteArray> answers;
  QStringList requests;

  void get(const QUrl& url, qint64 maxBytes, QObject* context, Progress, Done done) override {
    requests << url.toString();
    TextureReply reply;
    if (answers.contains(url.toString())) {
      reply.data = answers.value(url.toString());
      reply.status = 200;
      if (reply.data.size() > maxBytes) {
        reply = TextureReply();
        reply.error = TextureReply::Error::TooLarge;
      }
    } else {
      reply.error = TextureReply::Error::Http;
      reply.status = 404;
    }
    later(context, [reply, done] { done(reply); });
  }
};

QByteArray jpeg(const QColor& color) {
  QImage image(8, 8, QImage::Format_RGB32);
  image.fill(color);
  QByteArray bytes;
  QBuffer buffer(&bytes);
  buffer.open(QIODevice::WriteOnly);
  CHECK(image.save(&buffer, "JPEG"));
  return bytes;
}

// A zip of a set as ambientCG makes it: the zip's "bytes" are its
// entries' names, which the fake reader lists; each entry's content is
// kept here.
struct FakeZip {
  QMap<QString, QByteArray> entries;
  QStringList extracted;
  int opened = 0;
  QString damaged;  // the entry that cannot be unpacked
  QString tooLarge; // the entry larger than a design embeds

  TextureZipOpener reader() {
    return [this](const QString& file, QString* error) {
      ++opened;
      TextureZip zip;
      QFile read(file);
      if (!read.open(QIODevice::ReadOnly) || read.readAll() != QByteArray("zip of Metal009")) {
        *error = QStringLiteral("not a zip");
        return zip;
      }
      zip.names = entries.keys();
      zip.extract = [this](const QString& name, const QString& target) {
        extracted << name;
        if (name == damaged) {
          return QStringLiteral("its checksum is wrong");
        }
        QFile write(target);
        if (!QDir().mkpath(QFileInfo(target).absolutePath()) || !write.open(QIODevice::WriteOnly)) {
          return QStringLiteral("cannot write");
        }
        write.write(entries.value(name));
        if (name == tooLarge && !write.resize(kMaxEmbeddedImage + 1)) {
          return QStringLiteral("cannot write");
        }
        return QString();
      };
      return zip;
    };
  }
};

void mapTests() {
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Color.jpg")) == QStringLiteral("base_color"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_NormalGL.jpg")) == QStringLiteral("normal"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_NormalDX.jpg")).isEmpty());
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Roughness.jpg")) == QStringLiteral("roughness"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Metalness.jpg")) == QStringLiteral("metalness"));
  CHECK(ambientCgMapOf(QStringLiteral("Wood090A_2K-JPG_AmbientOcclusion.jpg")) == QStringLiteral("occlusion"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Displacement.jpg")) == QStringLiteral("displacement"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG.mtlx")).isEmpty());
  CHECK(ambientCgMapOf(QStringLiteral("Metal009.png")).isEmpty());
  CHECK(AmbientCgTextureSource::zipUrl(QStringLiteral("Metal009"), QStringLiteral("2k")) ==
        QStringLiteral("https://ambientcg.com/get?file=Metal009_2K-JPG.zip"));
}

void fetchTests(const QString& cache) {
  FakeZip zip;
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG_Color.jpg"), jpeg(Qt::gray));
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG_NormalGL.jpg"), jpeg(QColor(128, 128, 255)));
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG_NormalDX.jpg"), jpeg(QColor(128, 127, 255)));
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG_Roughness.jpg"), jpeg(Qt::darkGray));
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG_Metalness.jpg"), jpeg(Qt::white));
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG_Displacement.jpg"), jpeg(Qt::black));
  zip.entries.insert(QStringLiteral("Metal009_2K-JPG.mtlx"), QByteArray("<materialx/>"));
  zip.entries.insert(QStringLiteral("Metal009.png"), jpeg(Qt::red));
  auto fetcher = std::make_unique<ZipFetcher>();
  ZipFetcher* requests = fetcher.get();
  fetcher->answers.insert(QStringLiteral("https://ambientcg.com/get?file=Metal009_2K-JPG.zip"),
                          QByteArray("zip of Metal009"));
  AmbientCgTextureSource source(zip.reader(), std::move(fetcher));
  CHECK(source.id() == QStringLiteral("ambientcg"));
  CHECK(source.usesNetwork());
  QObject context;
  TextureAsset asset;
  asset.id = QStringLiteral("Metal009");
  asset.name = QStringLiteral("Steel - Satin");
  asset.bytes.insert(QStringLiteral("2k"), 100);

  bool done = false;
  TextureFiles files;
  QString error;
  source.fetch(asset, QStringLiteral("2k"), &context, {},
               [&](const TextureFiles& got, const QString& why) {
                 files = got;
                 error = why;
                 done = true;
               });
  waitFor([&] { return done; });
  CHECK(done);
  CHECK(error.isEmpty());
  CHECK(requests->requests.size() == 1);
  CHECK(files.resolution == QStringLiteral("2k"));
  CHECK(files.maps.keys() == (QStringList{QStringLiteral("base_color"), QStringLiteral("displacement"),
                                          QStringLiteral("metalness"), QStringLiteral("normal"),
                                          QStringLiteral("roughness")}));
  const QString folder = cache + QStringLiteral("/ambientcg/Metal009/2k");
  CHECK(files.maps.value(QStringLiteral("normal")) == folder + QStringLiteral("/Metal009_2K-JPG_NormalGL.jpg"));
  CHECK(QFileInfo(files.maps.value(QStringLiteral("base_color"))).size() > 0);
  // Only the maps taken were unpacked, from the zip opened once, and the
  // zip is not kept.
  CHECK(zip.opened == 1);
  CHECK(zip.extracted.size() == 5);
  CHECK(!zip.extracted.contains(QStringLiteral("Metal009_2K-JPG_NormalDX.jpg")));
  CHECK(QDir(folder).entryList(QStringList{QStringLiteral("*.zip")}, QDir::Files).isEmpty());

  // Fetched again: from the cache, no request.
  done = false;
  TextureFiles again;
  source.fetch(asset, QStringLiteral("2k"), &context, {},
               [&](const TextureFiles& got, const QString& why) {
                 again = got;
                 error = why;
                 done = true;
               });
  waitFor([&] { return done; });
  CHECK(error.isEmpty());
  CHECK(again.maps == files.maps);
  CHECK(zip.opened == 1);
  CHECK(requests->requests.size() == 1);

  // A set kept from before the height image was taken (mitcad#6169), whose
  // note names the other maps alone: fetched again for it; without the
  // source its maps are given as they are.
  {
    QJsonObject names;
    for (auto it = files.maps.cbegin(); it != files.maps.cend(); ++it) {
      if (it.key() != QStringLiteral("displacement")) {
        names.insert(it.key(), QFileInfo(it.value()).fileName());
      }
    }
    QFile note(folder + QStringLiteral("/unpacked-set.json"));
    CHECK(note.open(QIODevice::WriteOnly | QIODevice::Truncate));
    note.write(QJsonDocument(QJsonObject{{QStringLiteral("maps"), names}}).toJson());
  }
  const auto fetchAgain = [&] {
    done = false;
    again = TextureFiles();
    error.clear();
    source.fetch(asset, QStringLiteral("2k"), &context, {},
                 [&](const TextureFiles& got, const QString& why) {
                   again = got;
                   error = why;
                   done = true;
                 });
    waitFor([&] { return done; });
    CHECK(done);
  };
  const QByteArray kept = requests->answers.take(QStringLiteral("https://ambientcg.com/get?file=Metal009_2K-JPG.zip"));
  fetchAgain();
  CHECK(error.isEmpty());
  CHECK(again.maps.size() == files.maps.size() - 1);
  requests->answers.insert(QStringLiteral("https://ambientcg.com/get?file=Metal009_2K-JPG.zip"), kept);
  fetchAgain();
  CHECK(error.isEmpty());
  CHECK(again.maps == files.maps);
  CHECK(requests->requests.size() == 3);
  // The height image is there now: from the cache.
  fetchAgain();
  CHECK(again.maps == files.maps);
  CHECK(requests->requests.size() == 3);

  // A set ambientCG does not have: the error as a sentence, nothing kept.
  TextureAsset missing;
  missing.id = QStringLiteral("Metal999");
  done = false;
  source.fetch(missing, QStringLiteral("2k"), &context, {},
               [&](const TextureFiles& got, const QString& why) {
                 files = got;
                 error = why;
                 done = true;
               });
  waitFor([&] { return done; });
  CHECK(files.maps.isEmpty());
  CHECK(error.contains(QStringLiteral("HTTP 404")));
  // An id that is no plain one is not asked for.
  TextureAsset escape;
  escape.id = QStringLiteral("../Metal009");
  done = false;
  error.clear();
  const int asked = static_cast<int>(requests->requests.size());
  source.fetch(escape, QStringLiteral("2k"), &context, {},
               [&](const TextureFiles&, const QString& why) {
                 error = why;
                 done = true;
               });
  waitFor([&] { return done; });
  CHECK(done);
  CHECK(!error.isEmpty());
  CHECK(requests->requests.size() == asked);
  // The source searches nothing: it is not offered in the selector.
  done = false;
  source.search(QString(), QString(), &context, [&](const QVector<TextureAsset>& found, const QString& why) {
    CHECK(found.isEmpty());
    CHECK(why.isEmpty());
    done = true;
  });
  waitFor([&] { return done; });
  CHECK(done);
}

// A set whose fetch fails after its first map is not in the cache: the next
// fetch asks again and gives every map (mitcad#6307).
void failedSetTests(const QString& cache) {
  const QString color = QStringLiteral("Metal047A_2K-JPG_Color.jpg");
  const QString normal = QStringLiteral("Metal047A_2K-JPG_NormalGL.jpg");
  const QString roughness = QStringLiteral("Metal047A_2K-JPG_Roughness.jpg");
  const QString folder = cache + QStringLiteral("/ambientcg/Metal047A/2k");
  FakeZip zip;
  zip.entries.insert(color, jpeg(Qt::gray));
  zip.entries.insert(normal, jpeg(QColor(128, 128, 255)));
  zip.entries.insert(roughness, jpeg(Qt::darkGray));
  auto fetcher = std::make_unique<ZipFetcher>();
  ZipFetcher* requests = fetcher.get();
  fetcher->answers.insert(QStringLiteral("https://ambientcg.com/get?file=Metal047A_2K-JPG.zip"),
                          QByteArray("zip of Metal009"));
  AmbientCgTextureSource source(zip.reader(), std::move(fetcher));
  QObject context;
  TextureAsset asset;
  asset.id = QStringLiteral("Metal047A");
  TextureFiles files;
  QString error;
  const auto fetch = [&] {
    bool done = false;
    source.fetch(asset, QStringLiteral("2k"), &context, {},
                 [&](const TextureFiles& got, const QString& why) {
                   files = got;
                   error = why;
                   done = true;
                 });
    waitFor([&] { return done; });
    CHECK(done);
  };
  const auto kept = [&] { return QDir(folder).entryList(QDir::AllEntries | QDir::NoDotAndDotDot); };
  const QStringList all{QStringLiteral("base_color"), QStringLiteral("normal"), QStringLiteral("roughness")};

  // The second map cannot be unpacked: the error, and nothing kept.
  zip.damaged = normal;
  fetch();
  CHECK(error.contains(QStringLiteral("its checksum is wrong")));
  CHECK(files.maps.isEmpty());
  CHECK(zip.extracted == (QStringList{color, normal}));
  CHECK(kept().isEmpty());
  // The last one is larger than a design embeds: the same.
  zip.damaged.clear();
  zip.tooLarge = roughness;
  fetch();
  CHECK(requests->requests.size() == 2);
  CHECK(error.contains(QStringLiteral("is larger than a design embeds")));
  CHECK(files.maps.isEmpty());
  CHECK(kept().isEmpty());

  // A base color image left there by an earlier MitCad, without a note: not
  // taken for the set. The sound zip gives every map, over the old image.
  zip.tooLarge.clear();
  {
    QFile old(folder + QLatin1Char('/') + color);
    CHECK(old.open(QIODevice::WriteOnly));
    old.write("left over");
  }
  fetch();
  CHECK(requests->requests.size() == 3);
  CHECK(error.isEmpty());
  CHECK(files.maps.keys() == all);
  QFile image(files.maps.value(QStringLiteral("base_color")));
  CHECK(image.open(QIODevice::ReadOnly) && image.readAll() == zip.entries.value(color));
  image.close();
  // Whole now: from the cache, though the set has no height image
  // (mitcad#6169: it was looked for).
  fetch();
  CHECK(requests->requests.size() == 3);
  CHECK(files.maps.keys() == all);
  // One of its maps gone: fetched again, every map.
  CHECK(QFile::remove(folder + QLatin1Char('/') + normal));
  fetch();
  CHECK(requests->requests.size() == 4);
  CHECK(error.isEmpty());
  CHECK(files.maps.keys() == all);
}

} // namespace

int ambientCgSourceTests() {
  QTemporaryDir dir;
  CHECK(dir.isValid());
  const QString cache = dir.filePath(QStringLiteral("cache"));
  const QByteArray previous = qgetenv("MITCAD_TEXTURES_DIR");
  qputenv("MITCAD_TEXTURES_DIR", cache.toUtf8());
  mapTests();
  fetchTests(cache);
  failedSetTests(cache);
  if (previous.isNull()) {
    qunsetenv("MITCAD_TEXTURES_DIR");
  } else {
    qputenv("MITCAD_TEXTURES_DIR", previous);
  }
  return failures;
}
MITCAD_UNIT_TEST(ambientCgSourceTests);
