// SPDX-License-Identifier: MIT
// A library sent from the command line with its components' 3D views
// (mitcad#8141): what Publish to Library does (app/library/LibrarySending.cpp),
// without a window. MitCad Cloud's client has no geometry kernel, so the views
// are made here, of the designs opened as mitcad-cli opens them, by the
// application's writer (app/web/ComponentView.hpp), and `library_submit` gets
// the files.
#include "cloud-library-views.hpp"

#include <clocale>
#include <exception>
#include <iostream>
#include <memory>
#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

#include "framework/Json.hpp"
#include "import.hpp"
#include "rust/cxx.h"
#include "web/ComponentView.hpp"

namespace mitcad::cli {

namespace {

QJsonObject object_of(const std::string& json) {
  return QJsonDocument::fromJson(QByteArray::fromStdString(json)).object();
}

QJsonObject run(const QJsonObject& command, const mitcad::SyncControl& control) {
  return parseObject(mitcad::cloud_command(rustStr(compactJson(command)), control));
}

// Qt's image plugins read a design's textures and need the application
// object, which the caller holds and ends: left to a static it would end in
// exit(), among the destructors of the libraries' own statics (W-1039). It is
// made after the first design is read, as gltf.cpp makes it: on Unix it takes
// the user's locale, of which numbers stay the C one.
void need_application(std::unique_ptr<QCoreApplication>& application) {
  static int argc = 1;
  static char name[] = "mitcad-cli";
  static char* argv[] = {name, nullptr};
  if (QCoreApplication::instance() == nullptr) {
    application = std::make_unique<QCoreApplication>(argc, argv);
    std::setlocale(LC_NUMERIC, "C");
  }
}

// The view of the design at `design`, written to `path`; why there is none,
// "" when there is. `application` takes Qt's application object when there is
// none yet; the caller ends it after the last view. On a Mac (arm64) the
// command ended with signal 11 in 10 of 10 runs when the object lived on until
// exit(), and in none of 10 since.
QString make_view(const QString& design, const QString& path, qint64 max_bytes,
                  std::unique_ptr<QCoreApplication>& application) {
  try {
    rust::Box<mitcad::Document> document = open_document(design.toStdString());
    need_application(application);
    const QFileInfo file(design);
    web::ComponentViewOptions options;
    options.maxBytes = max_bytes;
    options.title = file.completeBaseName();
    options.designFolder = file.absolutePath();
    const web::GltfResult made = web::writeComponentView(*document, path, options);
    if (made.ok) {
      return QString();
    }
    return made.error.isEmpty() ? QStringLiteral("its 3D view could not be made") : made.error;
  } catch (const std::exception& error) {
    return errorText(error);
  }
}

} // namespace

bool makes_library_views(const std::string& json) {
  const QJsonObject command = object_of(json);
  return command.value(QStringLiteral("cmd")).toString() == QLatin1String("library_submit") &&
         command.value(QStringLiteral("make_views")).toBool();
}

std::string submit_with_library_views(const std::string& json, const mitcad::SyncControl& control) {
  QJsonObject submit = object_of(json);
  submit.remove(QStringLiteral("make_views"));
  QJsonObject ask{{QStringLiteral("cmd"), QStringLiteral("library_views")}};
  for (const char* key : {"service", "dir", "stage"}) {
    ask.insert(QLatin1String(key), submit.value(QLatin1String(key)));
  }
  const QJsonObject asked = run(ask, control);
  if (!asked.value(QStringLiteral("error")).isNull()) {
    return compactJson(asked).toStdString();
  }
  const QTemporaryDir folder;
  const QJsonArray needed = asked.value(QStringLiteral("needed")).toArray();
  const qint64 max_bytes = asked.value(QStringLiteral("max_bytes")).toInteger();
  // The views that the caller gives stay as they are.
  QJsonArray views = submit.value(QStringLiteral("views")).toArray();
  QStringList given;
  for (const QJsonValue& view : std::as_const(views)) {
    given << view.toObject().value(QStringLiteral("component")).toString();
  }
  std::unique_ptr<QCoreApplication> application;
  for (qsizetype at = 0; at < needed.size(); ++at) {
    const QJsonObject view = needed.at(at).toObject();
    const QString component = view.value(QStringLiteral("component")).toString();
    if (given.contains(component)) {
      continue;
    }
    std::cerr << "3D view " << at + 1 << " of " << needed.size() << ": "
              << view.value(QStringLiteral("name")).toString().toStdString() << "\n";
    const QString path = folder.filePath(QStringLiteral("%1.glb").arg(at));
    const QString error =
        folder.isValid()
            ? make_view(view.value(QStringLiteral("design")).toString(), path, max_bytes, application)
            : QStringLiteral("no temporary folder for its 3D view: %1").arg(folder.errorString());
    QJsonObject made{{QStringLiteral("component"), component},
                     {QStringLiteral("key"), view.value(QStringLiteral("key"))}};
    if (error.isEmpty()) {
      made.insert(QStringLiteral("file"), path);
    } else {
      made.insert(QStringLiteral("error"), error);
    }
    views.append(made);
  }
  application.reset(); // only the views need it
  submit.insert(QStringLiteral("views"), views);
  QJsonObject answer = run(submit, control);
  // A refresh token rotated by the first command goes to the caller too.
  if (answer.value(QStringLiteral("session")).isNull()) {
    answer.insert(QStringLiteral("session"), asked.value(QStringLiteral("session")));
  }
  return compactJson(answer).toStdString();
}

} // namespace mitcad::cli
