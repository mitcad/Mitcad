// SPDX-License-Identifier: MIT
#include "../browser/DocumentSnapshot.hpp"
#include "../framework/BackgroundCheck.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Theme.hpp"
#include "Print3d.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QComboBox>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QProcess>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QSignalBlocker>
#include <QStandardPaths>
#include <QTextStream>
#include <QVariantMap>
#include <QtLogging>

#ifndef _WIN32
#include <unistd.h>
#endif

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kPrint3dChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Folder only"),
    QT_TRANSLATE_NOOP("Choice", "Other program…"),
};

namespace mitcad {
namespace {

// The slicers 3D Print knows by name.
struct KnownSlicer {
  const char* name;
  // In the registry's DisplayName and a desktop file's Name,
  // comma-separated: Creality Print writes the two differently.
  const char* label;
  // Windows: the folder under Program Files ('*' ends a folder name that
  // goes on with a version) and the program in it.
  const char* folder;
  const char* windowsProgram;
  // The program's names on PATH.
  const char* programs;
  // The Flatpak app IDs, comma-separated: OrcaSlicer's current one and its
  // older one (mitcad#3004).
  const char* flatpak;
  // macOS: the application bundles' names in the Applications folders.
  const char* bundles;
};

const KnownSlicer kKnownSlicers[] = {
    {"Bambu Studio", "Bambu Studio", "Bambu Studio", "bambu-studio.exe", "bambu-studio,BambuStudio",
     "com.bambulab.BambuStudio", "BambuStudio.app,Bambu Studio.app"},
    {"OrcaSlicer", "OrcaSlicer", "OrcaSlicer", "orca-slicer.exe", "orca-slicer,OrcaSlicer,orcaslicer",
     "com.orcaslicer.OrcaSlicer,io.github.softfever.OrcaSlicer", "OrcaSlicer.app"},
    // QIDI Studio (mitcad#640): no Flatpak.
    {"QIDI Studio", "QIDI Studio", "QIDIStudio", "qidi-studio.exe", "qidi-studio,QIDIStudio,qidistudio", "",
     "QIDIStudio.app,QIDI Studio.app"},
    {"PrusaSlicer", "PrusaSlicer", "Prusa3D/PrusaSlicer", "prusa-slicer.exe", "prusa-slicer,PrusaSlicer",
     "com.prusa3d.PrusaSlicer", "PrusaSlicer.app,Original Prusa Drivers/PrusaSlicer.app"},
    {"UltiMaker Cura", "Cura", "UltiMaker Cura*", "UltiMaker-Cura.exe", "cura,UltiMaker-Cura,ultimaker-cura",
     "com.ultimaker.cura", "UltiMaker Cura.app,Ultimaker Cura.app"},
    // Creality Print (mitcad#4347), last so that the first one found stays
    // what it was. The names are those of its sources' packaging (v7.3.3:
    // package/package.cmake, package/macx.cmake, src/platform/unix, flatpak):
    // "Creality\Creality Print 7.3" under Program Files, "Creality Print
    // 7.3" in the registry, "CrealityPrint" in its desktop files.
    {"Creality Print", "Creality Print,CrealityPrint", "Creality/Creality Print*", "CrealityPrint.exe", "CrealityPrint",
     "io.github.crealityofficial.CrealityPrint", "CrealityPrint.app"},
};

const QString kGroup = QStringLiteral("print");
const QString kOpen = QStringLiteral("/usr/bin/open");

// A path without the separators at its end ("Name.app/" → "Name.app"); a
// root ("/", "C:\") stays as it is.
QString withoutTrailingSeparator(const QString& path) {
  QString trimmed = path;
  while (trimmed.size() > 1 && (trimmed.endsWith(QLatin1Char('/')) || trimmed.endsWith(QLatin1Char('\\'))) &&
         !(trimmed.size() == 3 && trimmed.at(1) == QLatin1Char(':'))) {
    trimmed.chop(1);
  }
  return trimmed;
}

void addSlicer(QVector<Slicer>& found, Slicer slicer) {
  if (slicer.isValid() && !found.contains(slicer)) {
    found.append(std::move(slicer));
  }
}

// Whether folder name `a` comes before `b` with their numbers compared as
// numbers, so that "Cura 5.10" comes after "Cura 5.9" and "Creality Print
// 7.10" after "Creality Print 7.3" (by name alone they would not).
bool versionNameLess(const QString& a, const QString& b) {
  qsizetype i = 0;
  qsizetype j = 0;
  while (i < a.size() && j < b.size()) {
    if (a.at(i).isDigit() && b.at(j).isDigit()) {
      qsizetype endA = i;
      qsizetype endB = j;
      while (endA < a.size() && a.at(endA).isDigit()) {
        ++endA;
      }
      while (endB < b.size() && b.at(endB).isDigit()) {
        ++endB;
      }
      while (i < endA - 1 && a.at(i) == QLatin1Char('0')) {
        ++i;
      }
      while (j < endB - 1 && b.at(j) == QLatin1Char('0')) {
        ++j;
      }
      if (endA - i != endB - j) {
        return endA - i < endB - j;
      }
      const int order = a.mid(i, endA - i).compare(b.mid(j, endB - j));
      if (order != 0) {
        return order < 0;
      }
      i = endA;
      j = endB;
      continue;
    }
    const QChar x = a.at(i).toLower();
    const QChar y = b.at(j).toLower();
    if (x != y) {
      return x < y;
    }
    ++i;
    ++j;
  }
  return a.size() - i < b.size() - j;
}

// A program file in `dir`, following a '*' at the end of the folder's last
// name (the newest version: the highest version number in the name).
QString programIn(const QString& base, const KnownSlicer& known) {
  QString folder = QString::fromLatin1(known.folder);
  QString dir = base;
  if (folder.endsWith(QLatin1Char('*'))) {
    const QString parent = QFileInfo(base + QLatin1Char('/') + folder).path();
    const QString pattern = QFileInfo(folder).fileName();
    const QStringList versions = QDir(parent).entryList({pattern}, QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name);
    if (versions.isEmpty()) {
      return QString();
    }
    dir = parent + QLatin1Char('/') + *std::max_element(versions.cbegin(), versions.cend(), versionNameLess);
  } else {
    dir = base + QLatin1Char('/') + folder;
  }
  const QString program = dir + QLatin1Char('/') + QString::fromLatin1(known.windowsProgram);
  return QFileInfo(program).isFile() ? QDir::toNativeSeparators(program) : QString();
}

// Whether an installed program's or a desktop file's name is the slicer's.
bool hasLabel(const KnownSlicer& known, const QString& name) {
  const QStringList labels = QString::fromLatin1(known.label).split(QLatin1Char(','));
  return std::any_of(labels.cbegin(), labels.cend(),
                     [&name](const QString& label) { return name.contains(label, Qt::CaseInsensitive); });
}

#ifdef _WIN32
// The installed programs the registry lists (read only): a known slicer's
// install folder, or the program its icon is taken from.
void searchRegistry(QVector<Slicer>& found) {
  const QString uninstall = QStringLiteral("\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall");
  const QPair<QString, QSettings::Format> places[] = {
      {QStringLiteral("HKEY_LOCAL_MACHINE") + uninstall, QSettings::Registry64Format},
      {QStringLiteral("HKEY_LOCAL_MACHINE") + uninstall, QSettings::Registry32Format},
      {QStringLiteral("HKEY_CURRENT_USER") + uninstall, QSettings::NativeFormat},
  };
  for (const auto& [key, format] : places) {
    QSettings registry(key, format);
    for (const QString& entry : registry.childGroups()) {
      const QString name = registry.value(entry + QStringLiteral("/DisplayName")).toString();
      for (const KnownSlicer& known : kKnownSlicers) {
        if (!hasLabel(known, name)) {
          continue;
        }
        QString program;
        const QString location = registry.value(entry + QStringLiteral("/InstallLocation")).toString();
        const QString inFolder = location + QLatin1Char('/') + QString::fromLatin1(known.windowsProgram);
        if (!location.isEmpty() && QFileInfo(inFolder).isFile()) {
          program = inFolder;
        } else {
          // DisplayIcon: "C:\...\program.exe,0", maybe quoted.
          QString icon = registry.value(entry + QStringLiteral("/DisplayIcon")).toString();
          icon = icon.section(QLatin1Char(','), 0, 0).remove(QLatin1Char('"')).trimmed();
          if (icon.endsWith(QStringLiteral(".exe"), Qt::CaseInsensitive) && QFileInfo(icon).isFile()) {
            program = icon;
          }
        }
        if (!program.isEmpty()) {
          addSlicer(found, Slicer{QString::fromLatin1(known.name), QDir::toNativeSeparators(program), {}, {}});
        }
      }
    }
  }
}
#endif

// A desktop file's Name and Exec (its main group).
struct DesktopEntry {
  QString name;
  QString exec;
};

DesktopEntry readDesktopEntry(const QString& path) {
  DesktopEntry entry;
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    return entry;
  }
  QTextStream in(&file);
  bool main = false;
  while (!in.atEnd()) {
    const QString line = in.readLine().trimmed();
    if (line.startsWith(QLatin1Char('['))) {
      main = line == QStringLiteral("[Desktop Entry]");
    } else if (main && line.startsWith(QStringLiteral("Name="))) {
      entry.name = line.mid(5).trimmed();
    } else if (main && line.startsWith(QStringLiteral("Exec="))) {
      entry.exec = line.mid(5).trimmed();
    }
  }
  return entry;
}

QStringList flatpakIds(const KnownSlicer& known) {
  return QString::fromLatin1(known.flatpak).split(QLatin1Char(','), Qt::SkipEmptyParts);
}

// A known slicer's Flatpak, run by `flatpak` with the files forwarded into
// the sandbox (its /tmp is its own): flatpak run --file-forwarding <id> @@
// <files> @@.
Slicer flatpakSlicer(const KnownSlicer& known, const QString& id, const QString& flatpak) {
  return Slicer{QStringLiteral("%1 (Flatpak)").arg(QString::fromLatin1(known.name)), QDir::toNativeSeparators(flatpak),
                {QStringLiteral("run"), QStringLiteral("--file-forwarding"), id, QStringLiteral("@@")},
                {QStringLiteral("@@")}};
}

// A Flatpak's exported launcher of a known slicer (mitcad#3004): the shell
// script Flatpak puts into exports/bin, "exec /usr/bin/flatpak run
// --branch=stable --arch=x86_64 <id> "$@"", which hands the files on as
// they are, so that the sandbox does not see them. It runs the app's
// current branch, as `flatpak run <id>` does: the slicer is that Flatpak
// with the files forwarded, as findSlicers finds it. None for any other
// program, also a script of the user's that already forwards the files.
Slicer flatpakLauncherSlicer(const QString& program) {
  QFile file(program);
  if (!QFileInfo(program).isFile() || !file.open(QIODevice::ReadOnly)) {
    return Slicer{};
  }
  // A launcher is a few lines; a program's first bytes are not a script's.
  const QByteArray head = file.read(4096);
  if (!head.startsWith("#!")) {
    return Slicer{};
  }
  for (const QByteArray& line : head.split('\n')) {
    QStringList words = QProcess::splitCommand(QString::fromUtf8(line).trimmed());
    if (!words.isEmpty() && words.first() == QStringLiteral("exec")) {
      words.removeFirst();
    }
    // <flatpak> run [--branch=… --arch=…] <id> "$@"
    if (words.size() < 4 || QFileInfo(words.first()).fileName() != QStringLiteral("flatpak") ||
        words.at(1) != QStringLiteral("run") || words.constLast() != QStringLiteral("$@")) {
      continue;
    }
    const QStringList options = words.mid(2, words.size() - 4);
    const bool exported = std::all_of(options.cbegin(), options.cend(), [](const QString& option) {
      return option.startsWith(QStringLiteral("--branch=")) || option.startsWith(QStringLiteral("--arch="));
    });
    if (!exported) {
      continue;
    }
    QString flatpak = words.first();
    if (QFileInfo(flatpak).isRelative()) {
      flatpak = QStandardPaths::findExecutable(flatpak);
    }
    if (flatpak.isEmpty() || !QFileInfo(flatpak).isFile()) {
      continue;
    }
    const QString id = words.at(words.size() - 2);
    for (const KnownSlicer& known : kKnownSlicers) {
      if (flatpakIds(known).contains(id)) {
        return flatpakSlicer(known, id, flatpak);
      }
    }
  }
  return Slicer{};
}

// An instance's placement: its path of occurrence uids ("O1/O4"), as a
// pick names it; empty in the root component.
QString placementOf(const QJsonObject& instance) {
  QStringList path;
  for (const QJsonValue& occurrence : instance.value(QStringLiteral("path")).toArray()) {
    path << occurrence.toString();
  }
  return path.join(QLatin1Char('/'));
}

// What a slicer is recognized by, in lower case: its name, then its
// program's file name (a program chosen by hand).
QString slicerNames(const Slicer& slicer) {
  return (slicer.name + QLatin1Char(' ') + QFileInfo(slicer.location()).fileName()).toLower();
}

// Creality Print (mitcad#4347), found or chosen by hand: a fork of
// OrcaSlicer, whose print settings have no dialect here.
bool isCrealityPrint(const Slicer& slicer) {
  const QString names = slicerNames(slicer);
  return slicerDialect(slicer).isEmpty() &&
         (names.contains(QStringLiteral("creality print")) || names.contains(QStringLiteral("crealityprint")));
}

// Creality Print's settings files in the configuration folder `config`:
// Creality/Creality Print/<version>/Creality.conf, a folder per version of
// its data ("6.0", "7.0", "7.3"); the one written last, that of the version
// used last, first.
QStringList crealitySettingsFiles(const QString& config) {
  QFileInfoList files;
  const QDir root(config + QStringLiteral("/Creality/Creality Print"));
  for (const QString& version : root.entryList(QDir::Dirs | QDir::NoDotAndDotDot, QDir::Name)) {
    const QFileInfo file(root.filePath(version + QStringLiteral("/Creality.conf")));
    if (file.isFile()) {
      files << file;
    }
  }
  std::stable_sort(files.begin(), files.end(),
                   [](const QFileInfo& a, const QFileInfo& b) { return a.lastModified() > b.lastModified(); });
  QStringList paths;
  for (const QFileInfo& file : std::as_const(files)) {
    paths << file.filePath();
  }
  return paths;
}

} // namespace

