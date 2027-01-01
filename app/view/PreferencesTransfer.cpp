// SPDX-License-Identifier: MIT
// Preferences › Export Settings and Import Settings (mitcad#1889, GitHub
// mitcad/Mitcad#357; app/COMMANDS.md "Exporting and importing settings"):
// the groups of settings chosen saved to a `.mitcad-settings` file
// (framework/SettingsTransfer.hpp), and such a file read back after a
// question that says what it holds and which groups it replaces. The
// imported settings then apply as a change in Preferences applies: each
// setting whose change the open windows follow goes through the function
// that saves it, the view takes the view's settings again, the keyboard
// shortcuts and the pins are read again; what takes effect at the next
// start (language, interface, text and icon size, font, layout) does so
// then.

#include "ViewController.hpp"

#include <functional>
#include <optional>
#include <utility>

#include <QCheckBox>
#include <QCoreApplication>
#include <QDateTime>
#include <QDebug>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QLabel>
#include <QLocale>
#include <QMap>
#include <QPushButton>
#include <QSettings>
#include <QStandardPaths>
#include <QVBoxLayout>
#include <QVariant>
#include <QtLogging>

#include "../agent/ChatSettings.hpp"
#include "../browser/BrowserBackground.hpp"
#include "../browser/BrowserPreferences.hpp"
#include "../browser/DocumentHost.hpp"
#include "../drawings/DrawingPreferences.hpp"
#include "../drawings/DraftBackground.hpp"
#include "../files/Libraries.hpp"
#include "../files/NewDesignMaterial.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/AppTheme.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/ToolVariants.hpp" // mitcad#5804
#include "../framework/ChoiceDropDowns.hpp"
#include "../framework/CompactView.hpp"
#include "../framework/DocumentSession.hpp"
#include "../mcp/LogNames.hpp"
#include "CubePlace.hpp"
#include "../framework/DebugLog.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/MenuBarReveal.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/BoostButton.hpp"
#include "../framework/DiscordButton.hpp"
#include "../framework/QuickAccess.hpp"
#include "../framework/RibbonLabels.hpp"
#include "../framework/SettingsTransfer.hpp"
#include "../files/OwnDesignPresets.hpp"
#include "../print/MaterialProperties.hpp"
#include "../render/RenderDevice.hpp"
#include "../render/RenderMode.hpp"
#include "../render/RenderWorkerChoice.hpp"
#include "../sketch/FontFiles.hpp"
#include "../sketch/SketchPreferences.hpp"
#include "ComponentColorsPreference.hpp"
#include "OriginPreference.hpp"
#include "OriginPlaneNames.hpp"
#include "SelectionLook.hpp"
#include "ConstrainedCurveLook.hpp"
#include "ProfileFillLook.hpp"
#include "ProjectedCurveWidth.hpp"
#include "SmallCirclesPreference.hpp"
#include "TransparencyPreference.hpp"
#include "PointerPreference.hpp"
#include "HiddenEdgeStylePreference.hpp"
#include "../simulate/SimulationPreferences.hpp"
#include "BodyEdgeLook.hpp"
#include "PlaneAndConstructionColors.hpp"
#include "ShadedBrightnessPreference.hpp"
#include "ViewLighting.hpp"
#include "FrameRateLine.hpp"
#include "VersionWatermark.hpp"
#include "../framework/MessageBandHints.hpp"
#include "../framework/MessageBandTime.hpp"
#include "../framework/SelectionCardFields.hpp"

