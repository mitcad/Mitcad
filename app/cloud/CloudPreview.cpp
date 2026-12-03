// SPDX-License-Identifier: MIT
#include "CloudPreview.hpp"

#include <algorithm>

#include <QBuffer>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSaveFile>

namespace mitcad::cloudpreview {

QString relativePath() { return QStringLiteral(".mitcad/preview.png"); }

QString filePath(const QString& root) { return QDir(root).filePath(relativePath()); }

QString rootFor(const ProjectState& project, bool cloudOn, const QString& design) {
  if (!cloudOn || project.kind != ProjectState::Kind::MitCadCloud || project.root.isEmpty() || design.isEmpty()) {
    return QString();
  }
  const QString root = QDir::cleanPath(project.root);
  const QString path = QDir::cleanPath(QFileInfo(design).absoluteFilePath());
  return path.startsWith(root + QLatin1Char('/')) ? root : QString();
}

QByteArray png(const QImage& image, QSize* size) {
  if (image.isNull()) {
    return QByteArray();
  }
  QImage picture = image.convertToFormat(image.hasAlphaChannel() ? QImage::Format_ARGB32 : QImage::Format_RGB32);
  for (;;) {
    QByteArray bytes;
    QBuffer buffer(&bytes);
    // Quality 0: PNG's strongest compression (the same pixels, a smaller
    // file).
    if (!buffer.open(QIODevice::WriteOnly) || !picture.save(&buffer, "PNG", 0)) {
      return QByteArray();
    }
    buffer.close();
    if (bytes.size() <= kMaxBytes || picture.width() <= kMinWidth) {
      if (size != nullptr) {
        *size = picture.size();
      }
      return bytes;
    }
    picture = picture.scaledToWidth(std::max(kMinWidth, picture.width() * 4 / 5), Qt::SmoothTransformation);
  }
}

Written write(const QString& root, const QImage& image) {
  Written written;
  const QByteArray bytes = png(image, &written.size);
  if (bytes.isEmpty()) {
    written.error = QStringLiteral("the picture could not be made");
    return written;
  }
  written.bytes = bytes.size();
  const QString path = filePath(root);
  QFile existing(path);
  if (existing.open(QIODevice::ReadOnly)) {
    const bool same = QCryptographicHash::hash(existing.readAll(), QCryptographicHash::Sha256) ==
                      QCryptographicHash::hash(bytes, QCryptographicHash::Sha256);
    existing.close();
    if (same) {
      return written; // the same picture: no new version
    }
  }
  if (!QDir().mkpath(QFileInfo(path).absolutePath())) {
    written.error = QStringLiteral("cannot make the folder %1").arg(QFileInfo(path).absolutePath());
    return written;
  }
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    written.error = file.errorString();
    return written;
  }
  written.changed = true;
  return written;
}

} // namespace mitcad::cloudpreview