QString Slicer::describe() const {
  if (!isValid()) {
    return QStringLiteral("none");
  }
  QStringList command{QDir::toNativeSeparators(program)};
  command << arguments << QStringLiteral("<files>") << argumentsAfter;
  return QStringLiteral("%1 (%2)").arg(name.isEmpty() ? QFileInfo(program).fileName() : name,
                                        command.join(QLatin1Char(' ')));
}

QString Slicer::location() const {
  if (program == kOpen && arguments.size() == 2 && arguments.first() == QStringLiteral("-a")) {
    return arguments.last();
  }
  return program;
}

QString slicerDialect(const Slicer& slicer) {
  const QString lower = slicerNames(slicer);
  if (lower.contains(QStringLiteral("bambu"))) {
    return QStringLiteral("bambu_studio");
  }
  if (lower.contains(QStringLiteral("orca"))) {
    return QStringLiteral("orcaslicer");
  }
  if (lower.contains(QStringLiteral("qidi"))) {
    return QStringLiteral("qidi_studio");
  }
  if (lower.contains(QStringLiteral("prusa"))) {
    return QStringLiteral("prusaslicer");
  }
  if (lower.contains(QStringLiteral("cura"))) {
    return QStringLiteral("cura");
  }
  return QString();
}

bool slicerTakesPlates(const Slicer& slicer, const QString& dialect) {
  if (dialect == QStringLiteral("bambu_studio") || dialect == QStringLiteral("orcaslicer") ||
      dialect == QStringLiteral("qidi_studio")) {
    return true;
  }
  if (dialect != QStringLiteral("prusaslicer")) {
    return false;
  }
  // PrusaSlicer keeps several beds in a project since 2.9: an older one
  // named by its version ("PrusaSlicer-2.8.1+linux-x64-....AppImage", a
  // folder "PrusaSlicer 2.7") takes a 3MF per plate; an unknown version is
  // taken to be a current one.
  static const QRegularExpression version(QStringLiteral("prusa[^/\\\\]*?(\\d+)\\.(\\d+)"),
                                          QRegularExpression::CaseInsensitiveOption);
  const QString named = slicer.name + QLatin1Char(' ') + slicer.location();
  const QRegularExpressionMatch match = version.match(named);
  if (!match.hasMatch()) {
    return true;
  }
  const int major = match.captured(1).toInt();
  const int minor = match.captured(2).toInt();
  return major > 2 || (major == 2 && minor >= 9);
}

