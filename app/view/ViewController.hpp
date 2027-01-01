// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QColor>
#include <QHash>
#include <QJsonObject>
#include <QList>
#include <QMap>
#include <QObject>
#include <QPointer>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QVariant>

#include "../OcctViewer.hpp"
#include "../browser/ComponentColors.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Selection.hpp"
#include "TurntableAnimation.hpp"

class QAction;
class QActionGroup;
class QDialog;
class QMenu;
class QSettings;
class QWidget;

namespace mitcad {

class CommandRegistry;
class DocumentHost;
class RenderEnvironmentDialog;
class RenderImageDialog;
class RenderMode;
enum class CubeBodyResult; // view/CubeBodyChoice.hpp

// The display settings of the view (U5), kept in the user's settings
// (group "view").
struct ViewSettings {
  // Automatic (Follow System in Preferences) follows MitCad's theme, as
  // the window's chrome does (isDarkTheme, mitcad#2145): the default
  // gradient while the theme is light, a dark one while it is dark. It
  // comes last: the settings keep the number.
  enum class Background { Gradient, Light, White, Dark, Custom, Automatic };

  VisualStyle style = VisualStyle::ShadedVisibleEdges;
  bool perspective = false;
  // Perspective with Orthographic Faces (mitcad#2473,
  // `view/orthographicFaces` beside `view/perspective`, which is true with
  // it): perspective, orthographic while the camera looks along a face.
  bool orthographicFaces = false;
  // The camera's projection these choose (View › Camera, Preferences).
  CameraProjection projection() const {
    return !perspective         ? CameraProjection::Orthographic
           : orthographicFaces ? CameraProjection::PerspectiveOrthographicFaces
                               : CameraProjection::Perspective;
  }
  void setProjection(CameraProjection projection) {
    perspective = projection != CameraProjection::Orthographic;
    orthographicFaces = projection == CameraProjection::PerspectiveOrthographicFaces;
  }
  bool componentColors = false;
  // Component Colors' grouping (mitcad#5523, `view/componentColorGrouping`
  // by its id, saved with KeyComponentColors): For Each Component by
  // default.
  ComponentColorGrouping componentColorGrouping = ComponentColorGrouping::Component;
  // Follow System on every platform (mitcad#2145; macOS only before): a
  // dark window never sits over a light view by default, also after
  // Preferences › Restore Defaults.
  Background background = Background::Automatic;
  // Custom: the default gradient's colours (sRGB).
  QColor top = QColor(247, 248, 250);
  QColor bottom = QColor(223, 227, 234);
  bool gridShown = true;
  double gridSpacing = 0.0; // mm; 0: automatic, the spacing follows the zoom
  bool snapToGrid = true;
  NavigationSettings navigation;
  // Everything outside the active component drawn as ghosts (mitcad#420,
  // `view/ghostInactive`).
  bool ghostInactive = true;
  // How opaque those ghosts are, in percent (mitcad#8085, Global opacity,
  // `view/inactiveOpacity`; framework/InactiveOpacity.hpp).
  int inactiveOpacity = InactiveOpacity::kDefault;
  // Picks take the active component's items first (mitcad#420,
  // `view/activePickPriority`).
  bool activePickPriority = true;
  // The orientation cube's projection (mitcad#774, `view/cubeProjection`
  // by its id): as the view's by default (owner 27.10.2026).
  CubeProjection cubeProjection = CubeProjection::FollowView;
  // The orientation cube's size in percent (mitcad#2071, `view/cubeSize`):
  // 75, 100 (the default), 125 or 150; any other value reads as 100.
  int cubeSize = 100;
  // The height of the orientation cube's face names in percent
  // (mitcad#3131, `view/cubeLabelHeight`): 100 (the default), 110, 125 or
  // 150, the letters stretched vertically only; any other value reads as
  // 100.
  int cubeLabelHeight = 100;
  // The orientation cube's style (mitcad#4774, `view/cubeStyle` by its id,
  // "glass" or "plain"): Glass by default; any other value reads as Glass.
  CubeStyle cubeStyle = CubeStyle::Glass;
  // The orientation cube shown with its Home button, arrows, Pan and Zoom
  // and handle (mitcad#5428, `view/orientationCube`): on by default; off,
  // the corner is empty in every window (OcctViewer::setCubeShown).
  bool orientationCube = true;
  // The navigation bar at the bottom of the view (mitcad#1086,
  // `view/navigationBar`): shown by default.
  bool navigationBar = true;
  // Anaglyph 3D (mitcad#1449, `view/anaglyph`): off by default. Its stereo
  // depth (`view/stereoDepth`), the eyes' separation in percent of the
  // focus distance, and convergence (`view/stereoConvergence`), the focus
  // distance in percent of the distance to the view's centre; OCCT's own
  // defaults.
  bool anaglyph = false;
  int stereoDepth = 5;
  int stereoConvergence = 100;
  static constexpr int kMinStereoDepth = 1;
  static constexpr int kMaxStereoDepth = 20;
  static constexpr int kMinStereoConvergence = 25;
  static constexpr int kMaxStereoConvergence = 400;
  // The focal lengths (mitcad#1717), mm as on a 35 mm frame: the
  // perspective camera's (`view/focalLength`, 29 mm: OCCT's 45-degree
  // field of view, the picture from before) and Anaglyph 3D's
  // (`view/anaglyphFocalLength`, 50 mm: a narrower view that looks less
  // rounded in stereo).
  int focalLength = 29;
  int anaglyphFocalLength = 50;
  // Every shown sketch drawn through the bodies outside sketch mode
  // (mitcad#1931, `view/sketchesThroughBodies`): on by default.
  bool sketchesThroughBodies = true;
  // The selection drawn through the bodies (mitcad#1956,
  // `view/selectionThroughBodies`): on by default.
  bool selectionThroughBodies = true;
  static constexpr int kMinFocalLength = 20;
  static constexpr int kMaxFocalLength = 70;

