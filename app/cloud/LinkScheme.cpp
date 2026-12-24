// SPDX-License-Identifier: MIT
#include "LinkScheme.hpp"

#include <optional>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QProcessEnvironment>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSettings>
#include <QStandardPaths>
#include <QtLogging>

#include "../framework/DesktopEntry.hpp"
#include "../framework/OutsideProgram.hpp"
#include "../framework/TrialIdentity.hpp"

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <shlobj.h>
#endif

namespace mitcad::links {
namespace {

const QString kAskKey = QStringLiteral("links/askScheme");

// The context lupdate gives tr() in this namespace.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::links", text); }

// A path as compared: the file's own when it is there, else cleaned.
QString normalised(const QString& path) {
  if (path.isEmpty()) {
    return QString();
  }
  const QFileInfo info(QDir::fromNativeSeparators(path));
  const QString canonical = info.canonicalFilePath();
  return QDir::cleanPath(canonical.isEmpty() ? info.absoluteFilePath() : canonical);
}

#ifndef Q_OS_WIN

// The scheme's MIME type on Linux desktops and this MitCad's usual desktop
// file (packaging/linux/mitcad.desktop, the AppImage's of DesktopEntry).
const QString kMime = QStringLiteral("x-scheme-handler/mitcad");
const QString kDesktopId = QStringLiteral("mitcad.desktop");
// How long xdg-mime may take, in milliseconds.
constexpr int kProcessMs = 3000;

QString readText(const QString& path) {
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly)) {
    return QString();
  }
  return QString::fromUtf8(file.readAll());
}

bool writeText(const QString& path, const QString& text) {
  if (!QDir().mkpath(QFileInfo(path).absolutePath())) {
    return false;
  }
  QSaveFile file(path);
  const QByteArray bytes = text.toUtf8();
  return file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size() && file.commit();
}

#endif

#ifdef Q_OS_WIN

// The command of the scheme's shell\open\command in a Classes key ("" none).
// Read through the Classes key itself, which is there: QSettings would make
// a missing key it is opened on.
QString registryCommand(const QString& classes) {
  if (classes.isEmpty()) {
    return QString();
  }
  const QSettings key(classes, QSettings::Registry64Format);
  return key.value(QStringLiteral("mitcad/shell/open/command/Default")).toString();
}

QString registryHandler(const SchemeLocation& location) {
  QString command = registryCommand(location.userClasses);
  if (command.isEmpty()) {
    command = registryCommand(location.machineClasses);
  }
  return command.isEmpty() ? QString() : commandProgram(command);
}

bool registryRegister(const SchemeLocation& location, SchemeFailure* failure) {
  const QString program = QDir::toNativeSeparators(location.program);
  QSettings key(location.userClasses, QSettings::Registry64Format);
  // The installer's keys (packaging/windows/filetype.nsh), the user's own.
  key.setValue(QStringLiteral("mitcad/Default"), QStringLiteral("URL:MitCad link"));
  key.setValue(QStringLiteral("mitcad/URL Protocol"), QString());
  key.setValue(QStringLiteral("mitcad/DefaultIcon/Default"), QStringLiteral("\"%1\",0").arg(program));
  key.setValue(QStringLiteral("mitcad/shell/open/command/Default"), commandFor(location.program));
  key.sync();
  if (key.status() != QSettings::NoError) {
    qDebug().noquote() << QStringLiteral("Links: could not write %1\\mitcad").arg(location.userClasses);
    *failure = SchemeFailure::Refused;
    return false;
  }
  qDebug().noquote() << QStringLiteral("Links: registered in %1\\mitcad").arg(location.userClasses);
  if (location.notify) {
    // As the installer: the shell reads the associations again.
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, nullptr, nullptr);
  }
  return true;
}

#else

// The XDG folders of a location: its own, else the process's, else the
// specification's defaults.
struct XdgFolders {
  QString dataHome;
  QString configHome;
  QStringList dataDirs;
  QStringList configDirs;
};