Slicer slicerForProgram(const QString& name, const QString& chosen) {
  // A bundle picked as a folder comes with a separator at its end
  // ("Name.app/", mitcad#2925), which neither `.app` matches nor QProcess
  // starts.
  const QString program = withoutTrailingSeparator(chosen);
  if (program.endsWith(QStringLiteral(".app"), Qt::CaseInsensitive) && QFileInfo(program).isDir()) {
    return Slicer{name, kOpen, {QStringLiteral("-a"), program}, {}};
  }
  // A slicer's exported Flatpak launcher hands the files on unforwarded
  // (mitcad#3004).
  const Slicer flatpak = flatpakLauncherSlicer(program);
  if (flatpak.isValid()) {
    return flatpak;
  }
  return Slicer{name, QDir::toNativeSeparators(program), {}, {}};
}

QString slicerPickedFolderPath(const QString& picked, const Slicer& slicer) {
  // A Flatpak launcher's slicer runs `flatpak`: the launcher's folder.
  return slicer.arguments.contains(QStringLiteral("--file-forwarding")) ? picked : slicer.location();
}

Slicer slicerForChosenProgram(const QString& program) {
  const QString path = withoutTrailingSeparator(program);
  return slicerForProgram(QFileInfo(path).completeBaseName(), path);
}

Slicer upgradedSavedSlicer(const Slicer& saved) {
  Slicer slicer = saved;
  const bool launcher =
      slicer.program == kOpen && slicer.arguments.size() == 2 && slicer.arguments.first() == QStringLiteral("-a");
  if (launcher) {
    slicer.arguments.last() = withoutTrailingSeparator(slicer.arguments.last());
  } else if (slicer.isValid() && slicer.arguments.isEmpty() && slicer.argumentsAfter.isEmpty()) {
    // A direct bundle path: the app launcher while the bundle is there; a
    // slicer's exported Flatpak launcher: the Flatpak with the files
    // forwarded (mitcad#3004).
    const Slicer started = slicerForProgram(slicer.name, slicer.program);
    if (started.program == kOpen || !started.arguments.isEmpty()) {
      slicer = started;
    }
  }
  // Picked as "Name.app/", an older version saved no name.
  if (slicer.name.isEmpty() && slicer.program == kOpen) {
    slicer.name = QFileInfo(slicer.location()).completeBaseName();
  }
  return slicer;
}

SlicerHandOver slicerHandOver(const Slicer& slicer) {
  // An application bundle: `open -a` exits at once, and macOS gives the
  // running application the files itself.
  if (slicer.program == kOpen) {
    return SlicerHandOver::BringForward;
  }
  const QString dialect = slicerDialect(slicer);
  if (dialect == QStringLiteral("prusaslicer") || dialect == QStringLiteral("cura")) {
    return SlicerHandOver::SingleInstanceSwitch;
  }
  if (dialect == QStringLiteral("bambu_studio") || dialect == QStringLiteral("orcaslicer") ||
      dialect == QStringLiteral("qidi_studio") || isCrealityPrint(slicer)) {
    return SlicerHandOver::OwnPreference;
  }
  return SlicerHandOver::BringForward;
}

QStringList slicerArguments(const Slicer& slicer, const QStringList& files, bool singleInstance) {
  QStringList arguments = slicer.arguments;
  if (singleInstance && !arguments.contains(QStringLiteral("--single-instance"))) {
    // A Flatpak's arguments end with the file forwarding's "@@": the
    // switch goes before it, to the application.
    const qsizetype at =
        !arguments.isEmpty() && arguments.constLast() == QStringLiteral("@@") ? arguments.size() - 1 : arguments.size();
    arguments.insert(at, QStringLiteral("--single-instance"));
  }
  for (const QString& file : files) {
    arguments << QDir::toNativeSeparators(file);
  }
  arguments << slicer.argumentsAfter;
  return arguments;
}

bool slicerSingleInstanceSetting(const QByteArray& text) {
  // The JSON without the comment lines ("# MD5 checksum …").
  QByteArray json;
  for (const QByteArray& line : text.split('\n')) {
    if (!line.trimmed().startsWith('#')) {
      json += line + '\n';
    }
  }
  const QJsonObject app = QJsonDocument::fromJson(json).object().value(QStringLiteral("app")).toObject();
  const QJsonValue value = app.value(QStringLiteral("single_instance"));
  if (value.isBool()) {
    return value.toBool();
  }
  const QString setting = value.toString().trimmed().toLower();
  return setting == QStringLiteral("true") || setting == QStringLiteral("1");
}