  static ViewSettings load();
  // The same from another store (defaults()).
  static ViewSettings load(const QSettings& store);
  // What load() gives with nothing saved: the platform's defaults
  // (Preferences › Restore Defaults, mitcad#1887).
  static ViewSettings defaults();
  // The groups of keys save() writes (mitcad#4454, GitHub
  // mitcad/Mitcad#1547). Each open design window keeps a copy of its own:
  // a change saves only its own keys, so that the rest of an older copy
  // (another window's, another MitCad's) is not written over what was
  // saved since. The keys and their format are the same as before.
  enum Key : unsigned {
    KeyStyle = 1u << 0,
    KeyProjection = 1u << 1, // perspective and orthographicFaces
    KeyComponentColors = 1u << 2,
    KeyBackground = 1u << 3, // the background and its Custom colours
    KeyGrid = 1u << 4,       // the grid shown
    KeyGridSpacing = 1u << 5,
    KeySnapToGrid = 1u << 6,
    // The whole navigation: the scheme, preset, bindings, speeds, zoom and
    // orbit options, the 3D mouse's and the mouse gestures' settings.
    KeyNavigation = 1u << 7,
    KeySpaceMouse = 1u << 8, // only the 3D mouse's settings
    KeyGhostInactive = 1u << 9,
    KeyActivePickPriority = 1u << 10,
    KeyCubeProjection = 1u << 11,
    KeyCubeSize = 1u << 12,
    KeyCubeLabelHeight = 1u << 13,
    KeyNavigationBar = 1u << 14,
    KeyAnaglyph = 1u << 15,
    KeyStereo = 1u << 16,       // stereo depth and convergence
    KeyFocalLengths = 1u << 17, // the perspective's and Anaglyph 3D's
    KeySketchesThroughBodies = 1u << 18,
    KeySelectionThroughBodies = 1u << 19,
    KeyCubeStyle = 1u << 20, // mitcad#4774
    KeyOrientationCube = 1u << 21, // mitcad#5428: the cube shown
    KeyInactiveOpacity = 1u << 22, // mitcad#8085
  };
  using Keys = unsigned;
  static constexpr Keys kAllKeys = (1u << 23) - 1u;
  // Writes the keys of `keys` (every key by default) to the user's
  // settings, or to `store`.
  void save(Keys keys = kAllKeys) const;
  void save(QSettings& store, Keys keys) const;
  // Takes the fields of `keys` from `from` (another window's change).
  void take(const ViewSettings& from, Keys keys);
  // The background's colours (a gradient from top to bottom, or `top`).
  void colors(QColor& top, QColor& bottom, bool& gradient) const;
  // Follow System's gradient for a dark or a light theme (mitcad#2145): the
  // one place of its colours, which colors() and the test driver's
  // expect-view-background read.
  static void automaticColors(bool dark, QColor& top, QColor& bottom);
};

// The View menu (U5): standard views and Home, Look At, the camera's
// projection, visual styles, the layout grid and grid snap, the
// environment's background, named views (saved in the document), the view
// cube's menu, Preferences (navigation) and the keyboard and mouse
// overview. Its commands are registry actions without a tab (menus,
// command search, shortcuts), as COMMANDS.md asks of view commands.
class ViewController : public QObject {
  Q_OBJECT

public:
  // `lookAt` turns the view to the selection (a plane, a planar face, a
  // sketch; the sketch plane in sketch mode).
  ViewController(OcctViewer& viewer, CommandRegistry& registry, DocumentHost& host,
                 std::function<void()> lookAt, QWidget* window);