QStringList environmentList(const char* name, const QStringList& fallback) {
  const QStringList list = qEnvironmentVariable(name).split(QLatin1Char(':'), Qt::SkipEmptyParts);
  return list.isEmpty() ? fallback : list;
}

XdgFolders xdgFolders(const SchemeLocation& location) {
  XdgFolders folders;
  folders.dataHome = location.dataHome;
  if (folders.dataHome.isEmpty()) {
    folders.dataHome = qEnvironmentVariable("XDG_DATA_HOME");
  }
  if (folders.dataHome.isEmpty()) {
    folders.dataHome = QDir::home().filePath(QStringLiteral(".local/share"));
  }
  folders.configHome = location.configHome;
  if (folders.configHome.isEmpty()) {
    folders.configHome = qEnvironmentVariable("XDG_CONFIG_HOME");
  }
  if (folders.configHome.isEmpty()) {
    folders.configHome = QDir::home().filePath(QStringLiteral(".config"));
  }
  folders.dataDirs = location.isolated ? location.dataDirs
                                       : environmentList("XDG_DATA_DIRS", {QStringLiteral("/usr/local/share"),
                                                                           QStringLiteral("/usr/share")});
  folders.configDirs =
      location.isolated ? location.configDirs : environmentList("XDG_CONFIG_DIRS", {QStringLiteral("/etc/xdg")});
  return folders;
}

// xdg-mime's answer, nothing when it is not there or failed. An isolated
// location gives it only its own folders, and no desktop's tools.
std::optional<QString> runXdgMime(const SchemeLocation& location, const XdgFolders& folders,
                                  const QStringList& arguments) {
  const QString tool = QStandardPaths::findExecutable(QStringLiteral("xdg-mime"));
  if (tool.isEmpty()) {
    return std::nullopt;
  }
  // The user's environment, without MitCad's own changes (mitcad#4099):
  // xdg-mime may run the desktop's Qt tools.
  QProcessEnvironment environment = userEnvironment();
  if (location.isolated) {
    environment.insert(QStringLiteral("XDG_DATA_HOME"), folders.dataHome);
    environment.insert(QStringLiteral("XDG_CONFIG_HOME"), folders.configHome);
    environment.insert(QStringLiteral("XDG_DATA_DIRS"), folders.dataDirs.join(QLatin1Char(':')));
    environment.insert(QStringLiteral("XDG_CONFIG_DIRS"), folders.configDirs.join(QLatin1Char(':')));
    for (const char* name : {"XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION", "KDE_FULL_SESSION",
                             "KDE_SESSION_VERSION", "GNOME_DESKTOP_SESSION_ID", "XDG_MENU_PREFIX", "DISPLAY",
                             "WAYLAND_DISPLAY"}) {
      environment.remove(QString::fromLatin1(name));
    }
    // No session bus either: xdg-mime would ask it which desktop runs.
    environment.insert(QStringLiteral("DBUS_SESSION_BUS_ADDRESS"),
                       QStringLiteral("unix:path=/nonexistent/mitcad-link-scheme-bus"));
  }
  QProcess process;
  process.setProcessEnvironment(environment);
  process.start(tool, arguments);
  if (!process.waitForFinished(kProcessMs)) {
    process.kill();
    process.waitForFinished(500);
    qDebug().noquote() << QStringLiteral("Links: xdg-mime %1 did not answer").arg(arguments.join(QLatin1Char(' ')));
    return std::nullopt;
  }
  if (process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0) {
    qDebug().noquote() << QStringLiteral("Links: xdg-mime %1 failed (%2)")
                              .arg(arguments.join(QLatin1Char(' ')))
                              .arg(process.exitCode());
    return std::nullopt;
  }
  return QString::fromUtf8(process.readAllStandardOutput()).trimmed();
}

