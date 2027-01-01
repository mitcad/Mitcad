// SPDX-License-Identifier: MIT
#pragma once

#include <optional>

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "TrialIdentity.hpp"

namespace mitcad {

// The release's stored name.
inline QString releaseStoredName() { return QStringLiteral("Mitcad"); }

// The organization and application name that Qt keys the settings and the
// data, cache and autosave folders on (Mitcad/Mitcad, the registry's
// HKCU\Software\Mitcad\Mitcad, org.mitcad.Mitcad.plist). A stored name: it
// keeps this spelling, although the program's name is written MitCad
// (docs/naming.md, mitcad#822), so that an installation keeps its settings,
// libraries and autosaves; the CLI's shared library cache expects the same
// folders (app/tests/library_paths.cpp). One switch at run time for every
// MitCad that stands beside the release with a name of its own: a trial
// version's (TrialIdentity.hpp, "MitCad Trial <channel>", mitcad#5973), or
// the 3Dconnexion test build's.
inline QString storedApplicationName() {
  if (trialIdentity()) {
    return trialIdentity()->storedName;
  }
#ifdef MITCAD_3DXWARE_PREVIEW
  return QStringLiteral("MitCad 3DxWare Test");
#else
  return releaseStoredName();
#endif
}

// This MitCad stands beside the release: it has preferences, folders and
// keychain entries of its own.
inline bool besideRelease() { return storedApplicationName() != releaseStoredName(); }

// A keychain service of this MitCad: `name` as the release has it, and with
// the trial's own name in a trial ("MitCad Cloud (MitCad Trial
// simulation)"), as two programs that rotate one sign-in's token would sign
// each other out (mitcad#5973).
inline QString keychainServiceName(const QString& name) {
  return trialIdentity() ? QStringLiteral("%1 (%2)").arg(name, trialIdentity()->storedName) : name;
}

// The program's name as people read it (docs/naming.md): what --version
// prints before the version (app/main.cpp).
inline QString programName() {
#ifdef MITCAD_3DXWARE_PREVIEW
  return storedApplicationName();
#else
  return QStringLiteral("MitCad");
#endif
}

// The application's general settings (Preferences, General), kept in the
// user's settings (autosave/enabled, autosave/minutes). Minutes, like every
// unit the application chooses, are metric; there is no unit to pick.
struct GeneralSettings {
  static constexpr int kMinAutosaveMinutes = 1;
  static constexpr int kMaxAutosaveMinutes = 60;

  // Autosave (P8): a modified document is written to the recovery folder
  // this often (app/files/Autosave.hpp).
  bool autosave = true;
  int autosaveMinutes = 5;

  // The .f3d import's geometric tolerance (mm, mitcad#224; the setting
  // import/geometricTolerance): how far the replay's geometry may be from
  // the file's where it is not exact (the model's import option
  // geometric_tolerance).
  static constexpr double kMinImportTolerance = 0.001;
  static constexpr double kMaxImportTolerance = 1.0;
  double importTolerance = 0.01;

