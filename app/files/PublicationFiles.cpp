// SPDX-License-Identifier: MIT
#include "PublicationFiles.hpp"

#include <utility>

#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QTemporaryDir>
#include <QThread>
#include <QtLogging>

#include "../web/WebPage.hpp"
#include "Libraries.hpp"
#include "RecentDesigns.hpp"

namespace mitcad::publication {

QStringList projectDesigns(const QString& root) {
  // The working copy's designs (on this computer only), in a steady order.
  QStringList found;
  if (root.isEmpty()) {
    return found;
  }
  QDirIterator it(root, {QStringLiteral("*.mitcad")}, QDir::Files, QDirIterator::Subdirectories);
  while (it.hasNext()) {
    const QString design = it.next();
    if (!design.contains(QStringLiteral("/.mitcad/"))) {
      found << design;
    }
  }
  found.sort();
  return found.mid(0, 24);
}

QStringList designPictures(const QStringList& designs) {
  QStringList found;
  for (const QString& design : designs) {
    const QString preview = recent::designPreviewPath(design);
    if (!preview.isEmpty() && QFileInfo::exists(preview)) {
      found << preview;
    }
    if (found.size() >= 12) {
      break;
    }
  }
  return found;
}

void makeViewer(QObject* context, const QStringList& designs,
                std::function<void(std::shared_ptr<QTemporaryDir> folder, const QStringList& files)> done) {
  auto folder = std::make_shared<QTemporaryDir>();
  if (designs.isEmpty() || !folder->isValid()) {
    done(folder, {});
    return;
  }
  auto made = std::make_shared<QStringList>();
  auto failed = std::make_shared<QStringList>();
  const QString base = folder->path();
  // Each design loaded and meshed off the UI thread (as the web viewer's
  // pages are), each in a folder of its own so that equal names stay apart.
  QThread* worker = QThread::create([designs, base, made, failed] {
    for (qsizetype i = 0; i < designs.size(); ++i) {
      const QString dir = QDir(base).filePath(QString::number(i));
      QDir().mkpath(dir);
      const QFileInfo design(designs[i]);
      const QString out = QDir(dir).filePath(design.completeBaseName() + QStringLiteral(".glb"));
      web::GltfOptions options;
      options.binary = true;
      const web::GltfResult result = web::writeGltfOfFile(designs[i], out, options);
      if (result.ok) {
        *made << out;
      } else {
        *failed << QStringLiteral("%1: %2").arg(design.fileName(), result.error);
      }
    }
  });
  QObject::connect(worker, &QThread::finished, worker, &QObject::deleteLater);
  QObject::connect(worker, &QThread::finished, context, [folder, made, failed, done = std::move(done)] {
    for (const QString& failure : std::as_const(*failed)) {
      qWarning().noquote() << QStringLiteral("Start page publish: no 3D view of %1").arg(failure);
    }
    done(folder, *made);
  });
  worker->start();
}

void readLicensedParts(QObject* context, const QStringList& designs,
                       std::function<void(const QStringList& names)> done) {
  if (designs.isEmpty()) {
    done({});
    return;
  }
  auto names = std::make_shared<QStringList>();
  auto failure = std::make_shared<QString>();
  QThread* worker = QThread::create([designs, names, failure] {
    const QJsonObject answer =
        libraryCommand({{QStringLiteral("cmd"), QStringLiteral("design_library_parts")},
                        {QStringLiteral("designs"), QJsonArray::fromStringList(designs)}});
    *failure = answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
    for (const QJsonValue& value : answer.value(QStringLiteral("parts")).toArray()) {
      const QJsonObject part = value.toObject();
      const QString name = part.value(QStringLiteral("name")).toString();
      if (part.value(QStringLiteral("subscriber")).toBool() && !name.isEmpty() && !names->contains(name)) {
        *names << name;
      }
    }
  });
  QObject::connect(worker, &QThread::finished, worker, &QObject::deleteLater);
  QObject::connect(worker, &QThread::finished, context, [names, failure, done = std::move(done)] {
    if (!failure->isEmpty()) {
      qWarning().noquote() << QStringLiteral("Publish: the designs' library parts not read: %1").arg(*failure);
    } else {
      qInfo().noquote() << QStringLiteral("Publish: parts that keep their own license: %1")
                               .arg(names->isEmpty() ? QStringLiteral("none") : names->join(QStringLiteral(", ")));
    }
    done(*names);
  });
  worker->start();
}

bool copyPreview(const QString& design, const QString& copy) {
  const QString preview = recent::designPreviewPath(design);
  const QString copied = recent::designPreviewPath(copy);
  if (preview.isEmpty() || copied.isEmpty() || !QFileInfo::exists(preview)) {
    return false;
  }
  QDir().mkpath(QFileInfo(copied).absolutePath());
  QFile::remove(copied);
  const bool done = QFile::copy(preview, copied);
  qInfo().noquote() << (done ? QStringLiteral("Cloud publish design: the preview copied with it")
                             : QStringLiteral("Cloud publish design: the preview not copied"));
  return done;
}

} // namespace mitcad::publication