// The default handler's desktop id: xdg-mime's, else the mimeapps.list
// files in the specification's order.
QString defaultHandlerId(const SchemeLocation& location, const XdgFolders& folders) {
  if (const std::optional<QString> answer =
          runXdgMime(location, folders, {QStringLiteral("query"), QStringLiteral("default"), kMime})) {
    return answer->section(QLatin1Char('\n'), 0, 0).trimmed();
  }
  QStringList lists{QDir(folders.configHome).filePath(QStringLiteral("mimeapps.list"))};
  for (const QString& folder : folders.configDirs) {
    lists << QDir(folder).filePath(QStringLiteral("mimeapps.list"));
  }
  lists << QDir(folders.dataHome).filePath(QStringLiteral("applications/mimeapps.list"));
  for (const QString& folder : folders.dataDirs) {
    lists << QDir(folder).filePath(QStringLiteral("applications/mimeapps.list"));
  }
  for (const QString& list : lists) {
    const QString id = defaultHandlerIn(readText(list), kMime);
    if (!id.isEmpty()) {
      return id;
    }
  }
  return QString();
}

// The desktop file of an id: the user's first, then the data folders'.
QString desktopFilePath(const XdgFolders& folders, const QString& id) {
  if (id.isEmpty() || id.contains(QLatin1Char('/'))) {
    return QString();
  }
  QStringList candidates{QDir(folders.dataHome).filePath(QStringLiteral("applications/") + id)};
  for (const QString& folder : folders.dataDirs) {
    candidates << QDir(folder).filePath(QStringLiteral("applications/") + id);
  }
  for (const QString& candidate : candidates) {
    if (QFileInfo::exists(candidate)) {
      return candidate;
    }
  }
  return QString();
}

// The program a desktop file runs: a name without a folder found on PATH.
QString desktopProgram(const QString& path) {
  const QString program = desktopExecProgram(readText(path));
  if (program.isEmpty() || program.contains(QLatin1Char('/'))) {
    return program;
  }
  return QStandardPaths::findExecutable(program);
}

QString xdgHandler(const SchemeLocation& location) {
  const XdgFolders folders = xdgFolders(location);
  const QString id = defaultHandlerId(location, folders);
  if (id.isEmpty()) {
    return QString();
  }
  const QString file = desktopFilePath(folders, id);
  qDebug().noquote() << QStringLiteral("Links: scheme handler's desktop file %1: %2")
                            .arg(id, file.isEmpty() ? QStringLiteral("not found") : file);
  return file.isEmpty() ? QString() : desktopProgram(file);
}

bool xdgRegister(const SchemeLocation& location, SchemeFailure* failure) {
  const XdgFolders folders = xdgFolders(location);
  // mitcad.desktop when the one the data folders give runs this MitCad and
  // takes the scheme, else a desktop file of this MitCad's own.
  QString id = kDesktopId;
  const QString usual = desktopFilePath(folders, kDesktopId);
  const bool usualIsThis = !usual.isEmpty() && readText(usual).contains(kMime) &&
                           stateForProgram(desktopProgram(usual), location.program) == SchemeState::ThisMitcad;
  const QString applications = QDir(folders.dataHome).filePath(QStringLiteral("applications"));
  bool wrote = false;
  if (!usualIsThis) {
    id = ownDesktopId(location.program);
    const QString path = QDir(applications).filePath(id);
    const QString content = ownDesktopFile(location.program);
    if (readText(path) != content) {
      if (!writeText(path, content)) {
        qDebug().noquote() << QStringLiteral("Links: could not write %1").arg(path);
        *failure = SchemeFailure::DesktopFile;
        return false;
      }
      wrote = true;
      qDebug().noquote() << QStringLiteral("Links: wrote %1").arg(path);
    }
  }
  // The default: xdg-mime (the desktop's own tool behind it), else the
  // user's mimeapps.list.
  const QString defaults = QDir(folders.configHome).filePath(QStringLiteral("mimeapps.list"));
  if (runXdgMime(location, folders, {QStringLiteral("default"), id, kMime})) {
    qDebug().noquote() << QStringLiteral("Links: registered %1 with xdg-mime").arg(id);
  } else if (writeText(defaults, withDefaultHandler(readText(defaults), kMime, id))) {
    qDebug().noquote() << QStringLiteral("Links: registered %1 in %2").arg(id, defaults);
  } else {
    qDebug().noquote() << QStringLiteral("Links: could not write %1").arg(defaults);
    *failure = SchemeFailure::DefaultsList;
    return false;
  }
  if (location.notify && wrote) {
    // The desktop's cache of which desktop file takes which scheme.
    const QString update = QStandardPaths::findExecutable(QStringLiteral("update-desktop-database"));
    if (update.isEmpty() || !startOutsideProgram(update, {applications})) {
      qDebug().noquote() << QStringLiteral("Links: the desktop database in %1 was not updated").arg(applications);
    }
  }
  return true;
}

