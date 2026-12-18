// SPDX-License-Identifier: MIT
#include "CloudClient.hpp"

#include <exception>

#include <QCoreApplication>
#include <QDesktopServices>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QProcess>
#include <QRegularExpression>
#include <QSettings>
#include <QStandardPaths>
#include <QUrl>
#include <QtLogging>

#include "../files/RemoteTask.hpp"
#include "../framework/Json.hpp"
#include "../framework/OutsideProgram.hpp"
#include "CloudService.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {
namespace {

// The file's texts in the context CloudClient (lupdate records them).
struct Text {
  Q_DECLARE_TR_FUNCTIONS(CloudClient)
};

// The address given with --cloud-service for this run ("" none).
QString& serviceOption() {
  static QString option;
  return option;
}

// A name made safe as a folder's name on every system.
QString folderName(const QString& name) {
  QString safe = name.trimmed();
  static const QRegularExpression unsafe(QStringLiteral("[\\\\/:*?\"<>|\\x00-\\x1f]"));
  safe.replace(unsafe, QStringLiteral("_"));
  while (safe.endsWith(QLatin1Char('.')) || safe.endsWith(QLatin1Char(' '))) {
    safe.chop(1);
  }
  if (safe.isEmpty()) {
    safe = QStringLiteral("Project");
  }
  return safe.left(80);
}

} // namespace

void setCloudServiceOption(const QString& address) { serviceOption() = address.trimmed(); }

void setCloudAppVersion(const QString& version) {
  if (!cloud_set_app_version(rustStr(version.toUtf8()))) {
    qWarning("MitCad Cloud: the app's version was set after the first request");
  }
}

QString cloudServiceAddress() {
  return cloudServiceAddressFrom(serviceOption(), qEnvironmentVariable("MITCAD_CLOUD_SERVICE"),
                                 QSettings().value(QStringLiteral("cloud/service")).toString());
}

QString cloudWorkingCopiesFolder() {
  const QString data = QStandardPaths::writableLocation(QStandardPaths::AppDataLocation);
  return QDir::cleanPath(data + QStringLiteral("/MitCad Cloud"));
}

QString cloudWorkingCopyFolder(const QString& space, const QString& project, const QString& id) {
  const QString base = cloudWorkingCopiesFolder() + QLatin1Char('/') +
                       folderName(space.isEmpty() ? QStringLiteral("Shared") : space) + QLatin1Char('/') +
                       folderName(project);
  for (int n = 1; n < 1000; ++n) {
    const QString folder = n == 1 ? base : QStringLiteral("%1 %2").arg(base).arg(n);
    // Empty with its hidden entries counted: a working copy of a project
    // without designs holds only its .mitcad folder, which QDir's default
    // filter skips on macOS and Linux, so an earlier project's copy was
    // taken for a free folder and the new project refused as not empty
    // (0.80.0's macOS gate, start-groups line 161).
    if (!QFileInfo::exists(folder) ||
        QDir(folder).isEmpty(QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System)) {
      return folder;
    }
    // The same project's working copy is opened again.
    QFile state(folder + QStringLiteral("/.mitcad/local/cloud.json"));
    if (state.open(QIODevice::ReadOnly) && state.size() < (32 << 20)) {
      const QJsonObject json = QJsonDocument::fromJson(state.readAll()).object();
      const QString known = json.value(QStringLiteral("project_id")).isString()
                                ? json.value(QStringLiteral("project_id")).toString()
                                : json.value(QStringLiteral("files")).toObject().isEmpty()
                                      ? QString()
                                      : json.value(QStringLiteral("files")).toObject().begin()->toObject().value(
                                            QStringLiteral("file_id")).toString();
      // The same project of the same service (another service's working
      // copy with an equal id is not this one's).
      const QString service = cloudServiceAddress();
      if (!id.isEmpty() && known == id && json.value(QStringLiteral("service")).toString() == service) {
        return folder;
      }
    }
  }
  return base;
}

QJsonObject cloudCommandNow(const QJsonObject& command) {
  try {
    const rust::Box<SyncControl> control = new_sync_control();
    return parseObject(cloud_command(rustStr(compactJson(command)), *control));
  } catch (const std::exception& e) {
    return {{QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), QStringLiteral("other")},
                                                  {QStringLiteral("message"), errorText(e)}}}};
  }
}