  // Adds the view commands to the registry (before its actions are made).
  void registerCommands();
  // The View, Tools and Help menus' actions made checkable and grouped,
  // their roles set (after the actions are made, before the menu bar is
  // built from the layout, mitcad#1951), and the saved settings applied.
  void prepareMenuActions();

  const ViewSettings& settings() const { return m_settings; }
  // Grid snap in sketches: on or off, and the step when the grid is fixed.
  std::function<void(bool on, double step)> gridSnapChanged;
  // Preferences saved new general settings (GeneralSettings: autosave).
  std::function<void()> generalChanged;
  // Preferences changed the default units for new designs (mitcad#1452).
  std::function<void()> newDesignUnitsChanged;
  // Help > Diagnostics, from Preferences' Cache group (P7d).
  std::function<void()> showDiagnostics;
  // A preference read only at a start changed (the Layout, mitcad#419; the
  // Language, Interface size, Text size, Icon size and Font, mitcad#3008)
  // and Restart Now was chosen: MitCad starts again, its window closed as
  // when it quits.
  std::function<void()> restartRequested;
  // Preferences' Show the navigation bar changed (mitcad#1086): the bar
  // shows or hides at once.
  std::function<void(bool shown)> navigationBarChanged;
  // Preferences › Import Settings wrote these groups (mitcad#1889,
  // framework/SettingsTransfer.hpp: "pins", "layout", ...): the window
  // reads what it keeps of them again (the navigation bar's, the toolbar's
  // and the quick-access group's pins).
  std::function<void(const QStringList& groups)> settingsImported;
  // Preferences › Export Settings is about to write the file (mitcad#3258):
  // the window keeps what it carries of the window as it is now (the Docked
  // panels' arrangement, MainWindow::keepDockLayoutForExport).
  std::function<void()> beforeSettingsExport;
  // Lock Rotation's command (mitcad#1910): the window toggles its 3D
  // mouse's rotation lock.
  std::function<void()> toggleSpaceMouseRotation;
  // Preferences › MitCad Cloud (mitcad#2322, cloud/CloudPreferences.hpp):
  // the account signed in for projects ("" none), turning it on (the
  // connecting sign-in) and off (signing out).
  std::function<QString()> cloudAccount;
  std::function<void()> cloudTurnOn;
  std::function<void()> cloudTurnOff;
  // Preferences › Sync (mitcad#1959): the profiles' page in the browser.
  std::function<void()> cloudManageSync;
  // Component Colors' grouping changed (mitcad#5523): the window draws its
  // bodies again with the new palette indices (MainWindow::showBodies).
  std::function<void()> componentColorGroupingChanged;
  // The 3D mouse's settings changed outside Preferences (Lock Rotation, a
  // device's default button, mitcad#1910): saved, and the view and an open
  // Navigation page follow.
  void setSpaceMouseSettings(const SpaceMouseSettings& settings);
  void setSnapToGrid(bool on);
  // The View menu's Visual Style actions in menu order (after prepareMenuActions),
  // Rendered after a null entry (a separator) when there is a render worker:
  // the navigation bar's drop-down (mitcad#1086).
  QList<QAction*> visualStyleActions() const;