#endif

// The platform's handler, without a stand-in.
QString platformHandler(const SchemeLocation& location) {
#ifdef Q_OS_WIN
  return registryHandler(location);
#else
  return xdgHandler(location);
#endif
}

bool platformRegister(const SchemeLocation& location, SchemeFailure* failure) {
#ifdef Q_OS_WIN
  return registryRegister(location, failure);
#else
  return xdgRegister(location, failure);
#endif
}

} // namespace

bool testSchemeLocationSet() {
  if (qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT") || qEnvironmentVariableIsEmpty("MITCAD_TEST_LINK_SCHEME")) {
    return false;
  }
#ifdef Q_OS_WIN
  return validTestKeyName(qEnvironmentVariable("MITCAD_TEST_LINK_SCHEME"));
#else
  return QDir::isAbsolutePath(qEnvironmentVariable("MITCAD_TEST_LINK_SCHEME"));
#endif
}

bool validTestKeyName(const QString& name) {
  static const QRegularExpression valid(QStringLiteral("^[A-Za-z0-9_-]{1,64}$"));
  return valid.match(name).hasMatch();
}

SchemeLocation testSchemeLocation(const QString& root, const QString& program) {
  SchemeLocation location;
  location.program = program;
  location.notify = false;
#if defined(Q_OS_WIN)
  location.userClasses = QStringLiteral("HKEY_CURRENT_USER\\Software\\MitcadTest\\%1\\Classes").arg(root);
#elif defined(Q_OS_MACOS)
  // In place of NSWorkspace: a file that holds the handler's bundle.
  const QString file = QDir(root).filePath(QStringLiteral("handler"));
  location.handler = [file] { return readText(file).trimmed(); };
  location.makeHandler = [file, program](SchemeFailure* failure) {
    if (writeText(file, program + QLatin1Char('\n'))) {
      return true;
    }
    *failure = SchemeFailure::Refused;
    return false;
  };
#else
  const QDir folder(root);
  location.dataHome = folder.filePath(QStringLiteral("data"));
  location.configHome = folder.filePath(QStringLiteral("config"));
  location.dataDirs = {folder.filePath(QStringLiteral("data-dirs"))};
  location.configDirs = {folder.filePath(QStringLiteral("config-dirs"))};
  location.isolated = true;
#endif
  return location;
}

SchemeCheck checkLinkScheme(const SchemeLocation& location) {
  SchemeCheck check;
  check.handler = location.handler ? location.handler() : platformHandler(location);
  check.state = stateForProgram(check.handler, location.program);
  return check;
}

SchemeState logLinkScheme(const SchemeCheck& check) {
  qDebug().noquote() << QStringLiteral("Links: scheme handler %1")
                            .arg(check.handler.isEmpty() ? QStringLiteral("none") : check.handler);
  qInfo().noquote() << QStringLiteral("Links: scheme opens %1").arg(schemeStateLog(check.state));
  return check.state;
}

SchemeState linkSchemeState(const SchemeLocation& location) { return logLinkScheme(checkLinkScheme(location)); }