  // The length unit new designs start in (mitcad#1036; the setting
  // units/newDesigns): New, New Design and the untitled design at the start
  // take it; opened and imported files keep their own, and a change of it
  // changes no open design. Millimetres by default (metric defaults, P11);
  // one of newDesignUnitChoices().
  QString newDesignUnits = QStringLiteral("mm");
  // The unit materials' temperatures are shown in, `C` or `F` (mitcad#1213;
  // the setting units/temperature): the maximum service temperature and
  // the extruder and bed temperatures, whatever the design's units.
  // Degrees Celsius by default.
  QString temperatureUnit = QStringLiteral("C");
  // Open normally adds a document; this restores replacement in the
  // current window. macOS uses system window tabs instead of a Qt frame.
  bool openInCurrentWindow = false;
#ifdef MITCAD_MAC_UI
  QString openDesignsIn = QStringLiteral("windows");
#else
  QString openDesignsIn = QStringLiteral("tabs");
#endif
  // Quit MitCad when the last design is closed (mitcad#2142; the setting
  // documents/quitOnLastClose): its tab's ×, File › Close and Ctrl+W on the
  // last design quit MitCad. Off by default: the window stays on the Start
  // page with no design open (WindowManager::closeDesign).
  bool quitOnLastClose = false;
  // Lock designs outside projects while editing (mitcad#5170; the setting
  // documents/lockDesigns, on by default): a hidden owner file beside the
  // design tells another MitCad who edits it (app/files/DesignOwner.hpp).
  // With no saved value, MITCAD_DESIGN_LOCKS=0 turns it off: the UI test
  // libraries set it, as their tests count files and kill MitCad.
  bool lockDesigns = true;
  // Follow the initial folder (mitcad#7912; the setting
  // documents/followInitialFolder, off by default): Save As and Export start
  // in the folder the design was first saved in (framework/InitialFolder.hpp)
  // rather than in the one their dialogs last used.
  bool followInitialFolder = false;
  // Idle after (mitcad#6378; the setting documents/idleMinutes): this long
  // without a key, a click or a command, and a design's Active time in
  // Design Properties stops until the next one (app/files/WorkTime.hpp).
  // Not a project's edit lock Idle time (Project Settings).
  static constexpr int kMinIdleMinutes = 1;
  static constexpr int kMaxIdleMinutes = 120;
  int idleMinutes = 10;
  qint64 idleMilliseconds() const { return qint64(idleMinutes) * 60 * 1000; }
  // Save of a design that has no file yet (mitcad#2183; the setting
  // documents/newDesignSave): "ask" (the default: the question On this
  // computer or To a project when a remote project is known, else Save As
  // as before), "computer" (the file dialog) or "project" (Save to
  // Project's picker); Remember my choice in the question sets it
  // (app/files/NewDesignSave.hpp).
  QString newDesignSave = QStringLiteral("ask");
  // Name of a new design (mitcad#8218; the setting documents/newDesignName):
  // text with the tokens {YYYY}, {YY}, {MM}, {DD}, {HH}, {mm} and {ss}
  // (framework/NewDesignName.hpp); empty, the default: Untitled, and Design1
  // and so on in a project.
  QString newDesignName;
  // Save new designs at once in (mitcad#8218; the settings
  // documents/saveNewDesigns, off by default, and documents/newDesignFolder):
  // a new design outside projects gets its file in that folder without a
  // question (MainWindow::saveNewDesignAtOnce). This computer's own.
  bool saveNewDesigns = false;
  QString newDesignFolder;
  // The preset of a new design (mitcad#3547; the setting
  // documents/newDesignPreset): "ask" (the default: Quick New, the
  // quick-access group, the Start page, the project indicator and the
  // Projects panel's New Design ask with Hybrid selected), or the preset
  // Remember my choice kept, "hybrid", "assembly" or "part"
  // (app/files/NewDesignPreset.hpp). File › New Design… always asks.
  QString newDesignPreset = QStringLiteral("ask");
  // Ground first component (mitcad#6033; the setting
  // documents/groundFirstComponent, off by default): a new design's
  // Component1:1 starts grounded (read where the units are, no undo step,
  // not modified), and a component placed in the root while the root holds
  // no other occurrence is grounded in the undo step that places it (the
  // model's set_ground_first_component, applyGroundFirstComponent()).
  // Opened and imported designs are not changed by it.
  bool groundFirstComponent = false;
  // Default material (mitcad#6570; the setting documents/newDesignMaterial):
  // the material new designs start with as their root's default, a library
  // item's key "<place>/<id>" of a built-in material (`mitcad`) or one of
  // My library (`user`). Steel, the default, puts nothing in a new design;
  // opened designs are not changed by it (files/NewDesignMaterial.hpp).
  static QString steelMaterial() { return QStringLiteral("mitcad/steel"); }
  QString newDesignMaterial = steelMaterial();
  // What an ordinary launch does (mitcad#3546; Start action, the setting
  // documents/startAction): "start_page" (the default: the Start page),
  // "new_design", "open_last_design" or "browse" (files/StartAction.hpp).
  // A new setting: the retired start/showAtLaunch is not read, so an older
  // installation starts on the Start page whatever it kept there.
  QString startAction = QStringLiteral("start_page");
  // Show splash screen at startup (mitcad#8097; the setting
  // documents/showSplash): off, no start shows one; on, a start whose
  // previous one was slow does (framework/StartupTimes.hpp).
  bool showSplash = true;
  // The ids startAction takes, the default first.
  static QStringList startActionIds();
  // The decimal places sketch lengths start with in a new design, by the
  // unit's symbol (mitcad#3618; Default sketch length decimal places, the
  // settings units/sketchLengthDecimals/<unit>): 0 to 12, a unit left out
  // starts with kDefaultSketchDecimals. Opened designs keep their own, and a
  // change changes no open design.
  static constexpr int kDefaultSketchDecimals = 4;
  static constexpr int kMaxSketchDecimals = 12;
  QHash<QString, int> newDesignSketchLengthDecimals;
  // The places of `unit`: its own choice, else kDefaultSketchDecimals.
  int sketchLengthDecimals(const QString& unit) const {
    return newDesignSketchLengthDecimals.value(unit, kDefaultSketchDecimals);
  }
  // The units to choose from, millimetres first: mm, cm, m, in, ft (the
  // choices of Change Active Units).
  static QStringList newDesignUnitChoices();
  // Warn after dragging a component (mitcad#6028, GitHub
  // mitcad/Mitcad#1863; the setting components/warnAfterDrag), off by
  // default: a drag in the view that moved components posts a warning with
  // Undo, Reset Pose or Put Back (MainWindow::warnAfterDrag). Read at each
  // release.
  bool warnAfterDrag = false;

  static GeneralSettings load();
  void save() const;
};

// How new designs' sketch readouts show numbers beside the lengths' places
// (mitcad#3618; Preferences, Sketch; the settings sketch/trimLengthZeros,
// sketch/angleDecimals, sketch/trimAngleZeros): decimal lengths without
// trailing zeros, the places of angles (0 to 12, four by default) and
// angles without trailing zeros. Opened designs keep their own (the Units
// dialog changes a design's).
struct SketchNumberSettings {
  bool lengthTrim = false;
  int angleDecimals = GeneralSettings::kDefaultSketchDecimals;
  bool angleTrim = false;

