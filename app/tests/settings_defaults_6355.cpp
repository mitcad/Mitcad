// SPDX-License-Identifier: MIT
// The settings sync's table of defaults (mitcad#6355,
// core/cloud/src/settings/defaults.tsv) against what the application stores
// for settings nobody changed: Preferences' OK writes the settings of its
// pages, and the sync takes one stored at its default for unchanged. A
// default changed here without its row would be sent as a change again. The
// same for settings stored only once the user changed them and put them back
// (mitcad#6438); that no synced setting lacks its row is the core test
// settings_catalogue's to find.
#include "UnitTests.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QFile>
#include <QHash>
#include <QJsonObject>
#include <QLatin1String>
#include <QMetaType>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVariant>

#include "browser/BrowserPreferences.hpp"
#include "commands/HolePresets.hpp"
#include "commands/JointNaming.hpp"
#include "files/Print3d.hpp"
#include "files/StartBrowser.hpp"
#include "framework/AppSettings.hpp"
#include "framework/CommandSearchPlace.hpp"
#include "framework/MessageBandTime.hpp"
#include "framework/NavigationBarPins.hpp"
#include "framework/QuickAccess.hpp"
#include "framework/RibbonLabels.hpp"
#include "sketch/BodyReferenceConstruction.hpp"
#include "sketch/PointAlignmentSetting.hpp"
#include "view/BodyEdgeLook.hpp"
#include "view/ConstrainedCurveLook.hpp"
#include "view/Navigation.hpp"
#include "view/ProfileFillLook.hpp"
#include "view/SelectionLook.hpp"
#include "view/ViewLighting.hpp"

namespace {

int failures = 0;

void fail(const QString& what) {
  std::fprintf(stderr, "settings_defaults_6355.cpp: %s\n", qPrintable(what));
  ++failures;
}

QLatin1String platform() {
#if defined(Q_OS_WIN)
  return QLatin1String("windows");
#elif defined(Q_OS_MACOS)
  return QLatin1String("macos");
#else
  return QLatin1String("linux");
#endif
}

// The table's defaults on this platform.
QHash<QString, QString> table() {
  QFile file(QString::fromUtf8(MITCAD_TEST_SETTING_DEFAULTS));
  if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    fail(QStringLiteral("cannot read the table of defaults"));
    return {};
  }
  QHash<QString, QString> rows;
  QHash<QString, QString> own;
  const QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'), Qt::SkipEmptyParts);
  for (const QString& line : lines) {
    if (line.startsWith(QLatin1Char('#'))) {
      continue;
    }
    const QStringList fields = line.split(QLatin1Char('\t'));
    if (fields.size() == 2) {
      rows.insert(fields.at(0), fields.at(1));
    } else if (fields.size() == 3 && fields.at(2) == platform()) {
      own.insert(fields.at(0), fields.at(1));
    }
  }
  for (auto it = own.constBegin(); it != own.constEnd(); ++it) {
    rows.insert(it.key(), it.value());
  }
  return rows;
}

// A stored value as the table writes it: an empty list "[]".
QString written(const QVariant& value) {
  if (!value.isValid() || value.typeId() == QMetaType::QStringList) {
    const QStringList list = value.toStringList();
    return list.isEmpty() ? QStringLiteral("[]") : list.join(QLatin1Char(','));
  }
  return value.toString();
}

bool alike(const QString& a, const QString& b) {
  bool aNumber = false;
  bool bNumber = false;
  const double x = a.toDouble(&aNumber);
  const double y = b.toDouble(&bNumber);
  return a == b || (aNumber && bNumber && qFuzzyCompare(1.0 + x, 1.0 + y));
}