  // A standard view: front, back, left, right, top, bottom, iso.
  void showStandardView(const QString& view);
  // Multiple Viewports opened or closed, or another pane became the active
  // one (mitcad#7663).
  void viewPanesChanged();
  // Saves the camera as a named view (the next free NamedView<n> when the
  // name is empty) as an undo step; `replace` overwrites one of the name.
  bool saveNamedView(const QString& name, bool replace);
  // The camera of a saved view (the `named_views` query's entry).
  static CameraState cameraOf(const QJsonObject& view);
  // The cube's right-click menu.
  void showOrientationCubeMenu(const QPoint& globalPosition);
  // The orientation cube's size in percent (mitcad#2071): applied to the
  // view and saved at once (the cube's menu, Preferences' Settings window).
  void setCubeSize(int percent);
  // A body of the open design in the orientation cube's place (mitcad#5825,
  // the cube's and the Home button's menu, OcctViewer::setCubeBody).
  // chooseCubeBody asks which body in a small dialog (the bodies of the
  // design by name, OK or Cancel; Cancel changes nothing). The choice is
  // the application's (mitcad#6379, view/CubeBodyKeep.hpp): every design
  // window shows the body, designs opened later and after a restart too,
  // until restoreCubeBody gives the standard cube back in all of them.
  // followCubeBody, after each change of the model and a save, draws the
  // body as it is now in the design that holds it and keeps that copy; a
  // body no longer in it, or one with nothing to draw, leaves the last
  // copy, without a message. A chosen body that is refused leaves the
  // corner as it is and is told as an error with its reason (mitcad#6510,
  // cubeBodyNotice), a design still computing before the dialog opens too
  // (mitcad#6611). Log "Orientation cube body chosen: <name>", "Orientation cube
  // body choice canceled", "Orientation cube restored (from the menu)".
  void chooseCubeBody();
  void restoreCubeBody();
  void followCubeBody();
  void showShortcutOverview();
  // Preferences on a page (`general`, `navigation`, `display`, `cache`,
  // `cloud`, `updates`, `print`); the last one shown when empty. `query`
  // goes into its search field (mitcad#2074): the words a page's command
  // was found by in the command search. `setting` (a setting's control's
  // object name, mitcad#3246: a field's preference link) is shown on the
  // page, on its sub-tab and in view, painted as a search match and given
  // the keyboard, also when the Settings window is already open on another
  // page.
  void showPreferences(const QString& page = QString(), const QString& query = QString(),
                       const QString& setting = QString());
  void showGridSettings();
  // View › Zoom to Scale… (mitcad#5164, view/ZoomToScale.cpp): the scale
  // asked (1:1 at first, then the last one chosen in this window), the view
  // zoomed so that the design shows at it on the physical screen, logged
  // "Zoom to scale <scale>: <px per mm> px/mm (calibrated|system), view <W>
  // x <H> mm, …".
  void showZoomToScale();
  // Settings sync (mitcad#1959, cloud/SettingsSync.hpp): writes these
  // settings (an invalid value: back to the default) and applies them to the
  // open windows as Import Settings does; the settings groups they are of.
  QStringList applySyncedSettings(const QMap<QString, QVariant>& values);
  // Another window applied them: what this window keeps of those groups is
  // read again (the shortcuts, the pins, autosave).
  void followSyncedSettings(const QStringList& groups);
  // The Settings window (macOS) is open.
  bool settingsWindowShown() const;
  // The design's length unit (mitcad#1210), after each change of the
  // model: Grid Settings shows the fixed spacing in it, and the automatic
  // grid steps through its series (an inch series in a design in in or ft).
  void setLengthUnit(const QString& unit);
  // The document's render settings (the `render_settings` query, mitcad#47)
  // and its file's folder, after each change of the model: the rendered
  // view and Render Environment follow them. Nothing without the render
  // worker.
  void setRenderSettings(const QJsonObject& settings, const QString& documentFolder);
  // Render Environment (only with the render worker).
  void showRenderEnvironment();
  // Render Image (mitcad#48; only with the render worker).
  void showRenderImage();
  // The Render workspace (mitcad#2013): the rendered view (null without the
  // render worker), and Render Environment and Render Image closed while
  // the workspace shows their contents.
  RenderMode* renderMode() const { return m_render; }
  void closeRenderWindows();
  // While the Render workspace is open its stage (`light` for Render
  // Environment, `output` for Render Image) shows instead of the window:
  // true when it did.
  std::function<bool(const QString& stage)> showInRenderWorkspace;
  // The design's file name without its folder and extension (the rendered
  // image's default name).
  void setDocumentName(const QString& name) { m_documentName = name; }
  // Show Build Volume (mitcad#640, view/BuildVolume.cpp): draws the design
  // printer's bed and height (the `build_volume` query) and the boxes of
  // the bodies that do not fit, after each change of the model while it is
  // on; logs "Build volume: …" when what is drawn changes.
  void refreshBuildVolume();
  bool buildVolumeShown() const { return m_buildVolume; }
  // View > Export Snapshot (mitcad#649, view/ViewSnapshot.cpp): asks for
  // the file and the choices (SnapshotDialog), renders the view at that
  // size with the shown measurements once the model is idle, and writes
  // the image; logs "Snapshot saved <path>: <w> x <h>, …".
  void exportSnapshot();
  // View › Quick Snapshot (mitcad#5432, view/ViewSnapshot.cpp): the view
  // at its own size, opaque, with the annotations it shows (the open
  // drawing's sheet as shown, shownSheet), saved without a dialog as the
  // next `<design>_NNN.png` (or .jpg, Preferences › General) in the
  // design's folder, else the remembered Export folder; with neither,
  // Export Snapshot's dialog asks. Logs "Quick snapshot saved <path>: <w> x
  // <h>, <what>".
  void quickSnapshot();
  // The open drawing's sheet as shown (null while no drawing is open):
  // Quick Snapshot takes its picture instead of the 3D view's.
  std::function<QWidget*()> shownSheet;
  // File › Export Turntable (mitcad#2523, view/TurntableExport.cpp): asks
  // for the file, the axis, the turn, the frames and the style
  // (TurntableDialog), then writes the frames through the turned camera
  // and the video by the FFmpeg program; logs "Turntable frame <i> of <n>:
  // …" and "Turntable video saved <path>: <n> frames, <w> x <h> …". The
  // frames can play an exploded view or a motion study too (mitcad#3840,
  // turntableContent).
  void exportTurntable();
  // The window's selection (Export Turntable's selected axis).
  std::function<Selection()> currentSelection;
  // The window's exploded views and motion studies, and their poses of the
  // shown bodies, that Export Turntable plays in its frames (mitcad#3840,
  // MainWindowTurntable.cpp).
  TurntableContentHost turntableContent;

signals:
  // Camera/background changed outside the non-modal Settings window.
  void displaySettingsChanged();
  // The window's MitCad Cloud account changed (Preferences › MitCad Cloud
  // follows it).
  void cloudAccountChanged();

protected:
  // The arrow keys' turn commands (mitcad#1211) take their keys only while
  // a 3D view has the keyboard: anywhere else (a value or text field, the
  // Browser, a list, a panel, a dialog) the key keeps its usual meaning.
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // Turns the view by Preferences › Navigation's step, `right` and `up`
  // steps (-1, 0 or 1) as the arrow keys do (mitcad#1211).
  void turnView(int right, int up);
  // View › Turntable (mitcad#3249, view/ViewTurntable.cpp): a click turns
  // the view on and on (OcctViewer::startTurntable) or stops it; the
  // command's check follows the view, which also stops by itself
  // (followTurntable). The design's revision is logged as the turn starts
  // and after it stops: the turn changes nothing in the design.
  void toggleTurntable();
  void followTurntable();
  void logTurntableRevision(bool start);
  bool m_turntableChecked = false;
  void apply();
  void setStyle(VisualStyle style);
  void setPerspective(bool perspective);
  // View › Camera's choice (mitcad#2473): applied, saved and logged
  // ("Camera orthographic", "Camera perspective", "Camera perspective with
  // orthographic faces"); Orthographic ends Anaglyph 3D.
  void setProjection(CameraProjection projection);
  // Anaglyph 3D (mitcad#1449): the view in red/cyan stereo, in perspective
  // while on; the rendered view is left and not offered meanwhile.
  void setAnaglyph(bool on);
  // Its stereo depth and convergence (percent) to the view.
  void applyStereo(int depth, int convergence);
  // The perspective camera's and Anaglyph 3D's focal lengths (mm,
  // mitcad#1717) to the view.
  void applyFocalLengths(int perspective, int anaglyph);
  // The shaded bodies' brightness to the view (mitcad#3285): the dark
  // theme's level (the saved one, or `darkLevel` while Preferences shows
  // another) while the theme is dark, the standard lighting while it is
  // light.
  void applyShadedBrightness();
  void applyShadedBrightness(int darkLevel);
  // Preferences' Light sources to the view (mitcad#4698): the saved ones, or
  // `lighting` while Preferences shows others.
  void applyLighting();
  void applyLighting(const ViewLighting& lighting);
  // Display's Light sources section (mitcad#4698, view/ViewLighting.hpp):
  // the lights' controls and their Preview, the view lit with each change
  // (put back on Cancel). Without a `dialog` (the Settings window) each
  // change is saved as it is made and `saved` called; with one its OK saves
  // the lighting shown. `darkBrightnessShown` is set to a function that
  // takes the Brightness in Dark Preferences shows, for the Preview. Logs
  // "Preferences: light sources <describe>" when saved.
  QWidget* lightSourcesSection(QWidget* host, QDialog* dialog, const std::function<void()>& saved,
                               std::function<void(int)>& darkBrightnessShown);
  void setBackground(ViewSettings::Background background);
  void setGridShown(bool shown);
  void syncChecks();
  // The projection the checks show: the preference, or the active pane's of
  // Multiple Viewports (mitcad#7663).
  CameraProjection shownProjection() const;
  // Asks once whether to restart now for the preferences read only at a
  // start that Preferences saved other than this run's (the Layout,
  // mitcad#419; with the Language and the sizes, mitcad#3008); Restart Now
  // calls restartRequested. Nothing waiting any more (Restore Defaults
  // right after OK, mitcad#1887): not asked.
  void askStartupRestart();
  // Preferences › Restore Defaults (mitcad#1887, view/PreferencesRestore.cpp):
  // asks first, saying what is reset and what is kept (the page's name, or
  // empty for every page); true to go on.
  bool confirmRestoreDefaults(QWidget* parent, const QString& pageName);
  // The settings of those pages (`general`, `display`, ...) back to their
  // defaults: saved, and applied as Preferences applies a change; logs
  // "Preferences: restore defaults, current group|all settings: <pages>".
  // Recent files, library sources, favourites, window places and
  // shortcuts are not on a page and stay.
  void restorePreferenceDefaults(const QStringList& pages, bool all);
  // Preferences › Export Settings and Import Settings (mitcad#1889,
  // view/PreferencesTransfer.cpp): the groups chosen, a file, one log line.
  // Import asks first, saying what the file holds and which groups it
  // replaces, then applies them as Preferences applies a change.
  void exportSettings(QWidget* parent);
  void importSettings(QWidget* parent);
  // What the open windows had before an import (PreferencesTransfer.cpp).
  struct SettingsBeforeImport;
  SettingsBeforeImport settingsBefore(const QStringList& touched) const;
  // The imported groups applied as a change in Preferences applies. Returns
  // what the import's message says besides (own design presets renamed).
  QStringList applyImportedSettings(const SettingsBeforeImport& before, const QStringList& groups);
  // A preference saved in this window (mitcad#4454): every other open
  // window's controller takes the fields of `keys` from this one's settings
  // and applies them to its view (follow), so that a navigation chosen in
  // Preferences works in every window and no window keeps an older copy.
  // The View menu's own choices (the visual style, the grid) stay the
  // window's and are not shared.
  void share(ViewSettings::Keys keys);
  void follow(const ViewSettings& from, ViewSettings::Keys keys);