bool registerLinkScheme(const SchemeLocation& location, SchemeFailure* failure) {
  SchemeFailure why = SchemeFailure::Refused;
  bool done = false;
  if (location.makeHandler) {
    // macOS: the system's answer decides (its database may follow later).
    done = location.makeHandler(&why);
    if (done) {
      // Where the links open now, logged as the other platforms log it after
      // their check ("Links: scheme opens …"); not a refusal here.
      linkSchemeState(location);
    }
  } else {
    done = platformRegister(location, &why);
    if (done && linkSchemeState(location) != SchemeState::ThisMitcad) {
      done = false;
      why = SchemeFailure::NotTaken;
    }
  }
  if (done) {
    qInfo().noquote() << QStringLiteral("Links: registered");
  } else {
    qInfo().noquote() << QStringLiteral("Links: registration failed: %1").arg(failureLog(why));
    if (failure != nullptr) {
      *failure = why;
    }
  }
  return done;
}

QString schemeStateLog(SchemeState state) {
  switch (state) {
  case SchemeState::ThisMitcad:
    return QStringLiteral("this MitCad");
  case SchemeState::OtherMitcad:
    return QStringLiteral("another MitCad");
  case SchemeState::None:
    return QStringLiteral("nothing");
  }
  return QString();
}

QString failureLog(SchemeFailure failure) {
  switch (failure) {
  case SchemeFailure::Refused:
    return QStringLiteral("the system refused the change");
  case SchemeFailure::NotTaken:
    return QStringLiteral("the system kept another program for them");
  case SchemeFailure::DesktopFile:
    return QStringLiteral("the desktop file could not be written");
  case SchemeFailure::DefaultsList:
    return QStringLiteral("the list of default programs could not be written");
  case SchemeFailure::TooOld:
    return QStringLiteral("macOS 12 or newer is needed");
  case SchemeFailure::NoAnswer:
    return QStringLiteral("the system did not answer in time");
  }
  return QString();
}

QString commandProgram(const QString& command) {
  const QString text = command.trimmed();
  if (text.startsWith(QLatin1Char('"'))) {
    const qsizetype end = text.indexOf(QLatin1Char('"'), 1);
    return end < 0 ? text.mid(1) : text.mid(1, end - 1);
  }
  // Unquoted: up to ".exe" (a folder may have spaces), else the first word.
  const qsizetype exe = text.indexOf(QStringLiteral(".exe"), 0, Qt::CaseInsensitive);
  if (exe >= 0) {
    return text.left(exe + 4);
  }
  const qsizetype space = text.indexOf(QLatin1Char(' '));
  return space < 0 ? text : text.left(space);
}

QString commandFor(const QString& program) {
  // The link after "--", so that nothing in it is read as an option.
  return QLatin1Char('"') + QDir::toNativeSeparators(program) + QStringLiteral("\" -- \"%1\"");
}

bool sameProgram(const QString& one, const QString& other) {
  if (one.isEmpty() || other.isEmpty()) {
    return false;
  }
#ifdef Q_OS_WIN
  constexpr Qt::CaseSensitivity sensitivity = Qt::CaseInsensitive;
#else
  constexpr Qt::CaseSensitivity sensitivity = Qt::CaseSensitive;
#endif
  return normalised(one).compare(normalised(other), sensitivity) == 0;
}

SchemeState stateForProgram(const QString& handler, const QString& program) {
  if (handler.isEmpty() || !QFileInfo::exists(QDir::fromNativeSeparators(handler))) {
    return SchemeState::None;
  }
  return sameProgram(handler, program) ? SchemeState::ThisMitcad : SchemeState::OtherMitcad;
}