// What Preferences' OK stores of settings as they are without a stored one.
void storeUnchanged() {
  using namespace mitcad;
  GeneralSettings::load().save();
  SketchNumberSettings::load().save();
  PrintSettings::load().save();
  QSettings settings;
  SelectionLook::load(settings).save(settings);
  ViewLighting::load(settings).save(settings);
  ConstrainedCurveLook::load(settings).save(settings);
  ProfileFillLook::load(settings).save(settings);
  BodyEdgeLook::load(settings).save(settings);
  NavigationSettings navigation;
  loadNavigationDetails(settings, navigation);
  saveNavigationDetails(settings, navigation);
  settings.sync();
  setBrowserConsumeSketches(browserConsumeSketches());
  setBrowserActivatePlace(browserActivatePlace());
  setBrowserEyePlace(browserEyePlace());
  setBrowserRowSpacing(browserRowSpacing());
  setBrowserHighlightActive(browserHighlightActive());
  setBrowserShowDesignPolicy(browserShowDesignPolicy());
  setBrowserSketchButtons(browserSketchButtons());
  setBrowserSketchButtonClick(browserSketchButtonClick());
  setBrowserSketchButtonEyes(browserSketchButtonEyes());
  setBrowserLinkedRowEditInPlace(browserLinkedRowEditInPlace());
  setComponentActivationAction(componentActivationAction());
  setTimelinePresentation(timelinePresentation());
  setHistoryRowSpacing(historyRowSpacing());
  setSketchStepsPlace(sketchStepsPlace());
  setTimelineDragOut(timelineDragOut());
  // Not of Preferences: the Start page's Tree or Cards (mitcad#7844).
  start::saveView(start::loadView());
  for (const KindNaming which : {KindNaming::Joints, KindNaming::MotionLinks}) {
    setNamesByType(which, namesByType(which));
    setNamesFollowType(which, namesFollowType(which));
  }
}

// What is stored of settings the user changed and put back (mitcad#6438):
// none of them is stored while it is unchanged.
void storePutBack() {
  using namespace mitcad;
  // The application's own defaults, read before they are changed: one that
  // is changed there without its row is stored here and differs from it.
  const MessageBandTime time = savedMessageBandTime();
  saveMessageBandTime(time == MessageBandTime::Long ? MessageBandTime::Standard : MessageBandTime::Long);
  saveMessageBandTime(time);
  const bool references = sketch::projectBodyReferencesAsConstruction();
  sketch::storeProjectBodyReferencesAsConstruction(!references);
  sketch::storeProjectBodyReferencesAsConstruction(references);
  // Point Alignment (mitcad#8066): a stored off is read as off.
  const bool alignment = sketch::snapToPointAlignment();
  sketch::saveSnapToPointAlignment(!alignment);
  if (sketch::snapToPointAlignment() == alignment) {
    fail(QStringLiteral("Point Alignment does not keep the user's choice"));
  }
  sketch::saveSnapToPointAlignment(alignment);
  NavigationBarPins pins = NavigationBarPins::load({});
  pins.pin(QStringLiteral("inspect.measure"));
  pins.unpin(QStringLiteral("inspect.measure"));
  // The top bar's group, as every window has it.
  const bool topBar = QuickAccessSettings::topBarDefaults();
  QuickAccessSettings::setTopBarDefaults(true);
  QuickAccessSettings::load().save();
  QuickAccessSettings::setTopBarDefaults(topBar);
  QSettings settings;
  cmd::HolePresetStore presets(settings);
  presets.save(QStringLiteral("One"), QJsonObject());
  presets.remove(QStringLiteral("One"));
  // The labels of the top bar (setDefaultRibbonLabels in main.cpp), and
  // Command Search's width dragged back.
  settings.setValue(ribbonLabelsKey(), ribbonLabelsId(RibbonLabels::UnderIcons));
  settings.setValue(QLatin1String(kCommandSearchWidthKey), kCommandSearchDefaultWidth);
  settings.sync();
}

void compare() {
  const QHash<QString, QString> rows = table();
  // Never synced: the slicer of this computer, and its folder of new designs.
  const QStringList own{QStringLiteral("print/slicerName"), QStringLiteral("print/slicerProgram"),
                        QStringLiteral("print/slicerArguments"), QStringLiteral("print/slicerArgumentsAfter"),
                        QStringLiteral("documents/saveNewDesigns"), QStringLiteral("documents/newDesignFolder")};
  const QSettings settings;
  const QStringList keys = settings.allKeys();
  int compared = 0;
  for (const QString& key : keys) {
    if (own.contains(key)) {
      continue;
    }
    const auto row = rows.constFind(key);
    if (row == rows.constEnd()) {
      fail(QStringLiteral("%1 has no default in the table").arg(key));
      continue;
    }
    ++compared;
    const QString value = written(settings.value(key));
    if (!alike(value, row.value())) {
      fail(QStringLiteral("%1 is stored as %2, the table has %3").arg(key, value, row.value()));
    }
  }
  if (compared < 80) {
    fail(QStringLiteral("only %1 settings were stored").arg(compared));
  }
}

} // namespace

int settingsDefaults6355Tests() {
  failures = 0;
  // The settings in a folder of the test's own, empty at first.
  const QTemporaryDir directory;
  if (!directory.isValid()) {
    fail(QStringLiteral("no folder for the settings"));
    return failures;
  }
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("settings_defaults"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  storeUnchanged();
  storePutBack();
  compare();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(settingsDefaults6355Tests);