QStringList slicerSettingsFiles(const Slicer& slicer) {
  if (slicerHandOver(slicer) != SlicerHandOver::OwnPreference) {
    return {};
  }
  // The configuration folders. A Flatpak keeps its own:
  // ~/.var/app/<id>/config.
  QStringList configs;
  const qsizetype forwarding = slicer.arguments.indexOf(QStringLiteral("--file-forwarding"));
  if (forwarding >= 0 && forwarding + 1 < slicer.arguments.size()) {
    configs << QDir::homePath() + QStringLiteral("/.var/app/") + slicer.arguments.at(forwarding + 1) +
                   QStringLiteral("/config");
  }
#ifdef _WIN32
  const QString appData = qEnvironmentVariable("APPDATA");
  if (!appData.isEmpty()) {
    configs << QDir::fromNativeSeparators(appData);
  }
#elif defined(__APPLE__)
  configs << QDir::homePath() + QStringLiteral("/Library/Application Support");
#else
  const QString config = qEnvironmentVariable("XDG_CONFIG_HOME");
  configs << (config.isEmpty() ? QDir::homePath() + QStringLiteral("/.config") : config);
#endif
  const QString dialect = slicerDialect(slicer);
  QStringList files;
  for (const QString& folder : std::as_const(configs)) {
    if (dialect.isEmpty()) {
      files << crealitySettingsFiles(folder);
      continue;
    }
    // The slicer's folder and file: BambuStudio/BambuStudio.conf, ….
    const QString name = dialect == QStringLiteral("bambu_studio") ? QStringLiteral("BambuStudio")
                         : dialect == QStringLiteral("orcaslicer") ? QStringLiteral("OrcaSlicer")
                                                                   : QStringLiteral("QIDIStudio");
    files << folder + QStringLiteral("/%1/%1.conf").arg(name);
  }
  return files;
}

bool slicerKeepsOneInstance(const Slicer& slicer) {
  for (const QString& path : slicerSettingsFiles(slicer)) {
    QFile file(path);
    if (file.open(QIODevice::ReadOnly)) {
      return slicerSingleInstanceSetting(file.readAll());
    }
  }
  return false;
}

SlicerSearch SlicerSearch::system() {
  SlicerSearch search;
  search.path = qEnvironmentVariable("PATH").split(QDir::listSeparator(), Qt::SkipEmptyParts);
#ifdef _WIN32
  for (const char* variable : {"ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"}) {
    const QString dir = qEnvironmentVariable(variable);
    if (!dir.isEmpty() && !search.programDirectories.contains(dir, Qt::CaseInsensitive)) {
      search.programDirectories << dir;
    }
  }
  const QString local = qEnvironmentVariable("LOCALAPPDATA");
  if (!local.isEmpty()) {
    search.programDirectories << local + QStringLiteral("/Programs");
  }
  search.registry = true;
#elif defined(__APPLE__)
  search.bundleDirectories = {QStringLiteral("/Applications"), QDir::homePath() + QStringLiteral("/Applications")};
#else
  search.applicationDirectories = QStandardPaths::standardLocations(QStandardPaths::ApplicationsLocation);
  search.flatpakDirectories = {QStringLiteral("/var/lib/flatpak/app"),
                               QDir::homePath() + QStringLiteral("/.local/share/flatpak/app")};
#endif
  return search;
}

QVector<Slicer> findSlicers(const SlicerSearch& search) {
  QVector<Slicer> found;
  for (const KnownSlicer& known : kKnownSlicers) {
    const QString name = QString::fromLatin1(known.name);
    for (const QString& dir : search.programDirectories) {
      addSlicer(found, Slicer{name, programIn(dir, known), {}, {}});
    }
    for (const QString& dir : search.bundleDirectories) {
      for (const QString& bundle : QString::fromLatin1(known.bundles).split(QLatin1Char(','))) {
        const QString path = dir + QLatin1Char('/') + bundle;
        if (QFileInfo(path).isDir()) {
          addSlicer(found, slicerForProgram(name, path));
        }
      }
    }
    for (const QString& program : QString::fromLatin1(known.programs).split(QLatin1Char(','))) {
      const QString path = QStandardPaths::findExecutable(program, search.path);
      if (!path.isEmpty()) {
        addSlicer(found, Slicer{name, QDir::toNativeSeparators(path), {}, {}});
      }
    }
  }
#ifdef _WIN32
  if (search.registry) {
    searchRegistry(found);
  }
#endif
  // Flatpaks: run with the files forwarded into the sandbox (its /tmp is
  // its own).
  const QString flatpak = QStandardPaths::findExecutable(QStringLiteral("flatpak"), search.path);
  for (const QString& dir : search.flatpakDirectories) {
    for (const KnownSlicer& known : kKnownSlicers) {
      for (const QString& id : flatpakIds(known)) {
        if (!flatpak.isEmpty() && QFileInfo(dir + QLatin1Char('/') + id).isDir()) {
          addSlicer(found, flatpakSlicer(known, id, flatpak));
        }
      }
    }
  }
  // Desktop files of the slicers (an AppImage integrated into the
  // desktop); Flatpaks' are found above.
  for (const QString& dir : search.applicationDirectories) {
    QDirIterator files(dir, {QStringLiteral("*.desktop")}, QDir::Files);
    while (files.hasNext()) {
      const DesktopEntry entry = readDesktopEntry(files.next());
      for (const KnownSlicer& known : kKnownSlicers) {
        if (!hasLabel(known, entry.name)) {
          continue;
        }
        QStringList command = QProcess::splitCommand(entry.exec);
        // Field codes (%f, %F, %u, %U, ...) stand for what is opened.
        command.erase(std::remove_if(command.begin(), command.end(),
                                     [](const QString& part) { return part.startsWith(QLatin1Char('%')); }),
                      command.end());
        if (command.isEmpty() || QFileInfo(command.first()).fileName() == QStringLiteral("flatpak")) {
          continue;
        }
        QString program = command.takeFirst();
        if (QFileInfo(program).isRelative()) {
          program = QStandardPaths::findExecutable(program, search.path);
        }
        if (!program.isEmpty() && QFileInfo(program).isFile()) {
          addSlicer(found, Slicer{QString::fromLatin1(known.name), QDir::toNativeSeparators(program), command, {}});
        }
      }
    }
  }
  return found;
}

PrintSettings PrintSettings::load() {
  QSettings settings;
  settings.beginGroup(kGroup);
  PrintSettings print;
  print.slicer.name = settings.value(QStringLiteral("slicerName")).toString();
  print.slicer.program = settings.value(QStringLiteral("slicerProgram")).toString();
  print.slicer.arguments = settings.value(QStringLiteral("slicerArguments")).toStringList();
  print.slicer.argumentsAfter = settings.value(QStringLiteral("slicerArgumentsAfter")).toStringList();
  print.slicer = upgradedSavedSlicer(print.slicer);
  print.folderOnly = settings.value(QStringLiteral("folderOnly"), print.folderOnly).toBool();
  const QString format = settings.value(QStringLiteral("format"), print.format).toString();
  print.format = format == QStringLiteral("stl") ? format : QStringLiteral("3mf");
  const QString refinement = settings.value(QStringLiteral("refinement"), print.refinement).toString();
  if (QStringList{QStringLiteral("low"), QStringLiteral("medium"), QStringLiteral("high"), QStringLiteral("custom")}
          .contains(refinement)) {
    print.refinement = refinement;
  }
  print.deviation = std::clamp(settings.value(QStringLiteral("deviation"), print.deviation).toDouble(), 0.001, 10.0);
  print.angle = std::clamp(settings.value(QStringLiteral("angle"), print.angle).toDouble(), 0.5, 90.0);
  print.reuseWindow = settings.value(QStringLiteral("reuseWindow"), print.reuseWindow).toBool();
  print.mergeOnePart = settings.value(QStringLiteral("mergeOnePart"), print.mergeOnePart).toBool();
  return print;
}