QString desktopExecProgram(const QString& desktopFile) {
  bool inEntry = false;
  QString exec;
  for (const QString& raw : desktopFile.split(QLatin1Char('\n'))) {
    const QString line = raw.trimmed();
    if (line.startsWith(QLatin1Char('['))) {
      inEntry = line == QLatin1String("[Desktop Entry]");
      continue;
    }
    if (inEntry && line.startsWith(QLatin1String("Exec="))) {
      exec = line.mid(5);
      break;
    }
  }
  if (exec.isEmpty()) {
    return QString();
  }
  // The value's escapes first.
  QString value;
  for (qsizetype i = 0; i < exec.size(); ++i) {
    const QChar c = exec.at(i);
    if (c != QLatin1Char('\\') || i + 1 >= exec.size()) {
      value += c;
      continue;
    }
    const QChar next = exec.at(++i);
    switch (next.unicode()) {
    case 's':
      value += QLatin1Char(' ');
      break;
    case 'n':
      value += QLatin1Char('\n');
      break;
    case 't':
      value += QLatin1Char('\t');
      break;
    case 'r':
      value += QLatin1Char('\r');
      break;
    default:
      value += next;
      break;
    }
  }
  // Then the first argument: quoted, with its escapes, or up to a space.
  value = value.trimmed();
  if (!value.startsWith(QLatin1Char('"'))) {
    const qsizetype space = value.indexOf(QLatin1Char(' '));
    return space < 0 ? value : value.left(space);
  }
  QString program;
  for (qsizetype i = 1; i < value.size(); ++i) {
    const QChar c = value.at(i);
    if (c == QLatin1Char('\\') && i + 1 < value.size()) {
      program += value.at(++i);
    } else if (c == QLatin1Char('"')) {
      break;
    } else {
      program += c;
    }
  }
  return program;
}

QString defaultHandlerIn(const QString& mimeapps, const QString& mime) {
  bool inDefaults = false;
  for (const QString& raw : mimeapps.split(QLatin1Char('\n'))) {
    const QString line = raw.trimmed();
    if (line.startsWith(QLatin1Char('['))) {
      inDefaults = line == QLatin1String("[Default Applications]");
      continue;
    }
    const qsizetype equals = line.indexOf(QLatin1Char('='));
    if (!inDefaults || equals < 0 || line.left(equals).trimmed() != mime) {
      continue;
    }
    const QStringList ids = line.mid(equals + 1).split(QLatin1Char(';'), Qt::SkipEmptyParts);
    for (const QString& id : ids) {
      if (!id.trimmed().isEmpty()) {
        return id.trimmed();
      }
    }
    return QString();
  }
  return QString();
}

QString withDefaultHandler(const QString& mimeapps, const QString& mime, const QString& id) {
  QStringList lines = mimeapps.split(QLatin1Char('\n'));
  if (!lines.isEmpty() && lines.last().isEmpty()) {
    lines.removeLast();
  }
  const QString entry = mime + QLatin1Char('=') + id + QLatin1Char(';');
  qsizetype section = -1; // the [Default Applications] line
  qsizetype last = -1;    // its last line with something on it
  for (qsizetype i = 0; i < lines.size(); ++i) {
    const QString line = lines.at(i).trimmed();
    if (line.startsWith(QLatin1Char('['))) {
      if (section >= 0) {
        break;
      }
      if (line == QLatin1String("[Default Applications]")) {
        section = i;
        last = i;
      }
      continue;
    }
    if (section < 0) {
      continue;
    }
    if (!line.isEmpty()) {
      last = i;
    }
    const qsizetype equals = line.indexOf(QLatin1Char('='));
    if (equals >= 0 && line.left(equals).trimmed() == mime) {
      lines[i] = entry;
      return lines.join(QLatin1Char('\n')) + QLatin1Char('\n');
    }
  }
  if (section >= 0) {
    lines.insert(last + 1, entry);
  } else {
    if (!lines.isEmpty() && !lines.last().trimmed().isEmpty()) {
      lines << QString();
    }
    lines << QStringLiteral("[Default Applications]") << entry;
  }
  return lines.join(QLatin1Char('\n')) + QLatin1Char('\n');
}