  OcctViewer& m_viewer;
  bool m_projectionDeferred = false; // chosen in another window while in panes
  CommandRegistry& m_registry;
  DocumentHost& m_host;
  std::function<void()> m_lookAt;
  QWidget* m_window;
  QPointer<QWidget> m_settingsWindow; // macOS: the Settings window, when open
  ViewSettings m_settings;
  QHash<QString, QAction*> m_checks; // checkable actions by command id
  // View > Rendered (docs/rendering.md); null without the render worker.
  RenderMode* m_render = nullptr;
  QPointer<RenderEnvironmentDialog> m_renderEnvironment;
  QPointer<RenderImageDialog> m_renderImage;
  QString m_documentFolder;
  QString m_documentName;
  QString m_lengthUnit = QStringLiteral("mm"); // the design's (mitcad#1210)
  // The kept body in the cube's place, or the cube (mitcad#6379).
  void showKeptCubeBody();
  // Whether the kept body is one of the design open here: this run's design,
  // or the file it was saved in.
  bool holdsKeptCubeBody() const;
  // Draws a body of the design as it is now in the cube's place and keeps
  // that copy; else why not (view/CubeBodyChoice.hpp), with the corner as it
  // was.
  CubeBodyResult drawCubeBody(const QString& uid);
  void setRendered(bool on);
  // View › Component Colors' groupings (mitcad#5523): sets the grouping,
  // turns Component Colors on when it is off, saves and logs both
  // ("Component colors on (by occurrence)").
  void setComponentColorGrouping(ComponentColorGrouping grouping);
  QString m_preferencesPage = QStringLiteral("general"); // the page Preferences opens on
  // The size the dialog opens again at after Restore Defaults, Export or
  // Import Settings (mitcad#8166); invalid: its pages' own.
  QSize m_preferencesSize;
  // Show Build Volume (mitcad#640): on or off for the window's session.
  void setBuildVolumeShown(bool shown);
  bool m_buildVolume = false;
  QString m_loggedBuildVolume;
  // The scale Zoom to Scale… last zoomed to in this window (mitcad#5164).
  QString m_zoomScale = QStringLiteral("1:1");
};

// The visual styles by command id and name, in menu order.
QString visualStyleName(VisualStyle style);

} // namespace mitcad