void PrintSettings::save() const {
  QSettings settings;
  settings.beginGroup(kGroup);
  settings.setValue(QStringLiteral("slicerName"), slicer.name);
  settings.setValue(QStringLiteral("slicerProgram"), slicer.program);
  settings.setValue(QStringLiteral("slicerArguments"), slicer.arguments);
  settings.setValue(QStringLiteral("slicerArgumentsAfter"), slicer.argumentsAfter);
  settings.setValue(QStringLiteral("folderOnly"), folderOnly);
  settings.setValue(QStringLiteral("format"), format);
  settings.setValue(QStringLiteral("refinement"), refinement);
  settings.setValue(QStringLiteral("deviation"), deviation);
  settings.setValue(QStringLiteral("angle"), angle);
  settings.setValue(QStringLiteral("reuseWindow"), reuseWindow);
  settings.setValue(QStringLiteral("mergeOnePart"), mergeOnePart);
}

namespace {

// The settings' group of a design's Center on Plate and Drop to Bed
// (mitcad#1109): "print/placement/<the SHA-1 of its file's path>", the
// path being no key QSettings takes as it is; "unsaved" without a file.
QString placementGroup(const QString& design) {
  const QString key =
      design.isEmpty()
          ? QStringLiteral("unsaved")
          : QString::fromLatin1(
                QCryptographicHash::hash(QDir::cleanPath(design).toUtf8(), QCryptographicHash::Sha1).toHex());
  return QStringLiteral("%1/placement/%2").arg(kGroup, key);
}

} // namespace

PrintPlacement PrintPlacement::load(const QString& design) {
  QSettings settings;
  settings.beginGroup(placementGroup(design));
  PrintPlacement placement;
  placement.center = settings.value(QStringLiteral("center"), placement.center).toBool();
  placement.drop = settings.value(QStringLiteral("drop"), placement.drop).toBool();
  return placement;
}

void PrintPlacement::save(const QString& design) const {
  QSettings settings;
  settings.beginGroup(placementGroup(design));
  settings.setValue(QStringLiteral("center"), center);
  settings.setValue(QStringLiteral("drop"), drop);
}

QString safeFileName(const QString& name) {
  QString safe;
  for (const QChar c : name.trimmed()) {
    const bool reserved = c.unicode() < 0x20 || QStringLiteral("<>:\"/\\|?*").contains(c);
    safe += reserved ? QLatin1Char('_') : c;
  }
  // Windows drops trailing dots and spaces.
  while (safe.endsWith(QLatin1Char('.')) || safe.endsWith(QLatin1Char(' '))) {
    safe.chop(1);
  }
  if (safe.isEmpty()) {
    return QStringLiteral("Body");
  }
  // Names Windows keeps for devices, also with an extension.
  static const QStringList devices = {QStringLiteral("CON"), QStringLiteral("PRN"), QStringLiteral("AUX"),
                                      QStringLiteral("NUL")};
  const QString stem = safe.section(QLatin1Char('.'), 0, 0).toUpper();
  const bool numbered = stem.size() == 4 && (stem.startsWith(QStringLiteral("COM")) || stem.startsWith(QStringLiteral("LPT"))) &&
                        stem.at(3).isDigit();
  if (devices.contains(stem) || numbered) {
    safe.prepend(QLatin1Char('_'));
  }
  return safe;
}

namespace {

// "<design> - <item>" of a saved design, made safe, or the design's name
// alone when the item is named as the design (as Windows and macOS compare
// file names: ignoring case).
QString joinDesignItem(const QString& designFile, const QString& item) {
  const QString design = safeFileName(QFileInfo(designFile).completeBaseName());
  if (safeFileName(item).compare(design, Qt::CaseInsensitive) == 0) {
    return design;
  }
  return safeFileName(QStringLiteral("%1 - %2").arg(QFileInfo(designFile).completeBaseName(), item));
}

} // namespace

QString designItemFileBase(const QString& designFile, const QString& item, int itemsOfKind) {
  if (designFile.isEmpty()) {
    return item;
  }
  if (itemsOfKind > 1) {
    return joinDesignItem(designFile, item);
  }
  return safeFileName(QFileInfo(designFile).completeBaseName());
}

QString designDrawingFileBase(const QString& designFile, const QString& drawing, const QJsonArray& drawings) {
  return designItemFileBase(designFile, drawing, static_cast<int>(drawings.size()));
}

QString designBodyFileBase(const QString& designFile, const QString& body) {
  if (designFile.isEmpty()) {
    return safeFileName(body);
  }
  return joinDesignItem(designFile, body);
}

QStringList printFileNames(const QStringList& bodies, const QString& extension) {
  QStringList names;
  QSet<QString> taken;
  for (const QString& body : bodies) {
    const QString base = safeFileName(body);
    QString name = base + QLatin1Char('.') + extension;
    for (int n = 2; taken.contains(name.toLower()); ++n) {
      name = QStringLiteral("%1_%2.%3").arg(base).arg(n).arg(extension);
    }
    taken.insert(name.toLower());
    names << name;
  }
  return names;
}

QVector<PrintPiece> printPieces(const QStringList& bodies, const QStringList& names, const QJsonArray& instances,
                                const Selection& chosen) {
  QVector<PrintPiece> pieces;
  for (int i = 0; i < bodies.size(); ++i) {
    QVector<QJsonObject> mine;
    QVector<QJsonObject> shown;
    for (const QJsonValue& value : instances) {
      const QJsonObject instance = value.toObject();
      if (instance.value(QStringLiteral("body")).toString() == bodies[i]) {
        mine << instance;
        if (instance.value(QStringLiteral("visible")).toBool()) {
          shown << instance;
        }
      }
    }
    const QVector<QJsonObject>& placed = shown.isEmpty() ? mine : shown;
    if (placed.size() <= 1) {
      pieces.append({bodies[i], QString(), names[i]});
      continue;
    }
    // The placements chosen (mitcad#234), all when none of them is.
    QVector<QJsonObject> sent;
    for (const QJsonObject& instance : placed) {
      if (chosen.contains(SelectionItem{SelectKind::Body, bodies[i], QString(), QString(), placementOf(instance)})) {
        sent << instance;
      }
    }
    for (const QJsonObject& instance : sent.isEmpty() ? placed : sent) {
      pieces.append({bodies[i], placementOf(instance),
                     QStringLiteral("%1 (%2)").arg(names[i], instance.value(QStringLiteral("occurrence")).toString())});
    }
  }
  return pieces;
}

namespace {

// A number of the bed's log line: three decimals, no "-0.000".
QString bedNumber(double value) {
  return QString::number(std::abs(value) < 0.0005 ? 0.0 : value, 'f', 3);
}

} // namespace