QString ownDesktopId(const QString& program) {
  const QByteArray key =
      QCryptographicHash::hash(normalised(program).toUtf8(), QCryptographicHash::Sha256).toHex().left(12);
  return QStringLiteral("mitcad-%1.desktop").arg(QString::fromLatin1(key));
}

QString ownDesktopFile(const QString& program) {
  // Hidden from the menus: it is there for the links only.
  const QString bundled = QStringLiteral("[Desktop Entry]\n"
                                         "Type=Application\n"
                                         "Name=MitCad\n"
                                         "Comment=Opens MitCad Cloud links in this MitCad\n"
                                         "Exec=mitcad -- %u\n"
                                         "Icon=mitcad\n"
                                         "Terminal=false\n"
                                         "NoDisplay=true\n"
                                         "MimeType=x-scheme-handler/mitcad;\n");
  return desktopEntryFor(bundled, program, QCoreApplication::applicationVersion(), QString());
}

QString runBlocker(bool screenshot, bool headless, bool testRun, bool testLocation) {
  if (trialIdentity()) {
    // The links stay the release's (mitcad#5973).
    return QStringLiteral("a trial version");
  }
  if (screenshot) {
    return QStringLiteral("a screenshot run");
  }
  if (headless) {
    return QStringLiteral("a headless run");
  }
  if (testRun && !testLocation) {
    return QStringLiteral("a test run");
  }
  return QString();
}

QString askBlocker(bool cloudOn, bool ask) {
  if (!cloudOn) {
    return QStringLiteral("MitCad Cloud is off");
  }
  if (!ask) {
    return QStringLiteral("don't ask again");
  }
  return QString();
}

QString stateBlocker(SchemeState state) {
  return state == SchemeState::ThisMitcad ? QStringLiteral("links open this MitCad") : QString();
}

bool schemeAskIn(const QSettings& settings) { return settings.value(kAskKey, true).toBool(); }
bool schemeAsk() { return schemeAskIn(QSettings()); }
void setSchemeAskIn(QSettings& settings, bool ask) { settings.setValue(kAskKey, ask); }
void setSchemeAsk(bool ask) {
  QSettings settings;
  setSchemeAskIn(settings, ask);
}

QString schemeTitle() { return tr("MitCad Cloud Links"); }

QString schemeQuestion(SchemeState state) {
  if (state == SchemeState::OtherMitcad) {
    return tr("MitCad Cloud links open another MitCad. Open them in this one?");
  }
  return tr("Let MitCad open MitCad Cloud links from web pages?");
}

QString schemeQuestionDetail() {
  return tr("Open in MitCad on a MitCad Cloud page then opens its project in this MitCad. Preferences › Links "
            "shows where the links open.");
}

QString schemeStatusText(SchemeState state) {
  switch (state) {
  case SchemeState::ThisMitcad:
    return tr("MitCad Cloud links open in this MitCad.");
  case SchemeState::OtherMitcad:
    return tr("MitCad Cloud links open in another MitCad.");
  case SchemeState::None:
    return tr("MitCad Cloud links open nothing on this computer.");
  }
  return QString();
}

QString registeredText() { return tr("MitCad Cloud links now open in this MitCad."); }

QString failureText(SchemeFailure failure) {
  switch (failure) {
  case SchemeFailure::Refused:
    return tr("the system refused the change");
  case SchemeFailure::NotTaken:
    return tr("the system kept another program for them");
  case SchemeFailure::DesktopFile:
    return tr("the desktop file could not be written");
  case SchemeFailure::DefaultsList:
    return tr("the list of default programs could not be written");
  case SchemeFailure::TooOld:
    return tr("macOS 12 or newer is needed");
  case SchemeFailure::NoAnswer:
    return tr("the system did not answer in time");
  }
  return QString();
}

QString registerFailedText(SchemeFailure failure) {
  return tr("MitCad could not register its links: %1.").arg(failureText(failure));
}

} // namespace mitcad::links