namespace mitcad {
namespace {

// A group as a dialog offers it.
struct GroupRow {
  QString id;
  QString label;
  bool checked = false;
};

QString groupName(const QString& id) {
  const SettingsGroup* group = settingsGroup(id);
  return group != nullptr ? QCoreApplication::translate("Settings", group->name) : id;
}

// The groups the user checks in a dialog of `rows`; nullopt when
// cancelled. `acceptDefault`: Return takes the accept button (else Cancel).
std::optional<QStringList> chooseGroups(QWidget* parent, const QString& title, const QString& text,
                                        const QString& detail, const QList<GroupRow>& rows,
                                        const QString& acceptText, bool acceptDefault, const QString& objectName) {
  QDialog dialog(parent);
  dialog.setObjectName(objectName);
  dialog.setWindowTitle(title);
  auto* column = new QVBoxLayout(&dialog);
  auto* heading = new QLabel(text);
  heading->setWordWrap(true);
  column->addWidget(heading);
  QList<QCheckBox*> checks;
  for (const GroupRow& row : rows) {
    auto* check = new QCheckBox(row.label);
    check->setObjectName(QStringLiteral("settingsGroup_") + row.id);
    check->setChecked(row.checked);
    check->setProperty("groupId", row.id);
    column->addWidget(check);
    checks << check;
  }
  if (!detail.isEmpty()) {
    auto* note = new QLabel(detail);
    note->setObjectName(QStringLiteral("settingsTransferDetail"));
    note->setWordWrap(true);
    note->setTextInteractionFlags(Qt::TextSelectableByMouse);
    column->addWidget(note);
  }
  auto* buttons = new QDialogButtonBox;
  QPushButton* accept = buttons->addButton(acceptText, QDialogButtonBox::AcceptRole);
  accept->setObjectName(QStringLiteral("settingsTransferAccept"));
  QPushButton* cancel = buttons->addButton(QDialogButtonBox::Cancel);
  (acceptDefault ? accept : cancel)->setDefault(true);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  // Nothing to do without a group.
  const auto update = [checks, accept] {
    bool any = false;
    for (const QCheckBox* check : checks) {
      any = any || check->isChecked();
    }
    accept->setEnabled(any);
  };
  for (QCheckBox* check : std::as_const(checks)) {
    QObject::connect(check, &QCheckBox::toggled, &dialog, update);
  }
  update();
  column->addWidget(buttons);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  QStringList chosen;
  for (const QCheckBox* check : std::as_const(checks)) {
    if (check->isChecked()) {
      chosen << check->property("groupId").toString();
    }
  }
  return chosen;
}

QString startFolder() {
  const QString documents = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
  return documents.isEmpty() ? QDir::homePath() : documents;
}

QString fileFilter() {
  return QCoreApplication::translate("Settings", "MitCad settings (*.%1)").arg(QLatin1String(kSettingsFileSuffix));
}

// The raw values of `keys` as they are now (an invalid value: no key).
QMap<QString, QVariant> snapshot(const QStringList& keys) {
  const QSettings settings;
  QMap<QString, QVariant> values;
  for (const QString& key : keys) {
    values.insert(key, settings.contains(key) ? settings.value(key) : QVariant());
  }
  return values;
}

// The keys whose values differ from `before` now.
bool changed(const QMap<QString, QVariant>& before, const QStringList& keys) {
  const QSettings settings;
  for (const QString& key : keys) {
    const QVariant now = settings.contains(key) ? settings.value(key) : QVariant();
    const QVariant was = before.value(key);
    if (now.isValid() != was.isValid() || (now.isValid() && now.toString() != was.toString()) ||
        (now.isValid() && now.toStringList() != was.toStringList())) {
      return true;
    }
  }
  return false;
}

// A setting the open windows follow through the function that saves it
// (which compares with what is saved and tells the windows): its new value
// is read from the imported settings, its keys put back as they were, and
// the value saved again through that function.
template <typename T>
void through(const QMap<QString, QVariant>& before, const QStringList& keys, const std::function<T()>& load,
             const std::function<void(const T&)>& save) {
  if (!changed(before, keys)) {
    return;
  }
  const T next = load();
  {
    QSettings settings;
    for (const QString& key : keys) {
      const QVariant was = before.value(key);
      if (was.isValid()) {
        settings.setValue(key, was);
      } else {
        settings.remove(key);
      }
    }
  }
  save(next);
}

} // namespace

struct ViewController::SettingsBeforeImport {
  QMap<QString, QVariant> raw; // the keys the import writes or removes
  GeneralSettings general;
  ThemeChoice theme = ThemeChoice::System;
  QString device;
  QString worker;
  bool debugLog = false;
  QString chatAgent;
  bool navigationBar = true;
  // The AI assistants' connections start again with their settings; not
  // for settings sync, which carries none of them (mitcad#1959).
  bool assistants = true;
  // From settings sync, not from a file (mitcad#7316).
  bool synced = false;
};

void ViewController::exportSettings(QWidget* parent) {
  QList<GroupRow> rows;
  for (const SettingsGroup& group : settingsGroups()) {
    rows.append({QLatin1String(group.id), QCoreApplication::translate("Settings", group.name), group.defaultOn});
  }
  const std::optional<QStringList> groups =
      chooseGroups(parent, tr("Export Settings"), tr("Choose the settings to save to a file."),
                   tr("Recent files and this computer's folders and programs are left out unless checked: "
                      "another computer may not have them."),
                   rows, tr("Export…"), true, QStringLiteral("exportSettingsDialog"));
  if (!groups) {
    qDebug().noquote() << QStringLiteral("Preferences: settings export cancelled");
    return;
  }
  const QString suffix = QLatin1Char('.') + QLatin1String(kSettingsFileSuffix);
  QString path = dialogSaveFileName(parent, tr("Save Settings File"),
                                    QDir(startFolder()).filePath(QStringLiteral("MitCad") + suffix), fileFilter());
  if (path.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Preferences: settings export cancelled");
    return;
  }
  if (!path.endsWith(suffix, Qt::CaseInsensitive)) {
    path += suffix;
  }
  // The Docked panels' arrangement as it is now (mitcad#3258).
  if (groups->contains(QStringLiteral("layout")) && beforeSettingsExport) {
    beforeSettingsExport();
  }
  QString error;
  int count = 0;
  if (!writeSettingsFile(QSettings(), *groups, path, &error, &count, myLibraryValues(myLibraryFolder()))) {
    qWarning().noquote() << QStringLiteral("Preferences: settings not exported to %1: %2")
                                .arg(QDir::toNativeSeparators(path), logname::text(error));
    sheetWarning(parent, tr("Export Settings"), tr("The settings were not saved.") + QStringLiteral("\n\n") + error);
    return;
  }
  qDebug().noquote() << QStringLiteral("Preferences: settings exported to %1: %2 (%3 settings)")
                            .arg(QDir::toNativeSeparators(path), groups->join(QStringLiteral(", ")))
                            .arg(count);
  m_host.showStatus(tr("Settings saved to %1.").arg(QFileInfo(path).fileName()), NoticeLevel::Success);
}

void ViewController::importSettings(QWidget* parent) {
  const QString path =
      dialogOpenFileName(parent, tr("Choose a Settings File"), startFolder(),
                         fileFilter() + QStringLiteral(";;") + tr("All files (*)"));
  if (path.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Preferences: settings import cancelled");
    return;
  }
  const QString shownPath = QDir::toNativeSeparators(path);
  const SettingsFileContents contents = readSettingsFile(path);
  QString problem = settingsFileProblemText(contents);
  if (problem.isEmpty() && contents.groups.isEmpty()) {
    problem = tr("The file holds no settings this MitCad can take.");
  }
  if (!problem.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Preferences: settings not imported from %1: %2")
                                .arg(shownPath, logname::text(problem));
    sheetWarning(parent, tr("Import Settings"),
                 tr("The settings were not imported.") + QStringLiteral("\n\n") + problem);
    return;
  }

  // What the file holds, and what would not be written here.
  const SettingsImportPlan offered = planSettingsImport(contents, contents.groups, QSettings());
  QList<GroupRow> rows;
  QStringList held;
  for (const QString& id : contents.groups) {
    const int count = contents.count(id);
    rows.append({id, QStringLiteral("%1 (%2)").arg(groupName(id)).arg(count), true});
    held << QStringLiteral("%1 (%2)").arg(id).arg(count);
  }
  const QDateTime written = QDateTime::fromString(contents.written, Qt::ISODate);
  QString text = tr("Import the settings in %1?").arg(QFileInfo(path).fileName());
  if (!contents.application.isEmpty()) {
    text += QStringLiteral(" ");
    text += written.isValid()
                ? tr("Written by MitCad %1 on %2, %3.")
                      .arg(contents.application, settingsPlatformName(contents.platform),
                           QLocale().toString(written.toLocalTime(), QLocale::ShortFormat))
                : tr("Written by MitCad %1 on %2.").arg(contents.application, settingsPlatformName(contents.platform));
  }
  QString detail = tr("The groups checked replace this computer's settings of the same groups: those not in the "
                      "file go back to their defaults. The others stay as they are.");
  // What the layout group carries of the Docked layout's panels
  // (mitcad#3258): their sides and visibility, or nothing (a file of an
  // earlier version, or written before the Docked layout was used).
  bool dockLayoutInFile = false;
  for (auto it = contents.values.cbegin(); it != contents.values.cend(); ++it) {
    dockLayoutInFile = dockLayoutInFile || it.key().startsWith(QLatin1String(kDockLayoutPrefix));
  }
  if (contents.groups.contains(QStringLiteral("layout"))) {
    detail += QStringLiteral("\n\n");
    detail += dockLayoutInFile
                  ? tr("%1 also places the Docked layout's panels at their sides, shown or hidden as in the file, "
                       "when MitCad starts again. A panel that floated there is docked here.")
                        .arg(groupName(QStringLiteral("layout")))
                  : tr("%1: the file has no arrangement of the Docked layout's panels, so this computer's stays as "
                       "it is.")
                        .arg(groupName(QStringLiteral("layout")));
  }
  // My Library's files (mitcad#6225) are the user's own work: added, none
  // of this computer's others taken away.
  if (contents.groups.contains(QStringLiteral("my_library"))) {
    detail += QStringLiteral("\n\n");
    detail += tr("%1: those in the file are added to this computer's, in place of the same ones here. The others in "
                 "My Library stay.")
                  .arg(groupName(QStringLiteral("my_library")));
  }
  QStringList skippedLog;
  if (!offered.skipped.isEmpty()) {
    detail += QStringLiteral("\n\n");
    detail += tr("Not on this computer, so skipped and not written:");
    for (const SkippedSettingsPath& skipped : offered.skipped) {
      detail += QStringLiteral("\n• %1: %2").arg(groupName(skipped.group), QDir::toNativeSeparators(skipped.path));
      skippedLog << QDir::toNativeSeparators(skipped.path);
    }
  }
  qDebug().noquote() << QStringLiteral("Preferences import settings asked: %1: written by MitCad %2 on %3; groups %4; "
                                       "skipped %5")
                            .arg(shownPath, contents.application, contents.platform,
                                 held.join(QStringLiteral(", ")),
                                 skippedLog.isEmpty() ? QStringLiteral("none") : skippedLog.join(QStringLiteral(", ")));
  const std::optional<QStringList> groups = chooseGroups(parent, tr("Import Settings"), text, detail, rows,
                                                         tr("Import"), false, QStringLiteral("importSettingsDialog"));
  if (!groups) {
    qDebug().noquote() << QStringLiteral("Preferences: settings import cancelled");
    return;
  }

  // Applied: as they are now, then the file's, then what follows them.
  const SettingsImportPlan plan = planSettingsImport(contents, *groups, QSettings());
  QStringList touched = plan.remove;
  for (auto it = plan.write.cbegin(); it != plan.write.cend(); ++it) {
    touched << it.key();
  }
  const SettingsBeforeImport was = settingsBefore(touched);
  {
    QSettings settings;
    applySettingsImport(settings, plan);
  }
  if (!plan.myLibrary.isEmpty()) {
    QString why;
    int added = 0;
    if (writeMyLibraryFiles(myLibraryFolder(), plan.myLibrary, &why, &added)) {
      qDebug().noquote() << QStringLiteral("Preferences: %1 files of My Library imported").arg(added);
    } else {
      qWarning().noquote() << QStringLiteral("Preferences: My Library not imported: %1").arg(logname::text(why));
      sheetWarning(parent, tr("Import Settings"),
                   tr("My Library was not imported whole.") + QStringLiteral("\n\n") + why);
    }
  }
  const QStringList notices = applyImportedSettings(was, plan.groups);
  const QMap<QString, QVariant>& before = was.raw;

  QStringList skipped;
  for (const SkippedSettingsPath& entry : plan.skipped) {
    skipped << QDir::toNativeSeparators(entry.path);
  }
  qDebug().noquote() << QStringLiteral("Preferences: settings imported from %1: %2; %3 written, %4 back to their "
                                       "defaults, skipped %5")
                            .arg(shownPath, plan.groups.join(QStringLiteral(", ")))
                            .arg(plan.write.size())
                            .arg(plan.remove.size())
                            .arg(skipped.isEmpty() ? QStringLiteral("none") : skipped.join(QStringLiteral(", ")));
  // What takes effect at the next start, as when it is chosen.
  const QStringList atStart = {QStringLiteral("interface/language"),  QStringLiteral("appearance/interfaceSize"),
                               QStringLiteral("appearance/textSize"),  QStringLiteral("appearance/iconSize"),
                               QStringLiteral("appearance/commandPanelIconSize"),
                               QStringLiteral("appearance/fontFamily"), QStringLiteral("appearance/layout")};
  QStringList restart;
  for (const QString& key : atStart) {
    if (before.contains(key) && changed(before, {key})) {
      restart << key;
    }
  }
  // The Docked panels' arrangement, taken by the next start's first window
  // (mitcad#3258).
  if (settingsImportCarriesDockLayout(plan)) {
    restart << QLatin1String(kDockLayoutPrefix);
  }
  const QString imported = restart.isEmpty()
                               ? tr("Settings imported from %1.").arg(QFileInfo(path).fileName())
                               : tr("Settings imported from %1. Some take effect when MitCad starts again.")
                                     .arg(QFileInfo(path).fileName());
  // One message with the notices (mitcad#6189): of two, the second would
  // take the first one's place in the message band at once.
  m_host.showStatus((QStringList{imported} + notices).join(QLatin1Char(' ')),
                    notices.isEmpty() ? NoticeLevel::Success : NoticeLevel::Information);
}

ViewController::SettingsBeforeImport ViewController::settingsBefore(const QStringList& touched) const {
  SettingsBeforeImport was;
  was.raw = snapshot(touched);
  was.general = GeneralSettings::load();
  was.theme = themePreference();
  was.device = render::renderDeviceChoice();
  was.worker = render::pickedWorker();
  was.debugLog = DebugLog::settingOn();
  was.chatAgent = agent::ChatSettings::load().agent;
  was.navigationBar = m_settings.navigationBar;
  return was;
}

QStringList ViewController::applySyncedSettings(const QMap<QString, QVariant>& values) {
  // Every setting as it is: those not among the values are not taken for
  // changed ones.
  QStringList known = QSettings().allKeys();
  for (auto it = values.cbegin(); it != values.cend(); ++it) {
    if (!known.contains(it.key())) {
      known << it.key();
    }
  }
  SettingsBeforeImport was = settingsBefore(known);
  was.assistants = false;
  was.synced = true;
  QStringList groups;
  {
    QSettings settings;
    for (auto it = values.cbegin(); it != values.cend(); ++it) {
      if (it.value().isValid()) {
        settings.setValue(it.key(), it.value());
      } else {
        settings.remove(it.key());
      }
      // A synced setting that a settings file does not carry is read where
      // it is used.
      QString group = settingsGroupOf(it.key());
      if (group.isEmpty()) {
        group = QStringLiteral("preferences");
      }
      if (!groups.contains(group)) {
        groups << group;
      }
      // The Docked panels' arrangement, taken by the next start's first
      // window, as an imported one (mitcad#3258).
      if (it.key().startsWith(QLatin1String(kDockLayoutPrefix))) {
        settings.setValue(QLatin1String(kDockLayoutImportedKey), true);
      }
    }
    settings.sync();
  }
  // Own design presets renamed are said, as an import says them (mitcad#6189).
  if (const QStringList notices = applyImportedSettings(was, groups); !notices.isEmpty()) {
    m_host.showStatus(notices.join(QLatin1Char(' ')), NoticeLevel::Information);
  }
  return groups;
}

void ViewController::followSyncedSettings(const QStringList& groups) {
  // The view's settings came with applyImportedSettings' share().
  if (groups.contains(QStringLiteral("preferences")) && generalChanged) {
    generalChanged();
  }
  if (groups.contains(QStringLiteral("shortcuts"))) {
    m_registry.reloadShortcuts();
  }
  if (settingsImported) {
    settingsImported(groups);
  }
}

bool ViewController::settingsWindowShown() const {
  return !m_settingsWindow.isNull() && m_settingsWindow->isVisible();
}

QStringList ViewController::applyImportedSettings(const SettingsBeforeImport& was, const QStringList& groups) {
  QStringList notices;
  const auto has = [&groups](const char* id) { return groups.contains(QLatin1String(id)); };
  const QMap<QString, QVariant>& before = was.raw;

  if (has("preferences")) {
    // Those the windows follow as Preferences saves them.
    through<bool>(before, {QStringLiteral("view/showVersion")}, [] { return versionWatermarkShown(); },
                  [](const bool& shown) { setVersionWatermarkShown(shown); });
    // The frame rate line in every open view (mitcad#7962).
    through<bool>(before, {QStringLiteral("diagnostics/showFrameRate")}, [] { return frameRateShown(); },
                  [](const bool& shown) { setFrameRateShown(shown); });
    through<bool>(before, {QStringLiteral("browser/consumeSketches")}, [] { return browserConsumeSketches(); },
                  [](const bool& on) { setBrowserConsumeSketches(on); });
    // The sketch buttons on feature rows and their click (mitcad#3199).
    through<bool>(before, {QStringLiteral("browser/sketchButtons")}, [] { return browserSketchButtons(); },
                  [](const bool& on) { setBrowserSketchButtons(on); });
    through<SketchButtonClick>(before, {QStringLiteral("browser/sketchButtonClick")},
                               [] { return browserSketchButtonClick(); },
                               [](const SketchButtonClick& click) { setBrowserSketchButtonClick(click); });
    // And their Show eyes (mitcad#7398).
    through<bool>(before, {QStringLiteral("browser/sketchButtonEyes")}, [] { return browserSketchButtonEyes(); },
                  [](const bool& on) { setBrowserSketchButtonEyes(on); });
    through<SelectionLook>(before,
                           {QStringLiteral("view/selectionColor"), QStringLiteral("view/selectedLineWidth"),
                            QStringLiteral("view/selectedFaceColor")}, // mitcad#4295
                           [] { return SelectionLook::load(QSettings()); },
                           [](const SelectionLook& look) { saveSelectionLook(look); });
    through<QColor>(before, {QStringLiteral("view/hoverColor")}, [] { return loadHoverColor(QSettings()); },
                    [](const QColor& color) { saveHoverColor(color); }); // mitcad#3270
    // The fully constrained curves' custom style (mitcad#3201).
    through<ConstrainedCurveLook>(before,
                                  {QStringLiteral("sketch/constrainedCustomStyle"),
                                   QStringLiteral("sketch/constrainedColor"),
                                   QStringLiteral("sketch/constrainedLineWidth")},
                                  [] { return ConstrainedCurveLook::load(QSettings()); },
                                  [](const ConstrainedCurveLook& look) { saveConstrainedCurveLook(look); });
    // The sketches' region fill (mitcad#4496).
    through<ProfileFillLook>(before,
                             {QStringLiteral("sketch/profileFillColor"), QStringLiteral("sketch/profileFillOpacity")},
                             [] { return ProfileFillLook::load(QSettings()); },
                             [](const ProfileFillLook& look) { saveProfileFillLook(look); });
    // The projected curves' line width (mitcad#4536).
    through<ProjectedLineWidth>(before, {QStringLiteral("sketch/projectedLineWidth")},
                                [] { return loadProjectedLineWidth(QSettings()); },
                                [](const ProjectedLineWidth& width) { saveProjectedLineWidth(width); });
    through<OriginDisplay>(
        before,
        {QStringLiteral("view/originStyle"), QStringLiteral("view/originSize"), QStringLiteral("view/originSizeMm")},
        [] { return OriginDisplay::load(QSettings()); },
        [](const OriginDisplay& display) { saveOriginDisplay(display); });
    // The origin planes' names (mitcad#3284): every window's Browser.
    through<OriginPlaneNames>(before,
                              {QStringLiteral("view/originPlaneNames/xy"), QStringLiteral("view/originPlaneNames/xz"),
                               QStringLiteral("view/originPlaneNames/yz")},
                              [] { return OriginPlaneNames::load(QSettings()); },
                              [](const OriginPlaneNames& names) { saveOriginPlaneNames(names); });
    through<drawings::CornerDots>(before, {QStringLiteral("drawing/alwaysShowCorners"), QStringLiteral("drawing/cornerDotSize")},
                        [] { return drawings::CornerDots::load(QSettings()); },
                        [](const drawings::CornerDots& dots) { drawings::saveCornerDots(dots); });
    // Preview drawing views while placing (mitcad#5931, carried since
    // mitcad#6470): every open drawing follows.
    through<bool>(before, {QStringLiteral("drawing/previewViewsWhilePlacing")},
                  [] { return drawings::viewPreviewsWhilePlacing(); },
                  [](const bool& on) { drawings::saveViewPreviewsWhilePlacing(on); });
    through<SmallCircles>(before, {QStringLiteral("view/smallCircles")}, [] { return savedSmallCircles(); },
                          [](const SmallCircles& choice) { saveSmallCircles(choice); });
    // Default transparency (mitcad#3250): every window's transparent bodies.
    through<int>(before, {QStringLiteral("view/transparency")}, [] { return savedTransparency(); },
                 [](const int& percent) { saveTransparency(percent); });
    // High-contrast pointer (mitcad#3368): every window's view.
    through<bool>(before, {QStringLiteral("view/highContrastPointer")}, [] { return savedHighContrastPointer(); },
                  [](const bool& on) { saveHighContrastPointer(on); });
    // Sketch pen pointer (mitcad#3911): every window's view.
    through<bool>(before, {QStringLiteral("view/sketchPenPointer")}, [] { return savedSketchPenPointer(); },
                  [](const bool& on) { saveSketchPenPointer(on); });
    // Sketch precision cross (mitcad#4442): every window's view.
    through<bool>(before, {QStringLiteral("view/sketchPrecisionCross")}, [] { return savedSketchPrecisionCross(); },
                  [](const bool& on) { saveSketchPrecisionCross(on); });
    // Hidden edge style (mitcad#3313): every window's hidden edges.
    through<HiddenEdgeStyle>(before, {QStringLiteral("view/hiddenEdgeStyle")}, [] { return savedHiddenEdgeStyle(); },
                             [](const HiddenEdgeStyle& style) { saveHiddenEdgeStyle(style); });
    // Simulation Glyphs (mitcad#6728): every window's supports and loads.
    through<simulate::GlyphStyle>(before, {QStringLiteral("simulate/glyphStyle")},
                                  [] { return simulate::glyphStyle(); },
                                  [](const simulate::GlyphStyle& style) { simulate::setGlyphStyle(style); });
    // Body edge color and width (mitcad#3839) and Ignore body appearances
    // in wireframe styles (mitcad#5819): every window's bodies.
    through<BodyEdgeLook>(before,
                          {QStringLiteral("view/bodyEdgeColor"), QStringLiteral("view/bodyEdgeWidth"),
                           QStringLiteral("view/bodyEdgeIgnoreAppearances")},
                          [] { return savedBodyEdgeLook(); }, [](const BodyEdgeLook& look) { saveBodyEdgeLook(look); });
    // Plane color and Construction curve color (mitcad#4680): every
    // window's planes and construction curves.
    through<std::optional<QColor>>(before, {QStringLiteral("view/planeColor")},
                                   [] { return loadPlaneColor(QSettings()); },
                                   [](const std::optional<QColor>& color) { savePlaneColor(color); });
    through<std::optional<QColor>>(before, {QStringLiteral("sketch/constructionColor")},
                                   [] { return loadConstructionCurveColor(QSettings()); },
                                   [](const std::optional<QColor>& color) { saveConstructionCurveColor(color); });
    // Brightness in Dark (mitcad#3285): every window's view in the dark theme.
    through<int>(before, {QStringLiteral("view/darkShadedBrightness")}, [] { return savedDarkShadedBrightness(); },
                 [](const int& percent) { saveDarkShadedBrightness(percent); });
    // Light sources (mitcad#4698): every window's view.
    through<ViewLighting>(before, lightingSettingsKeys(), [] { return savedViewLighting(); },
                          [](const ViewLighting& lighting) { saveViewLighting(lighting); });
    through<bool>(before, {MenuBarSettings::settingsKey()}, [] { return MenuBarSettings::loadShown(); },
                  [](const bool& shown) { MenuBarSettings::saveShown(shown); });
    through<bool>(before, {QuickAccessSettings::visibleKey()}, [] { return QuickAccessSettings::loadVisible(); },
                  [](const bool& visible) { QuickAccessSettings::saveVisible(visible); });
    // The Boost development button (mitcad#1990).
    through<bool>(before, {BoostSettings::visibleKey()}, [] { return BoostSettings::loadVisible(); },
                  [](const bool& visible) { BoostSettings::saveVisible(visible); });
    // Without a choice in the imported settings the default applies
    // (mitcad#2144): none is written for it.
    through<std::optional<BrowserBackground>>(
        before, {QStringLiteral("appearance/browserBackground")}, [] { return chosenBrowserBackground(); },
        [](const std::optional<BrowserBackground>& choice) { restoreBrowserBackground(choice); });
    // The Discord button (mitcad#2159).
    through<bool>(before, {DiscordSettings::visibleKey()}, [] { return DiscordSettings::loadVisible(); },
                  [](const bool& visible) { DiscordSettings::saveVisible(visible); });
    // The share of the view the Browser's rows take at most (mitcad#1932).
    through<int>(before, {QStringLiteral("appearance/browserRowsShare")}, [] { return savedBrowserRowsShare(); },
                 [](const int& percent) { saveBrowserRowsShare(percent); });
    // The ribbon's labels under its icons (mitcad#1936).
    through<RibbonLabels>(before, {ribbonLabelsKey()}, [] { return savedRibbonLabels(); },
                          [](const RibbonLabels& labels) { saveRibbonLabels(labels); });
    // The Browser rows' Activate radio button and Show eye (mitcad#2223).
    through<BrowserControlPlace>(before, {QStringLiteral("browser/activateButtonPlace")},
                                 [] { return browserActivatePlace(); },
                                 [](const BrowserControlPlace& place) { setBrowserActivatePlace(place); });
    through<BrowserControlPlace>(before, {QStringLiteral("browser/showEyePlace")}, [] { return browserEyePlace(); },
                                 [](const BrowserControlPlace& place) { setBrowserEyePlace(place); });
    // The timeline as the strip or the History list (mitcad#2427).
    through<TimelinePresentation>(before, {QStringLiteral("timeline/presentation")},
                                  [] { return timelinePresentation(); },
                                  [](const TimelinePresentation& shown) { setTimelinePresentation(shown); });
    // The Browser rows' spacing (mitcad#2513).
    through<BrowserRowSpacing>(before, {QStringLiteral("browser/rowSpacing")}, [] { return browserRowSpacing(); },
                               [](const BrowserRowSpacing& spacing) { setBrowserRowSpacing(spacing); });
    // The History list rows' spacing (mitcad#4121).
    through<BrowserRowSpacing>(before, {QStringLiteral("timeline/historyRowSpacing")},
                               [] { return historyRowSpacing(); },
                               [](const BrowserRowSpacing& spacing) { setHistoryRowSpacing(spacing); });
    // Where a sketch's work steps show (mitcad#5214).
    through<SketchStepsPlace>(before, {QStringLiteral("timeline/sketchSteps")}, [] { return sketchStepsPlace(); },
                              [](const SketchStepsPlace& place) { setSketchStepsPlace(place); });
    // The Timeline strip dragged out by its edge (mitcad#6989).
    through<bool>(before, {QStringLiteral("floating/timelineDragOut")}, [] { return timelineDragOut(); },
                  [](const bool& on) { setTimelineDragOut(on); });
    // The active component's highlight in the Browser (mitcad#2618).
    through<bool>(before, {QStringLiteral("browser/highlightActiveComponent")}, [] { return browserHighlightActive(); },
                  [](const bool& on) { setBrowserHighlightActive(on); });
    // The design policy's badges in the Browser (mitcad#4042).
    through<bool>(before, {QStringLiteral("browser/showDesignPolicy")}, [] { return browserShowDesignPolicy(); },
                  [](const bool& on) { setBrowserShowDesignPolicy(on); });
    // Edit in Place from a linked component's row (mitcad#3617).
    through<bool>(before, {QStringLiteral("browser/linkedRowEditInPlace")},
                  [] { return browserLinkedRowEditInPlace(); },
                  [](const bool& on) { setBrowserLinkedRowEditInPlace(on); });
    // The component colour palette and Custom's colours (mitcad#3134).
    through<ComponentColorsChoice>(
        before, {QStringLiteral("appearance/componentPalette"), QStringLiteral("appearance/componentCustomColors")},
        [] { return savedComponentColors(); },
        [](const ComponentColorsChoice& colors) { saveComponentColors(colors); });
    // Compact view (mitcad#3093): every window's Floating layout follows.
    through<bool>(before, {compactViewKey()}, [] { return savedCompactView(); },
                  [](const bool& on) { saveCompactView(on); });
    // The orientation cube's place (mitcad#3347): every view follows.
    through<CubePlace>(before, {cubePlaceKey()}, [] { return savedCubePlace(); },
                       [](const CubePlace& place) { saveCubePlace(place); });
    // Hints in the message band (mitcad#4535): every window's band follows.
    through<bool>(before, {messageBandHintsKey()}, [] { return savedMessageBandHints(); },
                  [](const bool& shown) { saveMessageBandHints(shown); });
    // How long the message band shows a message (mitcad#6253): the same.
    through<MessageBandTime>(before, {messageBandTimeKey()}, [] { return savedMessageBandTime(); },
                             [](const MessageBandTime& time) { saveMessageBandTime(time); });
    // The command panels' choices as lists or icon buttons (mitcad#7660):
    // every open panel follows.
    through<bool>(before, {QString::fromLatin1(kChoiceDropDownsSetting)}, [] { return choiceDropDownsPreferred(); },
                  [](const bool& on) { saveChoiceDropDownsPreferred(on); });
    // The selection card's lines (mitcad#4624): every window's card follows.
    through<SelectionCardFields>(before, selectionCardFieldKeys(), [] { return savedSelectionCardFields(); },
                                 [](const SelectionCardFields& fields) { saveSelectionCardFields(fields); });
    // The backgrounds of 2D drafting (mitcad#5227): every open drawing
    // paints its drafting areas again.
    through<drawings::DraftBackgrounds>(
        before,
        {QStringLiteral("drafting/background/model"), QStringLiteral("drafting/background/paper"),
         QStringLiteral("drafting/background/workspace")},
        [] { return drawings::DraftBackgrounds::load(QSettings()); },
        [](const drawings::DraftBackgrounds& backgrounds) { drawings::saveDraftBackgrounds(backgrounds); });
    const ThemeChoice themeNow = themePreference();
    if (themeNow != was.theme) {
      applyThemePreference(themeNow);
    }
    if (m_render != nullptr && render::renderDeviceChoice() != was.device) {
      m_render->deviceChanged();
    }
    // General: autosave, units, the temperature unit.
    const GeneralSettings generalNow = GeneralSettings::load();
    if (generalNow.temperatureUnit != was.general.temperatureUnit) {
      applyTemperaturePreference();
    }
    // The own design presets imported (mitcad#4973), which the model reads
    // for the whole process.
    // An imported preset named as a built-in preset is now (mitcad#5953):
    // renamed, and said in the import's message.
    notices = applyOwnDesignPresets();
    // Sketch: which features hide a sketch they use (mitcad#2393, mitcad#3414),
    // which the model reads for the whole process.
    sketch::applyUsedSketchHiding();
    // Show viewport size (mitcad#3234): an open sketch shows or hides it as
    // imported (one showing it already keeps it).
    emit sketch::SketchPreferenceNotifier::instance().viewportSizeChanged(sketch::showViewportSize());
    // Hide planes while sketching (mitcad#3315): an open sketch draws the
    // planes as imported.
    emit sketch::SketchPreferenceNotifier::instance().hidePlanesChanged(sketch::hidePlanesWhileSketching());
    // Show sketch points (mitcad#3625): every window's Show points as
    // imported.
    sketch::followShowSketchPoints();
    // Show center points (mitcad#4705): every window's centres as imported.
    emit sketch::SketchPreferenceNotifier::instance().centerPointsChanged(sketch::showCenterPoints());
    // Show Autoselect after sketching (mitcad#3797): every window's idle
    // card as imported.
    emit sketch::SketchPreferenceNotifier::instance().autoselectChanged(sketch::showAutoselectAfterSketching());
    // Keep the selection after a constraint (mitcad#4537): every Sketch
    // Palette's Keep Selection as imported.
    emit sketch::SketchPreferenceNotifier::instance().keepSelectionChanged(sketch::keepSelectionAfterConstraint());
    // Project the face's edges into a sketch on a face (mitcad#4700): an
    // open Project panel's box as imported.
    emit sketch::SketchPreferenceNotifier::instance().projectFaceChanged(sketch::projectFaceOnCreate());
    // Dark value fields on a dark view (mitcad#5162): every open sketch's
    // value fields as imported.
    emit sketch::SketchPreferenceNotifier::instance().darkValueFieldsChanged(sketch::darkValueFields());
    // Hide construction geometry of finished sketches (mitcad#5841): every
    // window's sketches drawn as imported.
    emit sketch::SketchPreferenceNotifier::instance().finishedConstructionChanged(sketch::hideFinishedConstruction());
    // Dimension text, Remember variants and Share variants with toolbar
    // (mitcad#5804): every open sketch and the tool families as imported.
    emit sketch::SketchPreferenceNotifier::instance().dimensionTextChanged();
    {
      const QSettings imported;
      ToolVariants::instance().setRemember(imported.value(ToolVariants::rememberKey(), false).toBool());
      ToolVariants::instance().setSync(imported.value(ToolVariants::syncKey(), false).toBool());
    }
    // Project body references as construction (mitcad#5897): every Sketch
    // Palette's box as imported.
    emit sketch::SketchPreferenceNotifier::instance().bodyReferenceConstructionChanged(
        sketch::projectBodyReferencesAsConstruction());
    // Point Alignment (mitcad#8066): every window's Sketch Palette as
    // imported or synced.
    emit sketch::SketchPreferenceNotifier::instance().pointAlignmentChanged(sketch::snapToPointAlignment());
    if (generalChanged) {
      generalChanged();
    }
    // Ground first component as imported (mitcad#6033).
    const bool groundFirstChanged = generalNow.groundFirstComponent != was.general.groundFirstComponent;
    if (groundFirstChanged) {
      applyGroundFirstComponent();
    }
    if (newDesignUnitsChanged &&
        (generalNow.newDesignUnits != was.general.newDesignUnits || groundFirstChanged)) {
      newDesignUnitsChanged();
    }
    // Default material as imported (mitcad#6570); one this computer does
    // not have is Steel again, said once.
    if (generalNow.newDesignMaterial != was.general.newDesignMaterial) {
      emit NewDesignMaterialNotifier::instance().changed();
    }
    // The debug log, at once (a log this run was started with stays).
    const bool debugLogNow = DebugLog::settingOn();
    if (debugLogNow != was.debugLog) {
      if (!debugLogNow) {
        DebugLog::instance().stop();
      } else if (!DebugLog::instance().running()) {
        QString error;
        if (!DebugLog::instance().start(QString(), QStringLiteral("Preferences"), &error)) {
          qWarning().noquote() << QStringLiteral("Debug log not started: %1").arg(logname::text(error));
        }
      }
    }
    // AI Assistants: the connections start again with the settings.
    if (was.assistants) {
      const QString agentNow = agent::ChatSettings::load().agent;
      agent::resetAgentConnections();
      if (agentNow != was.chatAgent) {
        emit agent::ChatNotifier::instance().agentChosen(agentNow);
      }
      emit agent::ChatNotifier::instance().apiSettingsChanged();
    }
  }

  if (has("folders")) {
    if (m_render != nullptr && render::pickedWorker() != was.worker) {
      m_render->workerChanged();
    }
    RemoteSettings::load().apply(); // the git program
    sketch::forgetFolderFonts();
  }

  if (has("preferences") || has("navigation")) {
    // The view's settings: the navigation, camera, lenses, cube,
    // background, grid, ghosts and picks.
    m_settings = ViewSettings::load();
    // Every open window takes the imported view settings too (mitcad#4454).
    share(ViewSettings::kAllKeys);
    apply();
    if (m_render != nullptr) {
      m_render->redisplay();
    }
    emit displaySettingsChanged();
    if (m_settings.navigationBar != was.navigationBar && navigationBarChanged) {
      navigationBarChanged(m_settings.navigationBar);
    }
  }

  if (has("shortcuts")) {
    // Keys of no shortcut set here are a new set, and no set of the user's
    // changes (mitcad#7316).
    m_registry.reloadShortcuts(was.synced ? ShortcutsFrom::Sync : ShortcutsFrom::Import);
  }
  if (settingsImported) {
    settingsImported(groups);
  }
  return notices;
}

} // namespace mitcad