QString printBedLog(const QJsonObject& bed) {
  const QJsonArray plate = bed.value(QStringLiteral("plate")).toArray();
  const QString centre = QStringLiteral("%1,%2").arg(bedNumber(plate.at(0).toDouble()),
                                                     bedNumber(plate.at(1).toDouble()));
  QStringList rows;
  for (const QJsonValue& row : bed.value(QStringLiteral("transform")).toArray()) {
    QStringList numbers;
    for (const QJsonValue& number : row.toArray()) {
      numbers << bedNumber(number.toDouble());
    }
    rows << numbers.join(QLatin1Char(' '));
  }
  // A face the automatic orientation chose (mitcad#1109).
  const QString automatic = bed.value(QStringLiteral("auto")).toBool() ? QStringLiteral(" (automatic)") : QString();
  QString line;
  if (bed.value(QStringLiteral("body")).isString()) {
    line = QStringLiteral("%1 on %2%3, plate %4, transform %5")
               .arg(bed.value(QStringLiteral("name")).toString(), bed.value(QStringLiteral("face")).toString(),
                    automatic, centre, rows.join(QStringLiteral(" | ")));
  } else {
    if (!bed.value(QStringLiteral("kept")).toArray().isEmpty()) {
      QStringList kept;
      for (const QJsonValue& uid : bed.value(QStringLiteral("kept")).toArray()) {
        kept << uid.toString();
      }
      line = QStringLiteral("kept as assembled: %1").arg(kept.join(QStringLiteral(", ")));
    } else {
      line = QStringLiteral("as in the design");
    }
    // Centred and dropped all the same (mitcad#1109).
    if (!rows.isEmpty()) {
      line += QStringLiteral(", plate %1, transform %2").arg(centre, rows.join(QStringLiteral(" | ")));
    }
  }
  // The file's other objects, each on the bed by itself (mitcad#856): with
  // no object of the rest only they.
  QStringList objects;
  for (const QJsonValue& value : bed.value(QStringLiteral("objects")).toArray()) {
    const QJsonObject object = value.toObject();
    const QString objectName = object.value(QStringLiteral("name")).toString();
    const QString objectAutomatic =
        object.value(QStringLiteral("auto")).toBool() ? QStringLiteral(" (automatic)") : QString();
    objects << (object.value(QStringLiteral("face")).isString()
                    ? QStringLiteral("%1 on %2%3")
                          .arg(objectName, object.value(QStringLiteral("face")).toString(), objectAutomatic)
                    : QStringLiteral("%1 kept as assembled").arg(objectName));
  }
  if (!objects.isEmpty()) {
    const bool rest = bed.value(QStringLiteral("body")).isString() ||
                      !bed.value(QStringLiteral("kept")).toArray().isEmpty();
    line = (rest ? line + QStringLiteral("; ") : QString()) +
           QStringLiteral("objects %1").arg(objects.join(QStringLiteral(", ")));
  }
  for (const QJsonValue& value : bed.value(QStringLiteral("problems")).toArray()) {
    const QJsonObject problem = value.toObject();
    line += QStringLiteral("; %1: %2").arg(problem.value(QStringLiteral("name")).toString(),
                                           problem.value(QStringLiteral("reason")).toString());
  }
  return line;
}

QColor printBedColor() { return viewColor(ColorRole::PrintBed, false); }

QString PrintBedFace::describe() const {
  return occurrenceName.isEmpty() ? QStringLiteral("%1 %2").arg(name, face)
                                  : QStringLiteral("%1 %2 in %3").arg(name, face, occurrenceName);
}

QVector<PrintBedAsk> printBedAsks(const QJsonObject& bed) {
  QVector<PrintBedAsk> asks;
  const auto add = [&asks](const QString& piece, const QJsonArray& choices) {
    if (choices.size() < 2) {
      return;
    }
    PrintBedAsk ask;
    ask.piece = piece;
    QStringList keys;
    for (const QJsonValue& value : choices) {
      const QJsonObject choice = value.toObject();
      PrintBedFace face;
      face.body = choice.value(QStringLiteral("body")).toString();
      face.name = choice.value(QStringLiteral("name")).toString();
      face.face = choice.value(QStringLiteral("face")).toString();
      face.occurrence = choice.value(QStringLiteral("occurrence")).toString();
      face.occurrenceName = choice.value(QStringLiteral("occurrence_name")).toString();
      keys << QStringLiteral("%1@%2").arg(face.body, face.occurrence);
      ask.faces.append(face);
    }
    keys.sort();
    ask.key = piece + QLatin1Char('|') + keys.join(QLatin1Char(','));
    asks.append(ask);
  };
  add(QString(), bed.value(QStringLiteral("choices")).toArray());
  for (const QJsonValue& value : bed.value(QStringLiteral("objects")).toArray()) {
    const QJsonObject object = value.toObject();
    add(object.value(QStringLiteral("name")).toString(), object.value(QStringLiteral("choices")).toArray());
  }
  return asks;
}

QString PrintBedAsk::pieceName() const {
  if (!piece.isEmpty()) {
    return piece;
  }
  // The occurrence names the faces' paths start with alike.
  QStringList shared;
  bool first = true;
  for (const PrintBedFace& face : faces) {
    const QStringList names = face.occurrenceName.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    if (first) {
      shared = names;
      first = false;
      continue;
    }
    qsizetype same = 0;
    while (same < shared.size() && same < names.size() && shared.at(same) == names.at(same)) {
      ++same;
    }
    shared = shared.mid(0, same);
  }
  return shared.join(QLatin1Char('/'));
}

namespace {

// The body of a face to choose, by name; with its place when the piece has
// faces of the body in several places (mitcad#857).
QString bedFaceOwner(const PrintBedAsk& ask, const PrintBedFace& face) {
  const auto sameBody = std::count_if(ask.faces.begin(), ask.faces.end(),
                                      [&face](const PrintBedFace& other) { return other.body == face.body; });
  if (sameBody < 2 || face.occurrenceName.isEmpty()) {
    return face.name;
  }
  return QStringLiteral("%1 (%2)").arg(face.name, face.occurrenceName);
}

} // namespace

QString printBedQuestion(const PrintBedAsk& ask) {
  const QString piece = ask.pieceName();
  return QObject::tr("Not sent yet: %1 has %2 print bed faces. Click the green one to put on the bed.")
      .arg(piece.isEmpty() ? QObject::tr("the piece") : piece)
      .arg(ask.faces.size());
}

QString printBedHover(const PrintBedAsk& ask, const PrintBedFace& face) {
  return QObject::tr("%1: print bed face").arg(bedFaceOwner(ask, face));
}

QString printBedRefused() { return QObject::tr("Not one of the print bed faces: click a green face."); }

QString printBedChosen(const PrintBedAsk& ask, const PrintBedFace& face) {
  const QString piece = ask.pieceName();
  return QObject::tr("%1 on %2's print bed face.")
      .arg(piece.isEmpty() ? QObject::tr("The piece") : piece, bedFaceOwner(ask, face));
}

QString printBedLine(const QString& message, int onFaces, const QStringList& chosen) {
  QString line = message;
  for (const QString& face : chosen) {
    line += QLatin1Char(' ') + face;
  }
  const int others = onFaces - static_cast<int>(chosen.size());
  if (others <= 0) {
    return line;
  }
  if (chosen.isEmpty()) {
    return line + QLatin1Char(' ') +
           (others == 1 ? QObject::tr("1 body on its print bed face.")
                        : QObject::tr("%1 bodies on their print bed faces.").arg(others));
  }
  return line + QLatin1Char(' ') +
         (others == 1 ? QObject::tr("1 other body on its print bed face.")
                      : QObject::tr("%1 other bodies on their print bed faces.").arg(others));
}

