// SPDX-License-Identifier: MIT
// The Projects panel's Show Previews (mitcad#7411): a design's saved preview
// found and scaled to the row's slot, none for a design without one or with
// a file that is no picture, a new one after a save, and the row's icon: the
// picture as large as fits, or the preset's icon centered in the same slot.
#include "UnitTests.hpp"
#include "projects/DesignPreviews.hpp"

#include <cstdio>
#include <functional>

#include <QByteArray>
#include <QColor>
#include <QCoreApplication>
#include <QDateTime>
#include <QDeadlineTimer>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QIcon>
#include <QImage>
#include <QPixmap>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QThread>

#include "files/RecentDesigns.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "design_previews.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// Waits for `done` with the events turning.
bool waitFor(const std::function<bool()>& done) {
  const QDeadlineTimer limit(20000);
  while (!done()) {
    if (limit.hasExpired()) {
      return false;
    }
    QCoreApplication::processEvents();
    QThread::msleep(1);
  }
  return true;
}

// A design's preview as a save writes it, at `when`.
void writePreview(const QString& design, const QSize& size, const QColor& color, const QDateTime& when) {
  const QString path = recent::designPreviewPath(design);
  QDir().mkpath(QFileInfo(path).absolutePath());
  QImage image(size, QImage::Format_RGB32);
  image.fill(color);
  CHECK(image.save(path, "PNG"));
  QFile file(path);
  CHECK(file.open(QIODevice::ReadWrite));
  CHECK(file.setFileTime(when, QFileDevice::FileModificationTime));
}

void pictureTests(const QTemporaryDir& folder) {
  const QString plate = folder.filePath(QStringLiteral("plate.mitcad"));
  const QString base = folder.filePath(QStringLiteral("base.mitcad"));
  const QString broken = folder.filePath(QStringLiteral("broken.mitcad"));
  const QDateTime saved = QDateTime::currentDateTime().addSecs(-60);
  writePreview(plate, QSize(256, 128), Qt::red, saved);
  {
    QFile file(recent::designPreviewPath(broken));
    CHECK(file.open(QIODevice::WriteOnly));
    file.write("no picture");
  }

  QStringList told;
  DesignPreviews previews([&told](const QStringList& designs) { told << designs; });
  previews.setDesigns({plate, base, broken}, QSize(72, 48));
  CHECK(waitFor([&] { return previews.known(plate) && previews.known(base) && previews.known(broken); }));
  CHECK(previews.picture(plate).size() == QSize(72, 36));
  CHECK(previews.picture(plate).pixelColor(36, 18) == QColor(Qt::red));
  CHECK(previews.picture(base).isNull());
  CHECK(previews.picture(broken).isNull());

  // Saved again, and a first save: these two alone are told.
  told.clear();
  writePreview(plate, QSize(128, 256), Qt::blue, saved.addSecs(30));
  writePreview(base, QSize(256, 128), Qt::red, saved.addSecs(30));
  previews.look(plate);
  previews.look(broken);
  previews.look(base);
  CHECK(waitFor([&] { return told.size() >= 2; }));
  told.sort();
  CHECK(told == QStringList({base, plate}));
  CHECK(previews.picture(plate).size() == QSize(24, 48));
  CHECK(previews.picture(plate).pixelColor(12, 24) == QColor(Qt::blue));
  CHECK(!previews.picture(base).isNull());
}

void iconTests() {
  const QSize slot(72, 48);
  QPixmap green(16, 16);
  green.fill(Qt::green);
  const QIcon preset(green);
  // A picture as high as the slot, centered in it.
  QImage tall(24, 48, QImage::Format_RGB32);
  tall.fill(Qt::blue);
  QImage drawn = designRowIcon(tall, preset, slot, 16).pixmap(slot, 1.0).toImage();
  CHECK(drawn.size() == slot);
  CHECK(drawn.pixelColor(36, 24) == QColor(Qt::blue));
  CHECK(drawn.pixelColor(10, 24).alpha() == 0);
  // Without one the preset's icon in its own size, in the same slot.
  drawn = designRowIcon(QImage(), preset, slot, 16).pixmap(slot, 1.0).toImage();
  CHECK(drawn.size() == slot);
  CHECK(drawn.pixelColor(36, 24) == QColor(Qt::green));
  CHECK(drawn.pixelColor(24, 24).alpha() == 0);
  CHECK(drawn.pixelColor(36, 12).alpha() == 0);
}

} // namespace

int designPreviewTests() {
  failures = 0;
  const QTemporaryDir folder;
  CHECK(folder.isValid());
  const bool had = qEnvironmentVariableIsSet("MITCAD_THUMBNAIL_DIR");
  const QByteArray before = qgetenv("MITCAD_THUMBNAIL_DIR");
  qputenv("MITCAD_THUMBNAIL_DIR", QFile::encodeName(folder.filePath(QStringLiteral("thumbnails"))));
  pictureTests(folder);
  if (had) {
    qputenv("MITCAD_THUMBNAIL_DIR", before);
  } else {
    qunsetenv("MITCAD_THUMBNAIL_DIR");
  }
  iconTests();
  return failures;
}
MITCAD_UNIT_TEST(designPreviewTests);
