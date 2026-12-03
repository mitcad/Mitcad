// SPDX-License-Identifier: MIT
// A MitCad Cloud project's picture (mitcad#2357, cloud/CloudPreview.hpp):
// a save writes `.mitcad/preview.png` once per changed picture (the same
// picture again writes nothing, so it adds no version); only a MitCad
// Cloud working copy's design while MitCad Cloud is on gets one, never a
// local or git project, a loose file or a design saved elsewhere; the PNG
// is 1200 x 900 within its size, and a picture too full of detail for it
// is made smaller, its shape kept.
#include "UnitTests.hpp"
#include "cloud/CloudPreview.hpp"

#include <cstdio>

#include <QColor>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImage>
#include <QPainter>
#include <QRandomGenerator>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cloud_preview.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A design's view as the snapshot gives it: a shaded box over a
// transparent background.
QImage picture(const QColor& color) {
  QImage image(cloudpreview::kWidth, cloudpreview::kHeight, QImage::Format_ARGB32);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(Qt::NoPen);
  painter.setBrush(color);
  painter.drawRect(300, 200, 600, 450);
  painter.setBrush(color.darker(140));
  painter.drawEllipse(500, 300, 200, 200);
  painter.end();
  return image;
}

QByteArray readAll(const QString& path) {
  QFile file(path);
  return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

void onlyMitCadCloudProjects(const QString& folder) {
  ProjectState cloud;
  cloud.kind = ProjectState::Kind::MitCadCloud;
  cloud.root = folder + QStringLiteral("/Gearbox");
  const QString design = cloud.root + QStringLiteral("/parts/shaft.mitcad");
  CHECK(cloudpreview::rootFor(cloud, true, design) == QDir::cleanPath(cloud.root));
  // Off: the working copy is a local folder.
  CHECK(cloudpreview::rootFor(cloud, false, design).isEmpty());
  // A design saved outside the working copy (Save As elsewhere).
  CHECK(cloudpreview::rootFor(cloud, true, folder + QStringLiteral("/Gearbox copy/shaft.mitcad")).isEmpty());
  CHECK(cloudpreview::rootFor(cloud, true, QString()).isEmpty());
  // A local project, one with a git remote, a folder without versions and
  // a loose file never get one.
  for (const ProjectState::Kind kind : {ProjectState::Kind::Local, ProjectState::Kind::Cloud,
                                        ProjectState::Kind::NoHistory, ProjectState::Kind::None}) {
    ProjectState other = cloud;
    other.kind = kind;
    CHECK(cloudpreview::rootFor(other, true, design).isEmpty());
  }
}

void writtenOncePerChangedPicture(const QString& folder) {
  const QString root = folder + QStringLiteral("/Lamp");
  const QString path = cloudpreview::filePath(root);
  CHECK(cloudpreview::relativePath() == QStringLiteral(".mitcad/preview.png"));
  CHECK(path == root + QStringLiteral("/.mitcad/preview.png"));
  // The first save writes it (its folder made).
  const cloudpreview::Written first = cloudpreview::write(root, picture(QColor(70, 130, 180)));
  CHECK(first.error.isEmpty());
  CHECK(first.changed);
  CHECK(first.size == QSize(cloudpreview::kWidth, cloudpreview::kHeight));
  CHECK(first.bytes > 0 && first.bytes <= cloudpreview::kMaxBytes);
  CHECK(QFileInfo(path).isFile());
  const QByteArray firstBytes = readAll(path);
  CHECK(firstBytes.size() == first.bytes);
  const QImage read = QImage::fromData(firstBytes, "PNG");
  CHECK(read.size() == QSize(cloudpreview::kWidth, cloudpreview::kHeight));
  CHECK(read.hasAlphaChannel());
  CHECK(qAlpha(read.pixel(5, 5)) == 0); // the background stays transparent
  // The same picture again: nothing written, so no new version.
  const QDateTime written = QFileInfo(path).lastModified();
  const cloudpreview::Written same = cloudpreview::write(root, picture(QColor(70, 130, 180)));
  CHECK(same.error.isEmpty());
  CHECK(!same.changed);
  CHECK(readAll(path) == firstBytes);
  CHECK(QFileInfo(path).lastModified() == written);
  // A changed picture is written again.
  const cloudpreview::Written changed = cloudpreview::write(root, picture(QColor(200, 90, 40)));
  CHECK(changed.error.isEmpty());
  CHECK(changed.changed);
  CHECK(readAll(path) != firstBytes);
  // And not again while it stays the same.
  CHECK(!cloudpreview::write(root, picture(QColor(200, 90, 40))).changed);
  // A null picture writes nothing and says why.
  const cloudpreview::Written none = cloudpreview::write(root, QImage());
  CHECK(!none.changed);
  CHECK(!none.error.isEmpty());
}

void withinItsSize() {
  // Noise does not compress: made narrower, its shape kept, never below
  // the narrowest.
  QImage noise(cloudpreview::kWidth, cloudpreview::kHeight, QImage::Format_ARGB32);
  QRandomGenerator random(2357);
  for (int y = 0; y < noise.height(); ++y) {
    auto* row = reinterpret_cast<QRgb*>(noise.scanLine(y));
    for (int x = 0; x < noise.width(); ++x) {
      row[x] = random.generate() | 0xff000000u;
    }
  }
  QSize size;
  const QByteArray png = cloudpreview::png(noise, &size);
  CHECK(!png.isEmpty());
  CHECK(size.width() < cloudpreview::kWidth);
  CHECK(size.width() >= cloudpreview::kMinWidth);
  CHECK(qAbs(size.width() * cloudpreview::kHeight - size.height() * cloudpreview::kWidth) <= cloudpreview::kWidth);
  CHECK(QImage::fromData(png, "PNG").size() == size);
  // An ordinary view fits at its full size.
  QSize full;
  CHECK(cloudpreview::png(picture(QColor(120, 120, 120)), &full).size() <= cloudpreview::kMaxBytes);
  CHECK(full == QSize(cloudpreview::kWidth, cloudpreview::kHeight));
  CHECK(cloudpreview::png(QImage()).isEmpty());
}

int cloudPreviewTests() {
  failures = 0;
  QTemporaryDir folder;
  CHECK(folder.isValid());
  if (!folder.isValid()) {
    return failures;
  }
  onlyMitCadCloudProjects(folder.path());
  writtenOncePerChangedPicture(folder.path());
  withinItsSize();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cloudPreviewTests);