QString preparePrintFolder(const QString& root, const QString& design, QString* error) {
  // mitcad-print is the user's own: on Linux the temporary folder is
  // shared, and a folder or link someone else put there must not decide
  // what is emptied.
  const QString base = QDir(root).filePath(QStringLiteral("mitcad-print"));
  if (!QFileInfo::exists(base) &&
      !QDir().mkdir(base, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner)) {
    *error = QObject::tr("The folder %1 could not be made.").arg(QDir::toNativeSeparators(base));
    return QString();
  }
  const QFileInfo baseInfo(base);
#ifdef _WIN32
  const bool own = true; // the temporary folder is the user's
#else
  const bool own = baseInfo.ownerId() == ::getuid();
#endif
  if (baseInfo.isSymLink() || !baseInfo.isDir() || !own) {
    *error = QObject::tr("%1 is not a folder of yours; the files are not written there.")
                 .arg(QDir::toNativeSeparators(base));
    return QString();
  }
  const QString folder = QDir(base).filePath(safeFileName(design));
  if (QFileInfo(folder).isSymLink()) {
    QFile::remove(folder);
  }
  // Emptied, not removed (mitcad#1162): on Windows a slicer still open
  // from the last send has the folder as its working folder, which keeps
  // the folder itself from being removed.
  QDir dir(folder);
  if (dir.exists()) {
    bool emptied = true;
    for (const QFileInfo& entry :
         dir.entryInfoList(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot)) {
      const bool removed = entry.isDir() && !entry.isSymLink() ? QDir(entry.filePath()).removeRecursively()
                                                               : QFile::remove(entry.filePath());
      emptied = emptied && removed;
    }
    if (!emptied) {
      *error =
          QObject::tr("The files of the last send in %1 could not be removed.").arg(QDir::toNativeSeparators(folder));
      return QString();
    }
  }
  if (!QDir().mkpath(folder)) {
    *error = QObject::tr("The folder %1 could not be made.").arg(QDir::toNativeSeparators(folder));
    return QString();
  }
  return folder;
}

// ---------------------------------------------------------------------------
// The slicer's combo box, the panel's rows and Preferences

namespace {

const QString kBrowse = QStringLiteral("browse");
// The panel's Slicer choices besides the slicers (slicerChoice): none, and
// another program, chosen in a file dialog.
const QString kNoSlicer = QStringLiteral("none");
const QString& kOtherSlicer = kBrowse;

QVariant slicerData(const Slicer& slicer) {
  return QVariantMap{{QStringLiteral("name"), slicer.name},
                     {QStringLiteral("program"), slicer.program},
                     {QStringLiteral("arguments"), slicer.arguments},
                     {QStringLiteral("after"), slicer.argumentsAfter}};
}

Slicer slicerFromData(const QVariant& data) {
  const QVariantMap map = data.toMap();
  return Slicer{map.value(QStringLiteral("name")).toString(), map.value(QStringLiteral("program")).toString(),
                map.value(QStringLiteral("arguments")).toStringList(), map.value(QStringLiteral("after")).toStringList()};
}

QString itemLabel(const Slicer& slicer) {
  return QStringLiteral("%1 - %2").arg(slicer.name.isEmpty() ? QFileInfo(slicer.location()).fileName() : slicer.name,
                                        QDir::toNativeSeparators(slicer.location()));
}

} // namespace

QComboBox* slicerComboBox(const QVector<Slicer>& found, const Slicer& current, const QString& noneLabel,
                          QWidget* parent) {
  auto* combo = new QComboBox(parent);
  combo->addItem(noneLabel, slicerData(Slicer{}));
  QVector<Slicer> listed = found;
  if (current.isValid() && !listed.contains(current)) {
    listed.prepend(current);
  }
  for (const Slicer& slicer : std::as_const(listed)) {
    combo->addItem(itemLabel(slicer), slicerData(slicer));
    combo->setItemData(combo->count() - 1, slicer.describe(), Qt::ToolTipRole);
  }
  combo->addItem(QObject::tr("Other program…"), kBrowse);
  const int chosen = current.isValid() ? static_cast<int>(listed.indexOf(current)) + 1 : 0;
  combo->setCurrentIndex(chosen);
  combo->setProperty("previous", chosen);
  QObject::connect(combo, &QComboBox::activated, combo, [combo](int index) {
    if (combo->itemData(index).toString() != kBrowse) {
      combo->setProperty("previous", index);
      return;
    }
    // Another program: an AppImage, a slicer installed elsewhere, an
    // application bundle.
    const QString program = dialogOpenFileName(combo->window(), QObject::tr("Slicer Program"),
                                               dialogStartFolder(DialogGroup::Program, QString()));
    if (program.isEmpty()) {
      combo->setCurrentIndex(combo->property("previous").toInt());
      return;
    }
    const Slicer chosenSlicer = slicerForChosenProgram(program);
    // The bundle's folder, not the inside of a bundle picked as "Name.app/";
    // a Flatpak launcher's, not flatpak's.
    rememberDialogFolder(DialogGroup::Program, slicerPickedFolderPath(program, chosenSlicer));
    // Before Other program…, the last entry: the found slicers may have
    // come in while the file dialog was open (mitcad#5518).
    const int at = combo->count() - 1;
    combo->insertItem(at, itemLabel(chosenSlicer), slicerData(chosenSlicer));
    combo->setCurrentIndex(at);
    combo->setProperty("previous", at);
  });
  return combo;
}

void setFoundSlicers(QComboBox* combo, const QVector<Slicer>& found, const Slicer& current,
                     const QString& noneLabel) {
  // No change is told: the choice stays what it was (the Settings window
  // saves on a change).
  const QSignalBlocker blocker(combo);
  const auto slicerAt = [combo](int index) {
    const QVariant data = combo->itemData(index);
    return index <= 0 || data.toString() == kBrowse ? Slicer{} : slicerFromData(data);
  };
  const bool onOther = combo->currentData().toString() == kBrowse;
  const Slicer selected = slicerAt(combo->currentIndex());
  const Slicer previous = slicerAt(combo->property("previous").toInt());
  // As slicerComboBox lists them, and after them the programs chosen by
  // hand meanwhile.
  QVector<Slicer> listed = found;
  if (current.isValid() && !listed.contains(current)) {
    listed.prepend(current);
  }
  for (int i = 1; i < combo->count(); ++i) {
    const Slicer slicer = slicerAt(i);
    if (slicer.isValid() && !listed.contains(slicer)) {
      listed << slicer;
    }
  }
  const QString otherLabel = combo->itemText(combo->count() - 1);
  combo->clear();
  combo->addItem(noneLabel, slicerData(Slicer{}));
  for (const Slicer& slicer : std::as_const(listed)) {
    combo->addItem(itemLabel(slicer), slicerData(slicer));
    combo->setItemData(combo->count() - 1, slicer.describe(), Qt::ToolTipRole);
  }
  combo->addItem(otherLabel, kBrowse);
  const auto indexOf = [&listed](const Slicer& slicer) {
    return slicer.isValid() ? static_cast<int>(listed.indexOf(slicer)) + 1 : 0;
  };
  combo->setCurrentIndex(onOther ? combo->count() - 1 : indexOf(selected));
  combo->setProperty("previous", indexOf(previous));
}

Slicer slicerOf(const QComboBox* combo) {
  const QVariant data = combo->currentData();
  return data.toString() == kBrowse ? Slicer{} : slicerFromData(data);
}

QString slicerChoice(const Slicer& slicer) {
  if (!slicer.isValid()) {
    return kNoSlicer;
  }
  return QString::fromUtf8(QJsonDocument(QJsonObject{{QStringLiteral("name"), slicer.name},
                                                     {QStringLiteral("program"), slicer.program},
                                                     {QStringLiteral("arguments"),
                                                      QJsonArray::fromStringList(slicer.arguments)},
                                                     {QStringLiteral("after"),
                                                      QJsonArray::fromStringList(slicer.argumentsAfter)}})
                               .toJson(QJsonDocument::Compact));
}

