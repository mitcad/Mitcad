// SPDX-License-Identifier: MIT
// ambientCG as the source of the library looks' textures (mitcad#4092),
// without the network or the bridge: the zip of a set answered by a fake
// fetcher and read by a fake zip reader, the maps taken by their names'
// endings (the OpenGL normal map, not the DirectX one; no displacement,
// previews or material files), the cache that makes a second fetch ask
// nothing, and the errors as sentences.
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
#include <QMap>
#include <QObject>
#include <QTemporaryDir>
#include <QThread>
#include <QUrl>

#include "materials/AmbientCgTextureSource.hpp"
#include "materials/TextureFetcher.hpp"
#include "materials/TextureSource.hpp"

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

  TextureZip reader() {
    TextureZip zip;
    zip.list = [this](const QString& file, QString* error) {
      QFile read(file);
      if (!read.open(QIODevice::ReadOnly) || read.readAll() != QByteArray("zip of Metal009")) {
        *error = QStringLiteral("not a zip");
        return QStringList();
      }
      return QStringList(entries.keys());
    };
    zip.extract = [this](const QString&, const QString& name, const QString& target) {
      extracted << name;
      QFile write(target);
      if (!QDir().mkpath(QFileInfo(target).absolutePath()) || !write.open(QIODevice::WriteOnly)) {
        return QStringLiteral("cannot write");
      }
      write.write(entries.value(name));
      return QString();
    };
    return zip;
  }
};

void mapTests() {
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Color.jpg")) == QStringLiteral("base_color"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_NormalGL.jpg")) == QStringLiteral("normal"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_NormalDX.jpg")).isEmpty());
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Roughness.jpg")) == QStringLiteral("roughness"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Metalness.jpg")) == QStringLiteral("metalness"));
  CHECK(ambientCgMapOf(QStringLiteral("Wood090A_2K-JPG_AmbientOcclusion.jpg")) == QStringLiteral("occlusion"));
  CHECK(ambientCgMapOf(QStringLiteral("Metal009_2K-JPG_Displacement.jpg")).isEmpty());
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
  CHECK(files.maps.keys() == (QStringList{QStringLiteral("base_color"), QStringLiteral("metalness"),
                                          QStringLiteral("normal"), QStringLiteral("roughness")}));
  const QString folder = cache + QStringLiteral("/ambientcg/Metal009/2k");
  CHECK(files.maps.value(QStringLiteral("normal")) == folder + QStringLiteral("/Metal009_2K-JPG_NormalGL.jpg"));
  CHECK(QFileInfo(files.maps.value(QStringLiteral("base_color"))).size() > 0);
  // Only the maps taken were unpacked, and the zip is not kept.
  CHECK(!zip.extracted.contains(QStringLiteral("Metal009_2K-JPG_NormalDX.jpg")));
  CHECK(!zip.extracted.contains(QStringLiteral("Metal009_2K-JPG_Displacement.jpg")));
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
  CHECK(requests->requests.size() == 1);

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
  const int asked = static_cast<int>(requests->requests.size());
  source.fetch(escape, QStringLiteral("2k"), &context, {},
               [&](const TextureFiles&, const QString& why) {
                 error = why;
                 done = true;
               });
  waitFor([&] { return done; });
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

} // namespace

int ambientCgSourceTests() {
  QTemporaryDir dir;
  CHECK(dir.isValid());
  const QString cache = dir.filePath(QStringLiteral("cache"));
  const QByteArray previous = qgetenv("MITCAD_TEXTURES_DIR");
  qputenv("MITCAD_TEXTURES_DIR", cache.toUtf8());
  mapTests();
  fetchTests(cache);
  if (previous.isNull()) {
    qunsetenv("MITCAD_TEXTURES_DIR");
  } else {
    qputenv("MITCAD_TEXTURES_DIR", previous);
  }
  return failures;
}
MITCAD_UNIT_TEST(ambientCgSourceTests);