  bool operator==(const SketchNumberSettings& other) const {
    return lengthTrim == other.lengthTrim && angleDecimals == other.angleDecimals && angleTrim == other.angleTrim;
  }
  bool operator!=(const SketchNumberSettings& other) const { return !(*this == other); }

  static SketchNumberSettings load();
  void save() const;
};

// The sketch display a new design starts with (mitcad#3618), from the
// preferences above as an object of the design file's fields: the model's
// `new_design_document_with` and the projects' `new_design` with
// `sketch_display` read it. newDesignSketchDisplayText() is the same as a
// compact JSON text.
QJsonObject newDesignSketchDisplay();
QString newDesignSketchDisplayText();

// The default author of versions (Preferences, Cloud; the settings
// versions/name, versions/email): a project's versions are recorded by the
// author in its repository's configuration (New Project and Project
// Settings set it), else git's configured user (user.name and user.email),
// else this name and email (mitcad#89).
struct VersionSettings {
  QString name;
  QString email;

  // Both a name and an email address are given.
  bool complete() const;
  // "Name <email>", the form the version history takes.
  QString author() const;

  static VersionSettings load();
  void save() const;
};

// Where File > New Project puts projects by default: "Mitcad" in the
// user's documents (MITCAD_PROJECTS_DIR for tests).
QString projectsDirectory();

// Cloud projects (P12 remote, mitcad#89; Preferences, Cloud; the settings
// remote/git, remote/checkMinutes, remote/autoPush, remote/allowLive,
// remote/defaultBroker): the git program that does the network work
// (empty: found on PATH, on Windows also where Git for Windows installs
// itself), how often the remote of the current project is checked for
// newer versions (when a design opens and then every so many minutes; 0:
// never on its own) and whether each version saved is sent to the remote
// at once, both the defaults of projects that do not set them (Project
// Settings); whether live updates (MQTT) are allowed at all, and the
// broker New Project offers. remote/takeNewer (mitcad#2348, "Get newer
// versions automatically", on by default; a project's default too): the
// remote's newer versions taken by themselves when nothing local is in the
// way, and the listed git projects synced in the background.
struct RemoteSettings {
  static constexpr int kMaxCheckMinutes = 240;

  QString git;
  int checkMinutes = 10;
  bool autoPush = true;
  bool takeNewer = true;
  bool allowLive = true;
  QString defaultBroker;

  static RemoteSettings load();
  void save() const;
  // Gives the remote work (core/vcs) the git program: the one chosen, or
  // none (MITCAD_GIT as the user's environment has it, else PATH). Held
  // under a lock in core/vcs, never written to the process environment
  // (mitcad#6034), so it may be called while git runs on other threads; a
  // run going on keeps the program it was started with.
  void apply() const;
};

// The recovery folder of autosave: "autosave" in the user's local
// application data (~/.local/share/Mitcad/Mitcad/autosave on Linux,
// %LOCALAPPDATA%\Mitcad\Mitcad\autosave on Windows), or MITCAD_AUTOSAVE_DIR
// (tests). Never a project's folder; empty when the system gives no place.
QString recoveryDirectory();

// The Projects panel (mitcad#145; the settings projects/known,
// projects/hidden, projects/panel): the projects made, opened or cloned on
// this computer (their folders, newest first), the projects folder's
// projects that Remove from List took out of the panel, and whether the
// panel is shown. Nothing here deletes a project.
struct ProjectsSettings {
  static constexpr int kMaxKnown = 100;

  QStringList known;
  QStringList hidden;
  // The user's last show or hide of the panel; none before the first
  // (mitcad#151: the panel then shows when a project is configured).
  std::optional<bool> panelShown;
  // The same choice in the Floating layout's top bar of Windows and Linux
  // (mitcad#1990, the setting projects/panelTopBar): there the panel is
  // hidden until it is shown in that layout (the owner, 17.11.2026: it was
  // in the way), whatever the other layouts chose.
  std::optional<bool> panelShownTopBar;
  // The panel's width as the user dragged it (mitcad#529; the settings
  // projects/cardWidth and projects/dockWidth): the Floating card's and
  // the Docked panel's; 0 none (the default width).
  int cardWidth = 0;
  int dockWidth = 0;
  // The place File > Open from Project showed last (mitcad#530; the
  // settings projects/browseRoot and projects/browseFolder): a project's
  // folder and a folder in it ("" its top); "" none.
  QString browseRoot;
  QString browseFolder;
  // Show Previews (mitcad#7411, the setting projects/previews): the design
  // rows show the designs' saved previews; off until it is turned on.
  bool previews = false;

  static ProjectsSettings load();
  void save() const;
  // A project made, opened or cloned: first in the list (and in the panel
  // again when it was removed from it).
  static void remember(const QString& root);
  // Remove from List: the project leaves the list, and the panel no longer
  // shows it (also when it is in the projects folder).
  static void forget(const QString& root);
};

} // namespace mitcad