Slicer slicerOfChoice(const QString& choice) {
  const QJsonObject object = QJsonDocument::fromJson(choice.toUtf8()).object();
  const auto strings = [&object](const char* key) {
    QStringList list;
    for (const QJsonValue& value : object.value(QLatin1String(key)).toArray()) {
      list << value.toString();
    }
    return list;
  };
  return Slicer{object.value(QStringLiteral("name")).toString(), object.value(QStringLiteral("program")).toString(),
                strings("arguments"), strings("after")};
}

QVector<QPair<QString, QString>> slicerChoices(const QVector<Slicer>& found, const Slicer& current,
                                               const Slicer& other) {
  // The words in the interface language (the panel shows this list as it
  // is, mitcad#3938), the slicers under their names.
  QVector<QPair<QString, QString>> choices{{kNoSlicer, QCoreApplication::translate("Choice", "Folder only")}};
  QVector<Slicer> listed;
  for (const Slicer& slicer : {current, other}) {
    if (slicer.isValid() && !found.contains(slicer) && !listed.contains(slicer)) {
      listed << slicer;
    }
  }
  listed += found;
  for (const Slicer& slicer : std::as_const(listed)) {
    choices.append({slicerChoice(slicer), itemLabel(slicer)});
  }
  choices.append({kOtherSlicer, QCoreApplication::translate("Choice", "Other program…")});
  return choices;
}

QString otherSlicerChoice() { return kOtherSlicer; }

Slicer installedSlicer(const Slicer& saved, const QVector<Slicer>& found) {
  if (!saved.isValid() || found.contains(saved)) {
    return saved;
  }
  const QString location = saved.location();
  const QFileInfo info(location);
  // A bare name (a program on PATH) is looked for there.
  const bool there = info.isAbsolute() || location.contains(QLatin1Char('/')) || location.contains(QLatin1Char('\\'))
                         ? info.exists()
                         : !QStandardPaths::findExecutable(location).isEmpty();
  return there ? saved : Slicer{};
}

Slicer panelSlicer(const PrintSettings& settings, const QVector<Slicer>& found) {
  if (settings.folderOnly) {
    return Slicer{};
  }
  const Slicer saved = installedSlicer(settings.slicer, found);
  return saved.isValid() ? saved : found.value(0);
}

namespace {

// A placement the view shows: visible, and isolated while Isolate is on
// (mitcad#2475).
bool placementShown(const QJsonObject& instance, const QString& occurrence, const Selection& isolation) {
  return instance.value(QStringLiteral("visible")).toBool() &&
         DocumentSnapshot::isolationShows(isolation, instance.value(QStringLiteral("body")).toString(), occurrence);
}

bool placedIn(const QString& occurrence, const SelectionItem& component) {
  return occurrence == component.occurrence || occurrence.startsWith(component.occurrence + QLatin1Char('/'));
}

} // namespace

QJsonArray printStartReferences(const Selection& selection, bool selected, const Selection& start,
                                const QJsonArray& instances, const Selection& isolation) {
  QJsonArray references;
  for (const QJsonValue& value : instances) {
    const QJsonObject instance = value.toObject();
    const QString occurrence = placementOf(instance);
    const QString body = instance.value(QStringLiteral("body")).toString();
    const bool stoodFor =
        !selected || std::any_of(selection.cbegin(), selection.cend(), [&occurrence](const SelectionItem& item) {
          return item.kind == SelectKind::Component && placedIn(occurrence, item);
        });
    const bool started = std::any_of(start.cbegin(), start.cend(),
                                     [&body](const SelectionItem& item) { return item.owner == body; });
    if (instance.value(QStringLiteral("reference")).toBool() && stoodFor && !started &&
        placementShown(instance, occurrence, isolation)) {
      references.append(instance);
    }
  }
  return references;
}

Selection printStartBodies(const Selection& selection, const QJsonArray& instances, bool* selected,
                           const Selection& isolation) {
  Selection bodies;
  const auto add = [&bodies](const QString& body, const QString& occurrence) {
    const SelectionItem item{SelectKind::Body, body, QString(), QString(), occurrence};
    if (!bodies.contains(item)) {
      bodies.append(item);
    }
  };
  const auto shown = [&isolation](const QJsonObject& instance, const QString& occurrence) {
    return placementShown(instance, occurrence, isolation);
  };
  // A wing that is only its structure's reference (mitcad#7196): picked
  // itself it is taken, with its component or the design it is not.
  const auto reference = [](const QJsonObject& instance) {
    return instance.value(QStringLiteral("reference")).toBool();
  };
  for (const SelectionItem& item : selection) {
    if (item.kind == SelectKind::Body || item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
        item.kind == SelectKind::Vertex) {
      add(item.owner, item.occurrence);
    } else if (item.kind == SelectKind::Component) {
      for (const QJsonValue& value : instances) {
        const QJsonObject instance = value.toObject();
        const QString occurrence = placementOf(instance);
        if (shown(instance, occurrence) && !reference(instance) && placedIn(occurrence, item)) {
          add(instance.value(QStringLiteral("body")).toString(), occurrence);
        }
      }
    }
  }
  *selected = !bodies.isEmpty();
  if (bodies.isEmpty()) {
    for (const QJsonValue& value : instances) {
      const QJsonObject instance = value.toObject();
      const QString occurrence = placementOf(instance);
      if (shown(instance, occurrence) && !reference(instance)) {
        add(instance.value(QStringLiteral("body")).toString(), occurrence);
      }
    }
  }
  return bodies;
}

bool printPlatesAtStart(int plates, bool printableSelection, bool isolated) {
  return plates > 0 && !printableSelection && !isolated;
}

SlicerPreferencesBox::SlicerPreferencesBox(QWidget* parent) : QGroupBox(tr("3D Print"), parent) {
  auto* form = new QFormLayout(this);
  const Slicer current = PrintSettings::load().slicer;
  // The saved choice at once; the slicers are looked for off the UI thread
  // (mitcad#5518: a real-time scanner checks each folder and program
  // probed), the first entry says "Looking…" until they are found.
  m_slicers = slicerComboBox({}, current, tr("Looking…"), this);
  runBackgroundCheck(
      this, QStringLiteral("Preferences slicer search"), [] { return findSlicers(); },
      [this, current](const QVector<Slicer>& found) {
        setFoundSlicers(m_slicers, found, current,
                        found.isEmpty() ? tr("Folder only") : tr("Automatic: %1").arg(found.first().name));
        QStringList names;
        for (const Slicer& slicer : found) {
          names << slicer.name;
        }
        qDebug().noquote() << QStringLiteral("Preferences: slicers found: %1")
                                  .arg(names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));
      });
  m_slicers->setToolTip(tr("The program 3D Print sends the files to"));
  // Its entries name programs with their paths: a long path neither widens
  // Preferences nor sets its minimum width (mitcad#690); each entry's
  // tooltip names its program whole.
  m_slicers->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_slicers->setMinimumContentsLength(32);
  // The same words as 3D Print's Open in (mitcad#655).
  form->addRow(tr("Open &in:"), m_slicers);
}

Slicer SlicerPreferencesBox::chosen() const { return slicerOf(m_slicers); }

} // namespace mitcad