RemoteTask* cloudTask(const QJsonObject& command, QObject* parent) {
  const QByteArray json = compactJson(command);
  return RemoteTask::custom(
      command.value(QStringLiteral("cmd")).toString(),
      [json](const SyncControl& control) { return parseObject(cloud_command(rustStr(json), control)); }, parent);
}

QString cloudErrorClass(const QJsonObject& answer) {
  return answer.value(QStringLiteral("error")).toObject().value(QStringLiteral("class")).toString();
}

QString cloudErrorText(const QJsonObject& answer) {
  const QJsonObject error = answer.value(QStringLiteral("error")).toObject();
  if (error.isEmpty()) {
    return {};
  }
  const QString cls = error.value(QStringLiteral("class")).toString();
  // A request the service refused (400, 403, 409): its own reason, when it
  // gives one in words (mitcad#2355: "Personal spaces have no folders; make
  // a project." rather than "MitCad Cloud refused the request"). Never one
  // that carries an id.
  if (cls == QLatin1String("bad_request") || cls == QLatin1String("forbidden") || cls == QLatin1String("name_taken") ||
      cls == QLatin1String("other")) {
    const QString said =
        error.value(QStringLiteral("detail")).toObject().value(QStringLiteral("message")).toString().simplified();
    static const QRegularExpression id(QStringLiteral("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-|[0-9a-fA-F]{24,}"));
    if (!said.isEmpty() && said.size() <= 300 && !id.match(said).hasMatch()) {
      return said;
    }
  }
  if (cls == QLatin1String("signed_out")) {
    return Text::tr("Sign in to MitCad Cloud first.");
  }
  if (cls == QLatin1String("sign_in_ended")) {
    return Text::tr("Your MitCad Cloud sign-in has ended. Sign in again; your saves are kept on this computer.");
  }
  if (cls == QLatin1String("network")) {
    return Text::tr("MitCad Cloud is not reachable. Saves stay on this computer and upload later.");
  }
  if (cls == QLatin1String("not_found")) {
    return Text::tr("It is no longer in MitCad Cloud, or you no longer have access to it.");
  }
  if (cls == QLatin1String("forbidden")) {
    return Text::tr("You do not have the right for this.");
  }
  if (cls == QLatin1String("locked")) {
    return Text::tr("Someone else is editing it.");
  }
  if (cls == QLatin1String("not_newest")) {
    return Text::tr("Someone else saved a newer version first.");
  }
  if (cls == QLatin1String("quota_exceeded")) {
    return Text::tr("The storage is full. Your save is kept on this computer and uploads when there is space.");
  }
  if (cls == QLatin1String("name_taken")) {
    return Text::tr("That name is taken. Choose another one.");
  }
  if (cls == QLatin1String("too_many_requests")) {
    return Text::tr("Too many attempts. Try again in a moment.");
  }
  if (cls == QLatin1String("timed_out")) {
    return Text::tr("Could not sign in: the browser did not answer within 5 minutes.");
  }
  if (cls == QLatin1String("cancelled")) {
    return Text::tr("Canceled.");
  }
  // The core's own words (a folder that is not usable, a file it cannot
  // read): they never carry ids.
  return error.value(QStringLiteral("message")).toString();
}

QString cloudRoleText(const QString& role) {
  if (role == QLatin1String("viewer")) {
    return Text::tr("Viewer");
  }
  if (role == QLatin1String("reader")) {
    return Text::tr("Reader");
  }
  if (role == QLatin1String("commenter")) {
    return Text::tr("Commenter");
  }
  if (role == QLatin1String("editor")) {
    return Text::tr("Editor");
  }
  if (role == QLatin1String("manager")) {
    return Text::tr("Manager");
  }
  return {};
}

bool openCloudSignInPage(const QString& url) {
  const QString program = qEnvironmentVariable("MITCAD_TEST_CLOUD_BROWSER").trimmed();
  if (!program.isEmpty()) {
    QStringList arguments = QProcess::splitCommand(program);
    const QString executable = arguments.isEmpty() ? QString() : arguments.takeFirst();
    arguments << url;
    qInfo().noquote() << QStringLiteral("MitCad Cloud: sign-in page opened with the test's program %1").arg(executable);
    // The user's environment, as a browser of theirs gets (mitcad#4099).
    return startOutsideProgram(executable, arguments);
  }
  return QDesktopServices::openUrl(QUrl(url));
}

} // namespace mitcad
