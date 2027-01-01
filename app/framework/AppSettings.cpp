// SPDX-License-Identifier: MIT
#include "AppSettings.hpp"

#include <algorithm>

#include <QByteArray>
#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QSettings>
#include <QStandardPaths>
#include <QtGlobal>

namespace mitcad {
namespace {

// Not in a group "general": Qt's INI files keep their top-level keys in a
// section [General], and would write that group as [%General].
const QString kAutosave = QStringLiteral("autosave/enabled");
const QString kAutosaveMinutes = QStringLiteral("autosave/minutes");
const QString kImportTolerance = QStringLiteral("import/geometricTolerance");
const QString kNewDesignUnits = QStringLiteral("units/newDesigns");
const QString kTemperatureUnit = QStringLiteral("units/temperature");
// Followed by a unit's symbol (mitcad#3618).
const QString kSketchLengthDecimals = QStringLiteral("units/sketchLengthDecimals/");
const QString kTrimLengthZeros = QStringLiteral("sketch/trimLengthZeros");
const QString kAngleDecimals = QStringLiteral("sketch/angleDecimals");
const QString kTrimAngleZeros = QStringLiteral("sketch/trimAngleZeros");
const QString kLockDesigns = QStringLiteral("documents/lockDesigns");

// Without a saved value.
bool locksDesignsByDefault() {
  return qEnvironmentVariable("MITCAD_DESIGN_LOCKS").trimmed() != QLatin1String("0");
}

// Whether `name` is one of the own design presets saved (mitcad#4973,
// files/NewDesignPreset.hpp: designPolicy/ownPresets, a JSON list of
// {name, policy}).
bool isOwnDesignPreset(const QSettings& settings, const QString& name) {
  if (name.trimmed().isEmpty()) {
    return false;
  }
  const QJsonArray list =
      QJsonDocument::fromJson(settings.value(QStringLiteral("designPolicy/ownPresets")).toString().toUtf8()).array();
  return std::any_of(list.begin(), list.end(), [&name](const QJsonValue& value) {
    return value.toObject().value(QStringLiteral("name")).toString().compare(name, Qt::CaseInsensitive) == 0;
  });
}

} // namespace

QStringList GeneralSettings::newDesignUnitChoices() {
  return {QStringLiteral("mm"), QStringLiteral("cm"), QStringLiteral("m"), QStringLiteral("in"),
          QStringLiteral("ft")};
}

QStringList GeneralSettings::startActionIds() {
  return {QStringLiteral("start_page"), QStringLiteral("new_design"), QStringLiteral("open_last_design"),
          QStringLiteral("browse")};
}

GeneralSettings GeneralSettings::load() {
  const QSettings settings;
  GeneralSettings general;
  general.autosave = settings.value(kAutosave, general.autosave).toBool();
  general.autosaveMinutes = std::clamp(settings.value(kAutosaveMinutes, general.autosaveMinutes).toInt(),
                                       kMinAutosaveMinutes, kMaxAutosaveMinutes);
  general.importTolerance = std::clamp(settings.value(kImportTolerance, general.importTolerance).toDouble(),
                                       kMinImportTolerance, kMaxImportTolerance);
  // A unit not among the choices (an edited settings file) is millimetres.
  const QString units = settings.value(kNewDesignUnits, general.newDesignUnits).toString();
  if (newDesignUnitChoices().contains(units)) {
    general.newDesignUnits = units;
  }
  // Each unit's own places; a value that is no number of places (an
  // edited settings file) is left out.
  for (const QString& unit : newDesignUnitChoices()) {
    bool number = false;
    const int places = settings.value(kSketchLengthDecimals + unit).toInt(&number);
    if (number && places >= 0 && places <= kMaxSketchDecimals) {
      general.newDesignSketchLengthDecimals.insert(unit, places);
    }
  }
  const QString temperature = settings.value(kTemperatureUnit, general.temperatureUnit).toString();
  if (temperature == QStringLiteral("C") || temperature == QStringLiteral("F")) {
    general.temperatureUnit = temperature;
  }
  general.openInCurrentWindow = settings.value(QStringLiteral("documents/openInCurrentWindow"), false).toBool();
  const QString presentation = settings.value(QStringLiteral("documents/openDesignsIn"), general.openDesignsIn).toString();
  if (presentation == QStringLiteral("tabs") || presentation == QStringLiteral("windows")) {
    general.openDesignsIn = presentation;
  }
  general.quitOnLastClose = settings.value(QStringLiteral("documents/quitOnLastClose"), false).toBool();
  general.lockDesigns = settings.value(kLockDesigns, locksDesignsByDefault()).toBool();
  general.followInitialFolder =
      settings.value(QStringLiteral("documents/followInitialFolder"), general.followInitialFolder).toBool();
  general.idleMinutes = std::clamp(settings.value(QStringLiteral("documents/idleMinutes"), general.idleMinutes).toInt(),
                                   kMinIdleMinutes, kMaxIdleMinutes);
  // Another text (an edited settings file) is the question.
  const QString newDesignSave =
      settings.value(QStringLiteral("documents/newDesignSave"), general.newDesignSave).toString();
  if (newDesignSave == QStringLiteral("ask") || newDesignSave == QStringLiteral("computer") ||
      newDesignSave == QStringLiteral("project")) {
    general.newDesignSave = newDesignSave;
  }
  general.newDesignName = settings.value(QStringLiteral("documents/newDesignName")).toString();
  general.saveNewDesigns =
      settings.value(QStringLiteral("documents/saveNewDesigns"), general.saveNewDesigns).toBool();
  general.newDesignFolder = settings.value(QStringLiteral("documents/newDesignFolder")).toString();
  // Another text (an edited settings file) is the question too.
  const QString newDesignPreset =
      settings.value(QStringLiteral("documents/newDesignPreset"), general.newDesignPreset).toString();
  // An own preset's name too (mitcad#4973).
  if (newDesignPreset == QStringLiteral("ask") || newDesignPreset == QStringLiteral("hybrid") ||
      newDesignPreset == QStringLiteral("assembly") || newDesignPreset == QStringLiteral("part") ||
      newDesignPreset == QStringLiteral("drawing") ||
      isOwnDesignPreset(settings, newDesignPreset)) {
    general.newDesignPreset = newDesignPreset;
  }
  general.groundFirstComponent =
      settings.value(QStringLiteral("documents/groundFirstComponent"), general.groundFirstComponent).toBool();
  // A material of another place (an edited settings file) is Steel.
  const QString material =
      settings.value(QStringLiteral("documents/newDesignMaterial"), general.newDesignMaterial).toString();
  if ((material.startsWith(QLatin1String("mitcad/")) || material.startsWith(QLatin1String("user/"))) &&
      !material.endsWith(QLatin1Char('/'))) {
    general.newDesignMaterial = material;
  }
  // Another text (an edited settings file) is the Start page.
  const QString startAction = settings.value(QStringLiteral("documents/startAction"), general.startAction).toString();
  if (startActionIds().contains(startAction)) {
    general.startAction = startAction;
  }
  general.showSplash = settings.value(QStringLiteral("documents/showSplash"), general.showSplash).toBool();
  general.warnAfterDrag = settings.value(QStringLiteral("components/warnAfterDrag"), false).toBool();
  return general;
}

void GeneralSettings::save() const {
  QSettings settings;
  settings.setValue(kAutosave, autosave);
  settings.setValue(kAutosaveMinutes, autosaveMinutes);
  settings.setValue(kImportTolerance, importTolerance);
  settings.setValue(kNewDesignUnits, newDesignUnits);
  settings.setValue(kTemperatureUnit, temperatureUnit);
  for (const QString& unit : newDesignUnitChoices()) {
    if (newDesignSketchLengthDecimals.contains(unit)) {
      settings.setValue(kSketchLengthDecimals + unit, newDesignSketchLengthDecimals.value(unit));
    } else {
      settings.remove(kSketchLengthDecimals + unit);
    }
  }
  settings.setValue(QStringLiteral("documents/openInCurrentWindow"), openInCurrentWindow);
  settings.setValue(QStringLiteral("documents/openDesignsIn"), openDesignsIn);
  settings.setValue(QStringLiteral("documents/quitOnLastClose"), quitOnLastClose);
  // A default the environment gave this run is no choice of the user's.
  if (settings.contains(kLockDesigns) || lockDesigns != locksDesignsByDefault()) {
    settings.setValue(kLockDesigns, lockDesigns);
  }
  settings.setValue(QStringLiteral("documents/followInitialFolder"), followInitialFolder);
  settings.setValue(QStringLiteral("documents/idleMinutes"), idleMinutes);
  settings.setValue(QStringLiteral("documents/newDesignSave"), newDesignSave);
  settings.setValue(QStringLiteral("documents/newDesignName"), newDesignName);
  settings.setValue(QStringLiteral("documents/saveNewDesigns"), saveNewDesigns);
  settings.setValue(QStringLiteral("documents/newDesignFolder"), newDesignFolder);
  settings.setValue(QStringLiteral("documents/newDesignPreset"), newDesignPreset);
  settings.setValue(QStringLiteral("documents/groundFirstComponent"), groundFirstComponent);
  settings.setValue(QStringLiteral("documents/newDesignMaterial"), newDesignMaterial);
  settings.setValue(QStringLiteral("documents/startAction"), startAction);
  settings.setValue(QStringLiteral("documents/showSplash"), showSplash);
  settings.setValue(QStringLiteral("components/warnAfterDrag"), warnAfterDrag);
}

SketchNumberSettings SketchNumberSettings::load() {
  const QSettings settings;
  SketchNumberSettings numbers;
  numbers.lengthTrim = settings.value(kTrimLengthZeros, numbers.lengthTrim).toBool();
  numbers.angleDecimals = std::clamp(settings.value(kAngleDecimals, numbers.angleDecimals).toInt(), 0,
                                     GeneralSettings::kMaxSketchDecimals);
  numbers.angleTrim = settings.value(kTrimAngleZeros, numbers.angleTrim).toBool();
  return numbers;
}

void SketchNumberSettings::save() const {
  QSettings settings;
  settings.setValue(kTrimLengthZeros, lengthTrim);
  settings.setValue(kAngleDecimals, angleDecimals);
  settings.setValue(kTrimAngleZeros, angleTrim);
}

QJsonObject newDesignSketchDisplay() {
  const GeneralSettings general = GeneralSettings::load();
  const SketchNumberSettings numbers = SketchNumberSettings::load();
  QJsonObject lengths;
  for (const QString& unit : GeneralSettings::newDesignUnitChoices()) {
    if (general.newDesignSketchLengthDecimals.contains(unit)) {
      lengths.insert(unit, general.sketchLengthDecimals(unit));
    }
  }
  return {{QStringLiteral("sketch_length_decimals"), lengths},
          {QStringLiteral("sketch_length_trim"), numbers.lengthTrim},
          {QStringLiteral("sketch_angle_decimals"), numbers.angleDecimals},
          {QStringLiteral("sketch_angle_trim"), numbers.angleTrim}};
}

QString newDesignSketchDisplayText() {
  return QString::fromUtf8(QJsonDocument(newDesignSketchDisplay()).toJson(QJsonDocument::Compact));
}

bool VersionSettings::complete() const {
  return !name.trimmed().isEmpty() && !email.trimmed().isEmpty();
}

QString VersionSettings::author() const {
  return QStringLiteral("%1 <%2>").arg(name.trimmed(), email.trimmed());
}

VersionSettings VersionSettings::load() {
  const QSettings settings;
  VersionSettings versions;
  versions.name = settings.value(QStringLiteral("versions/name")).toString();
  versions.email = settings.value(QStringLiteral("versions/email")).toString();
  return versions;
}

void VersionSettings::save() const {
  QSettings settings;
  settings.setValue(QStringLiteral("versions/name"), name.trimmed());
  settings.setValue(QStringLiteral("versions/email"), email.trimmed());
  // Of the author's dialog before mitcad#89.
  settings.remove(QStringLiteral("versions/useGit"));
  settings.remove(QStringLiteral("versions/confirmed"));
}

RemoteSettings RemoteSettings::load() {
  const QSettings settings;
  RemoteSettings remote;
  remote.git = settings.value(QStringLiteral("remote/git")).toString().trimmed();
  remote.checkMinutes = std::clamp(settings.value(QStringLiteral("remote/checkMinutes"), remote.checkMinutes).toInt(),
                                   0, kMaxCheckMinutes);
  remote.autoPush = settings.value(QStringLiteral("remote/autoPush"), remote.autoPush).toBool();
  remote.takeNewer = settings.value(QStringLiteral("remote/takeNewer"), remote.takeNewer).toBool();
  remote.allowLive = settings.value(QStringLiteral("remote/allowLive"), remote.allowLive).toBool();
  remote.defaultBroker = settings.value(QStringLiteral("remote/defaultBroker")).toString().trimmed();
  return remote;
}

void RemoteSettings::save() const {
  QSettings settings;
  settings.setValue(QStringLiteral("remote/git"), git.trimmed());
  settings.setValue(QStringLiteral("remote/checkMinutes"), checkMinutes);
  settings.setValue(QStringLiteral("remote/autoPush"), autoPush);
  settings.setValue(QStringLiteral("remote/takeNewer"), takeNewer);
  settings.setValue(QStringLiteral("remote/allowLive"), allowLive);
  settings.setValue(QStringLiteral("remote/defaultBroker"), defaultBroker.trimmed());
}

// RemoteSettings::apply() is in files/RemoteController.cpp, with the
// bridge it calls (mitcad#6034).

QString projectsDirectory() {
  const QString given = qEnvironmentVariable("MITCAD_PROJECTS_DIR");
  if (!given.isEmpty()) {
    return QDir::cleanPath(QDir(given).absolutePath());
  }
  const QString documents = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  return documents.isEmpty() ? QString() : QDir(documents).filePath(storedApplicationName());
}

QString recoveryDirectory() {
  const QString given = qEnvironmentVariable("MITCAD_AUTOSAVE_DIR");
  if (!given.isEmpty()) {
    return QDir::cleanPath(QDir(given).absolutePath());
  }
  const QString data = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
  // Never relative to the working directory, which may be a project's.
  return data.isEmpty() ? QString() : QDir(data).filePath(QStringLiteral("autosave"));
}

namespace {

// A project's folder as the lists keep it, and whether two are the same.
QString projectKey(const QString& root) { return QDir::cleanPath(QDir::fromNativeSeparators(root)); }

void removePath(QStringList& list, const QString& root) {
  const QString key = projectKey(root);
  list.erase(std::remove_if(list.begin(), list.end(),
                            [&key](const QString& other) {
#ifdef _WIN32
                              return projectKey(other).compare(key, Qt::CaseInsensitive) == 0;
#else
                              return projectKey(other) == key;
#endif
                            }),
             list.end());
}

} // namespace

ProjectsSettings ProjectsSettings::load() {
  const QSettings settings;
  ProjectsSettings projects;
  projects.known = settings.value(QStringLiteral("projects/known")).toStringList();
  projects.hidden = settings.value(QStringLiteral("projects/hidden")).toStringList();
  if (settings.contains(QStringLiteral("projects/panel"))) {
    projects.panelShown = settings.value(QStringLiteral("projects/panel")).toBool();
  }
  if (settings.contains(QStringLiteral("projects/panelTopBar"))) {
    projects.panelShownTopBar = settings.value(QStringLiteral("projects/panelTopBar")).toBool();
  }
  projects.cardWidth = std::max(0, settings.value(QStringLiteral("projects/cardWidth")).toInt());
  projects.dockWidth = std::max(0, settings.value(QStringLiteral("projects/dockWidth")).toInt());
  projects.browseRoot = settings.value(QStringLiteral("projects/browseRoot")).toString();
  projects.browseFolder = settings.value(QStringLiteral("projects/browseFolder")).toString();
  projects.previews = settings.value(QStringLiteral("projects/previews"), false).toBool();
  return projects;
}

void ProjectsSettings::save() const {
  QSettings settings;
  settings.setValue(QStringLiteral("projects/known"), known);
  settings.setValue(QStringLiteral("projects/hidden"), hidden);
  // Never written before a choice: the default follows the projects.
  if (panelShown) {
    settings.setValue(QStringLiteral("projects/panel"), *panelShown);
  }
  if (panelShownTopBar) {
    settings.setValue(QStringLiteral("projects/panelTopBar"), *panelShownTopBar);
  }
  // Written once dragged (mitcad#529).
  if (cardWidth > 0) {
    settings.setValue(QStringLiteral("projects/cardWidth"), cardWidth);
  }
  if (dockWidth > 0) {
    settings.setValue(QStringLiteral("projects/dockWidth"), dockWidth);
  }
  // Written once Open from Project showed a place (mitcad#530).
  if (!browseRoot.isEmpty()) {
    settings.setValue(QStringLiteral("projects/browseRoot"), browseRoot);
    settings.setValue(QStringLiteral("projects/browseFolder"), browseFolder);
  }
  // Written once Show Previews was used (mitcad#7411).
  if (previews || settings.contains(QStringLiteral("projects/previews"))) {
    settings.setValue(QStringLiteral("projects/previews"), previews);
  }
}

void ProjectsSettings::remember(const QString& root) {
  if (root.isEmpty()) {
    return;
  }
  ProjectsSettings projects = load();
  removePath(projects.known, root);
  removePath(projects.hidden, root);
  projects.known.prepend(projectKey(root));
  while (projects.known.size() > kMaxKnown) {
    projects.known.removeLast();
  }
  projects.save();
}

void ProjectsSettings::forget(const QString& root) {
  ProjectsSettings projects = load();
  removePath(projects.known, root);
  removePath(projects.hidden, root);
  projects.hidden.append(projectKey(root));
  projects.save();
}

} // namespace mitcad
