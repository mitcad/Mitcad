// SPDX-License-Identifier: MIT
#include "ViewController.hpp"
#include "NavigationPreferences.hpp"
#include "NewDesignMaterialBox.hpp"
#include "GridSpacing.hpp"
#include "DefaultView.hpp"
#include "FaceProjection.hpp"
#include "ViewCubeLabel.hpp"
#include "EditNamedView.hpp"
#include "../platform/SpaceMouseDevice.hpp"
#include "../notebook/NotebookSharing.hpp"
#include "../agent/PrivateMark.hpp"
#include "../platform/SpaceMouseDriverReports.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QAction>
#include <QAbstractButton>
#include <QAbstractSpinBox>
#include <QActionGroup>
#include <QApplication>
#include <QCheckBox>
#include <QColorDialog>
#include <QComboBox>
#include <QCoreApplication>
#include <QDate>
#include <QDesktopServices>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QFrame>
#include <QFont>
#include <QFontComboBox>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonArray>
#include <QKeyCombination>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLocale>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPrinter>
#include <QStandardPaths>
#include <QLabel>
#include <QLineEdit>
#include <QRegularExpression>
#include <QRegularExpressionValidator>
#include <QListWidget>
#include <QMessageBox>
#include <QMenu>
#include <QPushButton>
#include <QRadioButton>
#include <QScreen>
#include <QScrollArea>
#include <QSettings>
#include <QSignalBlocker>
#include <QSlider>
#include <QSpinBox>
#include <QStackedWidget>
#include <QStyle>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/BrowserBackground.hpp"
#include "../browser/DocumentHost.hpp"
#include "../drawings/DrawingPreferences.hpp"
#include "../drawings/DraftSelection.hpp"
#include "../drawings/DraftBackground.hpp"
#include "../build/ListPages.hpp"
#include "../printing/PaperPrint.hpp"
#include "../framework/Command.hpp"
#include "../framework/BackgroundCheck.hpp"
#include "../framework/CommandLayout.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/Ribbon.hpp"
#include "../platform/NativeDialogs.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/DesignSwitch.hpp"
#include "../framework/DesignTags.hpp"
#include "../framework/DesignWindows.hpp"
#include "../framework/DocumentSession.hpp"
#include "../files/BoardModelFolders.hpp"
#include "../files/NewDesignMaterial.hpp"
#include "../files/IamMissingFiles.hpp"
#include "../files/NewDesignPreset.hpp"
#include "../files/NewDesignSave.hpp"
#include "../files/StartAction.hpp"
#include "../framework/AppTheme.hpp"
#include "../framework/BoostButton.hpp"
#include "../framework/DiscordButton.hpp"
#include "../framework/Language.hpp"
#include "../print/MaterialProperties.hpp"
#include "../framework/CachePreferences.hpp"
#include "../framework/InterfaceSize.hpp"
#include "../framework/MenuBarReveal.hpp"
#include "../framework/MenuSort.hpp"
#include "../framework/PreviewHold.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/ChoiceDropDowns.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandKeyTexts.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/DebugLog.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/Icons.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PreferencesPageLayout.hpp"
#include "../framework/PreferencesPageList.hpp"
#include "../framework/PreferencesRowLayout.hpp"
#include "LineSample.hpp"
#include "PreferencePages.hpp"
#include "../framework/PreferenceLinks.hpp"
#include "../framework/Application.hpp" // keepFieldWheelHandling (mitcad#5804)
#include "../framework/ToolVariants.hpp" // Remember and Share variants (mitcad#5804)
#include "../framework/PreferencesSearch.hpp"
#include "../framework/CommandSearch.hpp"
#include "../framework/CompactView.hpp"
#include "CubeBodyChoice.hpp"
#include "CubeBodyKeep.hpp"
#include "CubePlace.hpp"
#include "QuickSnapshot.hpp"
#include "PanelLayoutsPreference.hpp"
#include "../framework/SettingsWindow.hpp"
#include "../framework/StartupPreferences.hpp"
#include "../framework/NewDesignName.hpp"
#include "../framework/Theme.hpp"
#include "../platform/MacChrome.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/QuickAccess.hpp"
#include "../framework/RibbonLabels.hpp"
#include "../DocumentFrame.hpp"
#include "../WindowManager.hpp"
// 3D Print's slicer (mitcad#13).
#include "../files/Print3d.hpp"
#include "../update/UpdateController.hpp"
#include "../update/UpdatePreferences.hpp"
// Remote repositories' git program (P12 remote).
#include "../files/RemotePreferences.hpp"
// MitCad Cloud on or off (mitcad#2322).
#include "../cloud/CloudConsent.hpp"
#include "../cloud/CloudPreferences.hpp"
#include "../cloud/SettingLocks.hpp"
#include "../cloud/SettingsSync.hpp"
#include "../cloud/SyncPreferences.hpp"
#include "../cloud/CloudLinks.hpp"
// View > Rendered (mitcad#32).
#include "../render/RenderBatch.hpp"
#include "../render/RenderClient.hpp"
#include "../render/RenderDevice.hpp"
#include "../render/RenderWorkerChoice.hpp"
#include "../render/RenderEnvironmentDialog.hpp"
#include "../render/RenderImageDialog.hpp"
#include "../render/RenderMode.hpp"
// Texture folders for Edit Appearances (mitcad#315).
#include "../materials/TexturePreferences.hpp"
#include "../agent/ChatPreferences.hpp"
#include "../mcp/AgentFolders.hpp"
// Font folders for sketch text (mitcad#473).
#include "../sketch/FontFiles.hpp"
#include "../platform/MacDialogs.hpp"
// The Sketch page: the first dimension scales the sketch (mitcad#860).
#include "../sketch/SketchPreferences.hpp"
// Value field width's default and range (mitcad#5161).
#include "../sketch/SketchFieldStyle.hpp"
// The Suppliers page: the shops of the product links (mitcad#950).
#include "../library/SupplierPreferences.hpp"
// My Part Numbers on the same page (mitcad#6168).
#include "../library/MyPartNumbers.hpp"
// Preferences › AI Assistants › Agents may resolve comments (mitcad#1119).
#include "Comments.hpp"
// General: ask to activate the component of a picked face (mitcad#960).
#include "../browser/ActivateQuestion.hpp"
// Preferences › General › Show used sketches under their features (mitcad#1699).
#include "../browser/BrowserPreferences.hpp"
// Preferences › Assembly › When the picks are in another component than
// the active one (mitcad#1856).
#include "../browser/JointHolderQuestion.hpp"
#include "../commands/JointNaming.hpp"
// Preferences › Assembly › Warn when no component is grounded (mitcad#6027).
#include "../browser/GroundedWarning.hpp"
// General: show the version in the view (mitcad#1209).
#include "FrameRateLine.hpp"
#include "VersionWatermark.hpp"
#include "OriginPreference.hpp"
#include "OriginPlaneNames.hpp"
#include "SelectionLook.hpp"
#include "ConstrainedCurveLook.hpp"
#include "ProfileFillLook.hpp"
#include "ProjectedCurveWidth.hpp"
#include "ComponentColorsPreference.hpp"
#include "ShortcutOverview.hpp"
#include "SmallCirclesPreference.hpp"
#include "TransparencyPreference.hpp"
#include "PointerPreference.hpp"
#include "../framework/PointerNotice.hpp"
#include "HiddenEdgeStylePreference.hpp"
#include "ViewportAntialiasingPreference.hpp"
#include "ZoomToScale.hpp"
#include "BodyEdgeLook.hpp"
#include "PlaneAndConstructionColors.hpp"
#include "ClickSelection.hpp"
#include "ShadedBrightnessPreference.hpp"
// General: the operation a new Extrude starts with (mitcad#2164).
#include "../framework/ExtrudeStartPreference.hpp"
// Graphics: the GPU for simulation (mitcad#3282).
#include "../simulate/SimulationPreferences.hpp"
#include "../framework/DefaultDistance.hpp"
#include "../framework/MessageBandHints.hpp"
#include "../framework/MessageBandTime.hpp"
#include "../framework/SelectionCardFields.hpp"
#include "../framework/ModelShapes.hpp"
#include "../mcp/LogNames.hpp"

#include <gp_Trsf.hxx>

namespace mitcad {
namespace {

const QString kGroup = QStringLiteral("view/");

struct StyleEntry {
  VisualStyle style;
  const char* id;
  const char* name;
  const char* tooltip = nullptr; // none: the name says it
};

// In the navigation bar's order; View › Visual Style's is the command
// layout's (app/resources/layout/default.json).
const StyleEntry kStyles[] = {
    {VisualStyle::Shaded, "view.style.shaded", QT_TRANSLATE_NOOP("View", "Shaded")},
    {VisualStyle::ShadedVisibleEdges, "view.style.visible_edges",
     QT_TRANSLATE_NOOP("View", "Shaded with Visible Edges Only")},
    {VisualStyle::ShadedHiddenEdges, "view.style.hidden_edges",
     QT_TRANSLATE_NOOP("View", "Shaded with Hidden Edges")},
    // mitcad#5160 (GitHub mitcad/Mitcad#1693): drawn as Shaded, the body
    // under the pointer see-through with its hidden edges.
    {VisualStyle::ShadedHiddenEdgesOnHover, "view.style.hidden_edges_hover",
     QT_TRANSLATE_NOOP("View", "Shaded with Hidden Edges on Hover"),
     QT_TRANSLATE_NOOP("View", "Shows the bodies shaded, the one under the pointer see-through with hidden edges")},
    // mitcad#3256: every visible body drawn as the bodies outside the active
    // component are, without activating an empty component for it.
    {VisualStyle::Translucent, "view.style.translucent", QT_TRANSLATE_NOOP("View", "Translucent"),
     QT_TRANSLATE_NOOP("View", "Shows the visible bodies faint in their own colors, so what lies inside shows")},
    {VisualStyle::Wireframe, "view.style.wireframe", QT_TRANSLATE_NOOP("View", "Wireframe")},
    {VisualStyle::WireframeHiddenEdges, "view.style.wireframe_hidden",
     QT_TRANSLATE_NOOP("View", "Wireframe with Hidden Edges")},
    // mitcad#2155: the faces as Wireframe with Hidden Edges has them, the
    // edges in sight only.
    {VisualStyle::WireframeVisibleEdges, "view.style.wireframe_visible",
     QT_TRANSLATE_NOOP("View", "Wireframe with Visible Edges Only")},
};

// The command's name and tooltip are whole texts, not a view's name put
// into "%1 View": a language words each as it reads naturally (mitcad#1687;
// a name with a case ending would otherwise be needed).
struct StandardView {
  const char* key;
  const char* command;
  const char* tooltip;
  gp_Dir direction; // from the eye to the model
  gp_Dir up;
  Qt::Key shortcut; // its default key (mitcad#1684)
};

// The default keys 1 to 7 in this order (mitcad#1684), and Home for the
// home view; the 3D view's keys only (ViewController::eventFilter).
const StandardView kStandardViews[] = {
    {"front", QT_TRANSLATE_NOOP("View", "Front View"), QT_TRANSLATE_NOOP("View", "Looks at the design from the front"),
     gp_Dir(0, 1, 0), gp_Dir(0, 0, 1), Qt::Key_1},
    {"back", QT_TRANSLATE_NOOP("View", "Back View"), QT_TRANSLATE_NOOP("View", "Looks at the design from the back"),
     gp_Dir(0, -1, 0), gp_Dir(0, 0, 1), Qt::Key_2},
    {"left", QT_TRANSLATE_NOOP("View", "Left View"), QT_TRANSLATE_NOOP("View", "Looks at the design from the left"),
     gp_Dir(1, 0, 0), gp_Dir(0, 0, 1), Qt::Key_3},
    {"right", QT_TRANSLATE_NOOP("View", "Right View"), QT_TRANSLATE_NOOP("View", "Looks at the design from the right"),
     gp_Dir(-1, 0, 0), gp_Dir(0, 0, 1), Qt::Key_4},
    {"top", QT_TRANSLATE_NOOP("View", "Top View"), QT_TRANSLATE_NOOP("View", "Looks at the design from the top"),
     gp_Dir(0, 0, -1), gp_Dir(0, 1, 0), Qt::Key_5},
    {"bottom", QT_TRANSLATE_NOOP("View", "Bottom View"),
     QT_TRANSLATE_NOOP("View", "Looks at the design from the bottom"), gp_Dir(0, 0, 1), gp_Dir(0, -1, 0), Qt::Key_6},
    {"iso", QT_TRANSLATE_NOOP("View", "Isometric View"),
     QT_TRANSLATE_NOOP("View", "Looks at the design from an isometric corner"),
     isometricViewDirection(), gp_Dir(0, 0, 1), Qt::Key_7}, // exact, not the default view (mitcad#1698)
};

// The commands whose keys are the 3D view's only (mitcad#1211, mitcad#1684):
// any other widget with the keyboard keeps them (ViewController::eventFilter).
QStringList viewKeyCommands() {
  QStringList ids = {QStringLiteral("view.turn_left"), QStringLiteral("view.turn_right"),
                     QStringLiteral("view.turn_up"), QStringLiteral("view.turn_down"),
                     QStringLiteral("view.home")};
  for (const StandardView& view : kStandardViews) {
    ids.append(QStringLiteral("view.") + QLatin1String(view.key));
  }
  return ids;
}

struct BackgroundEntry {
  ViewSettings::Background background;
  const char* id;
  const char* name;
};

const BackgroundEntry kBackgrounds[] = {
    {ViewSettings::Background::Gradient, "view.environment.gradient",
     QT_TRANSLATE_NOOP("View", "Gradient Background")},
    {ViewSettings::Background::Light, "view.environment.light", QT_TRANSLATE_NOOP("View", "Light Background")},
    {ViewSettings::Background::White, "view.environment.white", QT_TRANSLATE_NOOP("View", "White Background")},
    {ViewSettings::Background::Dark, "view.environment.dark", QT_TRANSLATE_NOOP("View", "Dark Background")},
    {ViewSettings::Background::Custom, "view.environment.custom",
     QT_TRANSLATE_NOOP("View", "Custom Background")},
    {ViewSettings::Background::Automatic, "view.environment.automatic",
     QT_TRANSLATE_NOOP("View", "Automatic Background (follow system)")},
};

struct SchemeEntry {
  NavigationScheme scheme;
  const char* id; // in the settings and the log
  const char* name;
};

// In the order of NavigationScheme, which is also the order of the index
// that older settings kept under "view/navigation"; the presets appended
// later (mitcad#2784) come before Custom, which the list shows last.
const SchemeEntry kSchemes[] = {
    {NavigationScheme::MiddlePan, "middle-pan", QT_TRANSLATE_NOOP("View", "Middle pans, Shift + middle orbits")},
    {NavigationScheme::AltButtons, "alt-buttons",
     QT_TRANSLATE_NOOP("View", "Alt + left orbits, Alt + middle pans, Alt + right zooms")},
    {NavigationScheme::MiddlePanF4, "middle-pan-f4",
     QT_TRANSLATE_NOOP("View", "Middle pans, Shift + middle or F4 + left orbits")},
    {NavigationScheme::MiddleOrbit, "middle-orbit",
     QT_TRANSLATE_NOOP("View", "Middle orbits, Ctrl + middle pans, Shift + middle zooms")},
    {NavigationScheme::RightOrbit, "right-orbit", QT_TRANSLATE_NOOP("View", "Right orbits, middle or Shift + right pans")},
    {NavigationScheme::Trackpad, "trackpad",
     QT_TRANSLATE_NOOP("View", "Trackpad (two-finger scroll pans, pinch zooms, Alt orbits)")},
    {NavigationScheme::TrackpadShift, "trackpad-shift",
     QT_TRANSLATE_NOOP("View", "Trackpad (two-finger scroll pans, pinch zooms, Shift orbits)")},
    {NavigationScheme::PointerMove, "pointer-move",
     QT_TRANSLATE_NOOP("View", "Move without a click: Shift pans, Alt orbits, Ctrl + Shift zooms")},
    // The schemes only the named presets give (mitcad#3138): Preferences
    // lists them by their preset's abbreviation, not by these names.
    {NavigationScheme::MiddleOrbitShiftPan, "middle-orbit-shift-pan",
     QT_TRANSLATE_NOOP("View", "Middle orbits, Shift + middle pans, Ctrl + middle zooms")},
    {NavigationScheme::MiddleRightOrbit, "middle-right-orbit",
     QT_TRANSLATE_NOOP("View", "Middle pans, middle + right orbits")},
    {NavigationScheme::MiddleRightTapZoom, "middle-right-tap-zoom",
     QT_TRANSLATE_NOOP("View", "Middle pans, middle + right orbits, middle + a right tap zooms")},
    {NavigationScheme::MiddlePanCtrlShiftZoom, "middle-pan-ctrl-shift-zoom",
     QT_TRANSLATE_NOOP("View", "Middle pans, Shift + middle orbits, Ctrl + Shift + middle zooms")},
    {NavigationScheme::Custom, "custom", QT_TRANSLATE_NOOP("View", "Custom")},
};

const SchemeEntry& schemeEntry(NavigationScheme scheme) {
  for (const SchemeEntry& entry : kSchemes) {
    if (entry.scheme == scheme) {
      return entry;
    }
  }
  return kSchemes[0];
}

// The Alt and Ctrl keys as the platform names them (Option and Command on
// macOS, where Qt's Ctrl is the Command key).
QString altKey() { return nativeModifierText(Qt::AltModifier); }

QString ctrlKey() { return nativeModifierText(Qt::ControlModifier); }

// A scheme's name, with the keys as the platform names them.
QString schemeName(NavigationScheme scheme) {
  QString name = QCoreApplication::translate("View", schemeEntry(scheme).name);
#ifdef Q_OS_MACOS
  name.replace(QStringLiteral("Alt"), altKey()).replace(QStringLiteral("Ctrl"), ctrlKey());
#endif
  return name;
}

// What the navigation is called: a named preset's abbreviation
// (mitcad#3138), else its scheme's name.
QString navigationName(const NavigationSettings& settings) {
  if (const NavigationPresetSpec* preset = navigationPresetSpec(navigationPresetInEffect(settings))) {
    return QLatin1String(preset->label);
  }
  return schemeName(settings.scheme);
}

// The pages of Preferences (mitcad#25) in their order, under their groups
// (mitcad#5812, view/PreferencePages: the pages, their sections and where
// each setting is shown), each also a command (`tools.preferences.<id>`,
// "Preferences: <name>") that the command search finds by the page's
// settings. The pages Preferences shows: every page, MitCad Cloud's, Sync
// and the MitCad links' only where MitCad Cloud is available (mitcad#2988,
// cloudAvailable(); fixed for the run, so that a page's row is the same
// everywhere).
const std::vector<PreferencePage>& preferencePages() {
  static const std::vector<PreferencePage> pages = preferencePagesShown(cloudAvailable());
  return pages;
}

// The index of a page in preferencePages(), -1 for none.
int preferencePageIndex(const QString& id) {
  for (int i = 0; i < int(preferencePages().size()); ++i) {
    if (id == QLatin1String(preferencePages()[std::size_t(i)].id)) {
      return i;
    }
  }
  return -1;
}

// The pages whose list takes the page's height: the folder lists
// (mitcad#727, mitcad#732), Navigation's bindings table and Cloud's known
// brokers (mitcad#1394); the others keep their natural height at the top.
bool pageFills(const char* id) {
  const QLatin1String page(id);
  return page == QLatin1String("textures") || page == QLatin1String("agents") || page == QLatin1String("fonts") ||
         page == QLatin1String("navigation") || page == QLatin1String("cloud");
}

// A page's keywords as the command search and Preferences' search take
// them (an underscore is a space within a keyword).
QStringList pageKeywords(const PreferencePage& page) { return preferencePageKeywords(page); }

// The name of a page of preferencePages(), in the interface's language.
QString pageName(int row) {
  const int last = int(preferencePages().size()) - 1;
  return QCoreApplication::translate("View", preferencePages()[std::clamp(row, 0, last)].name);
}

QString onOff(bool on) { return on ? QStringLiteral("on") : QStringLiteral("off"); }

QJsonArray xyz(const gp_XYZ& v) { return QJsonArray{v.X(), v.Y(), v.Z()}; }

gp_XYZ xyzOf(const QJsonValue& value) {
  const QJsonArray a = value.toArray();
  return gp_XYZ(a.at(0).toDouble(), a.at(1).toDouble(), a.at(2).toDouble());
}

// The mouse of a navigation scheme, for the overview.
QVector<QPair<QString, QString>> mouseRows(const NavigationSettings& settings) {
  const NavigationScheme scheme = settings.scheme;
  if (scheme == NavigationScheme::Custom) {
    QVector<QPair<QString, QString>> result;
    for (const NavigationBinding& binding : settings.customBindings) {
      if (navigationBindingAllowed(binding) && binding.action != NavigationAction::None)
        result.append({navigationInputText(binding), navigationActionText(binding.action)});
    }
    result.append({QObject::tr("Mouse wheel"), QObject::tr("Zoom")});
    return result;
  }
  const QString wheel = QObject::tr("Mouse wheel");
  switch (scheme) {
  case NavigationScheme::PointerMove: {
    // With every pointer button up (mitcad#2784), then the Alt-orbit
    // Trackpad preset's gestures.
    const QString alt = altKey();
    const QString shift = QStringLiteral("Shift");
    return {{QObject::tr("%1 + pointer move").arg(shift), QObject::tr("Pan")},
            {QObject::tr("%1 + pointer move").arg(alt), QObject::tr("Orbit")},
            {QObject::tr("%1 + %2 + pointer move up or down").arg(ctrlKey(), shift), QObject::tr("Zoom")},
            {QObject::tr("Two-finger scroll"), QObject::tr("Pan")},
            {QObject::tr("%1 + two-finger scroll").arg(alt), QObject::tr("Orbit")},
            {QObject::tr("%1 or %2 + two-finger scroll").arg(shift, ctrlKey()), QObject::tr("Zoom")},
            {QObject::tr("%1 + left drag").arg(alt), QObject::tr("Orbit")},
            {QObject::tr("%1 + %2 + left drag, middle drag").arg(shift, alt), QObject::tr("Pan")},
            {QObject::tr("Right drag"), QObject::tr("Orbit")},
            {wheel, QObject::tr("Zoom")}};
  }
  case NavigationScheme::Trackpad:
  case NavigationScheme::TrackpadShift: {
    const QString alt = altKey();
    const QString shift = QStringLiteral("Shift");
    const bool shiftOrbit = scheme == NavigationScheme::TrackpadShift;
    return {{QObject::tr("Two-finger scroll"), QObject::tr("Pan")},
            {QObject::tr("%1 + two-finger scroll").arg(shiftOrbit ? shift : alt), QObject::tr("Orbit")},
            {QObject::tr("%1 or %2 + two-finger scroll").arg(shiftOrbit ? alt : shift, ctrlKey()), QObject::tr("Zoom")},
            {QObject::tr("%1 + left drag").arg(alt), QObject::tr("Orbit")},
            {QObject::tr("%1 + %2 + left drag, middle drag").arg(shift, alt), QObject::tr("Pan")},
            {QObject::tr("Right drag"), QObject::tr("Orbit")},
            {wheel, QObject::tr("Zoom")}};
  }
  case NavigationScheme::AltButtons:
    return {{QObject::tr("%1 + left drag").arg(altKey()), QObject::tr("Orbit")},
            {QObject::tr("%1 + middle drag").arg(altKey()), QObject::tr("Pan")},
            {QObject::tr("%1 + right drag").arg(altKey()), QObject::tr("Zoom")},
            {wheel, QObject::tr("Zoom")}};
  case NavigationScheme::MiddlePanF4:
    return {{QObject::tr("Middle drag"), QObject::tr("Pan")},
            {QObject::tr("Shift + middle drag, F4 + left drag"), QObject::tr("Orbit")},
            {wheel, QObject::tr("Zoom")}};
  case NavigationScheme::MiddleOrbit: {
    QVector<QPair<QString, QString>> bindings{{QObject::tr("Middle drag"), QObject::tr("Orbit")},
                                              {QObject::tr("%1 + middle drag").arg(ctrlKey()), QObject::tr("Pan")},
                                              {QObject::tr("Shift + middle drag"), QObject::tr("Zoom")},
                                              {wheel, QObject::tr("Zoom")}};
    // The SW preset's middle click (mitcad#3138).
    if (navigationMiddleClick(settings) == MiddleClickAction::OrbitCenter) {
      bindings.append({QObject::tr("Middle click on the model"), QObject::tr("Orbit about that point")});
    }
    return bindings;
  }
  case NavigationScheme::RightOrbit:
    return {{QObject::tr("Right drag"), QObject::tr("Orbit")},
            {QObject::tr("Middle drag, Shift + right drag"), QObject::tr("Pan")},
            {wheel, QObject::tr("Zoom")}};
  // The named presets' own schemes (mitcad#3138).
  case NavigationScheme::MiddleOrbitShiftPan:
    return {{QObject::tr("Middle drag"), QObject::tr("Orbit")},
            {QObject::tr("Shift + middle drag"), QObject::tr("Pan")},
            {QObject::tr("%1 + middle drag").arg(ctrlKey()), QObject::tr("Zoom")},
            {wheel, QObject::tr("Zoom")}};
  case NavigationScheme::MiddleRightOrbit:
  case NavigationScheme::MiddleRightTapZoom: {
    QVector<QPair<QString, QString>> rows{{QObject::tr("Middle drag"), QObject::tr("Pan")},
                                          {QObject::tr("Middle + right drag"), QObject::tr("Orbit")}};
    if (scheme == NavigationScheme::MiddleRightTapZoom) {
      rows.append({QObject::tr("Middle held, right tap, then drag up or down"), QObject::tr("Zoom")});
    }
    rows.append({wheel, QObject::tr("Zoom")});
    rows.append({QObject::tr("Middle click"), QObject::tr("Center the view there")});
    // The CA preset's double-click on empty space (mitcad#3397).
    if (navigationMiddleDoubleClickFitsOnEmpty(settings)) {
      rows.append({QObject::tr("Middle double-click in empty space"), QObject::tr("Fit")});
    }
    return rows;
  }
  case NavigationScheme::MiddlePanCtrlShiftZoom:
    return {{QObject::tr("Middle drag"), QObject::tr("Pan")},
            {QObject::tr("Shift + middle drag"), QObject::tr("Orbit")},
            {QObject::tr("%1 + Shift + middle drag").arg(ctrlKey()), QObject::tr("Zoom")},
            {wheel, QObject::tr("Zoom")},
            {QObject::tr("Middle double-click"), QObject::tr("Fit")}};
  case NavigationScheme::MiddlePan:
  case NavigationScheme::Custom:
    break;
  }
  return {{QObject::tr("Middle drag"), QObject::tr("Pan")},
          {QObject::tr("Shift + middle drag"), QObject::tr("Orbit")},
          {wheel, QObject::tr("Zoom")}};
}

// Preferences › Display › Origin planes › Names… (mitcad#3284): a field per
// origin plane, its built-in label as the placeholder; true and `names` as
// typed when OK closes it. Its own small dialog, as the Display page has no
// height for a row more (Preferences fits a 1366 x 768 screen).
bool editOriginPlaneNames(QWidget* parent, OriginPlaneNames& names) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("originPlaneNamesDialog"));
  dialog.setWindowTitle(ViewController::tr("Origin Plane Names"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* note = new QLabel(ViewController::tr("The Browser and the commands show these names instead of the "
                                             "built-in labels in every design. An empty field keeps the "
                                             "built-in label."));
  note->setWordWrap(true);
  layout->addWidget(note);
  auto* form = new QFormLayout;
  struct Field {
    const char* uid;
    const char* builtIn;
    QLineEdit* edit;
  };
  Field fields[] = {{"xy", "XY", nullptr}, {"xz", "XZ", nullptr}, {"yz", "YZ", nullptr}};
  for (Field& field : fields) {
    const QString uid = QString::fromLatin1(field.uid);
    const QString builtIn = QString::fromLatin1(field.builtIn);
    field.edit = new QLineEdit(names.of(uid));
    field.edit->setObjectName(QStringLiteral("originPlaneName_") + uid);
    field.edit->setPlaceholderText(builtIn);
    field.edit->setMaxLength(kOriginPlaneNameMaxLength);
    field.edit->setClearButtonEnabled(true);
    field.edit->setToolTip(ViewController::tr("A name of your own for the %1 origin plane").arg(builtIn));
    field.edit->setMinimumWidth(field.edit->fontMetrics().averageCharWidth() * 24);
    QLabel* label = nullptr;
    if (uid == QLatin1String("xy")) {
      label = new QLabel(ViewController::tr("&XY plane:"));
    } else if (uid == QLatin1String("xz")) {
      label = new QLabel(ViewController::tr("X&Z plane:"));
    } else {
      label = new QLabel(ViewController::tr("&YZ plane:"));
    }
    label->setBuddy(field.edit);
    form->addRow(label, field.edit);
  }
  layout->addLayout(form);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  qDebug().noquote() << QStringLiteral("Origin plane names dialog opened: %1").arg(names.describe());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Origin plane names dialog cancelled");
    return false;
  }
  for (const Field& field : fields) {
    names.set(QString::fromLatin1(field.uid), field.edit->text());
  }
  qDebug().noquote() << QStringLiteral("Origin plane names dialog accepted: %1").arg(names.describe());
  return true;
}

// The command of a Component Colors grouping (mitcad#5523, View ›
// Component Colors).
QString componentColorGroupingCommand(ComponentColorGrouping grouping) {
  switch (grouping) {
  case ComponentColorGrouping::Occurrence:
    return QStringLiteral("view.component_colors_by_occurrence");
  case ComponentColorGrouping::TopLevelComponent:
    return QStringLiteral("view.component_colors_by_top_level_component");
  case ComponentColorGrouping::TopLevelOccurrence:
    return QStringLiteral("view.component_colors_by_top_level_occurrence");
  case ComponentColorGrouping::Component:
    break;
  }
  return QStringLiteral("view.component_colors_by_component");
}

} // namespace

QString visualStyleName(VisualStyle style) {
  for (const StyleEntry& entry : kStyles) {
    if (entry.style == style) {
      return QCoreApplication::translate("View", entry.name);
    }
  }
  return QString();
}

// ---------------------------------------------------------------------------
// Settings

ViewSettings ViewSettings::load() { return load(QSettings()); }

ViewSettings ViewSettings::load(const QSettings& store) {
  ViewSettings s;
  const auto number = [&store](const char* key, int fallback) {
    return store.value(kGroup + QLatin1String(key), fallback).toInt();
  };
  const auto flag = [&store](const char* key, bool fallback) {
    return store.value(kGroup + QLatin1String(key), fallback).toBool();
  };
  s.style = static_cast<VisualStyle>(
      std::clamp(number("style", int(s.style)), 0, int(VisualStyle::ShadedHiddenEdgesOnHover)));
  s.perspective = flag("perspective", s.perspective);
  // Perspective with Orthographic Faces (mitcad#2473): only with perspective.
  s.orthographicFaces = s.perspective && flag("orthographicFaces", s.orthographicFaces);
  s.componentColors = flag("componentColors", s.componentColors);
  // Its grouping (mitcad#5523) by id; For Each Component without one.
  s.componentColorGrouping =
      componentColorGroupingOf(store.value(kGroup + QStringLiteral("componentColorGrouping")).toString());
  // Follow System (Automatic) unless the settings name another background.
  s.background = static_cast<Background>(
      std::clamp(number("background", int(s.background)), 0, int(Background::Automatic)));
  s.top = QColor(store.value(kGroup + QStringLiteral("top"), s.top.name()).toString());
  s.bottom = QColor(store.value(kGroup + QStringLiteral("bottom"), s.bottom.name()).toString());
  s.gridShown = flag("grid", s.gridShown);
  s.gridSpacing = std::max(0.0, store.value(kGroup + QStringLiteral("gridSpacing"), 0.0).toDouble());
  s.snapToGrid = flag("snapToGrid", s.snapToGrid);
#ifdef Q_OS_MACOS
  s.navigation.scheme = NavigationScheme::Trackpad; // unless the settings name another
#endif
  // The scheme by its id. Older settings kept its index under
  // "navigation" instead; it is read here and replaced by the id when the
  // settings are next saved.
  const QString scheme = store.value(kGroup + QStringLiteral("navigationScheme")).toString();
  const auto known = std::find_if(std::begin(kSchemes), std::end(kSchemes), [&scheme](const SchemeEntry& entry) {
    return scheme == QLatin1String(entry.id);
  });
  if (known != std::end(kSchemes)) {
    s.navigation.scheme = known->scheme;
  } else if (store.contains(kGroup + QStringLiteral("navigation"))) {
    s.navigation.scheme = static_cast<NavigationScheme>(
        std::clamp(number("navigation", 0), 0, int(NavigationScheme::RightOrbit)));
  }
  s.navigation.zoomToCursor = flag("zoomToCursor", true);
  s.navigation.reverseZoom = flag("reverseZoom", false);
  s.navigation.animate = flag("animate", true);
  loadNavigationDetails(store, s.navigation);
  s.ghostInactive = flag("ghostInactive", s.ghostInactive);
  s.inactiveOpacity = InactiveOpacity::bounded(number("inactiveOpacity", s.inactiveOpacity)); // mitcad#8085
  s.activePickPriority = flag("activePickPriority", s.activePickPriority);
  s.navigationBar = flag("navigationBar", s.navigationBar); // mitcad#1086
  s.orientationCube = flag("orientationCube", s.orientationCube); // mitcad#5428
  const QString cube = store.value(kGroup + QStringLiteral("cubeProjection")).toString();
  for (const CubeProjection projection :
       {CubeProjection::FollowView, CubeProjection::Orthographic, CubeProjection::Perspective}) {
    if (cube == cubeProjectionId(projection)) {
      s.cubeProjection = projection;
    }
  }
  s.cubeSize = number("cubeSize", s.cubeSize); // mitcad#2071
  if (!OcctViewer::isCubeScale(s.cubeSize)) {
    s.cubeSize = 100;
  }
  s.cubeLabelHeight = number("cubeLabelHeight", s.cubeLabelHeight); // mitcad#3131
  if (!isCubeLabelHeight(s.cubeLabelHeight)) {
    s.cubeLabelHeight = 100;
  }
  // mitcad#4774: any other value than "plain" reads as Glass.
  s.cubeStyle = cubeStyleFromId(store.value(kGroup + QStringLiteral("cubeStyle")).toString());
  s.anaglyph = flag("anaglyph", s.anaglyph); // mitcad#1449
  s.stereoDepth = std::clamp(number("stereoDepth", s.stereoDepth), kMinStereoDepth, kMaxStereoDepth);
  s.stereoConvergence =
      std::clamp(number("stereoConvergence", s.stereoConvergence), kMinStereoConvergence, kMaxStereoConvergence);
  s.focalLength = std::clamp(number("focalLength", s.focalLength), kMinFocalLength, kMaxFocalLength); // mitcad#1717
  s.anaglyphFocalLength =
      std::clamp(number("anaglyphFocalLength", s.anaglyphFocalLength), kMinFocalLength, kMaxFocalLength);
  s.sketchesThroughBodies = flag("sketchesThroughBodies", s.sketchesThroughBodies); // mitcad#1931
  s.selectionThroughBodies = flag("selectionThroughBodies", s.selectionThroughBodies); // mitcad#1956
  return s;
}

void ViewSettings::save(Keys keys) const {
  QSettings store;
  save(store, keys);
}

void ViewSettings::save(QSettings& store, Keys keys) const {
  // Only the keys asked for (mitcad#4454): another window's older copy of
  // the rest stays out of the store.
  const auto has = [keys](Key key) { return (keys & key) != 0u; };
  if (has(KeyStyle)) {
    store.setValue(kGroup + QStringLiteral("style"), int(style));
  }
  if (has(KeyProjection)) {
    store.setValue(kGroup + QStringLiteral("perspective"), perspective);
    store.setValue(kGroup + QStringLiteral("orthographicFaces"), orthographicFaces); // mitcad#2473
  }
  if (has(KeyComponentColors)) {
    store.setValue(kGroup + QStringLiteral("componentColors"), componentColors);
    store.setValue(kGroup + QStringLiteral("componentColorGrouping"), // mitcad#5523
                   componentColorGroupingId(componentColorGrouping));
  }
  if (has(KeyBackground)) {
    store.setValue(kGroup + QStringLiteral("background"), int(background));
    store.setValue(kGroup + QStringLiteral("top"), top.name());
    store.setValue(kGroup + QStringLiteral("bottom"), bottom.name());
  }
  if (has(KeyGrid)) {
    store.setValue(kGroup + QStringLiteral("grid"), gridShown);
  }
  if (has(KeyGridSpacing)) {
    store.setValue(kGroup + QStringLiteral("gridSpacing"), gridSpacing);
  }
  if (has(KeySnapToGrid)) {
    store.setValue(kGroup + QStringLiteral("snapToGrid"), snapToGrid);
  }
  if (has(KeyNavigation)) {
    store.setValue(kGroup + QStringLiteral("navigationScheme"), QLatin1String(schemeEntry(navigation.scheme).id));
    store.remove(kGroup + QStringLiteral("navigation"));
    store.setValue(kGroup + QStringLiteral("zoomToCursor"), navigation.zoomToCursor);
    store.setValue(kGroup + QStringLiteral("reverseZoom"), navigation.reverseZoom);
    store.setValue(kGroup + QStringLiteral("animate"), navigation.animate);
    saveNavigationDetails(store, navigation); // the 3D mouse's settings with them
  } else if (has(KeySpaceMouse)) {
    saveSpaceMouseSettings(store, navigation.spaceMouse);
  }
  if (has(KeyGhostInactive)) {
    store.setValue(kGroup + QStringLiteral("ghostInactive"), ghostInactive);
  }
  if (has(KeyInactiveOpacity)) {
    store.setValue(kGroup + QStringLiteral("inactiveOpacity"), inactiveOpacity); // mitcad#8085
  }
  if (has(KeyActivePickPriority)) {
    store.setValue(kGroup + QStringLiteral("activePickPriority"), activePickPriority);
  }
  if (has(KeyCubeProjection)) {
    store.setValue(kGroup + QStringLiteral("cubeProjection"), cubeProjectionId(cubeProjection));
  }
  if (has(KeyCubeSize)) {
    store.setValue(kGroup + QStringLiteral("cubeSize"), cubeSize); // mitcad#2071
  }
  if (has(KeyCubeLabelHeight)) {
    store.setValue(kGroup + QStringLiteral("cubeLabelHeight"), cubeLabelHeight); // mitcad#3131
  }
  if (has(KeyCubeStyle)) {
    store.setValue(kGroup + QStringLiteral("cubeStyle"), cubeStyleId(cubeStyle)); // mitcad#4774
  }
  if (has(KeyNavigationBar)) {
    store.setValue(kGroup + QStringLiteral("navigationBar"), navigationBar); // mitcad#1086
  }
  if (has(KeyOrientationCube)) {
    store.setValue(kGroup + QStringLiteral("orientationCube"), orientationCube); // mitcad#5428
  }
  if (has(KeyAnaglyph)) {
    store.setValue(kGroup + QStringLiteral("anaglyph"), anaglyph); // mitcad#1449
  }
  if (has(KeyStereo)) {
    store.setValue(kGroup + QStringLiteral("stereoDepth"), stereoDepth);
    store.setValue(kGroup + QStringLiteral("stereoConvergence"), stereoConvergence);
  }
  if (has(KeyFocalLengths)) {
    store.setValue(kGroup + QStringLiteral("focalLength"), focalLength); // mitcad#1717
    store.setValue(kGroup + QStringLiteral("anaglyphFocalLength"), anaglyphFocalLength);
  }
  if (has(KeySketchesThroughBodies)) {
    store.setValue(kGroup + QStringLiteral("sketchesThroughBodies"), sketchesThroughBodies); // mitcad#1931
  }
  if (has(KeySelectionThroughBodies)) {
    store.setValue(kGroup + QStringLiteral("selectionThroughBodies"), selectionThroughBodies); // mitcad#1956
  }
}

void ViewSettings::take(const ViewSettings& from, Keys keys) {
  const auto has = [keys](Key key) { return (keys & key) != 0u; };
  if (has(KeyStyle)) {
    style = from.style;
  }
  if (has(KeyProjection)) {
    perspective = from.perspective;
    orthographicFaces = from.orthographicFaces;
  }
  if (has(KeyComponentColors)) {
    componentColors = from.componentColors;
    componentColorGrouping = from.componentColorGrouping; // mitcad#5523
  }
  if (has(KeyBackground)) {
    background = from.background;
    top = from.top;
    bottom = from.bottom;
  }
  if (has(KeyGrid)) {
    gridShown = from.gridShown;
  }
  if (has(KeyGridSpacing)) {
    gridSpacing = from.gridSpacing;
  }
  if (has(KeySnapToGrid)) {
    snapToGrid = from.snapToGrid;
  }
  if (has(KeyNavigation)) {
    navigation = from.navigation;
  } else if (has(KeySpaceMouse)) {
    navigation.spaceMouse = from.navigation.spaceMouse;
  }
  if (has(KeyGhostInactive)) {
    ghostInactive = from.ghostInactive;
  }
  if (has(KeyInactiveOpacity)) {
    inactiveOpacity = from.inactiveOpacity;
  }
  if (has(KeyActivePickPriority)) {
    activePickPriority = from.activePickPriority;
  }
  if (has(KeyCubeProjection)) {
    cubeProjection = from.cubeProjection;
  }
  if (has(KeyCubeSize)) {
    cubeSize = from.cubeSize;
  }
  if (has(KeyCubeLabelHeight)) {
    cubeLabelHeight = from.cubeLabelHeight;
  }
  if (has(KeyCubeStyle)) {
    cubeStyle = from.cubeStyle;
  }
  if (has(KeyNavigationBar)) {
    navigationBar = from.navigationBar;
  }
  if (has(KeyOrientationCube)) {
    orientationCube = from.orientationCube; // mitcad#5428
  }
  if (has(KeyAnaglyph)) {
    anaglyph = from.anaglyph;
  }
  if (has(KeyStereo)) {
    stereoDepth = from.stereoDepth;
    stereoConvergence = from.stereoConvergence;
  }
  if (has(KeyFocalLengths)) {
    focalLength = from.focalLength;
    anaglyphFocalLength = from.anaglyphFocalLength;
  }
  if (has(KeySketchesThroughBodies)) {
    sketchesThroughBodies = from.sketchesThroughBodies;
  }
  if (has(KeySelectionThroughBodies)) {
    selectionThroughBodies = from.selectionThroughBodies;
  }
}

void ViewSettings::automaticColors(bool dark, QColor& top, QColor& bottom) {
  if (dark) {
    // A dark blue-grey (also the Dark Background).
    top = QColor(0x3b, 0x42, 0x4d);
    bottom = QColor(0x1c, 0x20, 0x27);
  } else {
    // The default gradient (also the Gradient Background): linear RGB 0.93,
    // 0.94, 0.96 and 0.74, 0.77, 0.82 as before U5; the view takes sRGB, as
    // colour dialogs give it.
    top = QColor(247, 248, 250);
    bottom = QColor(223, 227, 234);
  }
}

void ViewSettings::colors(QColor& upper, QColor& lower, bool& gradient) const {
  gradient = true;
  switch (background) {
  case Background::Gradient:
    automaticColors(false, upper, lower);
    break;
  case Background::Light:
    upper = QColor::fromRgbF(0.99f, 0.99f, 1.0f);
    lower = QColor::fromRgbF(0.87f, 0.89f, 0.92f);
    break;
  case Background::White:
    upper = lower = Qt::white;
    gradient = false;
    break;
  case Background::Dark:
    automaticColors(true, upper, lower);
    break;
  case Background::Custom:
    upper = top;
    lower = bottom;
    gradient = top != bottom;
    break;
  case Background::Automatic:
    // Dark exactly when the window's chrome is (mitcad#2145).
    automaticColors(isDarkTheme(), upper, lower);
    break;
  }
}

// ---------------------------------------------------------------------------
// Commands and menus

namespace {

// Every live controller, one per design window (mitcad#4454): a preference
// saved in one reaches the others (ViewController::share).
std::vector<QPointer<ViewController>>& liveViewControllers() {
  static std::vector<QPointer<ViewController>> controllers;
  return controllers;
}

} // namespace

ViewController::ViewController(OcctViewer& viewer, CommandRegistry& registry, DocumentHost& host,
                               std::function<void()> lookAt, QWidget* window)
    : QObject(window), m_viewer(viewer), m_registry(registry), m_host(host),
      m_lookAt(std::move(lookAt)), m_window(window), m_settings(ViewSettings::load()) {
  liveViewControllers().emplace_back(this); // mitcad#4454
  // Offered when the render worker is installed next to the application
  // (a package without it has no rendered view).
  if (!render::RenderClient::workerPath().isEmpty()) {
    m_render = new RenderMode(
        m_viewer, [this](QObject* context, std::function<void()> call) { m_host.whenIdle(context, std::move(call)); },
        this);
    connect(m_render, &RenderMode::stopped, this, [this] { syncChecks(); });
    // The picked render worker gave way to the shipped one (mitcad#1332).
    connect(m_render, &RenderMode::workerFallback, this,
            [this](const QString& text) { m_host.showStatus(text + QLatin1Char('.'), NoticeLevel::Warning); });
  } else {
    qInfo().noquote() << QStringLiteral("No render worker (%1) next to the application: no rendered view")
                             .arg(QString::fromLatin1(render::kWorkerName));
  }
  // A field's preference link (mitcad#3246, framework/PreferenceLinks): the
  // settings buttons of this window's command panels and Sketch Palette
  // open its Preferences on the setting.
  PreferenceLinks::setOpener(m_window, this, [this](const QString& page, const QString& control) {
    showPreferences(page, QString(), control);
  });
  // Preferences' Default transparency (mitcad#3250): the transparent bodies
  // of every open window drawn with the level saved in any of them.
  connect(&TransparencyNotifier::instance(), &TransparencyNotifier::changed, this,
          [this](int percent) { m_viewer.setTransparentLevel(percent); });
  // Preferences' High-contrast pointer (mitcad#3368): every open window's
  // view shows the pointer chosen in any of them.
  connect(&PointerNotifier::instance(), &PointerNotifier::changed, this,
          [this](bool on) { m_viewer.setHighContrastPointer(on); });
  // Preferences' Sketch pen pointer (mitcad#3911): the same for the sketch
  // editor's idle pen.
  connect(&PointerNotifier::instance(), &PointerNotifier::sketchPenChanged, this,
          [this](bool on) { m_viewer.setSketchPenPointer(on); });
  // Preferences' Sketch precision cross (mitcad#4442): the same for the
  // sketch tools' pointer.
  connect(&PointerNotifier::instance(), &PointerNotifier::sketchCrossChanged, this,
          [this](bool on) { m_viewer.setSketchPrecisionCross(on); });
  // Preferences' Hidden edge style (mitcad#3313): every open window's
  // hidden-edge styles draw the edges behind faces as chosen in any of them.
  connect(&HiddenEdgeStyleNotifier::instance(), &HiddenEdgeStyleNotifier::changed, this,
          [this] { m_viewer.setHiddenEdgeStyle(savedHiddenEdgeStyle()); });
  // Preferences' Simulation Glyphs (mitcad#6728): the supports and loads of
  // every open window's study.
  connect(&simulate::GlyphStyleNotifier::instance(), &simulate::GlyphStyleNotifier::changed, this, [this] {
    m_viewer.setSimulationGlyphsShaded(simulate::glyphStyle() == simulate::GlyphStyle::Shaded);
  });
  // Preferences' Anti-aliasing (mitcad#5002): every open window's view
  // draws with the choice made, or previewed, in any of them.
  connect(&ViewportAntialiasingNotifier::instance(), &ViewportAntialiasingNotifier::changed, this,
          [this](ViewportAntialiasing choice) { m_viewer.setViewportAntialiasing(choice); });
  // Preferences' Body edge color and width (mitcad#3839): every open
  // window's bodies drawn with the edges chosen in any of them.
  connect(&BodyEdgeLookNotifier::instance(), &BodyEdgeLookNotifier::changed, this,
          [this] { m_viewer.setBodyEdgeLook(savedBodyEdgeLook()); });
  // Preferences' Plane color and Construction curve color (mitcad#4680):
  // every open window's planes and construction curves drawn in the colours
  // chosen in any of them.
  connect(&PlaneAndConstructionColorsNotifier::instance(), &PlaneAndConstructionColorsNotifier::changed, this,
          [this] {
            m_viewer.setPlaneColor(savedPlaneColor());
            m_viewer.setConstructionCurveColor(savedConstructionCurveColor());
          });
  // The body kept as the orientation cube (mitcad#6379): every open window's
  // corner shows the one chosen, edited or restored in any of them.
  connect(&CubeBodyKeeper::instance(), &CubeBodyKeeper::changed, this, [this] { showKeptCubeBody(); });
  connect(&CubeBodyKeeper::instance(), &CubeBodyKeeper::notSaved, this, [this] {
    if (holdsKeptCubeBody()) {
      m_host.showStatus(tr("The body shown as the orientation cube could not be saved, so MitCad does not show it "
                           "after a restart."),
                        NoticeLevel::Warning);
    }
  });
  // View › Turntable's check follows the view, which also stops it by
  // itself (mitcad#3249); queued, as the view stops it while it draws.
  connect(&m_viewer, &OcctViewer::turntableChanged, this, [this](bool) { followTurntable(); },
          Qt::QueuedConnection);
  // Preferences' Brightness in Dark (mitcad#3285): every open window's view
  // lit with the level saved in any of them while the theme is dark.
  connect(&ShadedBrightnessNotifier::instance(), &ShadedBrightnessNotifier::changed, this,
          [this] { applyShadedBrightness(); });
  // Preferences' Light sources (mitcad#4698): every open window's view lit
  // with the lights saved in any of them.
  connect(&ViewLightingNotifier::instance(), &ViewLightingNotifier::changed, this, [this] { applyLighting(); });
  // The automatic background (Follow System) follows the theme while
  // MitCad runs: the Theme preference, the system's light and dark modes
  // (mitcad#2145). The view hears of it more than once for one change (its
  // own palette and the application's): only a change of colours redraws.
  // The shaded bodies' brightness follows the theme whatever the
  // background (mitcad#3285): the dark theme's level, or the standard one.
  connect(&m_viewer, &OcctViewer::themeChanged, this, [this] {
    applyShadedBrightness();
    if (m_settings.background != ViewSettings::Background::Automatic) {
      return;
    }
    QColor top;
    QColor bottom;
    bool gradient = true;
    m_settings.colors(top, bottom, gradient);
    QColor shownTop;
    QColor shownBottom;
    m_viewer.backgroundColors(shownTop, shownBottom);
    if (top == shownTop && bottom == shownBottom) {
      return;
    }
    m_viewer.setBackground(top, bottom, gradient);
    if (m_render != nullptr) {
      m_render->redisplay();
    }
    qDebug().noquote() << QStringLiteral("Background %1 %2").arg(top.name(), bottom.name());
  });
}

void ViewController::registerCommands() {
  const auto add = [this](const char* id, const QString& name, const char* icon, std::function<void()> run,
                          const QStringList& keywords = {}, const QString& tooltip = QString(),
                          const QKeySequence& shortcut = QKeySequence()) {
    CommandDef def;
    def.shortcut = shortcut;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Any;
    def.keywords = keywords;
    def.keywords << QStringLiteral("view");
    def.tooltip = tooltip;
    def.run = std::move(run);
    // The view can change while a command's panel is open; named views are
    // model commands and wait, and so does Look At, which looks at the
    // selection outside commands.
    static const QStringList waiting = {QStringLiteral("view.named_view"), QStringLiteral("view.set_home"),
                                        QStringLiteral("view.reset_home"), QStringLiteral("view.look_at")};
    def.duringCommands = !waiting.contains(def.id);
    if (def.id == QLatin1String("view.rendered")) {
      // Not offered in Anaglyph 3D (mitcad#1449, syncChecks).
      def.enabled = [this] { return !m_settings.anaglyph; };
    }
    m_registry.add(def);
  };
  // Home and 1 to 7 while a 3D view has the keyboard (mitcad#1684), as the
  // arrow keys below; changeable in Keyboard Shortcuts.
  add("view.home", tr("Home"), "home", [this] {
    qDebug() << "View home";
    m_viewer.goHome();
  }, {QStringLiteral("home view")}, tr("The home view of the whole design"),
      QKeySequence(Qt::Key_Home));
  for (const StandardView& view : kStandardViews) {
    const QString key = QString::fromLatin1(view.key);
    add(qPrintable(QStringLiteral("view.%1").arg(key)), QCoreApplication::translate("View", view.command),
        "orientation-cube", [this, key] { showStandardView(key); }, {QStringLiteral("standard view"), key},
        QCoreApplication::translate("View", view.tooltip), QKeySequence(view.shortcut));
  }
  add("view.look_at", tr("Look At"), "look-at", [this] { m_lookAt(); }, {QStringLiteral("normal to")},
      tr("Looks straight at the selected plane, planar face or sketch"));
  // The view at a typed scale on the physical screen (mitcad#5164,
  // view/ZoomToScale.cpp): in the View menu after Fit, while a command's
  // panel is open too; no default key. Its own icon (mitcad#5602): Fit's
  // `fit` beside it is another action.
  add("view.zoom_to_scale", tr("Zoom to Scale…"), "zoom-to-scale", [this] { showZoomToScale(); },
      {QStringLiteral("zoom"), QStringLiteral("scale"), QStringLiteral("1:1"), QStringLiteral("real size"),
       QStringLiteral("actual size"), QStringLiteral("true size"), QStringLiteral("ruler"),
       QStringLiteral("calibrate"), QStringLiteral("screen")},
      tr("Zooms the view so that the design shows at a typed scale, 1:1 at real size"));
  // The live view turned on and on about the design's Z axis (mitcad#3249,
  // view/ViewTurntable.cpp): a toggle, pinned to the navigation bar by
  // default (NavigationBarPins); no default key.
  add("view.turntable", tr("Turntable"), "turntable", [this] { toggleTurntable(); },
      {QStringLiteral("turntable"), QStringLiteral("spin"), QStringLiteral("orbit"), QStringLiteral("rotate"),
       QStringLiteral("turn"), QStringLiteral("animation"), QStringLiteral("presentation")},
      tr("Turns the view about the design's Z axis until you click again or move the view"));
  // The arrow keys turn the view by Preferences › Navigation's step while
  // a 3D view has the keyboard (mitcad#1211; eventFilter keeps them for
  // fields, lists and panels), as the orientation cube's arrows turn it;
  // changeable in Keyboard Shortcuts.
  struct Turn {
    const char* id;
    QString name;
    const char* icon;
    Qt::Key key;
    int right;
    int up;
  };
  for (const Turn& turn : {Turn{"view.turn_left", tr("Turn View Left"), "view-arrow-left", Qt::Key_Left, -1, 0},
                           Turn{"view.turn_right", tr("Turn View Right"), "view-arrow-right", Qt::Key_Right, 1, 0},
                           Turn{"view.turn_up", tr("Turn View Up"), "view-arrow-up", Qt::Key_Up, 0, 1},
                           Turn{"view.turn_down", tr("Turn View Down"), "view-arrow-down", Qt::Key_Down, 0, -1}}) {
    CommandDef def;
    def.id = QString::fromLatin1(turn.id);
    def.name = turn.name;
    def.icon = QString::fromLatin1(turn.icon);
    def.kind = CommandDef::Kind::Action;
    def.mode = CommandDef::Mode::Any;
    def.keywords = {QStringLiteral("view"), QStringLiteral("turn"), QStringLiteral("rotate"),
                    QStringLiteral("orbit"), QStringLiteral("arrow key")};
    def.tooltip = tr("Turns the 3D view by the arrow key step");
    def.shortcut = QKeySequence(turn.key);
    def.duringCommands = true; // the view turns while a panel is open
    const int right = turn.right;
    const int up = turn.up;
    def.run = [this, right, up] { turnView(right, up); };
    m_registry.add(def);
  }
  if (QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->installEventFilter(this);
  }
  add("view.orthographic", tr("Orthographic"), "orthographic", [this] { setPerspective(false); },
      {QStringLiteral("camera"), QStringLiteral("parallel")});
  add("view.perspective", tr("Perspective"), "perspective", [this] { setPerspective(true); },
      {QStringLiteral("camera")});
  // Perspective, orthographic while the camera looks along one of the six
  // face directions (mitcad#2473). Its own icon beside Perspective's
  // (mitcad#5573).
  add("view.perspective_orthographic_faces", tr("Perspective with Orthographic Faces"),
      "perspective-orthographic-faces", [this] { setProjection(CameraProjection::PerspectiveOrthographicFaces); },
      {QStringLiteral("camera"), QStringLiteral("orthographic"), QStringLiteral("face"), QStringLiteral("standard view")},
      tr("Shows the view in perspective, orthographic while it looks straight at a face"));
  for (const StyleEntry& entry : kStyles) {
    const VisualStyle style = entry.style;
    QStringList keywords = {QStringLiteral("visual style"), QStringLiteral("display")};
    if (style == VisualStyle::Translucent) {
      keywords << QStringLiteral("transparent") << QStringLiteral("see-through") << QStringLiteral("ghost");
    }
    if (style == VisualStyle::ShadedHiddenEdgesOnHover) {
      keywords << QStringLiteral("hover") << QStringLiteral("x-ray") << QStringLiteral("see-through");
    }
    add(entry.id, QCoreApplication::translate("View", entry.name), "visual-style",
        [this, style] { setStyle(style); }, keywords,
        entry.tooltip != nullptr ? QCoreApplication::translate("View", entry.tooltip) : QString());
  }
  if (m_render != nullptr) {
    add("view.rendered", tr("Rendered"), "visual-style", [this] { setRendered(!m_render->isEnabled()); },
        {QStringLiteral("render"), QStringLiteral("path tracing"), QStringLiteral("cycles"), QStringLiteral("visual style")},
        tr("Shows the visible bodies path traced, as a preview of rendering"));
    // The document's render settings (mitcad#47).
    add("view.render_environment", tr("Render Environment…"), "environment", [this] { showRenderEnvironment(); },
        {QStringLiteral("render"), QStringLiteral("lighting"), QStringLiteral("light"), QStringLiteral("studio"),
         QStringLiteral("hdr"), QStringLiteral("exposure"), QStringLiteral("ground"), QStringLiteral("shadow")},
        tr("The rendered view's light, background, ground and exposure, kept in the design"));
    // The final render to an image file (mitcad#48): the Solid tab's
    // RENDER group (mitcad#175; MAKE until mitcad#1070), and View > Visual
    // Style.
    add("file.render_image", tr("Render Image…"), "render-image", [this] { showRenderImage(); },
        {QStringLiteral("render"), QStringLiteral("image"), QStringLiteral("picture"), QStringLiteral("png"),
         QStringLiteral("jpeg"), QStringLiteral("exr"), QStringLiteral("photo"), QStringLiteral("cycles")},
        tr("Renders the view or a named view to an image file at a chosen size and quality"));
  }
  add("view.component_colors", tr("Component Colors"), "visual-style", [this] {
    m_settings.componentColors = !m_settings.componentColors;
    if (m_settings.componentColors) {
      setRendered(false);
    }
    m_viewer.setComponentColors(m_settings.componentColors);
    m_settings.save(ViewSettings::KeyComponentColors);
    syncChecks();
    // With its grouping while on (mitcad#5523): "Component colors on (by
    // component)".
    if (m_settings.componentColors) {
      qDebug().noquote() << QStringLiteral("Component colors on (by %1)")
                                .arg(componentColorGroupingId(m_settings.componentColorGrouping));
    } else {
      qDebug().noquote() << QStringLiteral("Component colors off");
    }
  }, {QStringLiteral("component"), QStringLiteral("color"), QStringLiteral("colour"), QStringLiteral("assembly")},
      tr("Shows each component in a distinct color"));
  // Its groupings (mitcad#5523, View › Component Colors after the toggle):
  // which bodies share a color; one exclusive group, no default keys.
  // The ids are componentColorGroupingCommand's.
  {
    const QStringList groupingWords = {QStringLiteral("component"),  QStringLiteral("color"),
                                       QStringLiteral("colour"),     QStringLiteral("assembly"),
                                       QStringLiteral("occurrence"), QStringLiteral("group")};
    const auto choose = [this](ComponentColorGrouping grouping) {
      return [this, grouping] { setComponentColorGrouping(grouping); };
    };
    add("view.component_colors_by_component", tr("For Each Component"), "visual-style",
        choose(ComponentColorGrouping::Component), groupingWords,
        tr("Component Colors gives every occurrence of a component the component's color"));
    add("view.component_colors_by_occurrence", tr("For Each Occurrence"), "visual-style",
        choose(ComponentColorGrouping::Occurrence), groupingWords,
        tr("Component Colors gives every occurrence a color of its own"));
    add("view.component_colors_by_top_level_component", tr("For Each Top-Level Component"), "visual-style",
        choose(ComponentColorGrouping::TopLevelComponent), groupingWords,
        tr("Component Colors colors each body by its top-level component"));
    add("view.component_colors_by_top_level_occurrence", tr("For Each Top-Level Occurrence"), "visual-style",
        choose(ComponentColorGrouping::TopLevelOccurrence), groupingWords,
        tr("Component Colors colors each body by its top-level occurrence"));
  }
  // Red/cyan stereo through OCCT's stereo camera (mitcad#1449), its depth
  // and convergence in Preferences › Display.
  add("view.anaglyph", tr("Anaglyph 3D"), "perspective", [this] { setAnaglyph(!m_settings.anaglyph); },
      {QStringLiteral("stereo"), QStringLiteral("anaglyph"), QStringLiteral("3d glasses"), QStringLiteral("red cyan"),
       QStringLiteral("depth"), QStringLiteral("camera")},
      tr("Shows the view in red/cyan stereo for 3D glasses, with a perspective camera"));
  // Every shown sketch through the bodies outside sketch mode (mitcad#1931,
  // GitHub mitcad/Mitcad#355): a preference, on by default.
  add("view.sketches_through", tr("Sketches Through Bodies"), "sketches-through", [this] {
    m_settings.sketchesThroughBodies = !m_settings.sketchesThroughBodies;
    m_viewer.setSketchesThroughBodies(m_settings.sketchesThroughBodies);
    m_settings.save(ViewSettings::KeySketchesThroughBodies);
    syncChecks();
    qDebug().noquote() << QStringLiteral("View sketches through bodies: %1")
                              .arg(m_settings.sketchesThroughBodies ? QStringLiteral("on") : QStringLiteral("off"));
  }, {QStringLiteral("sketch"), QStringLiteral("sketches"), QStringLiteral("profile"), QStringLiteral("hidden"),
      QStringLiteral("behind"), QStringLiteral("through"), QStringLiteral("x-ray"), QStringLiteral("display")},
      tr("Shows the parts of the shown sketches that bodies hide, faint and dashed"));
  // The selection through the bodies (mitcad#1956, GitHub mitcad/Mitcad#395):
  // a preference, on by default.
  add("view.selection_through", tr("Selection Through Bodies"), "select", [this] {
    m_settings.selectionThroughBodies = !m_settings.selectionThroughBodies;
    m_viewer.setSelectionThroughBodies(m_settings.selectionThroughBodies);
    m_settings.save(ViewSettings::KeySelectionThroughBodies);
    syncChecks();
    qDebug().noquote() << QStringLiteral("View selection through bodies: %1")
                              .arg(m_settings.selectionThroughBodies ? QStringLiteral("on") : QStringLiteral("off"));
  }, {QStringLiteral("selection"), QStringLiteral("selected"), QStringLiteral("highlight"), QStringLiteral("hidden"),
      QStringLiteral("behind"), QStringLiteral("through"), QStringLiteral("x-ray"), QStringLiteral("display")},
      tr("Shows the parts of the selection that bodies hide, faint and dashed"));
  // The design printer's bed and height (mitcad#640, view/BuildVolume.cpp).
  add("view.build_volume", tr("Show Build Volume"), "print-3d", [this] { setBuildVolumeShown(!m_buildVolume); },
      {QStringLiteral("printer"), QStringLiteral("bed"), QStringLiteral("print"), QStringLiteral("3d print"),
       QStringLiteral("build plate")},
      tr("Shows the design printer's bed and height; bodies that do not fit are marked"));
  add("view.grid", tr("Layout Grid"), "grid", [this] { setGridShown(!m_settings.gridShown); },
      {QStringLiteral("grid")}, tr("Shows the grid on the ground or sketch plane"));
  add("view.snap_grid", tr("Snap to Grid"), "snap-grid", [this] { setSnapToGrid(!m_settings.snapToGrid); },
      {QStringLiteral("grid"), QStringLiteral("snap")}, tr("Sketch points that snap to nothing else snap to the grid"));
  add("view.grid_settings", tr("Grid Settings…"), "grid", [this] { showGridSettings(); },
      {QStringLiteral("grid"), QStringLiteral("spacing")});
  for (const BackgroundEntry& entry : kBackgrounds) {
    const ViewSettings::Background background = entry.background;
    add(entry.id, QCoreApplication::translate("View", entry.name), "environment",
        [this, background] { setBackground(background); },
        {QStringLiteral("environment"), QStringLiteral("background")});
  }
  // A picture of the view with its measurements (mitcad#649,
  // view/ViewSnapshot.cpp).
  add("view.export_snapshot", tr("Export Snapshot…"), "render-image", [this] { exportSnapshot(); },
      {QStringLiteral("snapshot"), QStringLiteral("screenshot"), QStringLiteral("image"), QStringLiteral("picture"),
       QStringLiteral("png"), QStringLiteral("measurement"), QStringLiteral("dimension")},
      tr("Saves a large picture of the view with the shown annotations"));
  // The view saved at once as the next numbered image in the design's
  // folder (mitcad#5432, view/ViewSnapshot.cpp), from every workspace.
  add("view.quick_snapshot", tr("Quick Snapshot"), "render-image", [this] { quickSnapshot(); },
      {QStringLiteral("snapshot"), QStringLiteral("screenshot"), QStringLiteral("capture"), QStringLiteral("image"),
       QStringLiteral("picture"), QStringLiteral("png"), QStringLiteral("jpg")},
      tr("Saves the view as the next numbered image in the design's folder, no questions"),
      QKeySequence(Qt::CTRL | Qt::ALT | Qt::Key_E));
  // A video or PNG frames of the camera turning about the model
  // (mitcad#2523, view/TurntableExport.cpp).
  add("view.export_turntable", tr("Export Turntable…"), "render-image", [this] { exportTurntable(); },
      {QStringLiteral("turntable"), QStringLiteral("animation"), QStringLiteral("video"), QStringLiteral("movie"),
       QStringLiteral("mp4"), QStringLiteral("webm"), QStringLiteral("frames"), QStringLiteral("spin"),
       QStringLiteral("rotate"), QStringLiteral("orbit"), QStringLiteral("360")},
      tr("Saves a video or PNG frames of the camera turning about the model"));
  // The Annotations window (mitcad#702, MainWindowAnnotations.cpp).
  add("view.annotations", tr("Annotations…"), "annotations", [this] { m_host.openAnnotations(); },
      {QStringLiteral("annotation"), QStringLiteral("dimension"), QStringLiteral("measurement"),
       QStringLiteral("tolerance"), QStringLiteral("note"), QStringLiteral("leader"), QStringLiteral("fit")},
      tr("Lists, filters and edits the dimensions and notes kept in the design"));
  add("view.named_view", tr("New Named View"), "named-view", [this] { saveNamedView(QString(), false); },
      {QStringLiteral("save view"), QStringLiteral("camera")}, tr("Saves the current view in the design"));
  add("view.set_home", tr("Set Current View as Home"), "home",
      [this] { saveNamedView(QStringLiteral("Home"), true); }, {QStringLiteral("home")});
  add("view.reset_home", tr("Reset Home"), "home", [this] {
    m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("delete_named_view")},
                            {QStringLiteral("name"), QStringLiteral("Home")}});
  }, {QStringLiteral("home")});
  // Lock Rotation of the 3D mouse (mitcad#1910), checkable, for a button
  // of the device above all: the window's SpaceMouseController toggles it.
  add(qPrintable(spaceMouseLockRotationCommand()), tr("Lock Rotation"), "orientation-cube", [this] {
    if (toggleSpaceMouseRotation) {
      toggleSpaceMouseRotation();
    }
  }, {QStringLiteral("3d mouse"), QStringLiteral("space mouse"), QStringLiteral("spacemouse"),
      QStringLiteral("rotation"), QStringLiteral("lock"), QStringLiteral("orbit")},
      tr("Locks or frees the 3D mouse's rotation; in a sketch, for that sketch only"));

  CommandDef preferences;
  preferences.id = QStringLiteral("tools.preferences");
#ifdef Q_OS_MACOS
  preferences.name = tr("Settings…"); // as macOS names it since 13
#else
  preferences.name = tr("Preferences…");
#endif
  preferences.icon = QStringLiteral("settings");
  preferences.kind = CommandDef::Kind::Action;
  preferences.mode = CommandDef::Mode::Any;
  preferences.keywords = {QStringLiteral("options"), QStringLiteral("settings")};
  preferences.tooltip = tr("The look, the 3D view, sketches, files, navigation and other settings");
  preferences.run = [this] { showPreferences(); };
  preferences.duringCommands = true;
#ifdef Q_OS_MACOS
  preferences.shortcut = QKeySequence::Preferences; // Cmd+,
  // Minimal Qt platform themes may omit this macOS standard binding.
  if (preferences.shortcut.isEmpty()) preferences.shortcut = QKeySequence(Qt::CTRL | Qt::Key_Comma);
#endif
  m_registry.add(preferences);
  // Each page on its own (mitcad#25), so that the search finds where a
  // setting is.
  for (const PreferencePage& entry : preferencePages()) {
    CommandDef page = preferences;
    page.shortcut = QKeySequence();
    const QString id = QLatin1String(entry.id);
    const QString name = QCoreApplication::translate("View", entry.name);
    page.id = QStringLiteral("tools.preferences.%1").arg(id);
    page.name = tr("Preferences: %1").arg(name);
    page.keywords = pageKeywords(entry);
    page.tooltip = tr("Preferences, opened on its %1 page").arg(name);
    // Chosen in the command search, the words typed that are not in its
    // name go into Preferences' search (mitcad#2074): "temperature"
    // opens Design with Temperature unit highlighted.
    page.run = [this, id, command = page.id, title = page.name] {
      showPreferences(id, preferencesSearchQueryFor(takeCommandSearchText(command), title));
    };
    // The page's own icon, as the page list shows it (mitcad#5812).
    page.icon = QLatin1String(entry.icon);
    m_registry.add(page);
  }
  // The commands of the pages before mitcad#5812 that are no page now
  // (tools.preferences.display): still run by their ids (a key given to
  // one, the UI test driver), opening the first page that holds their
  // settings; the command search lists the pages instead, and finds them
  // by the old name (their keywords).
  for (const PreferencePageAlias& alias : preferencePageAliases()) {
    const QString id = QLatin1String(alias.id);
    if (findPreferencePage(id) != nullptr) {
      continue;
    }
    CommandDef old = preferences;
    old.shortcut = QKeySequence();
    old.id = QStringLiteral("tools.preferences.%1").arg(id);
    old.name = tr("Preferences");
    old.hiddenInUi = true;
    old.run = [this, id] { showPreferences(id); };
    m_registry.add(old);
  }

  CommandDef overview = preferences;
  overview.shortcut = QKeySequence(); // not Preferences' key
  overview.id = QStringLiteral("help.shortcuts");
  overview.name = tr("Keyboard and Mouse Overview");
  overview.icon = QStringLiteral("keyboard");
  overview.keywords = {QStringLiteral("shortcuts"), QStringLiteral("keys"), QStringLiteral("hotkeys"),
                       QStringLiteral("mouse")};
  overview.tooltip = tr("Every shortcut and how the mouse moves the view");
  overview.run = [this] { showShortcutOverview(); };
  overview.duringCommands = true;
  m_registry.add(overview);

  // A named view's Pitch, Yaw and Roll (mitcad#5476, view/EditNamedView.cpp),
  // opened from its Browser row (MainWindow::editNamedView).
  m_registry.add(editNamedViewCommand(m_viewer));
}

void ViewController::prepareMenuActions() {
  // The View, Tools and Help menus are the command layout's (mitcad#1951,
  // MainWindow::buildMenuBar): here their actions become checkable, the
  // exclusive ones grouped, and the roles set.
  const auto action = [this](const QString& id) { return m_registry.action(id); };
  const auto checkable = [this, &action](const QString& id, QActionGroup* group = nullptr) {
    QAction* a = action(id);
    if (a == nullptr) {
      return;
    }
    a->setCheckable(true);
    if (group != nullptr) {
      group->addAction(a);
    }
    m_checks.insert(id, a);
  };
  auto* projection = new QActionGroup(this);
  checkable(QStringLiteral("view.orthographic"), projection);
  checkable(QStringLiteral("view.perspective"), projection);
  checkable(QStringLiteral("view.perspective_orthographic_faces"), projection); // mitcad#2473
  checkable(QStringLiteral("view.anaglyph")); // mitcad#1449
  auto* styleGroup = new QActionGroup(this);
  for (const StyleEntry& entry : kStyles) {
    checkable(QString::fromLatin1(entry.id), styleGroup);
  }
  if (m_render != nullptr) {
    checkable(QStringLiteral("view.rendered"));
  }
  // Show: the origins, construction geometry and sketches of the whole
  // design (mitcad#1287, MainWindowVisibility.cpp, which keeps their check
  // marks as the design has them).
  // Their finer kinds since mitcad#5530.
  for (const char* id :
       {"view.show_origins", "view.show_construction", "view.show_sketches", "view.show_planes", "view.show_axes",
        "view.show_points", "view.show_curves", "view.show_planar_sketches", "view.show_sketches_3d",
        "view.show_surface_bodies", "view.show_mesh_bodies", "view.show_joints", "view.show_annotations"}) {
    if (QAction* kind = action(QString::fromLatin1(id))) {
      kind->setCheckable(true);
    }
  }
  checkable(QStringLiteral("view.sketches_through")); // mitcad#1931
  checkable(QStringLiteral("view.selection_through")); // mitcad#1956
  checkable(QStringLiteral("view.component_colors"));
  // Its groupings (mitcad#5523): one exclusive group.
  auto* componentGroupings = new QActionGroup(this);
  for (const ComponentColorGrouping grouping : kComponentColorGroupings) {
    checkable(componentColorGroupingCommand(grouping), componentGroupings);
  }
  checkable(QStringLiteral("view.build_volume"));
  auto* backgrounds = new QActionGroup(this);
  for (const BackgroundEntry& entry : kBackgrounds) {
    checkable(QString::fromLatin1(entry.id), backgrounds);
  }
  checkable(QStringLiteral("view.grid"));
  checkable(QStringLiteral("view.snap_grid"));
  // View › Turntable (mitcad#3249): checked while the view turns, as the
  // view says (followTurntable), also on the navigation bar's button.
  checkable(QStringLiteral("view.turntable"));
  // The comments for AI agents and their pins (mitcad#1119,
  // MainWindowComments.cpp, which keeps Comment Pins' check after this):
  // Comment Pins checked as the setting says, before the navigation bar
  // takes the action.
  if (QAction* pins = action(QStringLiteral("view.comment_pins"))) {
    pins->setCheckable(true);
    pins->setChecked(commentPinsShown());
  }
  // Lock Rotation (mitcad#1910), in no menu: checked as the 3D mouse's
  // rotation is locked now (the window's SpaceMouseController sets it).
  if (QAction* lock = action(spaceMouseLockRotationCommand())) {
    lock->setCheckable(true);
  }
  // PreferencesRole: "Settings..." (Cmd+,) in the application menu on macOS,
  // where the Tools menu then has no separator before it.
  if (QAction* preferences = action(QStringLiteral("tools.preferences"))) {
    preferences->setMenuRole(QAction::PreferencesRole);
  }
  apply();
}

QList<QAction*> ViewController::visualStyleActions() const {
  QList<QAction*> styles;
  for (const StyleEntry& entry : kStyles) {
    if (QAction* style = m_checks.value(QString::fromLatin1(entry.id))) {
      styles << style;
    }
  }
  if (QAction* rendered = m_checks.value(QStringLiteral("view.rendered"))) {
    styles << nullptr << rendered;
  }
  return styles;
}

void ViewController::apply() {
  m_viewer.setVisualStyle(m_settings.style);
  m_viewer.setComponentColors(m_settings.componentColors);
  m_viewer.setNavigation(m_settings.navigation);
  m_viewer.setCameraProjection(m_settings.projection()); // mitcad#2473
  // Anaglyph 3D (mitcad#1449) after the projection it goes back to.
  m_viewer.setStereoParameters(m_settings.stereoDepth / 100.0, m_settings.stereoConvergence / 100.0);
  // The focal lengths (mitcad#1717): the camera takes the one in force.
  m_viewer.setFocalLengths(m_settings.focalLength, m_settings.anaglyphFocalLength);
  m_viewer.setAnaglyph(m_settings.anaglyph);
  m_viewer.setCubeProjection(m_settings.cubeProjection); // mitcad#774
  m_viewer.setCubeScale(m_settings.cubeSize);             // mitcad#2071
  m_viewer.setCubeLabelHeight(m_settings.cubeLabelHeight); // mitcad#3131
  m_viewer.setCubeStyle(m_settings.cubeStyle);             // mitcad#4774
  showKeptCubeBody();                                      // mitcad#6379
  m_viewer.setCubeShown(m_settings.orientationCube);       // mitcad#5428
  QColor top;
  QColor bottom;
  bool gradient = true;
  m_settings.colors(top, bottom, gradient);
  m_viewer.setBackground(top, bottom, gradient);
  m_viewer.setGrid(m_settings.gridShown, m_settings.gridSpacing);
  if (gridSnapChanged) {
    gridSnapChanged(m_settings.snapToGrid, m_settings.gridSpacing);
  }
  m_viewer.setInactiveOpacity(m_settings.inactiveOpacity); // mitcad#8085
  m_viewer.setGhostInactive(m_settings.ghostInactive); // mitcad#420
  m_viewer.setActivePickPriority(m_settings.activePickPriority);
  m_viewer.setTransparentLevel(savedTransparency()); // mitcad#3250
  m_viewer.setHighContrastPointer(savedHighContrastPointer()); // mitcad#3368
  m_viewer.setSketchPenPointer(savedSketchPenPointer());       // mitcad#3911
  m_viewer.setSketchPrecisionCross(savedSketchPrecisionCross()); // mitcad#4442
  m_viewer.setHiddenEdgeStyle(savedHiddenEdgeStyle());         // mitcad#3313
  m_viewer.setSimulationGlyphsShaded(simulate::glyphStyle() == simulate::GlyphStyle::Shaded); // mitcad#6728
  m_viewer.setViewportAntialiasing(savedViewportAntialiasing()); // mitcad#5002
  m_viewer.setBodyEdgeLook(savedBodyEdgeLook());               // mitcad#3839
  m_viewer.setPlaneColor(savedPlaneColor());                   // mitcad#4680
  m_viewer.setConstructionCurveColor(savedConstructionCurveColor());
  applyShadedBrightness();                           // mitcad#3285
  applyLighting();                                   // mitcad#4698
  m_viewer.setSketchesThroughBodies(m_settings.sketchesThroughBodies); // mitcad#1931
  m_viewer.setSelectionThroughBodies(m_settings.selectionThroughBodies); // mitcad#1956
  syncChecks();
}

void ViewController::share(ViewSettings::Keys keys) {
  auto& controllers = liveViewControllers();
  controllers.erase(std::remove_if(controllers.begin(), controllers.end(),
                                   [](const QPointer<ViewController>& controller) { return controller.isNull(); }),
                    controllers.end());
  // A copy: a window's change must not change the list while it is read.
  const std::vector<QPointer<ViewController>> others = controllers;
  int followed = 0;
  for (const QPointer<ViewController>& other : others) {
    if (!other.isNull() && other.data() != this) {
      other->follow(m_settings, keys);
      ++followed;
    }
  }
  if (followed > 0) {
    qDebug().noquote() << QStringLiteral("View settings shared with %1 other window(s): keys 0x%2")
                              .arg(followed)
                              .arg(keys, 0, 16);
  }
}

void ViewController::follow(const ViewSettings& from, ViewSettings::Keys keys) {
  const bool navigationBarWas = m_settings.navigationBar;
  m_settings.take(from, keys);
  const auto has = [&keys](ViewSettings::Key key) { return (keys & key) != 0u; };
  if (has(ViewSettings::KeyProjection) && !m_settings.perspective && m_settings.anaglyph) {
    // Orthographic ends Anaglyph 3D (mitcad#1449) here too; saved, as
    // View › Camera does.
    m_settings.anaglyph = false;
    m_settings.save(ViewSettings::KeyAnaglyph);
    keys |= ViewSettings::KeyAnaglyph;
  }
  if (has(ViewSettings::KeyAnaglyph) && m_settings.anaglyph && m_render != nullptr && m_render->isEnabled()) {
    // The rendered view is not offered in Anaglyph 3D (mitcad#1449).
    m_render->setEnabled(false);
  }
  if (has(ViewSettings::KeyNavigation)) {
    m_viewer.setNavigation(m_settings.navigation);
  } else if (has(ViewSettings::KeySpaceMouse)) {
    NavigationSettings live = m_viewer.navigation();
    live.spaceMouse = m_settings.navigation.spaceMouse;
    m_viewer.setNavigation(live);
  }
  if (has(ViewSettings::KeyStyle)) {
    m_viewer.setVisualStyle(m_settings.style);
  }
  if (has(ViewSettings::KeyComponentColors)) {
    m_viewer.setComponentColors(m_settings.componentColors);
    if (componentColorGroupingChanged) {
      componentColorGroupingChanged(); // its grouping too (mitcad#5523)
    }
  }
  // In apply()'s order: the projection, the stereo camera's parameters, the
  // focal lengths, then Anaglyph 3D.
  if (has(ViewSettings::KeyProjection)) {
    if (m_viewer.inPanes()) {
      m_projectionDeferred = true; // each pane keeps its own (mitcad#7663)
    } else {
      m_viewer.setCameraProjection(m_settings.projection());
    }
  }
  if (has(ViewSettings::KeyStereo)) {
    applyStereo(m_settings.stereoDepth, m_settings.stereoConvergence);
  }
  if (has(ViewSettings::KeyFocalLengths)) {
    applyFocalLengths(m_settings.focalLength, m_settings.anaglyphFocalLength);
  }
  if (has(ViewSettings::KeyAnaglyph)) {
    m_viewer.setAnaglyph(m_settings.anaglyph);
  }
  if (has(ViewSettings::KeyCubeProjection)) {
    m_viewer.setCubeProjection(m_settings.cubeProjection);
  }
  if (has(ViewSettings::KeyCubeSize)) {
    m_viewer.setCubeScale(m_settings.cubeSize);
  }
  if (has(ViewSettings::KeyCubeLabelHeight)) {
    m_viewer.setCubeLabelHeight(m_settings.cubeLabelHeight);
  }
  if (has(ViewSettings::KeyCubeStyle)) {
    m_viewer.setCubeStyle(m_settings.cubeStyle);
  }
  if (has(ViewSettings::KeyOrientationCube)) {
    m_viewer.setCubeShown(m_settings.orientationCube); // mitcad#5428
  }
  if (has(ViewSettings::KeyBackground)) {
    QColor top;
    QColor bottom;
    bool gradient = true;
    m_settings.colors(top, bottom, gradient);
    m_viewer.setBackground(top, bottom, gradient);
    if (m_render != nullptr) {
      m_render->redisplay(); // a rendered frame over the new background
    }
  }
  if (has(ViewSettings::KeyGrid) || has(ViewSettings::KeyGridSpacing)) {
    m_viewer.setGrid(m_settings.gridShown, m_settings.gridSpacing);
  }
  if ((has(ViewSettings::KeySnapToGrid) || has(ViewSettings::KeyGridSpacing)) && gridSnapChanged) {
    gridSnapChanged(m_settings.snapToGrid, m_settings.gridSpacing);
  }
  if (has(ViewSettings::KeyInactiveOpacity)) {
    m_viewer.setInactiveOpacity(m_settings.inactiveOpacity);
  }
  if (has(ViewSettings::KeyGhostInactive)) {
    m_viewer.setGhostInactive(m_settings.ghostInactive);
  }
  if (has(ViewSettings::KeyActivePickPriority)) {
    m_viewer.setActivePickPriority(m_settings.activePickPriority);
  }
  if (has(ViewSettings::KeySketchesThroughBodies)) {
    m_viewer.setSketchesThroughBodies(m_settings.sketchesThroughBodies);
  }
  if (has(ViewSettings::KeySelectionThroughBodies)) {
    m_viewer.setSelectionThroughBodies(m_settings.selectionThroughBodies);
  }
  syncChecks();
  if (has(ViewSettings::KeyProjection) || has(ViewSettings::KeyAnaglyph) || has(ViewSettings::KeyBackground)) {
    emit displaySettingsChanged();
  }
  if (m_settings.navigationBar != navigationBarWas && navigationBarChanged) {
    navigationBarChanged(m_settings.navigationBar);
  }
}

void ViewController::applyShadedBrightness() { applyShadedBrightness(savedDarkShadedBrightness()); }

void ViewController::applyShadedBrightness(int darkLevel) {
  // The theme of MitCad's window, as the Follow System background reads it.
  m_viewer.setShadedBrightness(shadedBrightnessFor(isDarkTheme(), darkLevel));
}

void ViewController::applyLighting() { applyLighting(savedViewLighting()); }

void ViewController::applyLighting(const ViewLighting& lighting) { m_viewer.setLighting(lighting); }

void ViewController::syncChecks() {
  const auto check = [this](const QString& id, bool on) {
    if (QAction* a = m_checks.value(id)) {
      a->setChecked(on);
    }
  };
  for (const StyleEntry& entry : kStyles) {
    check(QString::fromLatin1(entry.id), entry.style == m_settings.style);
  }
  for (const BackgroundEntry& entry : kBackgrounds) {
    check(QString::fromLatin1(entry.id), entry.background == m_settings.background);
  }
  // Anaglyph 3D's camera is a perspective one (mitcad#1449).
  // Perspective with Orthographic Faces (mitcad#2473) stays checked in it:
  // the projection it goes back to.
  const CameraProjection projection = shownProjection();
  check(QStringLiteral("view.orthographic"), projection == CameraProjection::Orthographic && !m_settings.anaglyph);
  check(QStringLiteral("view.perspective"), projection == CameraProjection::Perspective ||
                                                (projection == CameraProjection::Orthographic && m_settings.anaglyph));
  check(QStringLiteral("view.perspective_orthographic_faces"),
        projection == CameraProjection::PerspectiveOrthographicFaces);
  check(QStringLiteral("view.anaglyph"), m_settings.anaglyph);
  check(QStringLiteral("view.component_colors"), m_settings.componentColors);
  for (const ComponentColorGrouping grouping : kComponentColorGroupings) { // mitcad#5523
    check(componentColorGroupingCommand(grouping), m_settings.componentColorGrouping == grouping);
  }
  check(QStringLiteral("view.sketches_through"), m_settings.sketchesThroughBodies);
  check(QStringLiteral("view.selection_through"), m_settings.selectionThroughBodies);
  check(QStringLiteral("view.grid"), m_settings.gridShown);
  check(QStringLiteral("view.snap_grid"), m_settings.snapToGrid);
  check(QStringLiteral("view.build_volume"), m_buildVolume);
  if (m_render != nullptr) {
    check(QStringLiteral("view.rendered"), m_render->isEnabled());
    // The rendered view is not offered in Anaglyph 3D (mitcad#1449): the
    // path tracer draws one eye's picture. Its tooltip says so meanwhile;
    // its own comes back after.
    if (QAction* rendered = m_checks.value(QStringLiteral("view.rendered"))) {
      static constexpr char kOwnTip[] = "mitcadOwnToolTip";
      rendered->setEnabled(!m_settings.anaglyph);
      if (m_settings.anaglyph) {
        if (!rendered->property(kOwnTip).isValid()) {
          rendered->setProperty(kOwnTip, rendered->toolTip());
        }
        rendered->setToolTip(tr("Rendered: not available in Anaglyph 3D; turn View › Anaglyph 3D off first"));
      } else if (rendered->property(kOwnTip).isValid()) {
        rendered->setToolTip(rendered->property(kOwnTip).toString());
        rendered->setProperty(kOwnTip, QVariant());
      }
    }
    if (m_renderEnvironment) {
      m_renderEnvironment->setRenderedShown(m_render->isEnabled());
    }
  }
}

void ViewController::setStyle(VisualStyle style) {
  // An ordinary visual style ends the rendered view (mitcad#3777), also the
  // one that was chosen under it: the worker stops, its frame leaves the
  // view (a frame still on its way is not shown, RenderMode::showFrame) and
  // the style shows with this one choice; View › Visual Style and the
  // navigation bar check it with Rendered off (syncChecks).
  if (m_render != nullptr && m_render->isEnabled()) {
    m_render->setEnabled(false); // logs "Rendered view off"
    qDebug().noquote() << QStringLiteral("Rendered view left for visual style %1").arg(visualStyleName(style));
  }
  m_settings.style = style;
  m_settings.save(ViewSettings::KeyStyle);
  m_viewer.setVisualStyle(style);
  syncChecks();
  qDebug().noquote() << QStringLiteral("Visual style %1").arg(visualStyleName(style));
}

void ViewController::setPerspective(bool perspective) {
  setProjection(perspective ? CameraProjection::Perspective : CameraProjection::Orthographic);
}

CameraProjection ViewController::shownProjection() const {
  return m_viewer.inPanes() ? m_viewer.cameraProjection() : m_settings.projection();
}

void ViewController::viewPanesChanged() {
  if (!m_viewer.inPanes() && std::exchange(m_projectionDeferred, false)) {
    m_viewer.setCameraProjection(m_settings.projection()); // chosen in another window meanwhile
  }
  syncChecks();
}

void ViewController::setProjection(CameraProjection projection) {
  if (projection == CameraProjection::Orthographic && m_settings.anaglyph) {
    // Anaglyph 3D's camera is a perspective one (mitcad#1449): Orthographic
    // ends it. Perspective with Orthographic Faces (mitcad#2473) keeps it,
    // as Perspective does: the camera stays a stereo one and goes back to
    // the mode when Anaglyph 3D ends.
    setAnaglyph(false);
  }
  if (m_viewer.inPanes()) {
    // The active pane's of Multiple Viewports (mitcad#7663), whose panes have
    // each their own: the preference stays.
    m_viewer.setCameraProjection(projection);
    syncChecks();
    qDebug().noquote() << QStringLiteral("Viewport camera %1").arg(cameraProjectionText(projection));
    return;
  }
  m_settings.setProjection(projection);
  m_settings.save(ViewSettings::KeyProjection);
  m_viewer.setCameraProjection(projection);
  syncChecks();
  emit displaySettingsChanged();
  qDebug().noquote() << QStringLiteral("Camera %1").arg(cameraProjectionText(projection));
}

void ViewController::setBackground(ViewSettings::Background background) {
  m_settings.background = background;
  m_settings.save(ViewSettings::KeyBackground);
  emit displaySettingsChanged();
  QColor top;
  QColor bottom;
  bool gradient = true;
  m_settings.colors(top, bottom, gradient);
  m_viewer.setBackground(top, bottom, gradient);
  // A rendered frame over the view's background is shown over the new one.
  if (m_render != nullptr) {
    m_render->redisplay();
  }
  syncChecks();
  qDebug().noquote() << QStringLiteral("Background %1 %2").arg(top.name(), bottom.name());
}

void ViewController::setAnaglyph(bool on) {
  if (on && m_render != nullptr && m_render->isEnabled()) {
    // The rendered view is not offered in Anaglyph 3D (mitcad#1449).
    m_render->setEnabled(false);
    qDebug().noquote() << QStringLiteral("Rendered view left for Anaglyph 3D");
  }
  m_settings.anaglyph = on;
  m_settings.save(ViewSettings::KeyAnaglyph);
  m_viewer.setAnaglyph(on); // logs "Anaglyph 3D on: …" or "… off: …"
  syncChecks();
  emit displaySettingsChanged();
}

void ViewController::applyStereo(int depth, int convergence) {
  m_viewer.setStereoParameters(depth / 100.0, convergence / 100.0);
}

void ViewController::applyFocalLengths(int perspective, int anaglyph) {
  m_viewer.setFocalLengths(perspective, anaglyph); // logs "View: focal length …"
}

void ViewController::setComponentColorGrouping(ComponentColorGrouping grouping) {
  const bool groupingChanged = m_settings.componentColorGrouping != grouping;
  m_settings.componentColorGrouping = grouping;
  // Choosing a grouping shows it: Component Colors on, out of the rendered
  // view as the toggle does.
  if (!m_settings.componentColors) {
    m_settings.componentColors = true;
    setRendered(false);
    m_viewer.setComponentColors(true);
  }
  m_settings.save(ViewSettings::KeyComponentColors);
  // The bodies' palette indices are the window's (MainWindow::displayBodies).
  if (groupingChanged && componentColorGroupingChanged) {
    componentColorGroupingChanged();
  }
  syncChecks();
  qDebug().noquote() << QStringLiteral("Component colors on (by %1)").arg(componentColorGroupingId(grouping));
}

void ViewController::setRendered(bool on) {
  if (on && m_settings.anaglyph) {
    // Not offered in Anaglyph 3D (mitcad#1449): the action is disabled; a
    // caller that runs it all the same is told so.
    qDebug().noquote() << QStringLiteral("Rendered view not available in Anaglyph 3D");
    syncChecks();
    return;
  }
  if (on && m_settings.componentColors) {
    m_settings.componentColors = false;
    m_viewer.setComponentColors(false);
    m_settings.save(ViewSettings::KeyComponentColors);
  }
  if (m_render != nullptr) {
    m_render->setEnabled(on);
  }
  syncChecks();
}

void ViewController::setRenderSettings(const QJsonObject& settings, const QString& documentFolder) {
  if (m_render == nullptr) {
    return;
  }
  m_render->setSettings(settings, documentFolder);
  if (m_renderEnvironment && m_renderEnvironment->isVisible()) {
    m_renderEnvironment->refresh();
  }
  m_documentFolder = documentFolder;
  if (m_renderImage) {
    m_renderImage->setDocument(m_documentFolder, m_documentName);
    if (m_renderImage->isVisible()) {
      m_renderImage->refresh();
    }
  }
}

void ViewController::closeRenderWindows() {
  if (m_renderEnvironment && m_renderEnvironment->isVisible()) {
    m_renderEnvironment->hide();
  }
  if (m_renderImage && m_renderImage->isVisible()) {
    m_renderImage->reject(); // a render it runs stops
  }
}

void ViewController::showRenderImage() {
  if (m_render == nullptr) {
    return;
  }
  if (showInRenderWorkspace && showInRenderWorkspace(QStringLiteral("output"))) {
    return;
  }
  if (!m_renderImage) {
    auto* dialog = new RenderImageDialog(m_host, m_viewer, m_window);
    m_renderImage = dialog;
    markDesignWindow(dialog, QStringLiteral("render image"));
    // The live rendered view rests while the dialog renders (mitcad#5741).
    connect(dialog, &RenderImageDialog::busyChanged, this, [this, dialog](bool busy) {
      if (m_render != nullptr) {
        m_render->rest(dialog, busy);
      }
    });
  }
  m_renderImage->setDocument(m_documentFolder, m_documentName);
  showDialog(m_renderImage);
  if (!m_renderImage->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_renderImage->raise();
    m_renderImage->activateWindow();
  }
  m_renderImage->refresh();
  qDebug().noquote() << "Render image dialog opened";
}

void ViewController::showRenderEnvironment() {
  if (m_render == nullptr) {
    return;
  }
  if (showInRenderWorkspace && showInRenderWorkspace(QStringLiteral("light"))) {
    return;
  }
  if (!m_renderEnvironment) {
    m_renderEnvironment =
        new RenderEnvironmentDialog(m_host, m_viewer, [this](bool on) { setRendered(on); }, m_window);
    markDesignWindow(m_renderEnvironment, QStringLiteral("render environment"));
  }
  showDialog(m_renderEnvironment);
  if (!m_renderEnvironment->testAttribute(Qt::WA_DontShowOnScreen)) {
    m_renderEnvironment->raise();
    m_renderEnvironment->activateWindow();
  }
  m_renderEnvironment->setRenderedShown(m_render->isEnabled());
  m_renderEnvironment->refresh();
  qDebug().noquote() << "Render environment dialog opened";
}

void ViewController::setGridShown(bool shown) {
  m_settings.gridShown = shown;
  m_settings.save(ViewSettings::KeyGrid);
  m_viewer.setGrid(shown, m_settings.gridSpacing);
  syncChecks();
  qDebug().noquote() << QStringLiteral("Layout grid %1").arg(onOff(shown));
}

void ViewController::setSnapToGrid(bool on) {
  if (on == m_settings.snapToGrid) {
    syncChecks();
    return;
  }
  m_settings.snapToGrid = on;
  m_settings.save(ViewSettings::KeySnapToGrid);
  if (gridSnapChanged) {
    gridSnapChanged(on, m_settings.gridSpacing);
  }
  syncChecks();
  qDebug().noquote() << QStringLiteral("Snap to grid %1").arg(onOff(on));
}

void ViewController::setSpaceMouseSettings(const SpaceMouseSettings& settings) {
  m_settings.navigation.spaceMouse = settings;
  // Only the 3D mouse's keys, and every window's 3D mouse follows
  // (mitcad#4454).
  m_settings.save(ViewSettings::KeySpaceMouse);
  share(ViewSettings::KeySpaceMouse);
  // The view's navigation as it is (an open Preferences page applies its
  // changes to it at once) with the 3D mouse's new settings; its signal
  // brings the 3D mouse and the open page along.
  NavigationSettings live = m_viewer.navigation();
  live.spaceMouse = settings;
  m_viewer.setNavigation(live);
}

void ViewController::showStandardView(const QString& key) {
  for (const StandardView& view : kStandardViews) {
    if (key == QLatin1String(view.key)) {
      // The six face views follow Keep zoom on cube turns and face views
      // (mitcad#2684); Isometric fits, also where the cube's corner keeps
      // the zoom (mitcad#3096).
      if (looksAlongFace(view.direction)) {
        m_viewer.turnToFace(view.direction, view.up);
      } else {
        m_viewer.turnTo(view.direction, view.up);
      }
      qDebug().noquote() << QStringLiteral("View %1").arg(key);
      return;
    }
  }
}

CameraState ViewController::cameraOf(const QJsonObject& view) {
  CameraState camera;
  camera.eye = gp_Pnt(xyzOf(view.value(QStringLiteral("eye"))));
  camera.target = gp_Pnt(xyzOf(view.value(QStringLiteral("target"))));
  const gp_XYZ up = xyzOf(view.value(QStringLiteral("up")));
  if (up.Modulus() > 1e-12) {
    camera.up = gp_Dir(up);
  }
  camera.perspective = view.value(QStringLiteral("perspective")).toBool();
  camera.orthographicFaces = view.value(QStringLiteral("orthographic_faces")).toBool(); // mitcad#2473
  camera.height = view.value(QStringLiteral("height")).toDouble(250.0);
  return camera;
}

bool ViewController::saveNamedView(const QString& name, bool replace) {
  const CameraState camera = m_viewer.camera();
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_named_view")},
                      {QStringLiteral("eye"), xyz(camera.eye.XYZ())},
                      {QStringLiteral("target"), xyz(camera.target.XYZ())},
                      {QStringLiteral("up"), xyz(camera.up.XYZ())},
                      {QStringLiteral("height"), camera.height},
                      {QStringLiteral("replace"), replace}};
  if (camera.perspective) {
    command.insert(QStringLiteral("perspective"), true);
  }
  // Perspective with Orthographic Faces (mitcad#2473): the mode, beside the
  // projection it gave the view as it was saved.
  if (camera.orthographicFaces) {
    command.insert(QStringLiteral("orthographic_faces"), true);
  }
  if (!name.isEmpty()) {
    command.insert(QStringLiteral("name"), name);
  }
  QJsonObject result;
  if (!m_host.runModelCommand(command, &result)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Saved named view %1").arg(result.value(QStringLiteral("name")).toString());
  return true;
}

void ViewController::showOrientationCubeMenu(const QPoint& globalPosition) {
  QMenu menu(m_window);
  QStringList entries;
  const auto add = [&menu, &entries](QAction* action) {
    menu.addAction(action);
    entries << action->text().remove(QLatin1Char('&'));
  };
  const auto addId = [this, &add](const char* id) {
    if (QAction* a = m_registry.action(QString::fromLatin1(id))) {
      add(a);
    }
  };
  addId("view.home");
  // The camera's projection in a submenu of its own, as View > Camera has
  // it: the shared checkable actions show the current choice, and the
  // title keeps it apart from Preferences' "Orientation cube" projection
  // (mitcad#774).
  QMenu* camera = menu.addMenu(themeIcon(QStringLiteral("perspective")), tr("Camera"));
  entries << camera->title();
  QStringList cameraEntries;
  for (const char* id : {"view.orthographic", "view.perspective", "view.perspective_orthographic_faces"}) {
    if (QAction* a = m_registry.action(QString::fromLatin1(id))) {
      camera->addAction(a);
      cameraEntries << a->text().remove(QLatin1Char('&'));
    }
  }
  // The cube's own size (mitcad#2071, GitHub mitcad/Mitcad#447), as
  // Preferences › Display has it: a short list that fits the menu, the
  // current one checked; a choice applies and saves at once.
  QMenu* size = menu.addMenu(tr("Cube Size"));
  entries << size->title();
  QStringList sizeEntries;
  auto* sizes = new QActionGroup(size);
  for (const int percent : {75, 100, 125, 150}) {
    //: The orientation cube's size in percent, e.g. "125 %".
    QAction* choice = size->addAction(tr("%1 %").arg(percent));
    choice->setCheckable(true);
    choice->setChecked(percent == m_settings.cubeSize);
    sizes->addAction(choice);
    connect(choice, &QAction::triggered, this, [this, percent] { setCubeSize(percent); });
    sizeEntries << choice->text();
  }
  // The cube's place back to the upper right corner (mitcad#3347), while it
  // is elsewhere; saved at once, every window follows.
  QAction* resetPlace = menu.addAction(tr("Reset Cube Position"));
  resetPlace->setObjectName(QStringLiteral("resetCubePosition"));
  resetPlace->setEnabled(!m_viewer.cubePlace().isDefault());
  connect(resetPlace, &QAction::triggered, this, [] {
    if (saveCubePlace(CubePlace{})) {
      qDebug().noquote() << "Orientation cube place reset";
    }
  });
  entries << resetPlace->text();
  // A body of the open design in the cube's place (mitcad#5825), and the
  // standard cube back, in every window, while a body stands for it.
  QAction* useBody = menu.addAction(tr("Use Body as Orientation Cube…"));
  useBody->setObjectName(QStringLiteral("useBodyAsOrientationCube"));
  useBody->setEnabled(!m_host.modelBusy());
  connect(useBody, &QAction::triggered, this, [this] { chooseCubeBody(); });
  entries << useBody->text();
  QAction* restoreCube = menu.addAction(tr("Restore Orientation Cube"));
  restoreCube->setObjectName(QStringLiteral("restoreOrientationCube"));
  restoreCube->setEnabled(CubeBodyKeeper::instance().kept() != nullptr);
  connect(restoreCube, &QAction::triggered, this, [this] { restoreCubeBody(); });
  entries << restoreCube->text();
  for (const char* id : {"view.set_home", "view.reset_home", "view.fit"}) {
    addId(id);
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Context menu Camera: %1").arg(cameraEntries.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Context menu Cube Size: %1").arg(sizeEntries.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Context menu Restore Orientation Cube: %1")
                            .arg(restoreCube->isEnabled() ? QStringLiteral("on") : QStringLiteral("off"));
  execMenu(&menu, globalPosition);
}

void ViewController::setCubeSize(int percent) {
  if (!OcctViewer::isCubeScale(percent) || percent == m_settings.cubeSize) {
    return;
  }
  m_settings.cubeSize = percent;
  m_settings.save(ViewSettings::KeyCubeSize);
  share(ViewSettings::KeyCubeSize); // Preferences' size: every window's cube (mitcad#4454)
  m_viewer.setCubeScale(percent); // logs "Orientation cube size 125 %"
}

// ---------------------------------------------------------------------------
// A body in the orientation cube's place (mitcad#5825)

void ViewController::chooseCubeBody() {
  if (m_host.modelBusy()) {
    if (const std::optional<CubeBodyNotice> refused = cubeBodyNotice(CubeBodyResult::Computing)) {
      m_host.showStatus(refused->message, refused->level);
    }
    return;
  }
  QJsonArray bodies;
  try {
    bodies = m_host.model().queryArray(QStringLiteral("bodies"));
  } catch (const std::exception& e) {
    qWarning().noquote() << "Orientation cube bodies not read:" << logname::text(e.what());
    m_host.showStatus(tr("The design's bodies could not be read, so the orientation cube stays as it is. Try again."),
                      NoticeLevel::Error);
    return;
  }
  // The bodies by name; a name that repeats (bodies of several components)
  // numbered from its second one on.
  QStringList uids;
  QStringList labels;
  QHash<QString, int> seen;
  for (const QJsonValue& value : std::as_const(bodies)) {
    const QJsonObject body = value.toObject();
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (uid.isEmpty()) {
      continue;
    }
    const QString name = body.value(QStringLiteral("name")).toString(uid);
    const int repeat = ++seen[name];
    uids << uid;
    labels << (repeat == 1 ? name : QStringLiteral("%1 (%2)").arg(name).arg(repeat));
  }
  if (uids.isEmpty()) {
    m_host.showStatus(tr("The design has no bodies to use as the orientation cube."), NoticeLevel::Information);
    return;
  }
  QDialog dialog(m_window);
  dialog.setObjectName(QStringLiteral("cubeBodyDialog"));
  dialog.setWindowTitle(tr("Use Body as Orientation Cube"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* form = new QFormLayout;
  auto* choice = new QComboBox(&dialog);
  choice->setObjectName(QStringLiteral("cubeBodyChoice"));
  choice->addItems(labels);
  const qsizetype current = holdsKeptCubeBody() ? uids.indexOf(CubeBodyKeeper::instance().kept()->body) : -1;
  choice->setCurrentIndex(current >= 0 ? static_cast<int>(current) : 0);
  form->addRow(tr("Body:"), choice);
  layout->addLayout(form);
  auto* note = new QLabel(tr("The body stands for the orientation cube in every design until you choose Restore "
                             "Orientation Cube. Its edits show in the corner while its design is open; the design "
                             "itself does not change."));
  note->setWordWrap(true);
  layout->addWidget(note);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << "Orientation cube body choice canceled";
    return;
  }
  const int index = choice->currentIndex();
  if (index < 0 || index >= uids.size()) {
    return;
  }
  if (const std::optional<CubeBodyNotice> refused = cubeBodyNotice(drawCubeBody(uids.at(index)))) {
    m_host.showStatus(refused->message, refused->level);
    return;
  }
  qDebug().noquote() << QStringLiteral("Orientation cube body chosen: %1").arg(labels.at(index));
}

void ViewController::restoreCubeBody() {
  if (CubeBodyKeeper::instance().kept() == nullptr) {
    return;
  }
  qDebug().noquote() << "Orientation cube restored (from the menu)";
  CubeBodyKeeper::instance().clear(); // every window's corner, this one's too
}

void ViewController::showKeptCubeBody() {
  const KeptCubeBody* kept = CubeBodyKeeper::instance().kept();
  if (kept != nullptr) {
    m_viewer.showCubeBody(kept->mesh, kept->colors);
  } else {
    m_viewer.showCubeBody(nullptr, CubeBodyColors());
  }
}

bool ViewController::holdsKeptCubeBody() const {
  const KeptCubeBody* kept = CubeBodyKeeper::instance().kept();
  if (kept == nullptr) {
    return false;
  }
  if (!kept->design.isEmpty() && kept->design == m_host.designId()) {
    return true;
  }
  return !kept->file.isEmpty() && kept->file == designSettingsKey(m_host.designFile());
}

void ViewController::followCubeBody() {
  // Another design shows the copy as it is; a job's refresh follows it.
  if (!holdsKeptCubeBody() || m_host.modelBusy()) {
    return;
  }
  const QString uid = CubeBodyKeeper::instance().kept()->body;
  drawCubeBody(uid); // deleted, undone, not read or without faces: the last copy stays, without a message
}

CubeBodyResult ViewController::drawCubeBody(const QString& uid) {
  const CubeBodyFound chosen = findCubeBody(m_host.model(), uid);
  if (chosen.result != CubeBodyResult::Drawn) {
    return chosen.result;
  }
  const QJsonObject& body = chosen.body;
  const std::shared_ptr<geometry::Shape>& shape = chosen.shape;
  CubeBodyColors colors;
  gp_Trsf placement;
  try {
    // Its appearance's colour and its faces' own (mitcad#6379), as the 3D
    // view draws them without textures (MainWindow::modelBodies); an
    // appearance the design does not have is the default look.
    const QString look = body.value(QStringLiteral("appearance")).toString();
    const QJsonArray faceLooks = body.value(QStringLiteral("face_appearances")).toArray();
    QStringList ids;
    if (!look.isEmpty()) {
      ids << look;
    }
    for (const QJsonValue& face : faceLooks) {
      ids << face.toObject().value(QStringLiteral("appearance")).toString();
    }
    ids.removeDuplicates();
    if (!ids.isEmpty()) {
      const QHash<QString, Appearance> known = appearancesById(
          appearancesOf(m_host.model()
                            .query(QJsonObject{{QStringLiteral("query"), QStringLiteral("appearances")},
                                               {QStringLiteral("ids"), QJsonArray::fromStringList(ids)}})
                            .toArray()));
      const auto colorOf = [&known](const QString& id) {
        const auto found = known.constFind(id);
        return found != known.cend() ? found->displayColor : QColor();
      };
      colors.body = colorOf(look);
      for (const QJsonValue& value : faceLooks) {
        const QJsonObject face = value.toObject();
        const QColor color = colorOf(face.value(QStringLiteral("appearance")).toString());
        for (const QJsonValue& name : face.value(QStringLiteral("faces")).toArray()) {
          for (const int index : shape->matching_faces(name.toString().toStdString())) {
            colors.faces[index] = color; // named twice: the later one
          }
        }
      }
    }
    // The shape is in its component's coordinates: where the body's
    // occurrence places it turns it into the design's axes (mitcad#5886), its
    // first placement's for a component placed more than once, a hidden one
    // too.
    const QJsonArray placed =
        m_host.model()
            .query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("hidden"), true}})
            .toArray();
    for (const QJsonValue& value : placed) {
      const QJsonObject instance = value.toObject();
      if (instance.value(QStringLiteral("body")).toString() == uid) {
        placement = trsfOf(instance.value(QStringLiteral("transform")).toArray());
        break;
      }
    }
  } catch (const std::exception& e) {
    return cubeBodyReadFailure(e);
  }
  try {
    if (!m_viewer.setCubeBody(shape->occt(), placement, colors)) {
      return cubeBodyWithoutTriangles(shape->occt());
    }
  } catch (const std::exception& e) { // OCCT's copy or mesh of it failed
    qWarning().noquote() << "Orientation cube body not drawn:" << logname::text(e.what());
    return CubeBodyResult::NotDrawn;
  }
  CubeBodyKeeper::instance().keep(KeptCubeBody{m_viewer.cubeBodyShown(), colors, uid,
                                               designSettingsKey(m_host.designFile()), m_host.designId()});
  return CubeBodyResult::Drawn;
}

// ---------------------------------------------------------------------------
// The arrow keys (mitcad#1211)

void ViewController::turnView(int right, int up) {
  const double step = sanitizeTurnStep(m_viewer.navigation().turnStep);
  m_viewer.turnView(right * step, up * step);
  const QString way = right > 0   ? QStringLiteral("right")
                      : right < 0 ? QStringLiteral("left")
                      : up > 0    ? QStringLiteral("up")
                                  : QStringLiteral("down");
  qDebug().noquote() << QStringLiteral("View turned %1 by %2 degrees").arg(way).arg(step);
}

bool ViewController::eventFilter(QObject* watched, QEvent* event) {
  // Before a key is a shortcut, the widget with the keyboard may keep it
  // (ShortcutOverride): the key of a turn command, Home or a standard view
  // (mitcad#1211, mitcad#1684) is kept by every widget but a 3D view, so a
  // field, the Browser, a list or a dialog moves or types with it as before
  // and the view stays. Only a key such a widget uses is kept: one that
  // types or moves (the arrows, Home, End, Page Up and Down); another key
  // given to these commands in Keyboard Shortcuts (a function key) works
  // from a field too, as any command's key.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<const QKeyEvent*>(event);
    const QKeySequence pressed(
        QKeyCombination(key->modifiers() & ~Qt::KeypadModifier, static_cast<Qt::Key>(key->key())));
    const bool types = !key->text().isEmpty() && key->text().at(0).isPrint();
    bool moves = false;
    for (const int navigation :
         {Qt::Key_Left, Qt::Key_Right, Qt::Key_Up, Qt::Key_Down, Qt::Key_Home, Qt::Key_End, Qt::Key_PageUp,
          Qt::Key_PageDown}) {
      moves = moves || key->key() == navigation;
    }
    static const QStringList ids = viewKeyCommands();
    bool viewKey = false;
    for (const QString& id : ids) {
      const QAction* action = m_registry.action(id);
      viewKey = viewKey || (action != nullptr && action->shortcuts().contains(pressed));
    }
    viewKey = viewKey && (types || moves);
    const auto* viewer = qobject_cast<const OcctViewer*>(QApplication::focusWidget());
    // A key that types (a digit) is kept by the 3D view too while a value
    // box shows in it: typed over the view it goes into the box at the
    // cursor (CommandSession::eventFilter), not to a standard view.
    bool typing = false;
    if (viewKey && viewer != nullptr && types) {
      const QList<QLineEdit*> boxes = viewer->findChildren<QLineEdit*>();
      typing = std::any_of(boxes.cbegin(), boxes.cend(), [](const QLineEdit* box) { return box->isVisible(); });
    }
    if (viewKey && (viewer == nullptr || typing)) {
      event->accept();
      return true;
    }
  }
  return QObject::eventFilter(watched, event);
}

// ---------------------------------------------------------------------------
// Dialogs

void ViewController::setLengthUnit(const QString& unit) {
  m_lengthUnit = unit.isEmpty() ? QStringLiteral("mm") : unit;
  m_viewer.setGridUnit(m_lengthUnit);
}

void ViewController::showGridSettings() {
  QDialog dialog(m_window);
  dialog.setWindowTitle(tr("Grid Settings"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* automatic = new QRadioButton(tr("Automatic: the spacing follows the zoom"));
  auto* fixed = new QRadioButton(tr("Fixed spacing"));
  // In the design's length unit (mitcad#1210); the settings keep mm, so a
  // change of the design's unit does not move the grid.
  const QString unit = m_lengthUnit;
  const int decimals = gridSpacingDecimals(unit);
  auto* spacing = new DecimalSpinBox;
  spacing->setObjectName(QStringLiteral("gridSpacing"));
  spacing->setDecimals(decimals);
  spacing->setRange(std::max(gridSpacingInUnit(0.01, unit), std::pow(10.0, -decimals)),
                    gridSpacingInUnit(10000.0, unit));
  spacing->setSuffix(QLatin1Char(' ') + unit);
  // Automatic: 10 mm as a sensible value of the unit (0.5 in).
  spacing->setValue(m_settings.gridSpacing > 0.0 ? gridSpacingInUnit(m_settings.gridSpacing, unit)
                                                 : niceLength(10.0, unit));
  const double shown = spacing->value();
  (m_settings.gridSpacing > 0.0 ? fixed : automatic)->setChecked(true);
  spacing->setEnabled(fixed->isChecked());
  connect(fixed, &QRadioButton::toggled, spacing, &QWidget::setEnabled);
  layout->addWidget(automatic);
  auto* row = new QHBoxLayout;
  row->addWidget(fixed);
  row->addWidget(spacing);
  layout->addLayout(row);
  layout->addWidget(new QLabel(tr("Sketch points snap to the fixed spacing; with the automatic "
                                  "spacing the snap steps follow the zoom.")));
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  // The design's unit (mitcad#1210): a metric grid of 1 or 5 times a power
  // of ten mm when automatic (P11), an inch series in a design in in or ft.
  qDebug().noquote() << QStringLiteral("Grid settings dialog opened: %1, fixed spacing %2%3")
                            .arg(fixed->isChecked() ? QStringLiteral("fixed") : QStringLiteral("automatic"))
                            .arg(spacing->value())
                            .arg(spacing->suffix());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  if (!fixed->isChecked()) {
    m_settings.gridSpacing = 0.0;
  } else if (m_settings.gridSpacing <= 0.0 || std::abs(spacing->value() - shown) > 0.5 * std::pow(10.0, -decimals)) {
    // A spacing shown rounded in the unit and left as it was stays as it
    // was kept (10 mm shown as 0.3937 in is not 9.99998 mm).
    m_settings.gridSpacing = gridSpacingMillimetres(spacing->value(), unit);
  }
  m_settings.save(ViewSettings::KeyGridSpacing);
  m_viewer.setGrid(m_settings.gridShown, m_settings.gridSpacing);
  if (gridSnapChanged) {
    gridSnapChanged(m_settings.snapToGrid, m_settings.gridSpacing);
  }
  qDebug().noquote() << (m_settings.gridSpacing > 0.0
                             ? QStringLiteral("Grid spacing %1").arg(gridSpacingText(m_settings.gridSpacing, unit))
                             : QStringLiteral("Grid spacing automatic"));
}

// The Preferences dialog (OK, Cancel and Apply) with a list of its pages; on
// macOS the Settings window instead: the same pages as panes, chosen in a row
// of buttons at the top, whose changes apply as they are made. The dialog
// opens at its largest page's size, at most kPreferencesFitHeight high and
// within the screen's available area; in a lower window the page scrolls and
// the buttons stay in sight (mitcad#8157). It has one least size for all its
// pages: a page chosen never changes the window's size, in a narrow window a
// page's rows go on lines of their own (mitcad#8166).
void ViewController::showPreferences(const QString& page, const QString& query, const QString& setting) {
  // A page before mitcad#5812 (`display`, a remembered or linked one) opens
  // the page that now holds the setting asked for, else the first that
  // holds its settings (view/PreferencePages).
  const QString wanted = resolvePreferencePage(page.isEmpty() ? m_preferencesPage : page, setting);
  const int wantedIndex = std::max(0, preferencePageIndex(wanted));
  // The size the dialog had before it opened again by itself (below).
  const QSize sizeBefore = std::exchange(m_preferencesSize, QSize());
  // A field's preference link (mitcad#3246): the setting's control shown on
  // its page, painted and given the keyboard (the search's field does it
  // where the window has one), and kept in view once the window is laid
  // out.
  const auto showSetting = [wantedIndex, setting](QWidget* shownIn, PreferencesSearchField* field) {
    if (setting.isEmpty() || shownIn == nullptr) {
      return;
    }
    if (field != nullptr) {
      field->showSetting(wantedIndex, setting);
    } else if (QWidget* shown = revealPreferenceControl(shownIn, setting)) {
      if (QWidget* target = preferenceFocusTarget(shown)) {
        target->setFocus(Qt::OtherFocusReason);
      }
      qDebug().noquote() << QStringLiteral("Preferences setting shown: %1 on %2").arg(setting, pageName(wantedIndex));
    }
    const QPointer<QWidget> guarded(shownIn);
    QTimer::singleShot(0, shownIn, [guarded, setting] {
      if (guarded) {
        revealPreferenceControl(guarded.data(), setting);
      }
    });
  };
  SettingsWindow* window = nullptr;
  std::unique_ptr<QDialog> dialog;
  QWidget* host = nullptr;
#ifdef Q_OS_MACOS
  // macOS: the Settings window, without OK, a change applied as it is made
  // (in the shared Qt UI with the shared page list, docs/macos-shared-qt.md).
  if (auto* open = qobject_cast<SettingsWindow*>(m_settingsWindow.data())) {
    if (!page.isEmpty()) {
      open->showPane(wantedIndex);
    }
    open->beforeShowAgain(); // over the design in full screen (mitcad#7289)
    showDialog(open);
#ifdef MITCAD_MACOS_NATIVE_UI
    if (!nativeDialogsActive())
#endif
    {
      open->raise();
      open->activateWindow();
    }
    auto* search = dynamic_cast<PreferencesSearchField*>(open->searchField());
    if (search != nullptr && setting.isEmpty()) {
      if (!query.isEmpty()) {
        search->setText(query);
      }
      search->setFocus(Qt::OtherFocusReason);
    }
    showSetting(open, search);
    return;
  }
#ifdef MITCAD_MAC_UI
  window = new SettingsWindow(m_window);
#else
  window = new SettingsWindow(m_window, SettingsWindow::Selector::PageList);
#endif
  m_settingsWindow = window;
  host = window;
#else
  dialog = std::make_unique<QDialog>(m_window);
  dialog->setWindowTitle(tr("Preferences"));
  host = dialog.get();
#endif
  // Pages (mitcad#25): the groups are made first and go to their pages
  // below.
  QHash<QString, QWidget*> groups;
  // A group with a frame and a title in the dialog, a plain area in a pane.
  const auto section = [window](const QString& title) -> QWidget* {
    return window != nullptr ? new QWidget : new QGroupBox(title);
  };
  // A row of only a control: in the dialog it spans the form, in a pane it
  // stands under the other controls, not under their labels.
  const auto control = [window](QFormLayout* form, auto* what) {
    if (window != nullptr) {
      // macOS sizes a check box a few pixels short of its text.
      if (auto* box = qobject_cast<QCheckBox*>(static_cast<QObject*>(what))) {
        box->ensurePolished();
        box->setMinimumWidth(box->sizeHint().width() + 8);
      }
      form->addRow(QString(), what);
    } else {
      form->addRow(what);
    }
  };
  // What a change does: the dialog takes all of them when it is accepted,
  // the window as each is made. The dialog's `accepted` is its save: Apply
  // emits it too, with the dialog open (mitcad#7750), so a page's handler on
  // it may run several times, saves only what differs from what is saved, and
  // leaves what Cancel puts back at what it saved.
  auto commit = std::make_shared<std::function<void()>>();
  // The preferences read only at a start as they are saved while
  // Preferences opens (mitcad#3008): a commit that changes one to other than
  // this run's asks once whether to restart (the dialog, as it closes), or shows
  // the Settings window's Restart Now (below, through restartShown).
  const auto startupBefore = std::make_shared<StartupPreferences>(savedStartupPreferences());
  const auto restartShown = std::make_shared<std::function<void()>>();
  // Every change the window saves shows its saved note (mitcad#1479): the
  // shared commit below, and through saving() the controls that save on
  // their own.
  const QPointer<SettingsWindow> savedIn(window);
  const auto saved = [savedIn, restartShown] {
    if (savedIn) {
      savedIn->noteSaved();
      if (*restartShown) {
        (*restartShown)();
      }
    }
  };
  const auto saving = [saved](auto apply) {
    return [apply, saved] {
      apply();
      saved();
    };
  };
  const auto changed = [commit, saved, live = window != nullptr] {
    if (live && *commit) {
      (*commit)();
      saved();
    }
  };

  // General (P8): how often autosave writes unsaved work, and where.
  const auto general = std::make_shared<GeneralSettings>(GeneralSettings::load());
  QWidget* generalBox = section(tr("General"));
  auto* generalForm = new QFormLayout(generalBox);
  // The interface language (mitcad#1460), for the next starts: Automatic
  // (the system's), English, or a language whose catalogue MitCad has, by
  // its own name (framework/Language).
  auto* languageChoice = new QComboBox;
  languageChoice->setObjectName(QStringLiteral("preferencesLanguage"));
  languageChoice->addItem(tr("Automatic"), QString());
  for (const InterfaceLanguage& language : availableLanguages()) {
    languageChoice->addItem(language.nativeName, language.code);
  }
  languageChoice->setCurrentIndex(std::max(0, languageChoice->findData(languagePreference())));
  languageChoice->setToolTip(tr("The language of MitCad's menus, panels and dialogs; Automatic follows the system"));
  auto* languageNote = new QLabel(tr("Takes effect when MitCad starts again."));
  languageNote->setObjectName(QStringLiteral("preferencesLanguageNote"));
  languageNote->setWordWrap(true);
  generalForm->addRow(tr("&Language:"), languageChoice);
  generalForm->addRow(QString(), languageNote);
  auto* autosave = new QCheckBox(tr("&Save recovery data every"));
  autosave->setObjectName(QStringLiteral("autosaveEnabled"));
  autosave->setChecked(general->autosave);
  autosave->setToolTip(tr("Unsaved changes are written to the recovery folder, from where they can be "
                          "recovered after a crash"));
  auto* minutes = new QSpinBox;
  minutes->setObjectName(QStringLiteral("autosaveMinutes"));
  minutes->setRange(GeneralSettings::kMinAutosaveMinutes, GeneralSettings::kMaxAutosaveMinutes);
  minutes->setSuffix(tr(" min"));
  minutes->setValue(general->autosaveMinutes);
  minutes->setEnabled(general->autosave);
  connect(autosave, &QCheckBox::toggled, minutes, &QWidget::setEnabled);
  auto* autosaveRow = new QHBoxLayout;
  autosaveRow->addWidget(autosave);
  autosaveRow->addWidget(minutes);
  autosaveRow->addStretch(1);
  if (window != nullptr) {
    generalForm->addRow(QString(), autosaveRow);
  } else {
    generalForm->addRow(autosaveRow);
  }
  const QString folder = recoveryDirectory();
  auto* folderPath = new QLineEdit(QDir::toNativeSeparators(folder));
  folderPath->setReadOnly(true);
  folderPath->setToolTip(tr("Never a project's folder. What is here goes when the design is saved or "
                            "MitCad ends normally."));
  if (window != nullptr) {
    folderPath->setMinimumWidth(240);
  }
  auto* openFolder = new QPushButton(tr("Open Folder"));
  openFolder->setEnabled(!folder.isEmpty());
  connect(openFolder, &QPushButton::clicked, host, [folder] {
    QDir().mkpath(folder);
    QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
  });
  auto* folderRow = new QHBoxLayout;
  folderRow->addWidget(folderPath, 1);
  folderRow->addWidget(openFolder);
  generalForm->addRow(tr("Recovery folder:"), folderRow);
  // The .f3d import's geometric tolerance (mitcad#224), shown and edited in
  // the unit of Default units for new designs below (mitcad#2787). The
  // setting and the import option stay in mm: `toleranceMillimetres` is the
  // value, changed only by what is typed or stepped in the field, so a unit
  // chosen and chosen back, or the dialog reopened, keeps it as it was.
  auto* importTolerance = new QDoubleSpinBox;
  importTolerance->setObjectName(QStringLiteral("importTolerance"));
  importTolerance->setToolTip(tr("How far replayed geometry of an imported design may be from the file's"));
  generalForm->addRow(tr("Import tolerance:"), importTolerance);
  const auto toleranceMillimetres = std::make_shared<double>(general->importTolerance);
  const auto toleranceUnit = std::make_shared<QString>();
  // The unit new designs start in (mitcad#1036): New and the untitled design
  // at the start; opened and imported files keep their own units.
  auto* newDesignUnits = new QComboBox;
  newDesignUnits->setObjectName(QStringLiteral("newDesignUnits"));
  newDesignUnits->addItems(GeneralSettings::newDesignUnitChoices());
  newDesignUnits->setCurrentText(general->newDesignUnits);
  newDesignUnits->setToolTip(tr("The length unit new designs start in; opened files keep their own"));
  generalForm->addRow(tr("Default &units for new designs:"), newDesignUnits);
  // The decimal places sketch lengths start with in a new design
  // (mitcad#3618), one choice for each unit: the field shows the unit of
  // Default units for new designs above, and what is set for one unit stays
  // with it while another is chosen. Opened designs keep their own (the
  // Units dialog changes a design's).
  auto* sketchLengthDecimals = new QSpinBox;
  sketchLengthDecimals->setObjectName(QStringLiteral("preferencesSketchLengthDecimals"));
  sketchLengthDecimals->setRange(0, GeneralSettings::kMaxSketchDecimals);
  sketchLengthDecimals->setToolTip(tr("How many decimal places sketch lengths show in new designs in this unit"));
  generalForm->addRow(tr("Default sketch len&gth decimal places:"), sketchLengthDecimals);
  const auto sketchPlaces = std::make_shared<QHash<QString, int>>(general->newDesignSketchLengthDecimals);
  const auto sketchPlacesUnit = std::make_shared<QString>();
  const auto showSketchPlaces = [sketchLengthDecimals, sketchPlaces, sketchPlacesUnit](const QString& unit) {
    const QSignalBlocker blocker(sketchLengthDecimals);
    *sketchPlacesUnit = unit;
    sketchLengthDecimals->setValue(sketchPlaces->value(unit, GeneralSettings::kDefaultSketchDecimals));
    qDebug().noquote() << QStringLiteral("Preferences sketch length decimal places shown: %1 for %2")
                              .arg(sketchLengthDecimals->value())
                              .arg(unit);
  };
  showSketchPlaces(newDesignUnits->currentText());
  // Connected before the dialog's own change handling (below), which reads
  // the places kept.
  connect(sketchLengthDecimals, &QSpinBox::valueChanged, sketchLengthDecimals,
          [sketchPlaces, sketchPlacesUnit](int places) {
            if (!sketchPlacesUnit->isEmpty()) {
              sketchPlaces->insert(*sketchPlacesUnit, places);
            }
          });
  connect(newDesignUnits, &QComboBox::currentTextChanged, sketchLengthDecimals, showSketchPlaces);
  const auto showTolerance = [importTolerance, toleranceMillimetres, toleranceUnit](const QString& unit) {
    const QSignalBlocker blocker(importTolerance);
    const UnitLengthField field =
        unitLengthField(GeneralSettings::kMinImportTolerance, GeneralSettings::kMaxImportTolerance, unit);
    *toleranceUnit = unit;
    importTolerance->setDecimals(field.decimals);
    importTolerance->setRange(field.minimum, field.maximum);
    importTolerance->setSingleStep(field.step);
    importTolerance->setSuffix(QLatin1Char(' ') + (unit.isEmpty() ? QStringLiteral("mm") : unit));
    importTolerance->setValue(*toleranceMillimetres / lengthUnitSize(unit));
    qDebug().noquote() << QStringLiteral("Preferences import tolerance shown: %1").arg(importTolerance->text());
  };
  showTolerance(newDesignUnits->currentText());
  // Connected before the dialog's own change handling (below), which reads
  // the value in mm.
  connect(importTolerance, &QDoubleSpinBox::valueChanged, importTolerance,
          [toleranceMillimetres, toleranceUnit](double shown) {
            *toleranceMillimetres = std::clamp(shown * lengthUnitSize(*toleranceUnit),
                                               GeneralSettings::kMinImportTolerance,
                                               GeneralSettings::kMaxImportTolerance);
          });
  connect(newDesignUnits, &QComboBox::currentTextChanged, importTolerance, showTolerance);
  // The unit materials' temperatures are shown in (mitcad#1213), whatever
  // the design's units.
  auto* temperatureUnit = new QComboBox;
  temperatureUnit->setObjectName(QStringLiteral("temperatureUnit"));
  temperatureUnit->addItem(QStringLiteral("°C"), QStringLiteral("C"));
  temperatureUnit->addItem(QStringLiteral("°F"), QStringLiteral("F"));
  temperatureUnit->setCurrentIndex(std::max(0, temperatureUnit->findData(general->temperatureUnit)));
  temperatureUnit->setToolTip(tr("The unit materials' temperatures are shown in"));
  generalForm->addRow(tr("Temperature unit:"), temperatureUnit);
  auto* openInCurrent = new QCheckBox(tr("Open in the current window"));
  openInCurrent->setObjectName(QStringLiteral("openInCurrentWindow"));
  openInCurrent->setChecked(general->openInCurrentWindow);
  control(generalForm, openInCurrent);
  auto* openDesignsIn = new QComboBox;
  openDesignsIn->setObjectName(QStringLiteral("openDesignsIn"));
  openDesignsIn->addItem(tr("Tabs"), QStringLiteral("tabs"));
  openDesignsIn->addItem(tr("Windows"), QStringLiteral("windows"));
  openDesignsIn->setCurrentIndex(openDesignsIn->findData(general->openDesignsIn));
#ifdef MITCAD_MAC_UI
  // The system supplies tabs for macOS windows; never add Qt document tabs.
  openDesignsIn->setEnabled(false);
#endif
  generalForm->addRow(tr("Open designs in:"), openDesignsIn);
  // Next Design and Previous Design's order (mitcad#4515,
  // framework/DesignSwitch.hpp): recently used, with a list while the key
  // is held, or tab order, one tab on as before.
  auto* designSwitchOrderChoice = new QComboBox;
  designSwitchOrderChoice->setObjectName(QStringLiteral("designSwitchOrder"));
  designSwitchOrderChoice->addItem(tr("In recently used order"), designSwitchOrderRecent());
  designSwitchOrderChoice->addItem(tr("In tab order"), designSwitchOrderTabs());
  designSwitchOrderChoice->setCurrentIndex(std::max(0, designSwitchOrderChoice->findData(designSwitchOrder())));
  designSwitchOrderChoice->setItemData(
      0, tr("Ctrl+Tab shows the design shown before; held, it lists the designs in the order they were shown"),
      Qt::ToolTipRole);
  designSwitchOrderChoice->setItemData(1, tr("Ctrl+Tab shows the next tab to the right, the last one the first"),
                                       Qt::ToolTipRole);
  designSwitchOrderChoice->setToolTip(tr("The order Next Design and Previous Design go through the window's designs"));
  generalForm->addRow(tr("Ctrl+Tab switches:"), designSwitchOrderChoice);
  // Off (the default), closing the last design leaves the window on the
  // Start page with no design open; on, it quits MitCad as closing the
  // window does (mitcad#2142, WindowManager::closeDesign).
  auto* quitOnLastClose = new QCheckBox(tr("Quit MitCad when the last design is closed"));
  quitOnLastClose->setObjectName(QStringLiteral("quitOnLastClose"));
  quitOnLastClose->setChecked(general->quitOnLastClose);
  quitOnLastClose->setToolTip(tr("Off, closing the last design shows the Start page and MitCad stays open"));
  control(generalForm, quitOnLastClose);
  // A hidden owner file beside a design that is in no project (mitcad#5170,
  // files/DesignOwner.hpp); off where an extra file is not wanted (a plain
  // git checkout). Save compares the design's file either way.
  auto* lockDesigns = new QCheckBox(tr("Lock designs outside projects while editing"));
  lockDesigns->setObjectName(QStringLiteral("lockDesigns"));
  lockDesigns->setChecked(general->lockDesigns);
  lockDesigns->setToolTip(tr("A hidden file beside the design makes it read-only in another MitCad"));
  control(generalForm, lockDesigns);
  // When a design's Active time in Design Properties stops (mitcad#6378,
  // files/WorkTime.hpp). A project's edit lock has an Idle time of its own
  // in Project Settings.
  auto* idleMinutes = new QSpinBox;
  idleMinutes->setObjectName(QStringLiteral("idleMinutes"));
  idleMinutes->setRange(GeneralSettings::kMinIdleMinutes, GeneralSettings::kMaxIdleMinutes);
  idleMinutes->setSuffix(tr(" min"));
  idleMinutes->setValue(general->idleMinutes);
  idleMinutes->setToolTip(tr("Active time in Design Properties stops after this long without a key, click or command"));
  generalForm->addRow(tr("Idle after:"), idleMinutes);
  // Save of a design that has no file yet (mitcad#2183): Ask (the question
  // On this computer or To a project, when a remote project is known), or
  // the answer Remember my choice keeps. Save As, Save to Project and a
  // design that has a file are not affected.
  auto* newDesignSave = new QComboBox;
  newDesignSave->setObjectName(QStringLiteral("newDesignSave"));
  for (const NewDesignSave choice : {NewDesignSave::Ask, NewDesignSave::Computer, NewDesignSave::Project}) {
    newDesignSave->addItem(newDesignSaveLabel(choice), newDesignSaveId(choice));
  }
  newDesignSave->setCurrentIndex(std::max(0, newDesignSave->findData(general->newDesignSave)));
  newDesignSave->setItemData(0, tr("With a remote project, Save of a design that has no file yet asks where"),
                             Qt::ToolTipRole);
  newDesignSave->setItemData(1, tr("Save of a design that has no file yet opens the file dialog"), Qt::ToolTipRole);
  newDesignSave->setItemData(2, tr("Save of a design that has no file yet opens Save to Project's picker"),
                             Qt::ToolTipRole);
  newDesignSave->setToolTip(tr("Where Save puts a design that has no file yet; Save As and Save to Project ask "
                               "as before"));
  generalForm->addRow(tr("Save of a new design:"), newDesignSave);
  // The name of a new design (mitcad#8218, framework/NewDesignName.hpp): a
  // character no file's name can have is not taken, and the note under the
  // field says why, as it does for a name that cannot be used.
  auto* newDesignName = new QLineEdit(general->newDesignName);
  newDesignName->setObjectName(QStringLiteral("newDesignName"));
  newDesignName->setToolTip(tr("For example {YY}{MM}{DD}_{HH}{mm}: the date and time the design is made"));
  newDesignName->setValidator(new QRegularExpressionValidator(
      QRegularExpression(QStringLiteral("[^\\\\/:*?\"<>|\\x00-\\x1f\\x7f]*")), newDesignName));
  auto* newDesignNameNote = new QLabel;
  newDesignNameNote->setObjectName(QStringLiteral("newDesignNameNote"));
  newDesignNameNote->setWordWrap(true);
  const auto showNameNote = [newDesignNameNote](const QString& problem) {
    newDesignNameNote->setText(
        problem.isEmpty() ? tr("{YYYY}, {YY}, {MM}, {DD}, {HH}, {mm} and {ss} stand for the date and time. Empty: "
                               "Untitled, or Design1 in a project.")
                          : problem);
    setErrorStyleSheet(newDesignNameNote, problem.isEmpty() ? QString() : QStringLiteral("color: %1;"));
  };
  showNameNote(newDesignPatternProblem(general->newDesignName));
  connect(newDesignName, &QLineEdit::textChanged, newDesignNameNote,
          [showNameNote](const QString& typed) { showNameNote(newDesignPatternProblem(typed)); });
  connect(newDesignName, &QLineEdit::inputRejected, newDesignNameNote,
          [showNameNote] { showNameNote(fileNameCharactersProblem()); });
  generalForm->addRow(tr("Name of a new design:"), newDesignName);
  generalForm->addRow(QString(), newDesignNameNote);
  // A new design's file at once, in a folder of the user's (mitcad#8218,
  // MainWindow::saveNewDesignAtOnce).
  auto* saveNewDesigns = new QCheckBox(tr("Save new designs at once in:"));
  saveNewDesigns->setObjectName(QStringLiteral("saveNewDesigns"));
  saveNewDesigns->setChecked(general->saveNewDesigns);
  saveNewDesigns->setToolTip(tr("New Design outside a project makes the design's file in this folder, without a "
                                "question"));
  auto* newDesignFolder = new QLineEdit(QDir::toNativeSeparators(general->newDesignFolder));
  newDesignFolder->setObjectName(QStringLiteral("newDesignFolder"));
  newDesignFolder->setAccessibleName(tr("Folder for new designs"));
  newDesignFolder->setToolTip(tr("The folder new designs are saved in"));
  auto* newDesignBrowse = new QPushButton(tr("Browse…"));
  newDesignBrowse->setObjectName(QStringLiteral("newDesignFolderBrowse"));
  newDesignBrowse->setToolTip(tr("Chooses the folder in the system's dialog"));
  for (QWidget* part : std::initializer_list<QWidget*>{newDesignFolder, newDesignBrowse}) {
    part->setEnabled(general->saveNewDesigns);
    connect(saveNewDesigns, &QCheckBox::toggled, part, &QWidget::setEnabled);
  }
  connect(newDesignBrowse, &QPushButton::clicked, host, [host, newDesignFolder, changed] {
    const QString chosenFolder = dialogDirectory(host, tr("Folder for New Designs"),
                                                 QDir::fromNativeSeparators(newDesignFolder->text().trimmed()));
    if (!chosenFolder.isEmpty()) {
      newDesignFolder->setText(QDir::toNativeSeparators(chosenFolder));
      changed();
    }
  });
  auto* newDesignFolderRow = new QHBoxLayout;
  newDesignFolderRow->addWidget(saveNewDesigns);
  newDesignFolderRow->addWidget(newDesignFolder, 1);
  newDesignFolderRow->addWidget(newDesignBrowse);
  if (window != nullptr) {
    generalForm->addRow(QString(), newDesignFolderRow);
  } else {
    generalForm->addRow(newDesignFolderRow);
  }
  // Save As and Export start in the design's first folder (mitcad#7912,
  // framework/InitialFolder.hpp), not in the one their dialogs last used.
  auto* followInitialFolder = new QCheckBox(tr("Follow the initial folder"));
  followInitialFolder->setObjectName(QStringLiteral("followInitialFolder"));
  followInitialFolder->setChecked(general->followInitialFolder);
  followInitialFolder->setToolTip(tr("Save As and Export start in the folder where the design was first saved, "
                                     "not in the folder used last"));
  control(generalForm, followInitialFolder);
  // The preset of a new design (mitcad#3547): Ask every time (Quick New and
  // the Projects panel's New Design ask), or the preset Remember my choice
  // keeps. File › New Design… asks whatever it is.
  auto* newDesignPreset = new QComboBox;
  newDesignPreset->setObjectName(QStringLiteral("newDesignPreset"));
  for (const QString& id : newDesignPresetIds()) {
    newDesignPreset->addItem(newDesignPresetLabel(id), id);
  }
  newDesignPreset->setCurrentIndex(std::max(0, newDesignPreset->findData(general->newDesignPreset)));
  newDesignPreset->setItemData(0, tr("Quick New and New Design in the Projects panel ask which preset"),
                               Qt::ToolTipRole);
  newDesignPreset->setToolTip(tr("The preset Quick New and the Projects panel's New Design use; File › New "
                                 "Design… always asks"));
  generalForm->addRow(tr("Default design &preset:"), newDesignPreset);
  // Ground first component (mitcad#6033, GitHub mitcad/Mitcad#1856): a new
  // design's Component1:1 starts grounded, and so does a component placed
  // in the root while the root holds no other occurrence. Off by default.
  auto* groundFirstComponent = new QCheckBox(tr("Ground first component"));
  groundFirstComponent->setObjectName(QStringLiteral("groundFirstComponent"));
  groundFirstComponent->setChecked(general->groundFirstComponent);
  // An inserted first component is grounded without it too (mitcad#5831).
  groundFirstComponent->setToolTip(
      tr("Grounds a new design's Component1 and a first component you make; an inserted one always is"));
  control(generalForm, groundFirstComponent);
  // Default material (mitcad#6570): the material new designs start with,
  // of the built-in ones and My library's; also set by the Materials
  // manager's Use for New Designs.
  auto* newDesignMaterial = new NewDesignMaterialBox;
  newDesignMaterial->setToolTip(tr("The material bodies of new designs are made of until you give them another"));
  generalForm->addRow(tr("Default material:"), newDesignMaterial);
  // What an ordinary launch does (mitcad#3546, files/StartAction.hpp): the
  // Start page (the default), New design, Open last design or Browse for a
  // file; saved for the next launch, nothing to restart.
  auto* startAction = new QComboBox;
  startAction->setObjectName(QStringLiteral("preferencesStartAction"));
  for (const StartAction action : startActions()) {
    startAction->addItem(startActionLabel(action), startActionId(action));
    startAction->setItemData(startAction->count() - 1, startActionToolTip(action), Qt::ToolTipRole);
  }
  startAction->setCurrentIndex(std::max(0, startAction->findData(general->startAction)));
  startAction->setToolTip(tr("What MitCad does when it starts without a file; the Start page when that fails"));
  generalForm->addRow(tr("Start action:"), startAction);
  // The splash screen of a slow start (mitcad#8097): read at the next start.
  auto* showSplash = new QCheckBox(tr("Show splash screen at startup"));
  showSplash->setObjectName(QStringLiteral("preferencesShowSplash"));
  showSplash->setChecked(general->showSplash);
  showSplash->setToolTip(tr("Shows that MitCad is starting, when its last start took longer than a second"));
  control(generalForm, showSplash);
  // The operation a new Extrude starts with (mitcad#2164, GitHub
  // mitcad/Mitcad#496): chosen from the bodies its tool touches (mitcad#289,
  // the default) or New Body. Saved when the dialog is accepted, at once in
  // the Settings window; the next Extrude follows it, an edit keeps its own.
  auto* extrudeStart = new QComboBox;
  extrudeStart->setObjectName(QStringLiteral("preferencesExtrudeStart"));
  extrudeStart->addItem(tr("Operation from the bodies it touches"),
                        newFeatureOperationId(NewFeatureOperation::Automatic));
  extrudeStart->addItem(tr("New Body"), newFeatureOperationId(NewFeatureOperation::NewBody));
  extrudeStart->setCurrentIndex(std::max(0, extrudeStart->findData(newFeatureOperationId(savedExtrudeStart()))));
  extrudeStart->setItemData(0, tr("Join where it touches a body, Cut where it goes into one, otherwise New Body"),
                            Qt::ToolTipRole);
  extrudeStart->setItemData(1, tr("Every new extrusion is a new body until you choose Join, Cut or another "
                                  "operation"),
                            Qt::ToolTipRole);
  extrudeStart->setToolTip(tr("The operation a new extrusion starts with; editing an extrusion keeps its own"));
  generalForm->addRow(tr("E&xtrude starts with:"), extrudeStart);
  const auto applyExtrudeStart = [extrudeStart] {
    const NewFeatureOperation chosen = newFeatureOperationFromId(extrudeStart->currentData().toString())
                                           .value_or(NewFeatureOperation::Automatic);
    if (saveExtrudeStart(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: extrude starts with %1").arg(newFeatureOperationId(chosen));
    }
  };
  if (window != nullptr) {
    connect(extrudeStart, &QComboBox::currentIndexChanged, host, saving(applyExtrudeStart));
  } else {
    connect(dialog.get(), &QDialog::accepted, extrudeStart, applyExtrudeStart);
  }
  // View › Quick Snapshot's file format (mitcad#5432, view/QuickSnapshot):
  // PNG (the default) or JPEG. Saved when the dialog is accepted, at once in
  // the Settings window; the next Quick Snapshot follows it.
  auto* quickSnapshot = new QComboBox;
  quickSnapshot->setObjectName(QStringLiteral("preferencesQuickSnapshotFormat"));
  quickSnapshot->addItem(tr("PNG"), QStringLiteral("png"));
  quickSnapshot->addItem(tr("JPEG"), QStringLiteral("jpeg"));
  quickSnapshot->setCurrentIndex(std::max(0, quickSnapshot->findData(quickSnapshotFormat())));
  quickSnapshot->setToolTip(tr("The file format Quick Snapshot saves the view in"));
  generalForm->addRow(tr("Quick Snapshot format:"), quickSnapshot);
  const auto applyQuickSnapshot = [quickSnapshot] {
    const QString chosen = quickSnapshot->currentData().toString();
    if (chosen != quickSnapshotFormat()) {
      setQuickSnapshotFormat(chosen);
      qDebug().noquote() << QStringLiteral("Preferences: quick snapshot format %1").arg(chosen);
    }
  };
  if (window != nullptr) {
    connect(quickSnapshot, &QComboBox::currentIndexChanged, host, saving(applyQuickSnapshot));
  } else {
    connect(dialog.get(), &QDialog::accepted, quickSnapshot, applyQuickSnapshot);
  }
  // The length the distances of new command panels start with (mitcad#3245,
  // GitHub mitcad/Mitcad#854; framework/DefaultDistance), shown in the unit
  // of Default units for new designs and kept with that unit, so that it is
  // the same length in a design of any unit. Off (0, the default) keeps each
  // command's own start. `distanceMillimetres` changes only by what is typed
  // or stepped, so a unit chosen and chosen back keeps it as it was; only an
  // edited value is saved. Saved when the dialog is accepted, at once in the
  // Settings window; the next new panel follows it, an edit keeps its own.
  auto* defaultDistance = new QDoubleSpinBox;
  defaultDistance->setObjectName(QStringLiteral("preferencesDefaultDistance"));
  defaultDistance->setSpecialValueText(tr("Off"));
  defaultDistance->setToolTip(tr("The distance new extrusions, chamfers and offsets start with; an edit and Repeat "
                                 "keep their values"));
  generalForm->addRow(tr("Default &distance:"), defaultDistance);
  auto* defaultDistanceNote = new QLabel(tr("Off (0): each command starts with its own distance."));
  defaultDistanceNote->setObjectName(QStringLiteral("preferencesDefaultDistanceNote"));
  defaultDistanceNote->setWordWrap(true);
  generalForm->addRow(QString(), defaultDistanceNote);
  const auto distanceMillimetres = std::make_shared<double>(savedDefaultDistance().value_or(0.0));
  const auto distanceUnit = std::make_shared<QString>();
  const auto distanceEdited = std::make_shared<bool>(false);
  const auto showDistance = [defaultDistance, distanceMillimetres, distanceUnit](const QString& unit) {
    const QSignalBlocker blocker(defaultDistance);
    const QString shown = unit.isEmpty() ? QStringLiteral("mm") : unit;
    const UnitLengthField field = unitLengthField(0.001, kMaxDefaultDistanceMillimetres, shown);
    *distanceUnit = shown;
    defaultDistance->setDecimals(field.decimals);
    defaultDistance->setRange(0.0, field.maximum);
    defaultDistance->setSingleStep(niceLength(1.0, shown));
    defaultDistance->setSuffix(QLatin1Char(' ') + shown);
    defaultDistance->setValue(*distanceMillimetres / lengthUnitSize(shown));
  };
  showDistance(newDesignUnits->currentText());
  // Connected before the saving below, which reads the value.
  connect(defaultDistance, &QDoubleSpinBox::valueChanged, defaultDistance,
          [distanceMillimetres, distanceUnit, distanceEdited](double shown) {
            *distanceMillimetres =
                std::clamp(shown * lengthUnitSize(*distanceUnit), 0.0, kMaxDefaultDistanceMillimetres);
            *distanceEdited = true;
          });
  connect(newDesignUnits, &QComboBox::currentTextChanged, defaultDistance, showDistance);
  const auto applyDefaultDistance = [defaultDistance, distanceUnit, distanceEdited] {
    if (!*distanceEdited) {
      return;
    }
    if (saveDefaultDistance(defaultDistance->value(), *distanceUnit)) {
      const QString kept = savedDefaultDistanceText();
      qDebug().noquote() << QStringLiteral("Preferences: default distance %1")
                                .arg(kept.isEmpty() ? QStringLiteral("off") : kept);
    }
    // Saved: another unit chosen after Apply alone does not save it again.
    *distanceEdited = false;
  };
  if (window != nullptr) {
    connect(defaultDistance, &QDoubleSpinBox::valueChanged, host, saving(applyDefaultDistance));
  } else {
    connect(dialog.get(), &QDialog::accepted, defaultDistance, applyDefaultDistance);
  }
  // Create Sketch and the Construct commands on another component's face
  // ask whether to activate it (mitcad#960); the question's Don't ask
  // again turns this off. Saved when the dialog is accepted, at once in
  // the Settings window.
  auto* askActivate = new QCheckBox(tr("Ask to &activate the component of a picked face"));
  askActivate->setObjectName(QStringLiteral("askActivateComponent"));
  askActivate->setChecked(askToActivateComponent());
  askActivate->setToolTip(tr("Ask before sketching or constructing on another component's geometry"));
  // Click adds to the selection in the 3D view (mitcad#3242, GitHub
  // mitcad/Mitcad#822, view/ClickSelection.hpp), off by default: outside
  // sketches a plain click adds or removes as Ctrl+click does. Named as the
  // Sketch page's Click adds to the selection in sketches (mitcad#1403).
  // Beside Ask to activate, both about picks in the view, in one row
  // (General is the tallest page; Preferences fits a 1366 x 768 screen).
  // Saved when the dialog is accepted, at once in the Settings window; read
  // at each click, so every window follows.
  auto* viewClickAdds = new QCheckBox(tr("&Click adds to the selection in the 3D view"));
  viewClickAdds->setObjectName(QStringLiteral("viewClickAddsToSelection"));
  viewClickAdds->setChecked(viewClickAddsToSelection());
  viewClickAdds->setToolTip(
      //: %1 a key's name: "Esc or empty space clears it".
      tr("Outside sketches, a click adds to the selection or removes from it; %1 or empty space clears it")
          .arg(QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  auto* pickRow = new QHBoxLayout;
  pickRow->addWidget(askActivate);
  pickRow->addSpacing(12);
  pickRow->addWidget(viewClickAdds);
  pickRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box : {askActivate, viewClickAdds}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(generalForm, pickRow);
  const auto applyViewClickAdds = [viewClickAdds] {
    const bool on = viewClickAdds->isChecked();
    if (saveViewClickAddsToSelection(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: click adds to the selection in the 3D view %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(viewClickAdds, &QCheckBox::toggled, host, saving(applyViewClickAdds));
  } else {
    connect(dialog.get(), &QDialog::accepted, viewClickAdds, applyViewClickAdds);
  }
  const auto applyAskActivate = [askActivate] {
    const bool on = askActivate->isChecked();
    if (on == askToActivateComponent()) {
      return;
    }
    saveAskToActivateComponent(on);
    qDebug().noquote() << QStringLiteral("Preferences: ask to activate the component of a picked face %1")
                              .arg(onOff(on));
  };
  if (window != nullptr) {
    connect(askActivate, &QCheckBox::toggled, host, saving(applyAskActivate));
  } else {
    connect(dialog.get(), &QDialog::accepted, askActivate, applyAskActivate);
  }
  // Sort menus (mitcad#3260, GitHub mitcad/Mitcad#1001; framework/MenuSort):
  // off by default, the toolbar's group menus and the view's, the
  // browser's and the timeline's context menus (mitcad#3498), the
  // navigation bar's Visual Style (mitcad#3635) and the ☰ menu with its
  // menus and their submenus (mitcad#7914; on macOS, without a ☰, only View
  // › Visual Style) in their configured order; on, from A to Z across separators. Saved when the
  // dialog is accepted, at once in the Settings window; every window's
  // toolbar makes its menus again.
  auto* sortMenusBox = new QCheckBox(tr("Sort &menus alphabetically"));
  sortMenusBox->setObjectName(QStringLiteral("sortMenus"));
  sortMenusBox->setChecked(sortMenus());
  sortMenusBox->setToolTip(
      MenuBarSettings::offered()
          ? tr("Lists toolbar, context, navigation bar and ☰ menus A to Z")
          : tr("Lists toolbar, context, navigation bar and View › Visual Style menus A to Z"));
  // Hold Ctrl to hide the preview (mitcad#4357, GitHub mitcad/Mitcad#1447;
  // framework/PreviewHold), on by default: off, Ctrl held in a feature
  // command hides no preview. The key as the platform names it (ctrlKey:
  // Command on macOS). Beside Sort menus in one row (General is the tallest
  // page; Preferences fits a 1366 x 768 screen). Saved when the dialog is
  // accepted, at once in the Settings window; read at each Ctrl press, so an
  // open command follows at the next one.
  auto* holdCtrl =
      new QCheckBox(tr("&Hold Ctrl to hide the preview").replace(QStringLiteral("Ctrl"), ctrlKey()));
  holdCtrl->setObjectName(QStringLiteral("ctrlHidesPreview"));
  holdCtrl->setChecked(ctrlHidesPreview());
  holdCtrl->setToolTip(tr("In a command, Ctrl held alone hides the preview until Ctrl is released")
                           .replace(QStringLiteral("Ctrl"), ctrlKey()));
  auto* menusRow = new QHBoxLayout;
  menusRow->addWidget(sortMenusBox);
  menusRow->addSpacing(12);
  menusRow->addWidget(holdCtrl);
  menusRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box : {sortMenusBox, holdCtrl}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(generalForm, menusRow);
  const auto applyHoldCtrl = [holdCtrl] {
    const bool on = holdCtrl->isChecked();
    if (saveCtrlHidesPreview(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: hold Ctrl to hide the preview %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(holdCtrl, &QCheckBox::toggled, host, saving(applyHoldCtrl));
  } else {
    connect(dialog.get(), &QDialog::accepted, holdCtrl, applyHoldCtrl);
  }
  const auto applySortMenus = [sortMenusBox] {
    const bool on = sortMenusBox->isChecked();
    if (saveSortMenus(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: sort menus %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(sortMenusBox, &QCheckBox::toggled, host, saving(applySortMenus));
  } else {
    connect(dialog.get(), &QDialog::accepted, sortMenusBox, applySortMenus);
  }
  // MitCad's version over the view's lower right (mitcad#1209); the
  // window title keeps it either way. Saved when the dialog is accepted, at
  // once in the Settings window; every window follows. Alt+W: on 3D View
  // (mitcad#5812) Alt+E is Convergence's.
  auto* showVersion = new QCheckBox(tr("Show the version in the vie&w"));
  showVersion->setObjectName(QStringLiteral("showVersionInView"));
  showVersion->setChecked(versionWatermarkShown());
  showVersion->setToolTip(tr("MitCad's version in small text at the lower right of the 3D view"));
  // Warn after dragging a component (mitcad#6028, GitHub
  // mitcad/Mitcad#1863), off by default: a drag in the view that moved
  // components posts a warning with how far they moved and Undo, Reset Pose
  // or Put Back (MainWindow::warnAfterDrag). Beside Show the version in one row,
  // both about the view (General is the tallest page; Preferences fits a
  // 1366 x 768 screen). Saved with the page's general settings; read at
  // each release, so every window follows.
  auto* warnAfterDrag = new QCheckBox(tr("&Warn after dragging a component"));
  warnAfterDrag->setObjectName(QStringLiteral("warnAfterDrag"));
  warnAfterDrag->setChecked(general->warnAfterDrag);
  warnAfterDrag->setToolTip(tr("A drag that moves components in the view tells how far they moved and offers "
                               "to put them back"));
  auto* viewRow = new QHBoxLayout;
  viewRow->addWidget(showVersion);
  viewRow->addSpacing(12);
  viewRow->addWidget(warnAfterDrag);
  viewRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box : {showVersion, warnAfterDrag}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(generalForm, viewRow);
  const auto applyShowVersion = [showVersion] {
    const bool on = showVersion->isChecked();
    if (on == versionWatermarkShown()) {
      return;
    }
    setVersionWatermarkShown(on);
    qDebug().noquote() << QStringLiteral("Preferences: show the version in the view %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(showVersion, &QCheckBox::toggled, host, saving(applyShowVersion));
  } else {
    connect(dialog.get(), &QDialog::accepted, showVersion, applyShowVersion);
  }
  // The simulation's GPU (mitcad#3282): the solver may run a large model's
  // iterations on the GPU; on by default, a setting of this machine. Saved
  // when the dialog is accepted, at once in the Settings window; the next
  // solve follows it.
  auto* simulationGpu = new QCheckBox(tr("Use the GPU for large simulations"));
  simulationGpu->setObjectName(QStringLiteral("simulationGpu"));
  simulationGpu->setChecked(simulate::gpuAllowed());
  simulationGpu->setToolTip(tr("Simulate solves large models on the GPU when this computer has one"));
  control(generalForm, simulationGpu);
  const auto applySimulationGpu = [simulationGpu] {
    const bool on = simulationGpu->isChecked();
    if (on == simulate::gpuAllowed()) {
      return;
    }
    simulate::setGpuAllowed(on);
    qDebug().noquote() << QStringLiteral("Preferences: GPU for simulation %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(simulationGpu, &QCheckBox::toggled, host, saving(applySimulationGpu));
  } else {
    connect(dialog.get(), &QDialog::accepted, simulationGpu, applySimulationGpu);
  }
  // How a study's supports and loads are drawn (mitcad#6728): lines by
  // default, or lit cones and shafts. Saved when the dialog is accepted, at
  // once in the Settings window; every open window draws them again. No
  // mnemonic: the page's letters are taken.
  auto* simulationGlyphs = new QComboBox;
  simulationGlyphs->setObjectName(QStringLiteral("simulationGlyphs"));
  simulationGlyphs->addItem(tr("Lines"), simulate::glyphStyleId(simulate::GlyphStyle::Lines));
  simulationGlyphs->addItem(tr("Shaded"), simulate::glyphStyleId(simulate::GlyphStyle::Shaded));
  simulationGlyphs->setCurrentIndex(simulationGlyphs->findData(simulate::glyphStyleId(simulate::glyphStyle())));
  simulationGlyphs->setToolTip(tr("Draws a study's supports and loads as lines or as shaded cones and arrows"));
  generalForm->addRow(tr("Simulation Glyphs:"), simulationGlyphs);
  const auto applySimulationGlyphs = [simulationGlyphs] {
    const simulate::GlyphStyle chosen = simulate::glyphStyleFromId(simulationGlyphs->currentData().toString());
    if (simulate::setGlyphStyle(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: simulation glyphs %1").arg(simulate::glyphStyleId(chosen));
    }
  };
  if (window != nullptr) {
    connect(simulationGlyphs, &QComboBox::currentIndexChanged, host, saving(applySimulationGlyphs));
  } else {
    connect(dialog.get(), &QDialog::accepted, simulationGlyphs, applySimulationGlyphs);
  }
  // The Browser's Features folder with the sketches each feature uses under
  // it (mitcad#1699), off by default. Saved when the dialog is accepted, at
  // once in the Settings window; every window's Browser follows at once.
  auto* consumeSketches = new QCheckBox(tr("Show used s&ketches under their features"));
  consumeSketches->setObjectName(QStringLiteral("browserConsumeSketches"));
  consumeSketches->setChecked(browserConsumeSketches());
  consumeSketches->setToolTip(tr("The Browser lists each component's features with the sketches they use"));
  // The design policy's badges on the Browser's component rows
  // (mitcad#4042), off by default, in the same row (General fits a 768 px
  // high screen, mitcad#3334). Saved when the dialog is accepted, at once in
  // the Settings window; every window's Browser follows at once. No
  // mnemonic: the page's letters are taken.
  auto* showDesignPolicy = new QCheckBox(tr("Show design policy in the Browser"));
  showDesignPolicy->setObjectName(QStringLiteral("browserShowDesignPolicy"));
  showDesignPolicy->setChecked(browserShowDesignPolicy());
  showDesignPolicy->setToolTip(
      tr("Each component's row shows its design policy: Hybrid, Component, Assembly or Custom"));
  auto* browserContentsRow = new QHBoxLayout;
  browserContentsRow->addWidget(consumeSketches);
  browserContentsRow->addSpacing(12);
  browserContentsRow->addWidget(showDesignPolicy);
  browserContentsRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box : {consumeSketches, showDesignPolicy}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(generalForm, browserContentsRow);
  const auto applyShowDesignPolicy = [showDesignPolicy] {
    const bool on = showDesignPolicy->isChecked();
    if (on == browserShowDesignPolicy()) {
      return;
    }
    setBrowserShowDesignPolicy(on);
    qDebug().noquote() << QStringLiteral("Preferences: show design policy in the Browser %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(showDesignPolicy, &QCheckBox::toggled, host, saving(applyShowDesignPolicy));
  } else {
    connect(dialog.get(), &QDialog::accepted, showDesignPolicy, applyShowDesignPolicy);
  }
  const auto applyConsumeSketches = [consumeSketches] {
    const bool on = consumeSketches->isChecked();
    if (on == browserConsumeSketches()) {
      return;
    }
    setBrowserConsumeSketches(on);
    qDebug().noquote() << QStringLiteral("Preferences: show used sketches under their features %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(consumeSketches, &QCheckBox::toggled, host, saving(applyConsumeSketches));
  } else {
    connect(dialog.get(), &QDialog::accepted, consumeSketches, applyConsumeSketches);
  }
  // Sketch buttons on the feature rows of the Features folder (mitcad#3199,
  // GitHub mitcad/Mitcad#676), off by default, and the click that opens a
  // sketch from its button (a double-click by default): only while Show used
  // sketches under their features is checked, as the rows they go on are
  // there only then. Saved when the dialog is accepted, at once in the
  // Settings window; every window's Browser follows at once. Alt+U: on
  // Browser and Timeline (mitcad#5812) Alt+B is Browser background's.
  auto* sketchButtons = new QCheckBox(tr("Show sketch b&uttons on feature rows"));
  sketchButtons->setObjectName(QStringLiteral("browserSketchButtons"));
  sketchButtons->setChecked(browserSketchButtons());
  sketchButtons->setToolTip(tr("A button for each sketch a feature uses, on the feature's row, opens the sketch"));
  auto* sketchButtonClick = new QComboBox;
  sketchButtonClick->setObjectName(QStringLiteral("browserSketchButtonClick"));
  sketchButtonClick->addItem(tr("Double-click"), sketchButtonClickId(SketchButtonClick::Double));
  sketchButtonClick->addItem(tr("Single click"), sketchButtonClickId(SketchButtonClick::Single));
  sketchButtonClick->setCurrentIndex(
      std::max(0, sketchButtonClick->findData(sketchButtonClickId(browserSketchButtonClick()))));
  sketchButtonClick->setToolTip(tr("The click on a sketch button that opens its sketch"));
  // The check box and its click in one row (mitcad#3334): in rows of their
  // own they made General the tallest page, and Preferences opened 700
  // pixels high, more than a 1366 x 768 screen shows (the Preferences tests'
  // 1366 x 690). Alt+O still reaches the click through its label.
  auto* sketchButtonClickLabel = new QLabel(tr("&Open a sketch from its button with:"));
  sketchButtonClickLabel->setBuddy(sketchButtonClick);
  auto* sketchButtonsRow = new QHBoxLayout;
  sketchButtonsRow->addWidget(sketchButtons);
  sketchButtonsRow->addSpacing(12);
  sketchButtonsRow->addWidget(sketchButtonClickLabel);
  sketchButtonsRow->addWidget(sketchButtonClick);
  sketchButtonsRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    sketchButtons->ensurePolished();
    sketchButtons->setMinimumWidth(sketchButtons->sizeHint().width() + 8);
  }
  control(generalForm, sketchButtonsRow);
  // The sketch's Show eye after each button (mitcad#7398, GitHub
  // mitcad/Mitcad#2016), off by default: under the buttons' row and, as
  // their click, only while they are on.
  auto* sketchButtonEyes = new QCheckBox(tr("Show sketch &eyes on feature rows"));
  sketchButtonEyes->setObjectName(QStringLiteral("browserSketchButtonEyes"));
  sketchButtonEyes->setChecked(browserSketchButtonEyes());
  sketchButtonEyes->setToolTip(tr("An eye after each sketch button shows or hides the sketch"));
  control(generalForm, sketchButtonEyes);
  const auto enableSketchButtons = [consumeSketches, sketchButtons, sketchButtonClick, sketchButtonEyes] {
    sketchButtons->setEnabled(consumeSketches->isChecked());
    sketchButtonClick->setEnabled(consumeSketches->isChecked() && sketchButtons->isChecked());
    sketchButtonEyes->setEnabled(consumeSketches->isChecked() && sketchButtons->isChecked());
  };
  enableSketchButtons();
  connect(consumeSketches, &QCheckBox::toggled, sketchButtons, enableSketchButtons);
  connect(sketchButtons, &QCheckBox::toggled, sketchButtonClick, enableSketchButtons);
  const auto applySketchButtons = [sketchButtons] {
    const bool on = sketchButtons->isChecked();
    if (on == browserSketchButtons()) {
      return;
    }
    setBrowserSketchButtons(on);
    qDebug().noquote() << QStringLiteral("Preferences: sketch buttons on feature rows %1").arg(onOff(on));
  };
  const auto applySketchButtonClick = [sketchButtonClick] {
    const SketchButtonClick click = sketchButtonClickFromId(sketchButtonClick->currentData().toString());
    if (click == browserSketchButtonClick()) {
      return;
    }
    setBrowserSketchButtonClick(click);
    qDebug().noquote() << QStringLiteral("Preferences: sketch buttons open with %1").arg(sketchButtonClickId(click));
  };
  const auto applySketchButtonEyes = [sketchButtonEyes] {
    const bool on = sketchButtonEyes->isChecked();
    if (on == browserSketchButtonEyes()) {
      return;
    }
    setBrowserSketchButtonEyes(on);
    qDebug().noquote() << QStringLiteral("Preferences: sketch eyes on feature rows %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(sketchButtons, &QCheckBox::toggled, host, saving(applySketchButtons));
    connect(sketchButtonClick, &QComboBox::currentIndexChanged, host, saving(applySketchButtonClick));
    connect(sketchButtonEyes, &QCheckBox::toggled, host, saving(applySketchButtonEyes));
  } else {
    connect(dialog.get(), &QDialog::accepted, sketchButtons, applySketchButtons);
    connect(dialog.get(), &QDialog::accepted, sketchButtonClick, applySketchButtonClick);
    connect(dialog.get(), &QDialog::accepted, sketchButtonEyes, applySketchButtonEyes);
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  // The native macOS interface (mitcad#1056): Qt is the default; the AppKit
  // frontend is an opt-in for the next starts (--ui overrides it for a
  // run). Saved as it is changed in the Settings window. Alt+E: on
  // Appearance (mitcad#5812) Alt+N is Icon size's.
  auto* nativeInterface = new QCheckBox(tr("Native macOS interfac&e (experimental)"));
  nativeInterface->setObjectName(QStringLiteral("nativeMacInterface"));
  nativeInterface->setChecked(nativeUiPreference());
  nativeInterface->setToolTip(tr("Start MitCad with an interface built from the windows and controls of macOS"));
  control(generalForm, nativeInterface);
  auto* nativeInterfaceNote = new QLabel(tr("Takes effect when MitCad starts again."));
  nativeInterfaceNote->setObjectName(QStringLiteral("nativeMacInterfaceNote"));
  setRoleStyleSheet(nativeInterfaceNote, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6413)
  control(generalForm, nativeInterfaceNote);
  const auto applyNativeInterface = [nativeInterface] {
    const bool on = nativeInterface->isChecked();
    if (on == nativeUiPreference()) {
      return;
    }
    setNativeUiPreference(on);
    qDebug().noquote() << QStringLiteral("Preferences: native macOS interface %1 (at the next start)").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(nativeInterface, &QCheckBox::toggled, host, saving(applyNativeInterface));
  } else {
    connect(dialog.get(), &QDialog::accepted, nativeInterface, applyNativeInterface);
  }
#endif
  groups.insert(QStringLiteral("general"), generalBox);
  // Automatic updates (mitcad#9). Check for Updates… (mitcad#3838): the
  // application's manual check on the channel the page shows, its result on
  // the page, Preferences staying open.
  auto* updatesBox =
      new UpdatePreferencesBox([](UpdateSettings::Channel channel) { UpdateController::application().checkNow(channel); },
                               &UpdateController::application().row());
  groups.insert(QStringLiteral("updates"), updatesBox);
  // Computed results in memory and on disk (P7d).
  auto* cacheBox = new CachePreferencesBox([this] {
    if (showDiagnostics) {
      showDiagnostics();
    }
  });
  groups.insert(QStringLiteral("cache"), cacheBox);
  // The slicer 3D Print starts (mitcad#13).
  auto* slicerBox = new SlicerPreferencesBox;
  groups.insert(QStringLiteral("print"), slicerBox);
  // Cloud projects: the git program, the default author, checks and pushes,
  // live updates (P12 remote, mitcad#89).
  auto* remoteBox = new RemotePreferencesBox;
  groups.insert(QStringLiteral("cloud"), remoteBox);
  // MitCad Cloud (mitcad#2322): connecting and signing out act at once.
  // Its page and the MitCad links' only where MitCad Cloud is available
  // (mitcad#2988, preferencePages()).
  CloudPreferencesBox* mitcadCloudBox = nullptr;
  LinkPreferencesBox* linksBox = nullptr;
  SyncPreferencesBox* syncBox = nullptr;
  // Preferences closed as OK closes it, the synced settings applied, then
  // shown again on Sync (set below for the dialog and the window). What OK
  // stores of settings nobody changed goes again (`storedBefore`,
  // mitcad#6355).
  const auto applySynced = std::make_shared<std::function<void()>>();
  const QStringList storedBefore = SettingsSync::storedKeys();
  if (cloudAvailable()) {
    CloudPreferencesBox::Host cloudHost;
    cloudHost.account = cloudAccount;
    cloudHost.turnOn = cloudTurnOn;
    cloudHost.turnOff = cloudTurnOff;
    mitcadCloudBox = new CloudPreferencesBox(std::move(cloudHost));
    connect(this, &ViewController::cloudAccountChanged, mitcadCloudBox, &CloudPreferencesBox::accountChanged);
    groups.insert(QStringLiteral("mitcad_cloud"), mitcadCloudBox);
    // Sync (mitcad#1959): its choices act at once.
    SyncPreferencesBox::Host syncHost;
    syncHost.signIn = cloudTurnOn;
    syncHost.manageOnWeb = cloudManageSync;
    syncHost.applyNow = [applySynced] {
      if (*applySynced) {
        (*applySynced)();
      }
    };
    syncBox = new SyncPreferencesBox(std::move(syncHost));
    groups.insert(QStringLiteral("sync"), syncBox);
    // MitCad links (mitcad#2403): each box saves at once.
    linksBox = new LinkPreferencesBox;
    groups.insert(QStringLiteral("links"), linksBox);
    // Make This MitCad Open Links' result in the status bar (mitcad#2450).
    connect(linksBox, &LinkPreferencesBox::schemeMessage, this, [this](const QString& text, bool error) {
      m_host.showStatus(text, error ? NoticeLevel::Error : NoticeLevel::Success);
    });
  }
  // Diagnostics (mitcad#269): the debug log, switched on or off at once.
  QWidget* diagnosticsBox = section(tr("Diagnostics"));
  auto* diagnosticsForm = new QFormLayout(diagnosticsBox);
  auto* debugLog = new QCheckBox(tr("&Write a debug log"));
  debugLog->setObjectName(QStringLiteral("debugLog"));
  debugLog->setChecked(DebugLog::instance().running());
  debugLog->setToolTip(tr("Writes a log of what MitCad does; it may hold file paths, design and entity names, not what "
                          "you type"));
  control(diagnosticsForm, debugLog);
  // The frame rate in the corner of every open 3D view (mitcad#7962).
  auto* frameRate = new QCheckBox(tr("Show &frame rate"));
  frameRate->setObjectName(QStringLiteral("showFrameRate"));
  frameRate->setChecked(frameRateShown());
  frameRate->setToolTip(tr("How many frames a second the 3D view draws, a frame's time and MitCad's part, in the "
                           "view's corner"));
  control(diagnosticsForm, frameRate);
  auto* logFolderPath = new QLineEdit(QDir::toNativeSeparators(DebugLog::instance().folder()));
  logFolderPath->setReadOnly(true);
  if (window != nullptr) {
    logFolderPath->setMinimumWidth(240);
  }
  auto* openLogFolder = new QPushButton(tr("Open Log Folder"));
  connect(openLogFolder, &QPushButton::clicked, host, [this] {
    if (QAction* open = m_registry.action(QStringLiteral("help.open_log_folder"))) {
      open->trigger();
    }
  });
  auto* logFolderRow = new QHBoxLayout;
  logFolderRow->addWidget(logFolderPath, 1);
  logFolderRow->addWidget(openLogFolder);
  diagnosticsForm->addRow(tr("Log folder:"), logFolderRow);
  auto* logPrivacy = new QLabel(tr("Logs stay on this computer until you attach one to a problem report."));
  logPrivacy->setWordWrap(true);
  control(diagnosticsForm, logPrivacy);
  groups.insert(QStringLiteral("diagnostics"), diagnosticsBox);
  // What the switch was when the window opened or last applied: a change
  // starts or stops the log and is saved; the log of a run started with
  // --debug-log stays a run's unless the switch is changed.
  const auto debugLogApplied = std::make_shared<bool>(debugLog->isChecked());
  // Texture folders for Edit Appearances (mitcad#315).
  auto* texturesBox = new TexturePreferencesBox;
  groups.insert(QStringLiteral("textures"), texturesBox);
  // Folders for MCP agents (mitcad#402).
  auto* agentsBox = new mcp::AgentPreferencesBox;
  connect(agentsBox, &mcp::AgentPreferencesBox::connectRequested, host, [this] {
    if (auto* action = m_registry.action(QStringLiteral("help.connect_assistant"))) action->trigger();
  });
  // The chat panel's settings below them (mitcad#947).
  auto* chatBox = new agent::ChatPreferencesBox;
  auto* agentsPage = new QWidget;
  auto* agentsColumn = new QVBoxLayout(agentsPage);
  agentsColumn->setContentsMargins(0, 0, 0, 0);
  agentsColumn->addWidget(agentsBox, 1);
  agentsColumn->addWidget(chatBox);
  // Comments for AI agents (mitcad#1119): whether an agent may resolve
  // them itself (the MCP bridge refuses its resolve_comment otherwise).
  // Saved when the dialog is accepted, at once in the Settings window.
  QWidget* commentsBox = section(tr("To-dos and pages"));
  auto* commentsForm = new QFormLayout(commentsBox);
  auto* agentsResolve = new QCheckBox(tr("A&gents may mark to-dos done"));
  agentsResolve->setObjectName(QStringLiteral("agentsMayResolveComments"));
  agentsResolve->setChecked(agentsMayResolveComments());
  agentsResolve->setToolTip(tr("Lets an AI agent mark a to-do Done itself, not only To check"));
  control(commentsForm, agentsResolve);
  // Share what I write with AI assistants (mitcad#8137): the user's alone,
  // no agent's click or key turns it on (notebook/NotebookSharing.hpp).
  auto* agentsShare = new QCheckBox(tr("S&hare what I write with AI assistants"));
  agentsShare->setObjectName(QStringLiteral("agentsShareWhatIWrite"));
  agentsShare->setChecked(agent::sharesWhatIWrite());
  agentsShare->setToolTip(tr("Approves what you write in to-dos and pages here as it is saved; others' texts wait for "
                             "your review"));
  agent::markUserOnly(agentsShare, QStringLiteral("Only the user decides what AI assistants may read."));
  control(commentsForm, agentsShare);
  const auto applyAgentsShare = [agentsShare] {
    const bool on = agentsShare->isChecked();
    if (on == agent::sharesWhatIWrite()) {
      return;
    }
    agent::saveSharesWhatIWrite(on);
    qInfo().noquote() << QStringLiteral("Preferences: share what I write %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(agentsShare, &QCheckBox::toggled, host, saving(applyAgentsShare));
  } else {
    connect(dialog.get(), &QDialog::accepted, agentsShare, applyAgentsShare);
  }
  const auto applyAgentsResolve = [agentsResolve] {
    const bool on = agentsResolve->isChecked();
    if (on == agentsMayResolveComments()) {
      return;
    }
    saveAgentsMayResolveComments(on);
    qDebug().noquote() << QStringLiteral("Preferences: agents may resolve comments %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(agentsResolve, &QCheckBox::toggled, host, saving(applyAgentsResolve));
  } else {
    connect(dialog.get(), &QDialog::accepted, agentsResolve, applyAgentsResolve);
  }
  agentsColumn->addWidget(commentsBox);
  // The print libraries for AI agents (mitcad#2224): whether an agent may
  // read My library and the project's library, choose an item for the
  // design and create, edit, delete or save items there (the MCP bridge
  // refuses those calls otherwise). Saved when the dialog is accepted, at
  // once in the Settings window.
  QWidget* librariesBox = section(tr("Print libraries"));
  auto* librariesForm = new QFormLayout(librariesBox);
  auto* agentsLibraries = new QCheckBox(tr("Agents may use my &print libraries"));
  agentsLibraries->setObjectName(QStringLiteral("agentsMayUsePrintLibraries"));
  agentsLibraries->setChecked(mcp::agentsMayUsePrintLibraries());
  agentsLibraries->setToolTip(
      tr("Lets an AI agent read and change My library and the project's library of materials and profiles"));
  control(librariesForm, agentsLibraries);
  const auto applyAgentsLibraries = [agentsLibraries] {
    const bool on = agentsLibraries->isChecked();
    if (on == mcp::agentsMayUsePrintLibraries()) {
      return;
    }
    mcp::saveAgentsMayUsePrintLibraries(on);
    qDebug().noquote() << QStringLiteral("Preferences: agents may use print libraries %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(agentsLibraries, &QCheckBox::toggled, host, saving(applyAgentsLibraries));
  } else {
    connect(dialog.get(), &QDialog::accepted, agentsLibraries, applyAgentsLibraries);
  }
  agentsColumn->addWidget(librariesBox);
  // The chat's API endpoints make the page taller than a 1366 x 768 screen
  // shows: it scrolls instead of growing the window. In the dialog the page's
  // own scroll area does that, and knows the width its rows need
  // (mitcad#8166).
  if (window != nullptr) {
    auto* agentsScroll = new QScrollArea;
    agentsScroll->setObjectName(QStringLiteral("agentsPageScroll"));
    agentsScroll->setWidgetResizable(true);
    agentsScroll->setFrameShape(QFrame::NoFrame);
    agentsScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    agentsScroll->setWidget(agentsPage);
    groups.insert(QStringLiteral("agents"), agentsScroll);
  } else {
    groups.insert(QStringLiteral("agents"), agentsPage);
  }
  // Font folders for sketch text (mitcad#473).
  auto* fontsBox = new sketch::FontPreferencesBox;
  groups.insert(QStringLiteral("fonts"), fontsBox);
  // Sketch (mitcad#860): the first dimension of a sketch drawn out of
  // proportion scales the whole sketch to it. Saved when the dialog is
  // accepted, at once in the Settings window.
  QWidget* sketchBox = section(tr("Sketch"));
  auto* sketchForm = new QFormLayout(sketchBox);
  auto* firstDimensionScale = new QCheckBox(tr("&Scale the sketch to its first dimension"));
  firstDimensionScale->setObjectName(QStringLiteral("scaleToFirstDimension"));
  firstDimensionScale->setChecked(sketch::scaleToFirstDimension());
  firstDimensionScale->setToolTip(
      tr("A sketch's first length dimension scales the whole sketch so that it holds"));
  control(sketchForm, firstDimensionScale);
  const auto applyScaleToFirstDimension = [firstDimensionScale] {
    const bool on = firstDimensionScale->isChecked();
    if (on == sketch::scaleToFirstDimension()) {
      return;
    }
    sketch::saveScaleToFirstDimension(on);
    qDebug().noquote() << QStringLiteral("Preferences: scale the sketch to its first dimension %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(firstDimensionScale, &QCheckBox::toggled, host, saving(applyScaleToFirstDimension));
  } else {
    connect(dialog.get(), &QDialog::accepted, firstDimensionScale, applyScaleToFirstDimension);
  }
  // Click adds to the selection in sketches (mitcad#1403), off by default:
  // a plain click adds or removes as Ctrl+click does.
  auto* clickAdds = new QCheckBox(tr("Click &adds to the selection in sketches"));
  clickAdds->setObjectName(QStringLiteral("clickAddsToSelection"));
  clickAdds->setChecked(sketch::clickAddsToSelection());
  //: %1 a key's name: "Esc or empty space clears it".
  clickAdds->setToolTip(tr("A click adds to the selection or removes from it; %1 or empty space clears it")
                            .arg(QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  control(sketchForm, clickAdds);
  const auto applyClickAdds = [clickAdds] {
    const bool on = clickAdds->isChecked();
    if (on == sketch::clickAddsToSelection()) {
      return;
    }
    sketch::saveClickAddsToSelection(on);
    qDebug().noquote() << QStringLiteral("Preferences: click adds to the selection in sketches %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(clickAdds, &QCheckBox::toggled, host, saving(applyClickAdds));
  } else {
    connect(dialog.get(), &QDialog::accepted, clickAdds, applyClickAdds);
  }
  // Keep the selection after a constraint (mitcad#4537, GitHub
  // mitcad/Mitcad#1543), on by default: the same saved setting as the
  // Sketch Palette's Keep Selection, which follows a change here at once
  // (keepSelectionChanged), as this box follows the palette's while the
  // Settings window is open. Every letter of its label is taken on this
  // page, so it has no mnemonic (docs/ui-conventions.md, Mnemonics).
  auto* keepSelection = new QCheckBox(tr("Keep the selection after a constraint"));
  keepSelection->setObjectName(QStringLiteral("keepSelectionAfterConstraint"));
  keepSelection->setChecked(sketch::keepSelectionAfterConstraint());
  followCommandKeys(m_registry, QStringLiteral("sketch.construction"), keepSelection,
                    [this, keepSelection] { keepSelection->setToolTip(keepSelectionTooltip(m_registry)); });
  control(sketchForm, keepSelection);
  const auto applyKeepSelection = [keepSelection] {
    const bool on = keepSelection->isChecked();
    if (on == sketch::keepSelectionAfterConstraint()) {
      return;
    }
    sketch::saveKeepSelectionAfterConstraint(on);
    qDebug().noquote() << QStringLiteral("Preferences: keep the selection after a constraint %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(keepSelection, &QCheckBox::toggled, host, saving(applyKeepSelection));
  } else {
    connect(dialog.get(), &QDialog::accepted, keepSelection, applyKeepSelection);
  }
  connect(&sketch::SketchPreferenceNotifier::instance(), &sketch::SketchPreferenceNotifier::keepSelectionChanged,
          keepSelection, [keepSelection](bool on) {
            const QSignalBlocker block(keepSelection);
            keepSelection->setChecked(on);
          });
  // Esc leaves an unchanged sketch (mitcad#1623), off by default: Esc with
  // nothing else to cancel leaves a sketch nothing was changed in.
  auto* escLeaves = new QCheckBox(tr("Esc &leaves an unchanged sketch"));
  escLeaves->setObjectName(QStringLiteral("escLeavesUnchangedSketch"));
  escLeaves->setChecked(sketch::escLeavesUnchangedSketch());
  escLeaves->setToolTip(
      tr("Esc with nothing else to cancel leaves a sketch you did not change; a new empty one is removed"));
  control(sketchForm, escLeaves);
  const auto applyEscLeaves = [escLeaves] {
    const bool on = escLeaves->isChecked();
    if (on == sketch::escLeavesUnchangedSketch()) {
      return;
    }
    sketch::saveEscLeavesUnchangedSketch(on);
    qDebug().noquote() << QStringLiteral("Preferences: Esc leaves an unchanged sketch %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(escLeaves, &QCheckBox::toggled, host, saving(applyEscLeaves));
  } else {
    connect(dialog.get(), &QDialog::accepted, escLeaves, applyEscLeaves);
  }
  // Show profiles when a sketch opens (mitcad#1670), on by default: each
  // sketch opens with the palette's Show profiles as this says.
  auto* profilesOnOpen = new QCheckBox(tr("Show &profiles when a sketch opens"));
  profilesOnOpen->setObjectName(QStringLiteral("showProfilesOnOpen"));
  profilesOnOpen->setChecked(sketch::showProfilesOnOpen());
  profilesOnOpen->setToolTip(
      tr("Sketches open with their closed regions shaded, as the palette's Show profiles does"));
  control(sketchForm, profilesOnOpen);
  const auto applyShowProfilesOnOpen = [profilesOnOpen] {
    const bool on = profilesOnOpen->isChecked();
    if (on == sketch::showProfilesOnOpen()) {
      return;
    }
    sketch::saveShowProfilesOnOpen(on);
    qDebug().noquote() << QStringLiteral("Preferences: show profiles when a sketch opens %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(profilesOnOpen, &QCheckBox::toggled, host, saving(applyShowProfilesOnOpen));
  } else {
    connect(dialog.get(), &QDialog::accepted, profilesOnOpen, applyShowProfilesOnOpen);
  }
  // Profile fill (mitcad#4496, GitHub mitcad/Mitcad#1507), beside Show
  // profiles when a sketch opens: the colour and the opacity every sketch's
  // regions are filled with, the finished sketches' in the design and the
  // edited one's. No colour of its own by default (no
  // sketch/profileFillColor key): the button shows the ProfileFill role's
  // until one is chosen; Restore Defaults takes it away again. Opacity 0 to
  // 60 %, 40 % by default (as before); 0 % draws the outlines only. Every
  // window follows at once (ProfileFillLookNotifier). Saved when the dialog
  // is accepted, at once in the Settings window. No mnemonic for the colour:
  // no letter of its label is free on this page.
  const ProfileFillLook savedFill = savedProfileFillLook();
  const auto chosenFillColor = std::make_shared<std::optional<QColor>>(savedFill.color);
  auto* fillColorButton = new QPushButton;
  fillColorButton->setObjectName(QStringLiteral("profileFillColor"));
  fillColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  fillColorButton->setToolTip(tr("The color every sketch's closed regions are filled with in the view"));
  const auto showFillColor = [fillColorButton, chosenFillColor] {
    const QColor shown = chosenFillColor->value_or(defaultProfileFillColor());
    fillColorButton->setIcon(swatchIcon(shown));
    fillColorButton->setText(shown.name());
  };
  showFillColor();
  auto* fillOpacity = new QSpinBox;
  fillOpacity->setObjectName(QStringLiteral("profileFillOpacity"));
  fillOpacity->setRange(kMinProfileFillOpacity, kMaxProfileFillOpacity);
  fillOpacity->setSingleStep(5);
  fillOpacity->setSuffix(tr(" %"));
  fillOpacity->setValue(savedFill.opacity);
  fillOpacity->setToolTip(tr("How strongly the regions are filled; at 0 % only their outlines show"));
  auto* fillColorLabel = new QLabel(tr("Profile fill:"));
  fillColorLabel->setBuddy(fillColorButton);
  auto* fillOpacityLabel = new QLabel(tr("Opacit&y:"));
  fillOpacityLabel->setBuddy(fillOpacity);
  auto* fillRow = new QHBoxLayout;
  fillRow->addWidget(fillColorButton);
  fillRow->addSpacing(12);
  fillRow->addWidget(fillOpacityLabel);
  fillRow->addWidget(fillOpacity);
  fillRow->addStretch(1);
  sketchForm->addRow(fillColorLabel, fillRow);
  const auto applyProfileFill = [chosenFillColor, fillOpacity] {
    ProfileFillLook chosen;
    chosen.color = *chosenFillColor;
    chosen.opacity = fillOpacity->value();
    if (saveProfileFillLook(chosen)) {
      // "Preferences: profile fill color #202020, opacity 10 %".
      qDebug().noquote() << QStringLiteral("Preferences: profile fill %1").arg(chosen.describe());
    }
  };
  const QString fillColorTitle = tr("Profile Fill Color");
  connect(fillColorButton, &QPushButton::clicked, host,
          [host, chosenFillColor, showFillColor, applyProfileFill, saved, fillColorTitle,
           live = window != nullptr] {
            const QColor picked =
                dialogColor(chosenFillColor->value_or(defaultProfileFillColor()), host, fillColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenFillColor = QColor(picked.rgb()); // opaque
            showFillColor();
            qDebug().noquote() << QStringLiteral("Preferences profile fill color chosen: %1")
                                      .arg((*chosenFillColor)->name());
            if (live) {
              applyProfileFill();
              saved();
            }
          });
  if (window != nullptr) {
    connect(fillOpacity, &QSpinBox::valueChanged, host, saving(applyProfileFill));
  } else {
    connect(dialog.get(), &QDialog::accepted, fillOpacity, applyProfileFill);
  }
  // Project the face's edges into a sketch on a face (mitcad#2051), on by
  // default: Create Sketch on a planar face starts with the face's outline.
  auto* projectFace = new QCheckBox(tr("Project the face's &edges into a sketch on a face"));
  projectFace->setObjectName(QStringLiteral("projectFaceOnCreate"));
  projectFace->setChecked(sketch::projectFaceOnCreate());
  projectFace->setToolTip(tr("A new sketch on a planar face starts with the face's outline, linked to the face"));
  control(sketchForm, projectFace);
  const auto applyProjectFace = [projectFace] {
    const bool on = projectFace->isChecked();
    if (on == sketch::projectFaceOnCreate()) {
      return;
    }
    sketch::saveProjectFaceOnCreate(on);
    qDebug().noquote() << QStringLiteral("Preferences: project the face's edges into a sketch on a face %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(projectFace, &QCheckBox::toggled, host, saving(applyProjectFace));
  } else {
    connect(dialog.get(), &QDialog::accepted, projectFace, applyProjectFace);
  }
  // Project's panel shows the same setting (mitcad#4700, GitHub
  // mitcad/Mitcad#1617): a change saved there shows here while this is
  // open (projectFaceChanged), as the panel follows this box.
  connect(&sketch::SketchPreferenceNotifier::instance(), &sketch::SketchPreferenceNotifier::projectFaceChanged,
          projectFace, [projectFace](bool on) {
            const QSignalBlocker block(projectFace);
            projectFace->setChecked(on);
          });
  // Hide planes while sketching (mitcad#3315, GitHub mitcad/Mitcad#1118), on
  // by default: a 2D sketch leaves out the origin's and the construction
  // planes' squares; an open sketch follows at once (hidePlanesChanged).
  auto* hidePlanes = new QCheckBox(tr("Hide pla&nes while sketching"));
  hidePlanes->setObjectName(QStringLiteral("hidePlanesWhileSketching"));
  hidePlanes->setChecked(sketch::hidePlanesWhileSketching());
  hidePlanes->setToolTip(
      tr("A sketch being edited hides the origin and construction planes; axes and points stay"));
  control(sketchForm, hidePlanes);
  const auto applyHidePlanes = [hidePlanes] {
    const bool on = hidePlanes->isChecked();
    if (on == sketch::hidePlanesWhileSketching()) {
      return;
    }
    sketch::saveHidePlanesWhileSketching(on);
    qDebug().noquote() << QStringLiteral("Preferences: hide planes while sketching %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(hidePlanes, &QCheckBox::toggled, host, saving(applyHidePlanes));
  } else {
    connect(dialog.get(), &QDialog::accepted, hidePlanes, applyHidePlanes);
  }
  // Hide a sketch when a feature uses it (mitcad#2393; a choice since
  // mitcad#3414, GitHub mitcad/Mitcad#1145), All features by default: None
  // keeps a shown sketch shown when a feature starts to use it,
  // Non-construction features while only construction features (Helix
  // Curve, Plane Along Path, ...) use it.
  auto* hideUsed = new QComboBox;
  hideUsed->setObjectName(QStringLiteral("hideUsedSketches"));
  hideUsed->addItem(tr("None"), sketch::usedSketchHidingId(sketch::UsedSketchHiding::None));
  hideUsed->addItem(tr("All features"), sketch::usedSketchHidingId(sketch::UsedSketchHiding::All));
  hideUsed->addItem(tr("Non-construction features"),
                    sketch::usedSketchHidingId(sketch::UsedSketchHiding::NonConstruction));
  hideUsed->setCurrentIndex(
      std::max(0, hideUsed->findData(sketch::usedSketchHidingId(sketch::usedSketchHiding()))));
  hideUsed->setToolTip(
      tr("Which features hide a shown sketch when they first use it; Helix Curve and planes are construction"));
  sketchForm->addRow(tr("&Hide a sketch when a feature uses it:"), hideUsed);
  const auto applyHideUsed = [hideUsed] {
    const sketch::UsedSketchHiding chosen = sketch::usedSketchHidingOf(hideUsed->currentData().toString());
    if (chosen == sketch::usedSketchHiding()) {
      return;
    }
    sketch::saveUsedSketchHiding(chosen);
    qDebug().noquote() << QStringLiteral("Preferences: hide a sketch when a feature uses it %1")
                              .arg(sketch::usedSketchHidingId(chosen));
  };
  if (window != nullptr) {
    connect(hideUsed, &QComboBox::currentIndexChanged, host, saving(applyHideUsed));
  } else {
    connect(dialog.get(), &QDialog::accepted, hideUsed, applyHideUsed);
  }
  // Hide construction geometry of finished sketches (mitcad#5841, GitHub
  // mitcad/Mitcad#1835), off by default: on, the shown sketches that are
  // not edited leave their construction curves out of the view, except
  // while a command's input takes sketch curves; every window draws its
  // sketches again at once (finishedConstructionChanged). Every letter of
  // its label is taken on this page, so it has no mnemonic
  // (docs/ui-conventions.md, Mnemonics).
  auto* hideConstruction = new QCheckBox(tr("Hide construction geometry of finished sketches"));
  hideConstruction->setObjectName(QStringLiteral("hideFinishedConstruction"));
  hideConstruction->setChecked(sketch::hideFinishedConstruction());
  hideConstruction->setToolTip(
      tr("Finished sketches hide their construction curves; a command that picks sketch curves shows them"));
  control(sketchForm, hideConstruction);
  const auto applyHideConstruction = [hideConstruction] {
    const bool on = hideConstruction->isChecked();
    if (on == sketch::hideFinishedConstruction()) {
      return;
    }
    sketch::saveHideFinishedConstruction(on);
    qDebug().noquote() << QStringLiteral("Preferences: hide construction geometry of finished sketches %1")
                              .arg(onOff(on));
  };
  if (window != nullptr) {
    connect(hideConstruction, &QCheckBox::toggled, host, saving(applyHideConstruction));
  } else {
    connect(dialog.get(), &QDialog::accepted, hideConstruction, applyHideConstruction);
  }
  // Look at the sketch plane when a sketch opens (mitcad#5163, GitHub
  // mitcad/Mitcad#1687), on by default: off, Create Sketch and Edit Sketch
  // of a 2D sketch keep the view the user had (a plane seen nearly edge-on
  // still turns). Every letter of its label is taken on this page, so it has
  // no mnemonic (docs/ui-conventions.md, Mnemonics).
  auto* lookAtOnOpen = new QCheckBox(tr("Look at the sketch plane when a sketch opens"));
  lookAtOnOpen->setObjectName(QStringLiteral("lookAtSketchOnOpen"));
  lookAtOnOpen->setChecked(sketch::lookAtOnOpen());
  lookAtOnOpen->setToolTip(tr("Off, a new or edited sketch opens in the view you had; Look At still turns"));
  control(sketchForm, lookAtOnOpen);
  const auto applyLookAtOnOpen = [lookAtOnOpen] {
    const bool on = lookAtOnOpen->isChecked();
    if (on == sketch::lookAtOnOpen()) {
      return;
    }
    sketch::saveLookAtOnOpen(on);
    qDebug().noquote() << QStringLiteral("Preferences: look at the sketch plane when a sketch opens %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(lookAtOnOpen, &QCheckBox::toggled, host, saving(applyLookAtOnOpen));
  } else {
    connect(dialog.get(), &QDialog::accepted, lookAtOnOpen, applyLookAtOnOpen);
  }
  // Apply Fit on sketch edit (mitcad#3214, GitHub mitcad/Mitcad#793), off by
  // default: Edit Sketch on an existing 2D sketch frames the view as Fit
  // does, zoomed by Fit zoom (100 %: the fit as it is), which is enabled
  // while this check box or the one below is on and keeps its value while
  // both are off.
  auto* fitOnEdit = new QCheckBox(tr("Apply &Fit on sketch edit"));
  fitOnEdit->setObjectName(QStringLiteral("fitOnSketchEdit"));
  fitOnEdit->setChecked(sketch::fitOnEdit());
  fitOnEdit->setToolTip(tr("Edit Sketch frames the sketch as Fit does, zoomed by Fit zoom"));
  control(sketchForm, fitOnEdit);
  // Apply Fit on sketch creation (mitcad#8197), off by default: a new 2D
  // sketch opens framed the same way, a choice of its own beside the one for
  // Edit Sketch. Every letter of its label is taken on this page, so it has
  // no mnemonic (docs/ui-conventions.md, Mnemonics).
  auto* fitOnCreate = new QCheckBox(tr("Apply Fit on sketch creation"));
  fitOnCreate->setObjectName(QStringLiteral("fitOnSketchCreation"));
  fitOnCreate->setChecked(sketch::fitOnCreate());
  fitOnCreate->setToolTip(tr("Create Sketch frames what is shown as Fit does, zoomed by Fit zoom"));
  control(sketchForm, fitOnCreate);
  auto* fitZoom = new QSpinBox;
  fitZoom->setObjectName(QStringLiteral("sketchFitZoom"));
  fitZoom->setRange(sketch::kMinFitZoom, sketch::kMaxFitZoom);
  fitZoom->setSingleStep(25);
  fitZoom->setSuffix(tr(" %"));
  fitZoom->setValue(sketch::fitZoom());
  // A zoom that the organization's profile locks stays disabled.
  const auto enableFitZoom = [fitOnEdit, fitOnCreate, fitZoom] {
    fitZoom->setEnabled((fitOnEdit->isChecked() || fitOnCreate->isChecked()) &&
                        !(cloudAvailable() &&
                          settingLocked(QStringLiteral("sketch/fitZoom"), SettingsSync::instance().locks())));
  };
  enableFitZoom();
  fitZoom->setToolTip(tr("100 % is Fit's view; less shows more around the sketch, more zooms in"));
  connect(fitOnEdit, &QCheckBox::toggled, fitZoom, enableFitZoom);
  connect(fitOnCreate, &QCheckBox::toggled, fitZoom, enableFitZoom);
  sketchForm->addRow(tr("Fit &zoom:"), fitZoom);
  const auto applyFitOnEdit = [fitOnEdit] {
    const bool on = fitOnEdit->isChecked();
    if (on == sketch::fitOnEdit()) {
      return;
    }
    sketch::saveFitOnEdit(on);
    qDebug().noquote() << QStringLiteral("Preferences: apply Fit on sketch edit %1").arg(onOff(on));
  };
  const auto applyFitOnCreate = [fitOnCreate] {
    const bool on = fitOnCreate->isChecked();
    if (on == sketch::fitOnCreate()) {
      return;
    }
    sketch::saveFitOnCreate(on);
    qDebug().noquote() << QStringLiteral("Preferences: apply Fit on sketch creation %1").arg(onOff(on));
  };
  const auto applyFitZoom = [fitZoom] {
    const int percent = fitZoom->value();
    if (percent == sketch::fitZoom()) {
      return;
    }
    sketch::saveFitZoom(percent);
    qDebug().noquote() << QStringLiteral("Preferences: fit zoom %1%").arg(percent);
  };
  if (window != nullptr) {
    connect(fitOnEdit, &QCheckBox::toggled, host, saving(applyFitOnEdit));
    connect(fitOnCreate, &QCheckBox::toggled, host, saving(applyFitOnCreate));
    connect(fitZoom, &QSpinBox::valueChanged, host, saving(applyFitZoom));
  } else {
    connect(dialog.get(), &QDialog::accepted, fitOnEdit, applyFitOnEdit);
    connect(dialog.get(), &QDialog::accepted, fitOnCreate, applyFitOnCreate);
    connect(dialog.get(), &QDialog::accepted, fitZoom, applyFitZoom);
  }
  // Circle and arc dimensions (mitcad#3213, GitHub mitcad/Mitcad#792): what
  // Sketch Dimension makes of one circle or arc picked by itself. Auto, the
  // default, gives a circle and a slot's end arc (the slot's width,
  // mitcad#5479) a diameter and any other arc a radius.
  auto* circleDimension = new QComboBox;
  circleDimension->setObjectName(QStringLiteral("sketchCircleDimension"));
  circleDimension->addItem(tr("Auto: diameter for circles and slot ends, radius for arcs"),
                           sketch::circleDimensionId(sketch::CircleDimension::Auto));
  circleDimension->addItem(tr("Radius"), sketch::circleDimensionId(sketch::CircleDimension::Radius));
  circleDimension->addItem(tr("Diameter"), sketch::circleDimensionId(sketch::CircleDimension::Diameter));
  circleDimension->setCurrentIndex(
      std::max(0, circleDimension->findData(sketch::circleDimensionId(sketch::circleDimension()))));
  circleDimension->setToolTip(
      tr("What a new dimension of a circle or arc picked by itself measures; one placement can differ"));
  sketchForm->addRow(tr("Circle and arc &dimensions:"), circleDimension);
  const auto applyCircleDimension = [circleDimension] {
    const sketch::CircleDimension chosen = sketch::circleDimensionOf(circleDimension->currentData().toString());
    if (chosen == sketch::circleDimension()) {
      return;
    }
    sketch::saveCircleDimension(chosen);
    qDebug().noquote() << QStringLiteral("Preferences: circle and arc dimensions %1")
                              .arg(sketch::circleDimensionId(chosen));
  };
  if (window != nullptr) {
    connect(circleDimension, &QComboBox::currentIndexChanged, host, saving(applyCircleDimension));
  } else {
    connect(dialog.get(), &QDialog::accepted, circleDimension, applyCircleDimension);
  }
  // Dimension text (mitcad#231; here since mitcad#5804, the Sketch
  // Palette's row before): what a sketch dimension shows. Every open
  // sketch follows a saved change at once (dimensionTextChanged). No
  // mnemonic: its letters are taken on this page.
  auto* dimensionText = new QComboBox;
  dimensionText->setObjectName(QStringLiteral("sketchDimensionText"));
  dimensionText->addItem(tr("Value"), sketch::dimensionTextId(sketch::DimensionTextChoice::Value));
  dimensionText->addItem(tr("Name"), sketch::dimensionTextId(sketch::DimensionTextChoice::Name));
  dimensionText->addItem(tr("Name = value"), sketch::dimensionTextId(sketch::DimensionTextChoice::NameValue));
  dimensionText->setCurrentIndex(std::max(0, dimensionText->findData(sketch::dimensionTextId(sketch::dimensionText()))));
  dimensionText->setToolTip(tr("What a dimension shows: its value, its parameter's name, like d3, or both"));
  // The Windows session 0 test uses the wheel to choose it because its
  // popups close at once (ui-windows-lib.ps1), as it did on the palette.
  if (qEnvironmentVariableIntValue("MITCAD_TEST_WHEEL_CHOOSES") == 1) {
    Application::keepFieldWheelHandling(*dimensionText);
  }
  sketchForm->addRow(tr("Dimension text:"), dimensionText);
  const auto applyDimensionText = [dimensionText] {
    const sketch::DimensionTextChoice chosen = sketch::dimensionTextOf(dimensionText->currentData().toString());
    if (chosen == sketch::dimensionText()) {
      return;
    }
    sketch::saveDimensionText(chosen);
    qDebug().noquote() << QStringLiteral("Preferences: dimension text %1").arg(sketch::dimensionTextId(chosen));
  };
  if (window != nullptr) {
    connect(dimensionText, &QComboBox::currentIndexChanged, host, saving(applyDimensionText));
  } else {
    connect(dialog.get(), &QDialog::accepted, dimensionText, applyDimensionText);
  }
  connect(&sketch::SketchPreferenceNotifier::instance(), &sketch::SketchPreferenceNotifier::dimensionTextChanged,
          dimensionText, [dimensionText] {
            const QSignalBlocker block(dimensionText);
            dimensionText->setCurrentIndex(
                std::max(0, dimensionText->findData(sketch::dimensionTextId(sketch::dimensionText()))));
          });
  // The tool families' variants (mitcad#3202; here since mitcad#5804, below
  // the Sketch Palette's groups before): Remember variants and Share
  // variants with toolbar, two options independent of each other
  // (ToolVariants), each acting at once on every window. The family
  // buttons' variant menus stay in the palette. No mnemonics: their letters
  // are taken on this page.
  auto* rememberVariants = new QCheckBox(tr("Remember variants"));
  rememberVariants->setObjectName(QStringLiteral("sketchRememberVariants"));
  rememberVariants->setChecked(ToolVariants::instance().remember());
  rememberVariants->setToolTip(tr("Keep the variants chosen in the Sketch Palette for later sessions and designs"));
  control(sketchForm, rememberVariants);
  auto* shareVariants = new QCheckBox(tr("Share variants with toolbar"));
  shareVariants->setObjectName(QStringLiteral("sketchShareVariants"));
  shareVariants->setChecked(ToolVariants::instance().sync());
  shareVariants->setToolTip(tr("The Sketch Palette and the toolbar show and choose the same variants"));
  control(sketchForm, shareVariants);
  const auto applyVariants = [rememberVariants, shareVariants] {
    // Both read first: each change tells optionsChanged, which shows the
    // options as they are on both boxes.
    const bool remember = rememberVariants->isChecked();
    const bool share = shareVariants->isChecked();
    if (remember != ToolVariants::instance().remember()) {
      ToolVariants::instance().setRemember(remember);
      qDebug().noquote() << QStringLiteral("Preferences: remember variants %1").arg(onOff(remember));
    }
    if (share != ToolVariants::instance().sync()) {
      ToolVariants::instance().setSync(share);
      qDebug().noquote() << QStringLiteral("Preferences: share variants with toolbar %1").arg(onOff(share));
    }
  };
  if (window != nullptr) {
    connect(rememberVariants, &QCheckBox::toggled, host, saving(applyVariants));
    connect(shareVariants, &QCheckBox::toggled, host, saving(applyVariants));
  } else {
    connect(dialog.get(), &QDialog::accepted, rememberVariants, applyVariants);
  }
  connect(&ToolVariants::instance(), &ToolVariants::optionsChanged, rememberVariants,
          [rememberVariants, shareVariants] {
            const QSignalBlocker blockRemember(rememberVariants);
            const QSignalBlocker blockShare(shareVariants);
            rememberVariants->setChecked(ToolVariants::instance().remember());
            shareVariants->setChecked(ToolVariants::instance().sync());
          });
  // Pause alignment hints with (mitcad#4771, GitHub mitcad/Mitcad#1539):
  // the key that pauses Line Extensions and Point Alignment while a 2D
  // sketch tool runs. Alt or Shift, the default, is the behavior before
  // it; with one key chosen, the other key's Pointer move gestures move
  // the view while the tool runs (OcctViewer::pointerMoveAllowed).
  auto* hintPauseKey = new QComboBox;
  hintPauseKey->setObjectName(QStringLiteral("sketchHintPauseKey"));
  hintPauseKey->addItem(tr("Alt or Shift"), sketch::hintPauseKeyId(sketch::HintPauseKey::AltOrShift));
  hintPauseKey->addItem(tr("Alt"), sketch::hintPauseKeyId(sketch::HintPauseKey::Alt));
  hintPauseKey->addItem(tr("Shift"), sketch::hintPauseKeyId(sketch::HintPauseKey::Shift));
  hintPauseKey->setCurrentIndex(std::max(0, hintPauseKey->findData(sketch::hintPauseKeyId(sketch::hintPauseKey()))));
  hintPauseKey->setToolTip(tr("The key that pauses Line Extensions and Point Alignment while a sketch tool draws"));
  sketchForm->addRow(tr("Pause align&ment hints with:"), hintPauseKey);
  const auto applyHintPauseKey = [hintPauseKey] {
    const sketch::HintPauseKey chosen = sketch::hintPauseKeyOf(hintPauseKey->currentData().toString());
    if (chosen == sketch::hintPauseKey()) {
      return;
    }
    sketch::saveHintPauseKey(chosen);
    qDebug().noquote() << QStringLiteral("Preferences: pause alignment hints with %1")
                              .arg(sketch::hintPauseKeyId(chosen));
  };
  if (window != nullptr) {
    connect(hintPauseKey, &QComboBox::currentIndexChanged, host, saving(applyHintPauseKey));
  } else {
    connect(dialog.get(), &QDialog::accepted, hintPauseKey, applyHintPauseKey);
  }
  // Snap to alignment guides (mitcad#5755, GitHub mitcad/Mitcad#1808), on
  // by default: off, Point Alignment's guides are shown but do not move
  // the cursor, show no snap marker and add no constraint
  // (SketchController reads it at each move). No mnemonic: its letters are
  // taken on this page.
  auto* guideSnap = new QCheckBox(tr("Snap to alignment guides"));
  guideSnap->setObjectName(QStringLiteral("sketchSnapToAlignmentGuides"));
  guideSnap->setChecked(sketch::snapToAlignmentGuides());
  guideSnap->setToolTip(tr("Point Alignment's guides move the cursor and add constraints; off, they are only shown"));
  control(sketchForm, guideSnap);
  const auto applyGuideSnap = [guideSnap] {
    const bool on = guideSnap->isChecked();
    if (on == sketch::snapToAlignmentGuides()) {
      return;
    }
    sketch::saveSnapToAlignmentGuides(on);
    qDebug().noquote() << QStringLiteral("Preferences: snap to alignment guides %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(guideSnap, &QCheckBox::toggled, host, saving(applyGuideSnap));
  } else {
    connect(dialog.get(), &QDialog::accepted, guideSnap, applyGuideSnap);
  }
  // Custom style for fully constrained curves (mitcad#3201, GitHub
  // mitcad/Mitcad#746), off by default: on, fully constrained curves are
  // drawn in the color and the line width beside it, without the automatic
  // outline, in every window (ConstrainedCurveLookNotifier). The color and
  // the width are enabled while the check box is on and keep their values
  // while it is off. Saved when the dialog is accepted, at once in the
  // Settings window.
  const ConstrainedCurveLook savedConstrained = savedConstrainedCurveLook();
  const auto chosenConstrainedColor = std::make_shared<QColor>(savedConstrained.color);
  auto* constrainedCustom = new QCheckBox(tr("Custom style for fully &constrained curves"));
  constrainedCustom->setObjectName(QStringLiteral("constrainedCustomStyle"));
  constrainedCustom->setChecked(savedConstrained.custom);
  constrainedCustom->setToolTip(
      tr("Fully constrained curves take the color and line width below instead of the automatic look"));
  control(sketchForm, constrainedCustom);
  auto* constrainedColorButton = new QPushButton;
  constrainedColorButton->setObjectName(QStringLiteral("constrainedColor"));
  constrainedColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  constrainedColorButton->setToolTip(tr("The color of fully constrained sketch curves in the view"));
  const auto showConstrainedColor = [constrainedColorButton, chosenConstrainedColor] {
    constrainedColorButton->setIcon(swatchIcon(*chosenConstrainedColor));
    constrainedColorButton->setText(chosenConstrainedColor->name());
  };
  showConstrainedColor();
  auto* constrainedWidth = new QComboBox;
  constrainedWidth->setObjectName(QStringLiteral("constrainedLineWidth"));
  constrainedWidth->addItem(tr("Thin"), constrainedLineWidthId(ConstrainedLineWidth::Thin));
  constrainedWidth->addItem(tr("Normal"), constrainedLineWidthId(ConstrainedLineWidth::Normal));
  constrainedWidth->addItem(tr("Thick"), constrainedLineWidthId(ConstrainedLineWidth::Thick));
  constrainedWidth->setCurrentIndex(
      std::max(0, constrainedWidth->findData(constrainedLineWidthId(savedConstrained.width))));
  constrainedWidth->setToolTip(tr("How wide fully constrained curves are drawn; Thin is as wide as other curves"));
  auto* constrainedColorLabel = new QLabel(tr("Constrained curve c&olor:"));
  constrainedColorLabel->setBuddy(constrainedColorButton);
  auto* constrainedWidthLabel = new QLabel(tr("Constrained line &width:"));
  constrainedWidthLabel->setBuddy(constrainedWidth);
  auto* constrainedRow = new QHBoxLayout;
  constrainedRow->addWidget(constrainedColorButton);
  constrainedRow->addSpacing(12);
  constrainedRow->addWidget(constrainedWidthLabel);
  constrainedRow->addWidget(constrainedWidth);
  constrainedRow->addStretch(1);
  sketchForm->addRow(constrainedColorLabel, constrainedRow);
  const auto enableConstrained = [constrainedColorLabel, constrainedColorButton, constrainedWidthLabel,
                                  constrainedWidth](bool on) {
    for (QWidget* widget : std::initializer_list<QWidget*>{constrainedColorLabel, constrainedColorButton,
                                                           constrainedWidthLabel, constrainedWidth}) {
      widget->setEnabled(on);
    }
  };
  enableConstrained(constrainedCustom->isChecked());
  connect(constrainedCustom, &QCheckBox::toggled, constrainedCustom, enableConstrained);
  const auto applyConstrainedLook = [constrainedCustom, chosenConstrainedColor, constrainedWidth] {
    ConstrainedCurveLook chosen;
    chosen.custom = constrainedCustom->isChecked();
    chosen.color = *chosenConstrainedColor;
    chosen.width = constrainedLineWidthFromId(constrainedWidth->currentData().toString())
                       .value_or(ConstrainedLineWidth::Normal);
    if (saveConstrainedCurveLook(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: fully constrained curves %1").arg(chosen.describe());
    }
  };
  const QString constrainedColorTitle = tr("Constrained Curve Color");
  connect(constrainedColorButton, &QPushButton::clicked, host,
          [host, chosenConstrainedColor, showConstrainedColor, applyConstrainedLook, saved, constrainedColorTitle,
           live = window != nullptr] {
            const QColor picked = dialogColor(*chosenConstrainedColor, host, constrainedColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenConstrainedColor = QColor(picked.rgb()); // opaque
            showConstrainedColor();
            qDebug().noquote() << QStringLiteral("Preferences constrained curve color chosen: %1")
                                      .arg(chosenConstrainedColor->name());
            if (live) {
              applyConstrainedLook();
              saved();
            }
          });
  if (window != nullptr) {
    connect(constrainedCustom, &QCheckBox::toggled, host, saving(applyConstrainedLook));
    connect(constrainedWidth, &QComboBox::currentIndexChanged, host, saving(applyConstrainedLook));
  } else {
    connect(dialog.get(), &QDialog::accepted, constrainedCustom, applyConstrainedLook);
  }
  // Construction curve color (mitcad#4680, GitHub mitcad/Mitcad#1616, the
  // reporter's "reference geometry"; view/PlaneAndConstructionColors.hpp):
  // the colour of free construction curves in 2D and 3D sketches, their
  // previews, guide lines and the cursor's construction badge, the
  // SketchConstruction orange by default; fully constrained construction
  // curves keep their look. A row of its own under Constrained curve
  // color's (a page taller than the dialog scrolls). Saved when the dialog
  // is accepted, at once in the Settings window; every open window draws
  // anew (PlaneAndConstructionColorsNotifier). No mnemonic: no letter of its
  // label is free on this page.
  const auto chosenConstructionColor = std::make_shared<QColor>(constructionCurveColor());
  auto* constructionColorButton = new QPushButton;
  constructionColorButton->setObjectName(QStringLiteral("constructionColor"));
  constructionColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  constructionColorButton->setToolTip(tr("The color of construction curves in sketches"));
  const auto showConstructionColor = [constructionColorButton, chosenConstructionColor] {
    constructionColorButton->setIcon(swatchIcon(*chosenConstructionColor));
    constructionColorButton->setText(chosenConstructionColor->name());
  };
  showConstructionColor();
  const auto applyConstructionColor = [chosenConstructionColor] {
    if (saveConstructionCurveColor(*chosenConstructionColor)) {
      qDebug().noquote() << QStringLiteral("Preferences: construction curve color %1")
                                .arg(describeChosenColor(savedConstructionCurveColor()));
    }
  };
  const QString constructionColorTitle = tr("Construction Curve Color");
  connect(constructionColorButton, &QPushButton::clicked, host,
          [host, chosenConstructionColor, showConstructionColor, applyConstructionColor, saved,
           constructionColorTitle, live = window != nullptr] {
            const QColor picked = dialogColor(*chosenConstructionColor, host, constructionColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenConstructionColor = QColor(picked.rgb()); // opaque
            showConstructionColor();
            qDebug().noquote() << QStringLiteral("Preferences construction curve color chosen: %1")
                                      .arg(chosenConstructionColor->name());
            if (live) {
              applyConstructionColor();
              saved();
            }
          });
  if (window == nullptr) {
    connect(dialog.get(), &QDialog::accepted, constructionColorButton, applyConstructionColor);
  }
  auto* constructionColorRow = new QHBoxLayout;
  constructionColorRow->addWidget(constructionColorButton);
  constructionColorRow->addStretch(1);
  auto* constructionColorLabel = new QLabel(tr("Construction curve color:"));
  constructionColorLabel->setBuddy(constructionColorButton);
  sketchForm->addRow(constructionColorLabel, constructionColorRow);
  // Projected line width (mitcad#4536, GitHub mitcad/Mitcad#1491), Thin by
  // default: how wide projected curves are drawn, with Constrained line
  // width's steps, so that one lying on its body's edge stands out; in every
  // window (ProjectedCurveWidthNotifier). Saved when the dialog is
  // accepted, at once in the Settings window.
  auto* projectedWidth = new QComboBox;
  projectedWidth->setObjectName(QStringLiteral("projectedLineWidth"));
  projectedWidth->addItem(tr("Thin"), projectedLineWidthId(ProjectedLineWidth::Thin));
  projectedWidth->addItem(tr("Normal"), projectedLineWidthId(ProjectedLineWidth::Normal));
  projectedWidth->addItem(tr("Thick"), projectedLineWidthId(ProjectedLineWidth::Thick));
  projectedWidth->setCurrentIndex(
      std::max(0, projectedWidth->findData(projectedLineWidthId(savedProjectedLineWidth()))));
  projectedWidth->setToolTip(tr("How wide projected curves are drawn; Thin is as wide as other curves"));
  sketchForm->addRow(tr("Projected line width:"), projectedWidth);
  const auto applyProjectedWidth = [projectedWidth] {
    const ProjectedLineWidth chosen =
        projectedLineWidthFromId(projectedWidth->currentData().toString()).value_or(ProjectedLineWidth::Thin);
    if (saveProjectedLineWidth(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: projected curves line width %1")
                                .arg(projectedLineWidthId(chosen));
    }
  };
  if (window != nullptr) {
    connect(projectedWidth, &QComboBox::currentIndexChanged, host, saving(applyProjectedWidth));
  } else {
    connect(dialog.get(), &QDialog::accepted, projectedWidth, applyProjectedWidth);
  }
  // Fade bodies (mitcad#3236, GitHub mitcad/Mitcad#970), 90 % by default:
  // how see-through Fade Bodies of a sketch's menu makes the bodies; a
  // sketch shown faded follows at once (SketchFadeNotifier).
  auto* fadeBodies = new QSpinBox;
  fadeBodies->setObjectName(QStringLiteral("sketchFadeBodies"));
  fadeBodies->setRange(sketch::kMinFadeBodies, sketch::kMaxFadeBodies);
  fadeBodies->setSingleStep(5);
  fadeBodies->setSuffix(tr(" %"));
  fadeBodies->setValue(sketch::fadeBodiesPercent());
  fadeBodies->setToolTip(tr("How see-through Fade Bodies makes the bodies while you sketch"));
  sketchForm->addRow(tr("Fade &bodies:"), fadeBodies);
  const auto applyFadeBodies = [fadeBodies] {
    const int percent = fadeBodies->value();
    if (percent == sketch::fadeBodiesPercent()) {
      return;
    }
    sketch::saveFadeBodiesPercent(percent);
    qDebug().noquote() << QStringLiteral("Preferences: fade bodies %1%").arg(percent);
  };
  if (window != nullptr) {
    connect(fadeBodies, &QSpinBox::valueChanged, host, saving(applyFadeBodies));
  } else {
    connect(dialog.get(), &QDialog::accepted, fadeBodies, applyFadeBodies);
  }
  // Value field width (mitcad#5161, GitHub mitcad/Mitcad#1694): the
  // characters a drawing tool's numeric value field makes room for when it
  // starts, from 6 up to what its default width holds with the view's font
  // (digits as the fields draw them, which is also the default: nothing
  // changes until a smaller count is chosen). A longer text still widens
  // the field. The next tool started follows. Every letter of its label is
  // taken on this page, so it has no mnemonic (docs/ui-conventions.md,
  // Mnemonics).
  const int defaultFieldCharacters = sketch::valueFieldDefaultCharacters(m_viewer.fontMetrics());
  const auto shownFieldCharacters = [defaultFieldCharacters] {
    const int saved = sketch::valueFieldCharacters();
    return saved > 0 ? std::min(saved, defaultFieldCharacters) : defaultFieldCharacters;
  };
  auto* fieldCharacters = new QSpinBox;
  fieldCharacters->setObjectName(QStringLiteral("sketchValueFieldCharacters"));
  fieldCharacters->setRange(sketch::kMinValueFieldCharacters, defaultFieldCharacters);
  fieldCharacters->setSuffix(tr(" characters"));
  fieldCharacters->setValue(shownFieldCharacters());
  fieldCharacters->setToolTip(tr("Characters a drawing tool's value field makes room for before it grows"));
  sketchForm->addRow(tr("Value field width:"), fieldCharacters);
  const auto applyFieldCharacters = [fieldCharacters, defaultFieldCharacters, shownFieldCharacters] {
    const int characters = fieldCharacters->value();
    if (characters == shownFieldCharacters()) {
      return;
    }
    sketch::saveValueFieldCharacters(characters, defaultFieldCharacters);
    qDebug().noquote() << QStringLiteral("Preferences: value field width %1 characters").arg(characters);
  };
  if (window != nullptr) {
    connect(fieldCharacters, &QSpinBox::valueChanged, host, saving(applyFieldCharacters));
  } else {
    connect(dialog.get(), &QDialog::accepted, fieldCharacters, applyFieldCharacters);
  }
  // Show viewport size (mitcad#3234, GitHub mitcad/Mitcad#888), off by
  // default: the 2D sketch editor shows the width and height the view spans
  // under the pointer's position; an open sketch follows the change at once.
  auto* viewportSize = new QCheckBox(tr("Show &viewport size"));
  viewportSize->setObjectName(QStringLiteral("showViewportSize"));
  viewportSize->setChecked(sketch::showViewportSize());
  viewportSize->setToolTip(tr("The 2D sketch editor shows the width and height that the view spans"));
  control(sketchForm, viewportSize);
  const auto applyViewportSize = [viewportSize] {
    const bool on = viewportSize->isChecked();
    if (on == sketch::showViewportSize()) {
      return;
    }
    sketch::saveShowViewportSize(on);
    qDebug().noquote() << QStringLiteral("Preferences: show viewport size %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(viewportSize, &QCheckBox::toggled, host, saving(applyViewportSize));
  } else {
    connect(dialog.get(), &QDialog::accepted, viewportSize, applyViewportSize);
  }
  // How new designs' sketch readouts show numbers beside the lengths'
  // places of General (mitcad#3618): decimal lengths without trailing
  // zeros, the angles' places and their trailing zeros. A new design takes
  // them as its own; opened designs keep theirs (the Units dialog changes a
  // design's). Without trailing zeros a value shows at most its places, so
  // at least one. Saved when the dialog is accepted, at once in the
  // Settings window.
  const SketchNumberSettings sketchNumbers = SketchNumberSettings::load();
  auto* trimLengths = new QCheckBox(tr("&Trim trailing zeros from sketch lengths"));
  trimLengths->setObjectName(QStringLiteral("preferencesTrimSketchLengths"));
  trimLengths->setChecked(sketchNumbers.lengthTrim);
  trimLengths->setToolTip(tr("New designs show sketch lengths at most with their decimal places, without zeros at "
                             "the end"));
  control(sketchForm, trimLengths);
  auto* angleDecimals = new QSpinBox;
  angleDecimals->setObjectName(QStringLiteral("preferencesSketchAngleDecimals"));
  angleDecimals->setRange(0, GeneralSettings::kMaxSketchDecimals);
  angleDecimals->setValue(sketchNumbers.angleDecimals);
  angleDecimals->setToolTip(tr("How many decimal places sketch angles show in degrees in new designs"));
  sketchForm->addRow(tr("Sketch an&gle decimal places:"), angleDecimals);
  auto* trimAngles = new QCheckBox(tr("T&rim trailing zeros from sketch angles"));
  trimAngles->setObjectName(QStringLiteral("preferencesTrimSketchAngles"));
  trimAngles->setChecked(sketchNumbers.angleTrim);
  trimAngles->setToolTip(tr("New designs show sketch angles at most with their decimal places, without zeros at "
                            "the end"));
  control(sketchForm, trimAngles);
  // At least one place while trailing zeros are trimmed.
  sketchLengthDecimals->setMinimum(sketchNumbers.lengthTrim ? 1 : 0);
  angleDecimals->setMinimum(sketchNumbers.angleTrim ? 1 : 0);
  connect(trimLengths, &QCheckBox::toggled, sketchLengthDecimals,
          [sketchLengthDecimals](bool on) { sketchLengthDecimals->setMinimum(on ? 1 : 0); });
  connect(trimAngles, &QCheckBox::toggled, angleDecimals,
          [angleDecimals](bool on) { angleDecimals->setMinimum(on ? 1 : 0); });
  const auto applySketchNumbers = [trimLengths, angleDecimals, trimAngles] {
    SketchNumberSettings chosen;
    chosen.lengthTrim = trimLengths->isChecked();
    chosen.angleDecimals = angleDecimals->value();
    chosen.angleTrim = trimAngles->isChecked();
    if (chosen == SketchNumberSettings::load()) {
      return;
    }
    chosen.save();
    qDebug().noquote() << QStringLiteral("Preferences: trim trailing zeros from sketch lengths %1, sketch angle "
                                         "decimal places %2, trim trailing zeros from sketch angles %3")
                              .arg(onOff(chosen.lengthTrim))
                              .arg(chosen.angleDecimals)
                              .arg(onOff(chosen.angleTrim));
  };
  if (window != nullptr) {
    connect(trimLengths, &QCheckBox::toggled, host, saving(applySketchNumbers));
    connect(angleDecimals, &QSpinBox::valueChanged, host, saving(applySketchNumbers));
    connect(trimAngles, &QCheckBox::toggled, host, saving(applySketchNumbers));
  } else {
    connect(dialog.get(), &QDialog::accepted, trimLengths, applySketchNumbers);
  }
  // Show sketch points (mitcad#3625), off by default: whether the points of
  // sketches get markers, the edited sketch's, the finished ones' shown in
  // the 3D view and 3D sketches'. Every window and its Sketch Palette's
  // Show points take a change at once (sketchPointsChanged). Alt+K:
  // Alt+T on this page goes to Trim trailing zeros from sketch lengths.
  auto* sketchPoints = new QCheckBox(tr("Show s&ketch points"));
  sketchPoints->setObjectName(QStringLiteral("showSketchPoints"));
  sketchPoints->setChecked(sketch::showSketchPoints());
  sketchPoints->setToolTip(
      tr("Draw the points on curves in every sketch; the Sketch Palette's Show points starts from this"));
  control(sketchForm, sketchPoints);
  const auto applySketchPoints = [sketchPoints] {
    const bool on = sketchPoints->isChecked();
    if (on == sketch::showSketchPoints()) {
      return;
    }
    sketch::saveShowSketchPoints(on);
    qDebug().noquote() << QStringLiteral("Preferences: show sketch points %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(sketchPoints, &QCheckBox::toggled, host, saving(applySketchPoints));
  } else {
    connect(dialog.get(), &QDialog::accepted, sketchPoints, applySketchPoints);
  }
  // Show center points (mitcad#4705, GitHub mitcad/Mitcad#1568), on by
  // default: off, while Show points is off a curve's centre is drawn
  // without its marker as the other points on curves, in every window at
  // once (centerPointsChanged). Every letter of its label is taken on this
  // page, so it has no mnemonic (docs/ui-conventions.md, Mnemonics).
  auto* centerPoints = new QCheckBox(tr("Show center points"));
  centerPoints->setObjectName(QStringLiteral("showCenterPoints"));
  centerPoints->setChecked(sketch::showCenterPoints());
  centerPoints->setToolTip(tr("With Show points off, also draw circle, arc and ellipse center points; hidden ones "
                              "still snap"));
  control(sketchForm, centerPoints);
  const auto applyCenterPoints = [centerPoints] {
    const bool on = centerPoints->isChecked();
    if (on == sketch::showCenterPoints()) {
      return;
    }
    sketch::saveShowCenterPoints(on);
    qDebug().noquote() << QStringLiteral("Preferences: show center points %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(centerPoints, &QCheckBox::toggled, host, saving(applyCenterPoints));
  } else {
    connect(dialog.get(), &QDialog::accepted, centerPoints, applyCenterPoints);
  }
  // Show Autoselect after sketching (mitcad#3797), on by default: off, the
  // idle card leaves out Autoselect's profile groups of the last unused
  // sketch, in every window at once (autoselectChanged). Profiles picked in
  // the view and Extrude's own start are as they were.
  auto* showAutoselect = new QCheckBox(tr("Show A&utoselect after sketching"));
  showAutoselect->setObjectName(QStringLiteral("showAutoselectAfterSketching"));
  showAutoselect->setChecked(sketch::showAutoselectAfterSketching());
  showAutoselect->setToolTip(
      tr("Offer the profile groups of a finished sketch in the selection card; nothing is selected by itself"));
  control(sketchForm, showAutoselect);
  const auto applyShowAutoselect = [showAutoselect] {
    const bool on = showAutoselect->isChecked();
    if (on == sketch::showAutoselectAfterSketching()) {
      return;
    }
    sketch::saveShowAutoselectAfterSketching(on);
    qDebug().noquote() << QStringLiteral("Preferences: show Autoselect after sketching %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(showAutoselect, &QCheckBox::toggled, host, saving(applyShowAutoselect));
  } else {
    connect(dialog.get(), &QDialog::accepted, showAutoselect, applyShowAutoselect);
  }
  // Link projected geometry by default (mitcad#3836, GitHub
  // mitcad/Mitcad#1337), on by default: Project's picks follow their
  // sources; off, they keep their place, their sources remembered for the
  // geometry's Projection Link. Project with Options… starts from it.
  auto* linkProjected = new QCheckBox(tr("Link pro&jected geometry by default"));
  linkProjected->setObjectName(QStringLiteral("linkProjectedGeometry"));
  linkProjected->setChecked(sketch::linkProjectionsByDefault());
  linkProjected->setToolTip(tr("Projected geometry follows its source when the design changes"));
  control(sketchForm, linkProjected);
  const auto applyLinkProjected = [linkProjected] {
    const bool on = linkProjected->isChecked();
    if (on == sketch::linkProjectionsByDefault()) {
      return;
    }
    sketch::saveLinkProjectionsByDefault(on);
    qDebug().noquote() << QStringLiteral("Preferences: link projected geometry by default %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(linkProjected, &QCheckBox::toggled, host, saving(applyLinkProjected));
  } else {
    connect(dialog.get(), &QDialog::accepted, linkProjected, applyLinkProjected);
  }
  // Add constraints while drawing (mitcad#4341), on by default: off, the
  // drawing tools' snaps and inferences place points without holding them
  // (SketchOp reads it at each action).
  auto* drawingConstraints = new QCheckBox(tr("Add constra&ints while drawing"));
  drawingConstraints->setObjectName(QStringLiteral("addConstraintsWhileDrawing"));
  drawingConstraints->setChecked(sketch::addConstraintsWhileDrawing());
  drawingConstraints->setToolTip(tr("Drawing tools add the constraints that their snaps and inferences show"));
  control(sketchForm, drawingConstraints);
  const auto applyDrawingConstraints = [drawingConstraints] {
    const bool on = drawingConstraints->isChecked();
    if (on == sketch::addConstraintsWhileDrawing()) {
      return;
    }
    sketch::saveAddConstraintsWhileDrawing(on);
    qDebug().noquote() << QStringLiteral("Preferences: add constraints while drawing %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(drawingConstraints, &QCheckBox::toggled, host, saving(applyDrawingConstraints));
  } else {
    connect(dialog.get(), &QDialog::accepted, drawingConstraints, applyDrawingConstraints);
  }
  // Project body references as construction (mitcad#5897, GitHub
  // mitcad/Mitcad#1834), off by default, beside Add constraints while
  // drawing: the same saved setting as the Sketch Palette's Project Body
  // References as Construction, which follows a change here at once
  // (bodyReferenceConstructionChanged), as this box follows the palette's
  // while the window is open. No mnemonic, as Keep the selection after a
  // constraint.
  auto* bodyConstruction = new QCheckBox(tr("Project body references as construction"));
  bodyConstruction->setObjectName(QStringLiteral("projectBodyReferencesAsConstruction"));
  bodyConstruction->setChecked(sketch::projectBodyReferencesAsConstruction());
  bodyConstruction->setToolTip(
      tr("Edges a snap, dimension or constraint projects from a body become construction, bounding no profile"));
  control(sketchForm, bodyConstruction);
  const auto applyBodyConstruction = [bodyConstruction] {
    const bool on = bodyConstruction->isChecked();
    if (on == sketch::projectBodyReferencesAsConstruction()) {
      return;
    }
    sketch::saveProjectBodyReferencesAsConstruction(on);
    qDebug().noquote() << QStringLiteral("Preferences: project body references as construction %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(bodyConstruction, &QCheckBox::toggled, host, saving(applyBodyConstruction));
  } else {
    connect(dialog.get(), &QDialog::accepted, bodyConstruction, applyBodyConstruction);
  }
  connect(&sketch::SketchPreferenceNotifier::instance(),
          &sketch::SketchPreferenceNotifier::bodyReferenceConstructionChanged, bodyConstruction,
          [bodyConstruction](bool on) {
            const QSignalBlocker block(bodyConstruction);
            bodyConstruction->setChecked(on);
          });
  // Dark value fields on a dark view (mitcad#5162, GitHub
  // mitcad/Mitcad#1695), off by default: on, the value fields a sketch
  // shows over the view and its dimensions' labels (mitcad#6956) take the
  // dark colours while the view's background is dark (SketchFieldStyle.hpp,
  // DimensionLabelLook.hpp); open sketches restyle theirs at once
  // (darkValueFieldsChanged). No mnemonic, as Show center points.
  auto* darkFields = new QCheckBox(tr("Dark value fields on a dark view"));
  darkFields->setObjectName(QStringLiteral("darkValueFields"));
  darkFields->setChecked(sketch::darkValueFields());
  darkFields->setToolTip(tr("Draw sketch value fields and dimension values dark while the view's background "
                            "is dark"));
  control(sketchForm, darkFields);
  const auto applyDarkFields = [darkFields] {
    const bool on = darkFields->isChecked();
    if (on == sketch::darkValueFields()) {
      return;
    }
    sketch::saveDarkValueFields(on);
    qDebug().noquote() << QStringLiteral("Preferences: dark value fields on a dark view %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(darkFields, &QCheckBox::toggled, host, saving(applyDarkFields));
  } else {
    connect(dialog.get(), &QDialog::accepted, darkFields, applyDarkFields);
  }
  groups.insert(QStringLiteral("sketch"), sketchBox);
  // Suppliers (mitcad#950): the region of the product links and the shops
  // the Supplier filters start with. Saved when the dialog is accepted, at
  // once in the Settings window.
  auto* suppliersBox = new SupplierPreferencesBox;
  if (window != nullptr) {
    connect(suppliersBox, &SupplierPreferencesBox::changed, suppliersBox,
            saving([suppliersBox] { suppliersBox->apply(); }));
  } else {
    connect(dialog.get(), &QDialog::accepted, suppliersBox, &SupplierPreferencesBox::apply);
  }
  // My Part Numbers (mitcad#6168): the user's own list, a group of its own
  // under the shops; Import… and Remove change the list at once, and the
  // shops that can be checked follow it.
  auto* suppliersPage = new QWidget;
  auto* suppliersLayout = new QVBoxLayout(suppliersPage);
  suppliersLayout->setContentsMargins(0, 0, 0, 0);
  suppliersLayout->addWidget(suppliersBox);
  // The shops as the page itself: no frame and no title of their own, the
  // page's header names it (mitcad#5812).
  if (auto* box = qobject_cast<QGroupBox*>(static_cast<QObject*>(suppliersBox))) {
    box->setTitle(QString());
    box->setFlat(true);
  }
  if (auto* form = qobject_cast<QFormLayout*>(suppliersBox->layout())) {
    form->setContentsMargins(0, 0, 0, 0);
    if (window != nullptr) {
      form->setFormAlignment(Qt::AlignLeft | Qt::AlignTop);
    }
  }
  auto* partNumbersBox = new MyPartNumbersBox;
  suppliersLayout->addWidget(partNumbersBox);
  connect(partNumbersBox, &MyPartNumbersBox::listChanged, suppliersBox, &SupplierPreferencesBox::refreshShops);
  groups.insert(QStringLiteral("suppliers"), suppliersPage);
  // Assembly (mitcad#1856): where Joint, As-Built Joint, Rigid Group and
  // Constraint Set go when their picks lie under another component
  // than the active one: Ask (the question after the pick), the component
  // that holds the picks, or the active one. The question's Don't ask
  // again sets it; Ask asks again. Saved when the dialog is accepted, at
  // once in the Settings window.
  QWidget* assemblyBox = section(tr("Assembly"));
  auto* assemblyForm = new QFormLayout(assemblyBox);
  auto* jointComponent = new QComboBox;
  jointComponent->setObjectName(QStringLiteral("preferencesJointComponent"));
  for (const JointHolderChoice choice : {JointHolderChoice::Ask, JointHolderChoice::Holder, JointHolderChoice::Active}) {
    jointComponent->addItem(jointHolderChoiceText(choice), jointHolderChoiceId(choice));
  }
  jointComponent->setCurrentIndex(std::max(0, jointComponent->findData(jointHolderChoiceId(jointHolderPreference()))));
  jointComponent->setToolTip(tr("Where a joint goes when its picks lie outside the active component"));
  assemblyForm->addRow(tr("When the picks are in another component than the active one:"), jointComponent);
  const auto applyJointComponent = [jointComponent] {
    const JointHolderChoice chosen = jointHolderChoiceOf(jointComponent->currentData().toString());
    if (chosen == jointHolderPreference()) {
      return;
    }
    saveJointHolderPreference(chosen);
    qDebug().noquote() << QStringLiteral("Preferences: when the picks are in another component %1")
                              .arg(jointHolderChoiceId(chosen));
  };
  if (window != nullptr) {
    connect(jointComponent, &QComboBox::currentIndexChanged, host, saving(applyJointComponent));
  } else {
    connect(dialog.get(), &QDialog::accepted, jointComponent, applyJointComponent);
  }
  // Component activation action (mitcad#3417, GitHub mitcad/Mitcad#1151):
  // what the Browser folds and opens when another component is activated;
  // Previous is the component that was active, Target the one activated.
  // None, the default, changes no row. Here with the other choice about the
  // active component: Display, beside Highlight the active component in the
  // Browser, has no height left for a row (Preferences fits a 1366 x 768
  // screen) nor width on that row. Saved when the dialog is accepted, at
  // once in the Settings window; the next switch reads it.
  auto* activationAction = new QComboBox;
  activationAction->setObjectName(QStringLiteral("preferencesComponentActivationAction"));
  activationAction->addItem(tr("None"), componentActivationActionId(ComponentActivationAction::None));
  activationAction->addItem(tr("Collapse previous, collapse target"),
                            componentActivationActionId(ComponentActivationAction::CollapsePreviousCollapseTarget));
  activationAction->addItem(tr("Collapse previous, expand target"),
                            componentActivationActionId(ComponentActivationAction::CollapsePreviousExpandTarget));
  activationAction->addItem(tr("Collapse target"), componentActivationActionId(ComponentActivationAction::CollapseTarget));
  activationAction->addItem(tr("Expand target"), componentActivationActionId(ComponentActivationAction::ExpandTarget));
  activationAction->setItemData(0, tr("The Browser's rows stay as they are"), Qt::ToolTipRole);
  activationAction->setItemData(1, tr("Folds the rows of the component left and of the one activated"),
                                Qt::ToolTipRole);
  activationAction->setItemData(2, tr("Folds the rows of the component left and opens those of the one activated"),
                                Qt::ToolTipRole);
  activationAction->setItemData(3, tr("Folds the rows of the component activated"), Qt::ToolTipRole);
  activationAction->setItemData(4, tr("Opens the rows of the component activated"), Qt::ToolTipRole);
  activationAction->setCurrentIndex(
      std::max(0, activationAction->findData(componentActivationActionId(componentActivationAction()))));
  activationAction->setToolTip(tr("What the Browser folds and opens when another component is activated"));
  // Alt+V: no other label of this page takes it.
  auto* activationActionLabel = new QLabel(tr("Component acti&vation action:"));
  activationActionLabel->setBuddy(activationAction);
  activationActionLabel->setWordWrap(true);
  assemblyForm->addRow(activationActionLabel, activationAction);
  const auto applyActivationAction = [activationAction] {
    const ComponentActivationAction chosen =
        componentActivationActionFromId(activationAction->currentData().toString());
    if (setComponentActivationAction(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: component activation action %1")
                                .arg(componentActivationActionId(chosen));
    }
  };
  if (window != nullptr) {
    connect(activationAction, &QComboBox::currentIndexChanged, host, saving(applyActivationAction));
  } else {
    connect(dialog.get(), &QDialog::accepted, activationAction, applyActivationAction);
  }
  // Edit in Place from a linked component's row (mitcad#3617): off by
  // default, the row's Activate radio button disabled and no row gesture
  // loading a source; on, its place the Edit in Place button and a
  // double-click on the row of an Assembly design starting it. Saved when
  // the dialog is accepted, at once in the Settings window.
  auto* linkedRowEdit = new QCheckBox(tr("Start Edit in Place from a linked component's row"));
  linkedRowEdit->setObjectName(QStringLiteral("preferencesLinkedRowEditInPlace"));
  linkedRowEdit->setChecked(browserLinkedRowEditInPlace());
  linkedRowEdit->setToolTip(
      tr("Adds an Edit in Place button to a linked component's Browser row; a double-click starts it too"));
  // Warn when no component is grounded (mitcad#6027, GitHub
  // mitcad/Mitcad#1858, browser/GroundedWarning.hpp): off by default; on, a
  // design that opens placing components, none grounded, gets a warning in
  // the message band. Beside Edit in Place's check box, on its row
  // (Preferences fits a 1366 x 768 screen and this page has no height left
  // for a row of its own). Saved when the dialog is accepted, at once in
  // the Settings window; the next open reads it.
  auto* groundedWarning = new QCheckBox(tr("Warn when no component is grounded"));
  groundedWarning->setObjectName(QStringLiteral("preferencesWarnNoGroundedComponent"));
  groundedWarning->setChecked(warnNoGroundedComponent());
  groundedWarning->setToolTip(tr("When a design opens, says if it places components and none is grounded"));
  auto* linkedAndGrounded = new QWidget;
  linkedAndGrounded->setObjectName(QStringLiteral("preferencesLinkedRowAndGroundedRow"));
  auto* linkedAndGroundedRow = new QHBoxLayout(linkedAndGrounded);
  linkedAndGroundedRow->setContentsMargins(0, 0, 0, 0);
  linkedAndGroundedRow->addWidget(linkedRowEdit);
  linkedAndGroundedRow->addWidget(groundedWarning);
  linkedAndGroundedRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()
    // does for a check box on a row of its own).
    for (QCheckBox* box : {linkedRowEdit, groundedWarning}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(assemblyForm, linkedAndGrounded);
  const auto applyGroundedWarning = [groundedWarning] {
    if (!setWarnNoGroundedComponent(groundedWarning->isChecked())) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Preferences: warn when no component is grounded %1")
                              .arg(groundedWarning->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
  };
  if (window != nullptr) {
    connect(groundedWarning, &QCheckBox::toggled, host, saving(applyGroundedWarning));
  } else {
    connect(dialog.get(), &QDialog::accepted, groundedWarning, applyGroundedWarning);
  }
  const auto applyLinkedRowEdit = [linkedRowEdit] {
    if (linkedRowEdit->isChecked() == browserLinkedRowEditInPlace()) {
      return;
    }
    setBrowserLinkedRowEditInPlace(linkedRowEdit->isChecked());
    qDebug().noquote() << QStringLiteral("Preferences: Edit in Place from a linked component's row %1")
                              .arg(linkedRowEdit->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
  };
  if (window != nullptr) {
    connect(linkedRowEdit, &QCheckBox::toggled, host, saving(applyLinkedRowEdit));
  } else {
    connect(dialog.get(), &QDialog::accepted, linkedRowEdit, applyLinkedRowEdit);
  }
  // Joints and motion links named after their type (mitcad#5485, GitHub
  // mitcad/Mitcad#1751, commands/JointNaming.hpp): off by default; each
  // second check box only while its first is on. Two by two in two rows
  // (Preferences fits a 1366 x 768 screen). Saved when the dialog is
  // accepted, at once in the Settings window; the next Joint or Motion
  // Link command reads them.
  const KindNamingChecks kindNaming = kindNamingChecks();
  control(assemblyForm, kindNaming.box);
  const auto applyKindNaming = [kindNaming] {
    if (!applyKindNamingChecks(kindNaming)) {
      return;
    }
    const auto onOff = [](const QCheckBox* box) { return box->isChecked() ? QStringLiteral("on") : QStringLiteral("off"); };
    qDebug().noquote() << QStringLiteral("Preferences: joints named after their type %1, renamed %2; motion links %3, "
                                         "renamed %4")
                              .arg(onOff(kindNaming.jointsByType), onOff(kindNaming.jointsFollow),
                                   onOff(kindNaming.linksByType), onOff(kindNaming.linksFollow));
  };
  if (window != nullptr) {
    for (QCheckBox* box :
         {kindNaming.jointsByType, kindNaming.jointsFollow, kindNaming.linksByType, kindNaming.linksFollow}) {
      connect(box, &QCheckBox::toggled, host, saving(applyKindNaming));
    }
  } else {
    connect(dialog.get(), &QDialog::accepted, kindNaming.box, applyKindNaming);
  }
  // The folders the Missing Files dialog of an .iam import searched
  // (mitcad#2658), which the next imports search first: listed, the one
  // searched last first; Remove takes the selected ones off the list. Saved
  // when the dialog is accepted, at once in the Settings window.
  auto* missingFolders = new QListWidget;
  missingFolders->setObjectName(QStringLiteral("missingFileFolders"));
  missingFolders->setAccessibleName(tr("Folders searched for missing files"));
  missingFolders->setToolTip(tr("Folders where an assembly's missing files were found, searched first next time"));
  missingFolders->setSelectionMode(QAbstractItemView::ExtendedSelection);
  missingFolders->setMinimumHeight(72);
  for (const QString& searched : iamSearchFolders(QSettings())) {
    missingFolders->addItem(QDir::toNativeSeparators(searched));
  }
  auto* removeMissingFolders = new QPushButton(tr("Remove"));
  removeMissingFolders->setObjectName(QStringLiteral("missingFileFoldersRemove"));
  removeMissingFolders->setToolTip(tr("Removes the selected folders from the list; the files stay"));
  removeMissingFolders->setAutoDefault(false);
  removeMissingFolders->setEnabled(false);
  connect(missingFolders, &QListWidget::itemSelectionChanged, removeMissingFolders,
          [missingFolders, removeMissingFolders] {
            removeMissingFolders->setEnabled(!missingFolders->selectedItems().isEmpty());
          });
  auto* missingFoldersBox = new QVBoxLayout;
  missingFoldersBox->addWidget(missingFolders);
  auto* missingFoldersRow = new QHBoxLayout;
  missingFoldersRow->addWidget(removeMissingFolders);
  missingFoldersRow->addStretch(1);
  missingFoldersBox->addLayout(missingFoldersRow);
  assemblyForm->addRow(tr("Folders searched for missing files:"), missingFoldersBox);
  const auto applyMissingFolders = [missingFolders] {
    QStringList folders;
    for (int i = 0; i < missingFolders->count(); ++i) {
      folders << QDir::fromNativeSeparators(missingFolders->item(i)->text());
    }
    QSettings settings;
    if (folders == iamSearchFolders(settings)) {
      return;
    }
    saveIamSearchFolders(settings, folders);
    qDebug().noquote() << QStringLiteral("Preferences: folders searched for missing files %1")
                              .arg(folders.isEmpty() ? QStringLiteral("none") : folders.join(QStringLiteral(", ")));
  };
  if (window != nullptr) {
    connect(removeMissingFolders, &QPushButton::clicked, host, [missingFolders, apply = saving(applyMissingFolders)] {
      qDeleteAll(missingFolders->selectedItems());
      apply();
    });
  } else {
    connect(removeMissingFolders, &QPushButton::clicked, missingFolders,
            [missingFolders] { qDeleteAll(missingFolders->selectedItems()); });
    connect(dialog.get(), &QDialog::accepted, missingFolders, applyMissingFolders);
  }
  // The folders for the variables of circuit boards' 3D model paths
  // (mitcad#3110, files/BoardModelFolders.hpp): a variable's name and its
  // folder each. Saved when the dialog is accepted, at once in the Settings
  // window.
  auto* boardModelFolders = new BoardModelFoldersBox;
  assemblyForm->addRow(tr("Circuit boards' 3D model folders:"), boardModelFolders);
  if (window != nullptr) {
    connect(boardModelFolders, &BoardModelFoldersBox::changed, host,
            saving([boardModelFolders] { boardModelFolders->apply(); }));
  } else {
    connect(dialog.get(), &QDialog::accepted, boardModelFolders, &BoardModelFoldersBox::apply);
  }
  groups.insert(QStringLiteral("assembly"), assemblyBox);

  QWidget* navigationBox = section(tr("Navigation"));
  auto* navigationLayout = new QVBoxLayout(navigationBox);
  // The style's inset around the tabs, as every other group has it
  // (mitcad#2561); none above under the dialog group's title.
  insetPreferencesGroup(navigationLayout, window == nullptr);
  QVector<QPair<NavigationScheme, QString>> navigationSchemes;
  for (const SchemeEntry& entry : kSchemes) {
    // The named presets' own schemes come as their presets (mitcad#3138,
    // NavigationPreferences adds those).
    if (!navigationSchemeOfPresetOnly(entry.scheme)) {
      navigationSchemes.append({entry.scheme, schemeName(entry.scheme)});
    }
  }
  // The view commands a 3D mouse's button can run (mitcad#951).
  QVector<QPair<QString, QString>> buttonCommands;
  const auto offer = [this, &buttonCommands](const QString& id) {
    if (const CommandDef* def = m_registry.find(id)) {
      buttonCommands.append({def->id, def->name});
    }
  };
  offer(QStringLiteral("view.fit"));
  offer(QStringLiteral("view.home"));
  for (const StandardView& view : kStandardViews) {
    offer(QStringLiteral("view.%1").arg(QString::fromLatin1(view.key)));
  }
  offer(QStringLiteral("view.look_at"));
  offer(QStringLiteral("view.orthographic"));
  offer(QStringLiteral("view.perspective"));
  offer(QStringLiteral("view.perspective_orthographic_faces")); // mitcad#2473
  offer(spaceMouseLockRotationCommand()); // mitcad#1910
  // The 3D Mouse tab's driver hint (mitcad#1981): whether the vendor's
  // driver runs now.
  spaceMouseStatus().vendorDriver = spaceMouseVendorDriverRunning();
  // Its Dominant hint (mitcad#5095): whether the driver's own Dominant
  // could not be turned off for MitCad, or the device's axes came one at a
  // time in motions along several although it was asked to.
  spaceMouseStatus().driverDominant = spaceMouseDriverDominantKept() || spaceMouseStatus().driverOneAxis;
  // The commands a mouse gesture's direction can run (mitcad#3225): those
  // Keyboard Shortcuts lists (the ones with a context of keys), by name; a
  // name two commands share also says its contexts, as that dialog does.
  // Whether one runs is decided at the release (MainWindow's hooks).
  QVector<QPair<QString, QString>> gestureCommands;
  {
    QHash<QString, int> named;
    std::vector<const CommandDef*> listed;
    for (const auto& def : m_registry.commands()) {
      if (def->withheld || shortcutContextList(m_registry.shortcutContexts(def->id)).isEmpty()) {
        continue;
      }
      listed.push_back(def.get());
      ++named[def->name];
    }
    for (const CommandDef* def : listed) {
      const QString contexts = shortcutContextName(m_registry.shortcutContexts(def->id));
      gestureCommands.append({def->id, named.value(def->name) > 1 && !contexts.isEmpty()
                                           ? tr("%1 (%2)").arg(def->name, contexts)
                                           : def->name});
    }
    std::stable_sort(gestureCommands.begin(), gestureCommands.end(),
                     [](const QPair<QString, QString>& a, const QPair<QString, QString>& b) {
                       return QString::localeAwareCompare(a.second, b.second) < 0;
                     });
  }
  auto* navigation =
      new NavigationPreferences(m_settings.navigation, navigationSchemes, nullptr, buttonCommands, gestureCommands);
  navigationLayout->addWidget(navigation);
  // Lock Rotation's toggle and a device's default button change the 3D
  // mouse's settings outside the tab (mitcad#1910): its Lock rotation and
  // buttons follow, so that its next change does not undo them.
  connect(&m_viewer, &OcctViewer::navigationChanged, navigation,
          [this, navigation] { navigation->followSpaceMouse(m_viewer.navigation().spaceMouse); });
  navigation->changed = [this, navigation, window, saved] {
    const NavigationSettings chosen = navigation->chosen();
    m_viewer.setNavigation(chosen);
    // A named preset (mitcad#3138), for the UI tests.
    if (const NavigationPresetSpec* preset = navigationPresetSpec(navigationPresetInEffect(chosen))) {
      qDebug().noquote() << QStringLiteral("Preferences: navigation preset %1").arg(QLatin1String(preset->label));
    }
    if (window != nullptr) {
      m_settings.navigation = chosen;
      // Only the navigation's keys, and every open window's view takes it
      // (mitcad#4454, GitHub mitcad/Mitcad#1547).
      m_settings.save(ViewSettings::KeyNavigation);
      share(ViewSettings::KeyNavigation);
      saved();
    }
    qDebug().noquote() << QStringLiteral("Preferences: navigation %1, orbit speed %2, pan speed %3, "
                                         "zoom speed %4, trackpad speed %5, 3D mouse %6 speed %7, %8 mode, "
                                         "horizon %9")
                              .arg(QLatin1String(schemeEntry(chosen.scheme).id))
                              .arg(chosen.orbitSpeed)
                              .arg(chosen.panSpeed)
                              .arg(chosen.zoomSpeed)
                              .arg(chosen.trackpadSpeed)
                              .arg(onOff(chosen.spaceMouse.enabled))
                              .arg(chosen.spaceMouse.speed)
                              .arg(QLatin1String(spaceMouseModeId(chosen.spaceMouse.mode)))
                              .arg(chosen.spaceMouse.lockHorizon ? QStringLiteral("locked") : QStringLiteral("free"));
  };
  groups.insert(QStringLiteral("navigation"), navigationBox);

  // Display: each shortcut letter on one label only (mitcad#3068; the UI
  // test tools/ui-preferences-mnemonics-test.sh checks every page). Taken:
  // A Camera, B Browser background, C Selection color, D Stereo depth,
  // E Convergence, F Font, G Ghost inactive components, H Focal length,
  // I Interface size, K Pick the active component first, L Layout, M Small
  // circles, N Icon size, O Orientation cube, P Origin planes, Q quick-access
  // toolbar, R Rows at most, S Style, T Theme, U the menu bar, V navigation
  // bar, W Always show corners, X Text size, Y Anaglyph 3D, Z Corner dot
  // size; only J is free, the labels without one (Size, Label height,
  // Compact view, Default transparency, Brightness in Dark, Anti-aliasing)
  // have no free letter.
  QWidget* displayBox = section(tr("Display"));
  auto* display = new QFormLayout(displayBox);
  auto* camera = new QComboBox;
  camera->setObjectName(QStringLiteral("preferencesCamera"));
  // In CameraProjection's order (Perspective with Orthographic Faces,
  // mitcad#2473, last).
  camera->addItems({tr("Orthographic"), tr("Perspective"), tr("Perspective with Orthographic Faces")});
  camera->setCurrentIndex(int(m_settings.projection()));
  // The camera's projection alone on its row; the orientation cube's
  // settings on the row after it (mitcad#4774: with the cube's Style the
  // one row made Preferences 1400 pixels wide, more than a 1366 x 768
  // screen shows; the pages scroll rather than grow, so a row more keeps
  // the window within it).
  auto* cameraRow = new QHBoxLayout;
  cameraRow->addWidget(camera);
  // Anti-aliasing (mitcad#5002, GitHub mitcad/Mitcad#1649,
  // view/ViewportAntialiasingPreference.hpp) beside the camera, the other
  // choice of how the view draws, on its row (a row more would make the
  // page taller): the 3D view's multisampling, Auto (four samples, none on
  // Windows with Intel's driver, mitcad#2874), Off, 2x, 4x, and 8x when the
  // driver allows eight samples (GL_MAX_SAMPLES; also while 8x is the saved
  // choice, which the view then draws with the most the driver allows).
  // Every open window's view takes a change at once (put back when the
  // dialog is cancelled); saved when the dialog is accepted, at once in the
  // Settings window. MITCAD_VIEWPORT_AA decides over it when set: the row
  // shows its value, disabled. On Windows with Intel's driver the view draws
  // without samples whatever is saved (mitcad#7299): the row shows Off,
  // disabled, and says why. A disabled row saves nothing, so the choice saved
  // before is kept. No mnemonic: no letter of its label is free on this page
  // (only J is).
  auto* antialiasing = new QComboBox;
  antialiasing->setObjectName(QStringLiteral("preferencesViewportAntialiasing"));
  const ViewportAntialiasing savedAntialiasing = savedViewportAntialiasing();
  //: The 3D view's anti-aliasing: the usual choice for this computer's graphics.
  antialiasing->addItem(tr("Auto"), viewportAntialiasingId(ViewportAntialiasing::Auto));
  //: The 3D view's anti-aliasing: none.
  antialiasing->addItem(tr("Off"), viewportAntialiasingId(ViewportAntialiasing::Off));
  //: The 3D view's anti-aliasing: two samples per pixel.
  antialiasing->addItem(tr("2x"), viewportAntialiasingId(ViewportAntialiasing::Samples2));
  //: The 3D view's anti-aliasing: four samples per pixel.
  antialiasing->addItem(tr("4x"), viewportAntialiasingId(ViewportAntialiasing::Samples4));
  if (m_viewer.maxSamples() >= 8 || savedAntialiasing == ViewportAntialiasing::Samples8) {
    //: The 3D view's anti-aliasing: eight samples per pixel.
    antialiasing->addItem(tr("8x"), viewportAntialiasingId(ViewportAntialiasing::Samples8));
  }
  antialiasing->setItemData(0, tr("Four samples, or none with Intel graphics on Windows"), Qt::ToolTipRole);
  antialiasing->setItemData(1, tr("Jagged edges, the fastest drawing"), Qt::ToolTipRole);
  const QString antialiasingVariable = qEnvironmentVariable("MITCAD_VIEWPORT_AA");
  const bool antialiasingByVariable = viewportAaVariableDecides(antialiasingVariable);
  const bool antialiasingWithheld = !antialiasingByVariable && m_viewer.samplesWithheld();
  const ViewportAntialiasing shownAntialiasing = antialiasingByVariable
                                                     ? viewportAntialiasingOfVariable(antialiasingVariable)
                                                 : antialiasingWithheld ? ViewportAntialiasing::Off
                                                                        : savedAntialiasing;
  antialiasing->setCurrentIndex(std::max(0, antialiasing->findData(viewportAntialiasingId(shownAntialiasing))));
  if (antialiasingByVariable) {
    antialiasing->setEnabled(false);
    antialiasing->setToolTip(tr("Set by the environment variable %1").arg(QStringLiteral("MITCAD_VIEWPORT_AA")));
  } else if (antialiasingWithheld) {
    antialiasing->setEnabled(false);
    antialiasing->setToolTip(tr("Off with Intel graphics on Windows, where smoothing can leave the window white"));
  } else {
    antialiasing->setToolTip(tr("Smooths the 3D view's edges; more samples look smoother but draw slower"));
  }
  auto* antialiasingLabel = new QLabel(tr("Anti-aliasing:"));
  antialiasingLabel->setBuddy(antialiasing);
  cameraRow->addSpacing(12);
  cameraRow->addWidget(antialiasingLabel);
  cameraRow->addWidget(antialiasing);
  cameraRow->addStretch(1);
  const auto chosenAntialiasing = [antialiasing] {
    return viewportAntialiasingFromId(antialiasing->currentData().toString()).value_or(ViewportAntialiasing::Auto);
  };
  const bool antialiasingFixed = antialiasingByVariable || antialiasingWithheld;
  const auto applyAntialiasing = [antialiasingFixed, chosenAntialiasing] {
    if (antialiasingFixed) {
      return; // the row shows what decides over the saved choice
    }
    const ViewportAntialiasing chosen = chosenAntialiasing();
    if (saveViewportAntialiasing(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: anti-aliasing %1").arg(viewportAntialiasingId(chosen));
    }
  };
  if (window != nullptr) {
    connect(antialiasing, &QComboBox::currentIndexChanged, host, saving(applyAntialiasing));
  } else {
    connect(antialiasing, &QComboBox::currentIndexChanged, host,
            [chosenAntialiasing] { previewViewportAntialiasing(chosenAntialiasing()); });
    connect(dialog.get(), &QDialog::accepted, antialiasing, applyAntialiasing);
  }
  // The orientation cube's projection (mitcad#774), in CubeProjection's
  // order, first on the cube's row, which its label names; Alt+O reaches
  // it through that label.
  auto* cubeProjection = new QComboBox;
  cubeProjection->setObjectName(QStringLiteral("preferencesCubeProjection"));
  cubeProjection->addItems({tr("Follow the View"), tr("Orthographic"), tr("Perspective")});
  cubeProjection->setCurrentIndex(int(m_settings.cubeProjection));
  auto* cubeProjectionLabel = new QLabel(tr("&Orientation cube:"));
  cubeProjectionLabel->setBuddy(cubeProjection);
  auto* cubeRow = new QHBoxLayout;
  cubeRow->addWidget(cubeProjection);
  // The cube's style (mitcad#4774, GitHub mitcad/Mitcad#1638) beside its
  // projection: Glass (the default) or Plain, in CubeStyle's order, by its
  // id. As Size: the view takes a change at once (put back when the dialog
  // is cancelled); saved when the dialog is accepted, at once in the
  // Settings window.
  auto* cubeStyle = new QComboBox;
  cubeStyle->setObjectName(QStringLiteral("preferencesCubeStyle"));
  //: The orientation cube's style: its see-through faces with a sheen.
  cubeStyle->addItem(tr("Glass"), cubeStyleId(CubeStyle::Glass));
  //: The orientation cube's style: one solid color with lines along the faces' edges.
  cubeStyle->addItem(tr("Plain"), cubeStyleId(CubeStyle::Plain));
  cubeStyle->setCurrentIndex(m_settings.cubeStyle == CubeStyle::Plain ? 1 : 0);
  cubeStyle->setToolTip(tr("Glass: see-through faces; Plain: one solid color with lines along the faces' edges"));
  // No mnemonic of its own: every letter of "Style" is taken on the page
  // (only J is free).
  auto* cubeStyleLabel = new QLabel(tr("Style:"));
  cubeStyleLabel->setBuddy(cubeStyle);
  cubeRow->addSpacing(6);
  cubeRow->addWidget(cubeStyleLabel);
  cubeRow->addWidget(cubeStyle);
  // The cube's size (mitcad#2071, GitHub mitcad/Mitcad#447) after its
  // projection, the same short list as the cube's menu: the view takes a
  // change at once (put back when the dialog is cancelled); saved when the
  // dialog is accepted, at once in the Settings window.
  auto* cubeSize = new QComboBox;
  cubeSize->setObjectName(QStringLiteral("preferencesCubeSize"));
  for (const int percent : {75, 100, 125, 150}) {
    cubeSize->addItem(tr("%1 %").arg(percent), percent);
    if (percent == m_settings.cubeSize) {
      cubeSize->setCurrentIndex(cubeSize->count() - 1);
    }
  }
  cubeSize->setToolTip(tr("The orientation cube's size, with its arrows and Home button"));
  // No mnemonic of its own: every letter of "Size" is taken on the page
  // (Alt+Z is Corner dot size's).
  auto* cubeSizeLabel = new QLabel(tr("Size:"));
  cubeSizeLabel->setBuddy(cubeSize);
  cubeRow->addSpacing(6);
  cubeRow->addWidget(cubeSizeLabel);
  cubeRow->addWidget(cubeSize);
  // The cube's place back to the upper right corner (mitcad#3347), as the
  // cube's menu's Reset Cube Position: at once, every window follows;
  // enabled while the cube is elsewhere. No mnemonic: no letter of its
  // label is free on the page.
  auto* resetCubePlace = new QPushButton(tr("Reset Position"));
  resetCubePlace->setObjectName(QStringLiteral("preferencesCubeResetPosition"));
  resetCubePlace->setToolTip(tr("Puts the orientation cube back in the view's upper right corner"));
  resetCubePlace->setEnabled(!savedCubePlace().isDefault());
  connect(&CubePlaceNotifier::instance(), &CubePlaceNotifier::cubePlaceChanged, resetCubePlace,
          [resetCubePlace] { resetCubePlace->setEnabled(!savedCubePlace().isDefault()); });
  connect(resetCubePlace, &QPushButton::clicked, host, [] {
    if (saveCubePlace(CubePlace{})) {
      qDebug().noquote() << "Preferences: orientation cube position reset";
    }
  });
  cubeRow->addSpacing(6);
  cubeRow->addWidget(resetCubePlace);
  // The height of the cube's face names (mitcad#3131, GitHub
  // mitcad/Mitcad#1075) after its size: taller letters, not a larger cube;
  // 100 % (the default) draws them as before. As Size: the view takes a
  // change at once (put back when the dialog is cancelled); saved when the
  // dialog is accepted, at once in the Settings window.
  auto* cubeLabelHeight = new QComboBox;
  cubeLabelHeight->setObjectName(QStringLiteral("preferencesCubeLabelHeight"));
  for (const int percent : kCubeLabelHeights) {
    //: The height of the orientation cube's face names in percent, e.g. "110 %".
    cubeLabelHeight->addItem(tr("%1 %").arg(percent), percent);
    if (percent == m_settings.cubeLabelHeight) {
      cubeLabelHeight->setCurrentIndex(cubeLabelHeight->count() - 1);
    }
  }
  // Says what it changes against Size (mitcad#3290): the letters, not the
  // cube.
  cubeLabelHeight->setToolTip(tr("Makes the names on the orientation cube's faces taller, not wider; Size sets the cube's size"));
  // No mnemonic of its own: every letter of "Label height" is taken on the
  // page (only J is free).
  auto* cubeLabelHeightLabel = new QLabel(tr("Label height:"));
  cubeLabelHeightLabel->setBuddy(cubeLabelHeight);
  cubeRow->addSpacing(6);
  cubeRow->addWidget(cubeLabelHeightLabel);
  cubeRow->addWidget(cubeLabelHeight);
  // Compact view (mitcad#3093, GitHub mitcad/Mitcad#916), under the
  // cube's settings, off by default: the Floating layout's command search
  // moves left and the cube up into the toolbar panel's corner when the
  // tab row has room (docs/ui-conventions.md chapter 7 and "The orientation
  // cube's corner"); the Docked layout ignores it. Saved when the dialog is
  // accepted, at once in the Settings window; every window follows at once
  // (CompactViewNotifier). No mnemonic: no letter of its label is free on
  // this page.
  auto* compactView = new QCheckBox(tr("Compact view"));
  compactView->setObjectName(QStringLiteral("preferencesCompactView"));
  compactView->setChecked(savedCompactView());
  // Its tooltip says when it moves anything (mitcad#3290, GitHub
  // mitcad/Mitcad#1117): in the Floating layout's toolbar panel under the
  // top bar (MainWindow::createFloatingPanels), when the tab row has room
  // and the cube is at its default place, the upper right (mitcad#3347);
  // in another layout (Docked, the macOS bar of MITCAD_MAC_UI) that it has
  // no effect there. The setting itself is kept either way, for the
  // Floating layout.
  const bool compactViewApplies = chromeStyle() == ChromeStyle::Floating && floatingTopCards();
  compactView->setToolTip(
      compactViewApplies
          ? tr("Moves Command Search left and the cube up by the tabs, with room and the cube at the upper right")
          : tr("Only the Floating layout moves Command Search and the orientation cube; this layout keeps them"));
  cubeRow->addStretch(1);
  const auto applyCompactView = [compactView] {
    if (saveCompactView(compactView->isChecked())) {
      qDebug().noquote() << QStringLiteral("Preferences: compact view %1").arg(onOff(compactView->isChecked()));
    }
  };
  if (window != nullptr) {
    connect(compactView, &QCheckBox::toggled, host, saving(applyCompactView));
  } else {
    connect(dialog.get(), &QDialog::accepted, compactView, applyCompactView);
  }
  auto* cameraLabel = new QLabel(tr("C&amera:"));
  cameraLabel->setBuddy(camera);
  display->addRow(cameraLabel, cameraRow);
  display->addRow(cubeProjectionLabel, cubeRow); // mitcad#4774
  // Show the orientation cube (mitcad#5428): on by default; off, every
  // window's view hides the cube with its Home button, arrows, Pan and Zoom
  // and handle, and the corner is free for the cards. On Compact view's row
  // under the cube's settings (the page has no height for a row of its own,
  // mitcad#3298), first. No mnemonic: no letter of its label is free on the
  // page. No entry in the cube's own menu: hidden, the cube could not bring
  // itself back. Saved and shared as Show the navigation bar.
  auto* orientationCube = new QCheckBox(tr("Show the orientation cube"));
  orientationCube->setObjectName(QStringLiteral("preferencesOrientationCube"));
  orientationCube->setChecked(m_settings.orientationCube);
  orientationCube->setToolTip(tr("The cube with its Home button, arrows, Pan and Zoom in a corner of the view"));
  const auto applyOrientationCube = [this, orientationCube] {
    if (orientationCube->isChecked() == m_settings.orientationCube) {
      return;
    }
    m_settings.orientationCube = orientationCube->isChecked();
    m_settings.save(ViewSettings::KeyOrientationCube);
    share(ViewSettings::KeyOrientationCube);
    m_viewer.setCubeShown(m_settings.orientationCube);
    qDebug().noquote() << QStringLiteral("Preferences: orientation cube %1")
                              .arg(m_settings.orientationCube ? QStringLiteral("shown") : QStringLiteral("hidden"));
  };
  if (window != nullptr) {
    connect(orientationCube, &QCheckBox::toggled, host, saving(applyOrientationCube));
  } else {
    connect(dialog.get(), &QDialog::accepted, orientationCube, applyOrientationCube);
  }
  // Compact view on a row of its own under the cube's settings (mitcad#4770:
  // beside them it made the Display pane wider than a 1366 x 768 screen on
  // macOS), after Show the orientation cube.
  auto* cubeShownRow = new QHBoxLayout;
  cubeShownRow->addWidget(orientationCube);
  cubeShownRow->addSpacing(12);
  cubeShownRow->addWidget(compactView);
  cubeShownRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box : {orientationCube, compactView}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(display, cubeShownRow);
  connect(cubeSize, &QComboBox::currentIndexChanged, host,
          [this, cubeSize] { m_viewer.setCubeScale(cubeSize->currentData().toInt()); });
  // Whether it saved anything: only a change shows the saved note.
  const auto saveCubeSize = [this, cubeSize]() -> bool {
    const int percent = cubeSize->currentData().toInt();
    if (percent == m_settings.cubeSize) {
      return false;
    }
    m_settings.cubeSize = percent;
    m_settings.save(ViewSettings::KeyCubeSize);
    share(ViewSettings::KeyCubeSize);
    qDebug().noquote() << QStringLiteral("Preferences: orientation cube size %1 %").arg(percent);
    return true;
  };
  if (window != nullptr) {
    connect(cubeSize, &QComboBox::currentIndexChanged, host, [saveCubeSize, saved] {
      if (saveCubeSize()) {
        saved();
      }
    });
  } else {
    connect(dialog.get(), &QDialog::accepted, cubeSize, saveCubeSize);
  }
  connect(cubeLabelHeight, &QComboBox::currentIndexChanged, host,
          [this, cubeLabelHeight] { m_viewer.setCubeLabelHeight(cubeLabelHeight->currentData().toInt()); });
  // Whether it saved anything: only a change shows the saved note.
  const auto saveCubeLabelHeight = [this, cubeLabelHeight]() -> bool {
    const int percent = cubeLabelHeight->currentData().toInt();
    if (percent == m_settings.cubeLabelHeight) {
      return false;
    }
    m_settings.cubeLabelHeight = percent;
    m_settings.save(ViewSettings::KeyCubeLabelHeight);
    share(ViewSettings::KeyCubeLabelHeight);
    qDebug().noquote() << QStringLiteral("Preferences: orientation cube label height %1 %").arg(percent);
    return true;
  };
  if (window != nullptr) {
    connect(cubeLabelHeight, &QComboBox::currentIndexChanged, host, [saveCubeLabelHeight, saved] {
      if (saveCubeLabelHeight()) {
        saved();
      }
    });
  } else {
    connect(dialog.get(), &QDialog::accepted, cubeLabelHeight, saveCubeLabelHeight);
  }
  // The cube's style (mitcad#4774), as Label height.
  connect(cubeStyle, &QComboBox::currentIndexChanged, host, [this, cubeStyle] {
    m_viewer.setCubeStyle(cubeStyleFromId(cubeStyle->currentData().toString()));
  });
  // Whether it saved anything: only a change shows the saved note.
  const auto saveCubeStyle = [this, cubeStyle]() -> bool {
    const CubeStyle style = cubeStyleFromId(cubeStyle->currentData().toString());
    if (style == m_settings.cubeStyle) {
      return false;
    }
    m_settings.cubeStyle = style;
    m_settings.save(ViewSettings::KeyCubeStyle);
    share(ViewSettings::KeyCubeStyle);
    qDebug().noquote() << QStringLiteral("Preferences: orientation cube style %1").arg(cubeStyleId(style));
    return true;
  };
  if (window != nullptr) {
    connect(cubeStyle, &QComboBox::currentIndexChanged, host, [saveCubeStyle, saved] {
      if (saveCubeStyle()) {
        saved();
      }
    });
  } else {
    connect(dialog.get(), &QDialog::accepted, cubeStyle, saveCubeStyle);
  }
  // The focal lengths (mitcad#1717, GitHub mitcad/Mitcad#282) of the
  // perspective camera and of Anaglyph 3D, each a slider with its value
  // field, in mm as on a 35 mm frame, side by side in one row as Anaglyph
  // 3D's two values (Preferences fits a 1366 x 768 screen). The view takes
  // a change at once (put back when the dialog is cancelled); saved when
  // the dialog is accepted, at once in the Settings window. The value field
  // is the setting; the slider moves with it.
  auto* focalRow = new QHBoxLayout;
  const auto addFocalLength = [focalRow](const QString& name, int value, const QString& tipText) {
    auto* lengthSlider = new QSlider(Qt::Horizontal);
    lengthSlider->setObjectName(name + QStringLiteral("Slider"));
    lengthSlider->setRange(ViewSettings::kMinFocalLength, ViewSettings::kMaxFocalLength);
    lengthSlider->setSingleStep(1);
    lengthSlider->setPageStep(5);
    lengthSlider->setValue(value);
    lengthSlider->setToolTip(tipText);
    lengthSlider->setMinimumWidth(90);
    auto* lengthValue = new QSpinBox;
    lengthValue->setObjectName(name);
    lengthValue->setRange(ViewSettings::kMinFocalLength, ViewSettings::kMaxFocalLength);
    lengthValue->setSuffix(tr(" mm"));
    lengthValue->setValue(value);
    lengthValue->setToolTip(tipText);
    QObject::connect(lengthSlider, &QSlider::valueChanged, lengthValue, &QSpinBox::setValue);
    QObject::connect(lengthValue, &QSpinBox::valueChanged, lengthSlider, &QSlider::setValue);
    focalRow->addWidget(lengthSlider, 1);
    focalRow->addWidget(lengthValue);
    return lengthValue;
  };
  QSpinBox* focalLength =
      addFocalLength(QStringLiteral("preferencesFocalLength"), m_settings.focalLength,
                     tr("The perspective camera's lens, as on a 35 mm frame: shorter shows more, longer is flatter"));
  focalRow->addSpacing(12);
  auto* anaglyphFocalLengthLabel = new QLabel(tr("Anagl&yph 3D"));
  focalRow->addWidget(anaglyphFocalLengthLabel);
  QSpinBox* anaglyphFocalLength =
      addFocalLength(QStringLiteral("preferencesAnaglyphFocalLength"), m_settings.anaglyphFocalLength,
                     tr("Anaglyph 3D's lens, as on a 35 mm frame: longer looks less rounded"));
  anaglyphFocalLengthLabel->setBuddy(anaglyphFocalLength);
  auto* focalLengthLabel = new QLabel(tr("Focal lengt&h:"));
  focalLengthLabel->setBuddy(focalLength);
  display->addRow(focalLengthLabel, focalRow);
  const auto previewFocalLengths = [this, focalLength, anaglyphFocalLength] {
    applyFocalLengths(focalLength->value(), anaglyphFocalLength->value());
  };
  connect(focalLength, &QSpinBox::valueChanged, host, previewFocalLengths);
  connect(anaglyphFocalLength, &QSpinBox::valueChanged, host, previewFocalLengths);
  // Whether it saved anything: only a change shows the saved note.
  const auto saveFocalLengths = [this, focalLength, anaglyphFocalLength]() -> bool {
    if (focalLength->value() == m_settings.focalLength &&
        anaglyphFocalLength->value() == m_settings.anaglyphFocalLength) {
      return false;
    }
    m_settings.focalLength = focalLength->value();
    m_settings.anaglyphFocalLength = anaglyphFocalLength->value();
    m_settings.save(ViewSettings::KeyFocalLengths);
    share(ViewSettings::KeyFocalLengths);
    qDebug().noquote() << QStringLiteral("Preferences: focal length %1 mm, anaglyph focal length %2 mm")
                              .arg(m_settings.focalLength)
                              .arg(m_settings.anaglyphFocalLength);
    return true;
  };
  if (window != nullptr) {
    const auto saveFocalLengthsNoted = [saveFocalLengths, saved] {
      if (saveFocalLengths()) {
        saved();
      }
    };
    connect(focalLength, &QSpinBox::valueChanged, host, saveFocalLengthsNoted);
    connect(anaglyphFocalLength, &QSpinBox::valueChanged, host, saveFocalLengthsNoted);
  } else {
    connect(dialog.get(), &QDialog::accepted, focalLength, saveFocalLengths);
  }
  // Anaglyph 3D's stereo depth and convergence (mitcad#1449), in percent,
  // side by side in one row (Preferences fits a 1366 x 768 screen): the
  // view takes a change at once (put back when the dialog is cancelled);
  // saved when the dialog is accepted, at once in the Settings window.
  auto* stereoDepth = new QSpinBox;
  stereoDepth->setObjectName(QStringLiteral("preferencesStereoDepth"));
  stereoDepth->setRange(ViewSettings::kMinStereoDepth, ViewSettings::kMaxStereoDepth);
  stereoDepth->setSuffix(tr(" %"));
  stereoDepth->setValue(m_settings.stereoDepth);
  stereoDepth->setToolTip(tr("Anaglyph 3D: how far apart the eyes are; more gives more depth"));
  auto* stereoConvergence = new QSpinBox;
  stereoConvergence->setObjectName(QStringLiteral("preferencesStereoConvergence"));
  stereoConvergence->setRange(ViewSettings::kMinStereoConvergence, ViewSettings::kMaxStereoConvergence);
  stereoConvergence->setSingleStep(5);
  stereoConvergence->setSuffix(tr(" %"));
  stereoConvergence->setValue(m_settings.stereoConvergence);
  stereoConvergence->setToolTip(tr("Anaglyph 3D: the distance that lies in the plane of the screen"));
  auto* stereoRow = new QHBoxLayout;
  auto* stereoDepthLabel = new QLabel(tr("Stereo &depth"));
  stereoDepthLabel->setBuddy(stereoDepth);
  // Alt+E: Alt+N is Icon size's (mitcad#3068).
  auto* stereoConvergenceLabel = new QLabel(tr("Conv&ergence"));
  stereoConvergenceLabel->setBuddy(stereoConvergence);
  stereoRow->addWidget(stereoDepthLabel);
  stereoRow->addWidget(stereoDepth);
  stereoRow->addSpacing(12);
  stereoRow->addWidget(stereoConvergenceLabel);
  stereoRow->addWidget(stereoConvergence);
  stereoRow->addStretch(1);
  display->addRow(tr("Anaglyph 3D:"), stereoRow);
  const auto previewStereo = [this, stereoDepth, stereoConvergence] {
    applyStereo(stereoDepth->value(), stereoConvergence->value());
  };
  connect(stereoDepth, &QSpinBox::valueChanged, host, previewStereo);
  connect(stereoConvergence, &QSpinBox::valueChanged, host, previewStereo);
  // Whether it saved anything: only a change shows the saved note.
  const auto saveStereo = [this, stereoDepth, stereoConvergence]() -> bool {
    if (stereoDepth->value() == m_settings.stereoDepth && stereoConvergence->value() == m_settings.stereoConvergence) {
      return false;
    }
    m_settings.stereoDepth = stereoDepth->value();
    m_settings.stereoConvergence = stereoConvergence->value();
    m_settings.save(ViewSettings::KeyStereo);
    share(ViewSettings::KeyStereo);
    qDebug().noquote() << QStringLiteral("Preferences: stereo depth %1 %, convergence %2 %")
                              .arg(m_settings.stereoDepth)
                              .arg(m_settings.stereoConvergence);
    return true;
  };
  if (window != nullptr) {
    // With the saved note, as every change the window saves (mitcad#1479,
    // mitcad#1610).
    const auto saveStereoNoted = [saveStereo, saved] {
      if (saveStereo()) {
        saved();
      }
    };
    connect(stereoDepth, &QSpinBox::valueChanged, host, saveStereoNoted);
    connect(stereoConvergence, &QSpinBox::valueChanged, host, saveStereoNoted);
  } else {
    connect(dialog.get(), &QDialog::accepted, stereoDepth, saveStereo);
  }
  auto* background = new QComboBox;
  background->setObjectName(QStringLiteral("preferencesBackground"));
  for (const BackgroundEntry& entry : kBackgrounds) {
    QString name = QCoreApplication::translate("View", entry.name);
    if (window != nullptr && entry.background == ViewSettings::Background::Automatic) {
      name = tr("Follow System"); // the light or the dark gradient by the appearance
    }
    background->addItem(name);
  }
  background->setCurrentIndex(int(m_settings.background));
  // Selection color and Selected line width (mitcad#1803, GitHub
  // mitcad/Mitcad#309) beside the background, the view's other colour, in
  // one row (Preferences fits a 1366 x 768 screen): the colour the view and
  // sketch mode draw the selection in, and how wide the selection's and the
  // hover's lines are. Saved when the dialog is accepted, at once in the
  // Settings window; every open window draws anew (SelectionLookNotifier).
  const SelectionLook savedLook = savedSelectionLook();
  const auto chosenSelectionColor = std::make_shared<QColor>(savedLook.color);
  auto* selectionColorButton = new QPushButton;
  selectionColorButton->setObjectName(QStringLiteral("selectionColor"));
  selectionColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  selectionColorButton->setToolTip(tr("The color of selected faces, edges and sketch curves in the view"));
  const auto showSelectionColor = [selectionColorButton, chosenSelectionColor] {
    selectionColorButton->setIcon(swatchIcon(*chosenSelectionColor));
    selectionColorButton->setText(chosenSelectionColor->name());
  };
  showSelectionColor();
  auto* lineWidth = new QComboBox;
  lineWidth->setObjectName(QStringLiteral("selectedLineWidth"));
  lineWidth->addItem(tr("Thin"), selectedLineWidthId(SelectedLineWidth::Thin));
  lineWidth->addItem(tr("Normal"), selectedLineWidthId(SelectedLineWidth::Normal));
  lineWidth->addItem(tr("Thick"), selectedLineWidthId(SelectedLineWidth::Thick));
  lineWidth->setCurrentIndex(lineWidth->findData(selectedLineWidthId(savedLook.width)));
  lineWidth->setToolTip(tr("How wide selected and highlighted edges and curves are drawn"));
  // Selected face color (mitcad#4295, GitHub mitcad/Mitcad#1452): the fill
  // of selected faces and bodies, so that a bright Selection color for
  // edges does not wash out a selected face or body. None of its own by
  // default (no view/selectedFaceColor key): the button shows Selection
  // color's, and follows it, until one is chosen; Restore Defaults takes
  // it away again. Saved with the selection's look (SelectionLook::faceColor).
  const auto chosenFaceColor = std::make_shared<std::optional<QColor>>(savedLook.faceColor);
  auto* faceColorButton = new QPushButton;
  faceColorButton->setObjectName(QStringLiteral("selectedFaceColor"));
  faceColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  faceColorButton->setToolTip(tr("The fill of selected faces and bodies; the selection color until you choose one"));
  const auto showFaceColor = [faceColorButton, chosenFaceColor, chosenSelectionColor] {
    const QColor shown = chosenFaceColor->value_or(*chosenSelectionColor);
    faceColorButton->setIcon(swatchIcon(shown));
    faceColorButton->setText(shown.name());
  };
  showFaceColor();
  const auto applySelectionLook = [chosenSelectionColor, chosenFaceColor, lineWidth] {
    const SelectionLook before = savedSelectionLook();
    SelectionLook chosen;
    chosen.color = *chosenSelectionColor;
    chosen.width = selectedLineWidthFromId(lineWidth->currentData().toString()).value_or(SelectedLineWidth::Normal);
    chosen.faceColor = *chosenFaceColor;
    if (saveSelectionLook(chosen)) {
      if (chosen.color.rgb() != before.color.rgb() || chosen.width != before.width) {
        qDebug().noquote() << QStringLiteral("Preferences: selection %1").arg(chosen.describe());
      }
      if (chosen.describeFaces() != before.describeFaces()) {
        // "Preferences: selected face color #806000" (mitcad#4295).
        qDebug().noquote() << QStringLiteral("Preferences: selected face color %1")
                                  .arg(chosen.faceColor ? chosen.faceColor->name() : QStringLiteral("= selection"));
      }
    }
  };
  const QString selectionColorTitle = tr("Selection Color");
  connect(selectionColorButton, &QPushButton::clicked, host,
          [host, chosenSelectionColor, showSelectionColor, showFaceColor, applySelectionLook, saved,
           selectionColorTitle, live = window != nullptr] {
            const QColor picked = dialogColor(*chosenSelectionColor, host, selectionColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenSelectionColor = QColor(picked.rgb()); // opaque
            showSelectionColor();
            showFaceColor(); // follows it while it has no colour of its own (mitcad#4295)
            qDebug().noquote() << QStringLiteral("Preferences selection color chosen: %1")
                                      .arg(chosenSelectionColor->name());
            if (live) {
              applySelectionLook();
              saved();
            }
          });
  const QString faceColorTitle = tr("Selected Face Color");
  connect(faceColorButton, &QPushButton::clicked, host,
          [host, chosenFaceColor, chosenSelectionColor, showFaceColor, applySelectionLook, saved, faceColorTitle,
           live = window != nullptr] {
            const QColor picked =
                dialogColor(chosenFaceColor->value_or(*chosenSelectionColor), host, faceColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenFaceColor = QColor(picked.rgb()); // opaque
            showFaceColor();
            qDebug().noquote() << QStringLiteral("Preferences selected face color chosen: %1")
                                      .arg((*chosenFaceColor)->name());
            if (live) {
              applySelectionLook();
              saved();
            }
          });
  if (window != nullptr) {
    connect(lineWidth, &QComboBox::currentIndexChanged, host, saving(applySelectionLook));
  } else {
    connect(dialog.get(), &QDialog::accepted, lineWidth, applySelectionLook);
  }
  // Hover color (mitcad#3270, GitHub mitcad/Mitcad#1100) on the row under
  // Selection color's: the colour of what the pointer is over in the view and in sketch
  // mode outside a command, the hover role's magenta by default; a setting
  // of its own (view/hoverColor), the selection's stay as they are. Saved
  // as Selection color is: when the dialog is accepted, at once in the
  // Settings window; every open window draws anew (SelectionLookNotifier).
  const auto chosenHoverColor = std::make_shared<QColor>(savedHoverColor());
  auto* hoverColorButton = new QPushButton;
  hoverColorButton->setObjectName(QStringLiteral("hoverColor"));
  hoverColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  hoverColorButton->setToolTip(tr("The color of the faces, edges and sketch curves under the pointer in the view"));
  const auto showHoverColor = [hoverColorButton, chosenHoverColor] {
    hoverColorButton->setIcon(swatchIcon(*chosenHoverColor));
    hoverColorButton->setText(chosenHoverColor->name());
  };
  showHoverColor();
  const auto applyHoverColor = [chosenHoverColor] {
    if (saveHoverColor(*chosenHoverColor)) {
      qDebug().noquote() << QStringLiteral("Preferences: hover color %1").arg(chosenHoverColor->name());
    }
  };
  const QString hoverColorTitle = tr("Hover Color");
  connect(hoverColorButton, &QPushButton::clicked, host,
          [host, chosenHoverColor, showHoverColor, applyHoverColor, saved, hoverColorTitle,
           live = window != nullptr] {
            const QColor picked = dialogColor(*chosenHoverColor, host, hoverColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenHoverColor = QColor(picked.rgb()); // opaque
            showHoverColor();
            qDebug().noquote() << QStringLiteral("Preferences hover color chosen: %1").arg(chosenHoverColor->name());
            if (live) {
              applyHoverColor();
              saved();
            }
          });
  if (window == nullptr) {
    connect(dialog.get(), &QDialog::accepted, hoverColorButton, applyHoverColor);
  }
  auto* selectionColorLabel = new QLabel(tr("Selection &color:"));
  selectionColorLabel->setBuddy(selectionColorButton);
  // No letter of its own: none is free on Display (mitcad#3068).
  auto* hoverColorLabel = new QLabel(tr("Hover color:"));
  hoverColorLabel->setBuddy(hoverColorButton);
  auto* lineWidthLabel = new QLabel(tr("Selected line width:"));
  lineWidthLabel->setBuddy(lineWidth);
  // The background, Selection color and Selected line width in one row;
  // Hover color on the next, after the custom colours, right under
  // Selection color's row: one more control on the background's row made
  // Preferences wider and taller than a 1366 x 768 screen shows
  // (mitcad#3270).
  auto* backgroundRow = new QHBoxLayout;
  backgroundRow->addWidget(background);
  backgroundRow->addSpacing(12);
  backgroundRow->addWidget(selectionColorLabel);
  backgroundRow->addWidget(selectionColorButton);
  backgroundRow->addSpacing(12);
  backgroundRow->addWidget(lineWidthLabel);
  backgroundRow->addWidget(lineWidth);
  backgroundRow->addStretch(1);
  auto* backgroundLabel = new QLabel(window != nullptr ? tr("View background:") : tr("Environment:"));
  backgroundLabel->setBuddy(background);
  display->addRow(backgroundLabel, backgroundRow);
  // The colours of the custom background; the buttons change them.
  const auto top = std::make_shared<QColor>(m_settings.top);
  const auto bottom = std::make_shared<QColor>(m_settings.bottom);
  const auto colorButton = [host, changed](const std::shared_ptr<QColor>& color, const QString& title) {
    auto* button = new QPushButton;
    const auto show = [button, color] {
      button->setIcon(swatchIcon(*color));
      button->setText(color->name());
    };
    show();
    connect(button, &QPushButton::clicked, host, [host, color, title, show, changed] {
      const QColor chosen = dialogColor(*color, host, title);
      if (chosen.isValid()) {
        *color = chosen;
        show();
        changed();
      }
    });
    return button;
  };
  auto* topButton = colorButton(top, tr("Top Color"));
  auto* bottomButton = colorButton(bottom, tr("Bottom Color"));
  if (window != nullptr) {
    connect(this, &ViewController::displaySettingsChanged, host,
            [this, camera, background, top, bottom, topButton, bottomButton] {
      const QSignalBlocker cameraSignals(camera);
      const QSignalBlocker backgroundSignals(background);
      camera->setCurrentIndex(int(m_settings.projection()));
      background->setCurrentIndex(int(m_settings.background));
      *top = m_settings.top;
      *bottom = m_settings.bottom;
      topButton->setIcon(swatchIcon(*top));
      topButton->setText(top->name());
      bottomButton->setIcon(swatchIcon(*bottom));
      bottomButton->setText(bottom->name());
      const bool custom = m_settings.background == ViewSettings::Background::Custom;
      topButton->setEnabled(custom);
      bottomButton->setEnabled(custom);
    });
  }
  // Both custom colours in one row, as Anaglyph 3D's two values, and Hover
  // color and Hidden edge style after them: the page keeps Preferences
  // within a 1366 x 768 screen.
  auto* customRow = new QHBoxLayout;
  auto* customBottomLabel = new QLabel(tr("Custom bottom:"));
  customBottomLabel->setBuddy(bottomButton);
  customRow->addWidget(topButton);
  customRow->addSpacing(12);
  customRow->addWidget(customBottomLabel);
  customRow->addWidget(bottomButton);
  customRow->addSpacing(12);
  customRow->addWidget(hoverColorLabel);
  customRow->addWidget(hoverColorButton);
  // Hidden edge style (mitcad#3313, GitHub mitcad/Mitcad#825,
  // view/HiddenEdgeStylePreference.hpp): how Shaded with Hidden Edges and
  // Wireframe with Hidden Edges draw the edges behind faces; Normal Dashes
  // by default, the look they always had. On the custom colours' row, below
  // the selection's line width, another look of the view's lines: a row of
  // its own made the page too tall for a 1366 x 768 screen. Saved when the
  // dialog is accepted, at once in the Settings window; every open window
  // lays its hidden edges again (HiddenEdgeStyleNotifier). No mnemonic: no
  // letter of its label is free on this page.
  auto* hiddenEdgeStyle = new QComboBox;
  hiddenEdgeStyle->setObjectName(QStringLiteral("preferencesHiddenEdgeStyle"));
  hiddenEdgeStyle->addItem(tr("Wide Dashes"), hiddenEdgeStyleId(HiddenEdgeStyle::WideDashes));
  hiddenEdgeStyle->addItem(tr("Normal Dashes"), hiddenEdgeStyleId(HiddenEdgeStyle::NormalDashes));
  hiddenEdgeStyle->addItem(tr("Close Dashes"), hiddenEdgeStyleId(HiddenEdgeStyle::CloseDashes));
  hiddenEdgeStyle->addItem(tr("Solid Line"), hiddenEdgeStyleId(HiddenEdgeStyle::SolidLine));
  hiddenEdgeStyle->setItemData(0, tr("Dashes and gaps 15% longer than Normal Dashes"), Qt::ToolTipRole);
  hiddenEdgeStyle->setItemData(1, tr("The usual dashes"), Qt::ToolTipRole);
  hiddenEdgeStyle->setItemData(2, tr("Dashes and gaps 15% shorter than Normal Dashes"), Qt::ToolTipRole);
  hiddenEdgeStyle->setItemData(3, tr("A continuous line in a color of its own"), Qt::ToolTipRole);
  hiddenEdgeStyle->setCurrentIndex(hiddenEdgeStyle->findData(hiddenEdgeStyleId(savedHiddenEdgeStyle())));
  hiddenEdgeStyle->setToolTip(tr("How the hidden-edge display styles draw the edges behind faces"));
  auto* hiddenEdgeStyleLabel = new QLabel(tr("Hidden edge style:"));
  hiddenEdgeStyleLabel->setBuddy(hiddenEdgeStyle);
  customRow->addSpacing(12);
  customRow->addWidget(hiddenEdgeStyleLabel);
  customRow->addWidget(hiddenEdgeStyle);
  if (window == nullptr) {
    // The style chosen as a picture beside its list (mitcad#8166), at the
    // view's dash lengths.
    auto* hiddenEdgeSample = new LineSample(tr("Picture of the hidden edge style"));
    const auto showHiddenEdgeSample = [hiddenEdgeStyle, hiddenEdgeSample] {
      const HiddenEdgeStyle style =
          hiddenEdgeStyleFromId(hiddenEdgeStyle->currentData().toString()).value_or(HiddenEdgeStyle::NormalDashes);
      const double period = style == HiddenEdgeStyle::SolidLine ? 0.0 : hiddenDashPeriodPixels(style);
      hiddenEdgeSample->showLine(1.0, period * kHiddenDashOn, period * (1.0 - kHiddenDashOn));
    };
    showHiddenEdgeSample();
    connect(hiddenEdgeStyle, &QComboBox::currentIndexChanged, hiddenEdgeSample, showHiddenEdgeSample);
    customRow->addWidget(hiddenEdgeSample);
  }
  customRow->addStretch(1);
  const auto applyHiddenEdgeStyle = [hiddenEdgeStyle] {
    const HiddenEdgeStyle chosen =
        hiddenEdgeStyleFromId(hiddenEdgeStyle->currentData().toString()).value_or(HiddenEdgeStyle::NormalDashes);
    if (saveHiddenEdgeStyle(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: hidden edge style %1").arg(hiddenEdgeStyleId(chosen));
    }
  };
  if (window != nullptr) {
    connect(hiddenEdgeStyle, &QComboBox::currentIndexChanged, host, saving(applyHiddenEdgeStyle));
  } else {
    connect(dialog.get(), &QDialog::accepted, hiddenEdgeStyle, applyHiddenEdgeStyle);
  }
  auto* customTopLabel = new QLabel(tr("Custom top:"));
  customTopLabel->setBuddy(topButton);
  display->addRow(customTopLabel, customRow);
  const auto enableCustom = [background, topButton, bottomButton] {
    const bool custom = background->currentIndex() == int(ViewSettings::Background::Custom);
    topButton->setEnabled(custom);
    bottomButton->setEnabled(custom);
  };
  enableCustom();
  connect(background, &QComboBox::currentIndexChanged, host, enableCustom);
  // Body edge color and Body edge width (mitcad#3839, GitHub
  // mitcad/Mitcad#1235, view/BodyEdgeLook.hpp): the colour and width of the
  // bodies' plain edges in the modeling view, the Edge role and Thin by
  // default (the look they always had); a darker colour and a wider line
  // make small fillets, chamfers and edges close together stand out. A
  // sketch being edited keeps the bodies' edges in the default look. A row
  // of its own under the custom colours' (a page taller than the dialog
  // scrolls, docs/ui-conventions.md "Preferences page height"). Saved when
  // the dialog is accepted, at once in the Settings window; every open
  // window draws its bodies anew (BodyEdgeLookNotifier). No mnemonic: no
  // letter of its labels is free on this page.
  const BodyEdgeLook savedEdges = savedBodyEdgeLook();
  const auto chosenEdgeColor = std::make_shared<QColor>(savedEdges.color);
  auto* bodyEdgeColorButton = new QPushButton;
  bodyEdgeColorButton->setObjectName(QStringLiteral("bodyEdgeColor"));
  bodyEdgeColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  bodyEdgeColorButton->setToolTip(tr("The color of the bodies' edges in the view; a sketch keeps the usual color"));
  const auto showBodyEdgeColor = [bodyEdgeColorButton, chosenEdgeColor] {
    bodyEdgeColorButton->setIcon(swatchIcon(*chosenEdgeColor));
    bodyEdgeColorButton->setText(chosenEdgeColor->name());
  };
  showBodyEdgeColor();
  auto* bodyEdgeWidth = new QComboBox;
  bodyEdgeWidth->setObjectName(QStringLiteral("preferencesBodyEdgeWidth"));
  bodyEdgeWidth->addItem(tr("Thin"), bodyEdgeWidthId(BodyEdgeWidth::Thin));
  bodyEdgeWidth->addItem(tr("Medium"), bodyEdgeWidthId(BodyEdgeWidth::Medium));
  bodyEdgeWidth->addItem(tr("Thick"), bodyEdgeWidthId(BodyEdgeWidth::Thick));
  bodyEdgeWidth->setCurrentIndex(bodyEdgeWidth->findData(bodyEdgeWidthId(savedEdges.width)));
  bodyEdgeWidth->setToolTip(tr("How wide the bodies' edges are drawn in the view; a sketch keeps them thin"));
  // Ignore body appearances in wireframe styles (mitcad#5819, GitHub
  // mitcad/Mitcad#1819): every body's edges in Body edge color in the
  // wireframe styles, whatever its appearance; off by default. A row of
  // its own under the edge controls; saved with them. No mnemonic (above).
  auto* ignoreAppearances = new QCheckBox(tr("Ignore body appearances in wireframe styles"));
  ignoreAppearances->setObjectName(QStringLiteral("preferencesBodyEdgeIgnoreAppearances"));
  ignoreAppearances->setChecked(savedEdges.ignoreAppearances);
  ignoreAppearances->setToolTip(
      tr("Wireframe styles draw every body's edges in the body edge color; Component Colors still applies"));
  const auto applyBodyEdgeLook = [chosenEdgeColor, bodyEdgeWidth, ignoreAppearances] {
    BodyEdgeLook chosen;
    chosen.color = *chosenEdgeColor;
    chosen.width = bodyEdgeWidthFromId(bodyEdgeWidth->currentData().toString()).value_or(BodyEdgeWidth::Thin);
    chosen.ignoreAppearances = ignoreAppearances->isChecked();
    if (saveBodyEdgeLook(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: body edges %1").arg(chosen.describe());
    }
  };
  const QString bodyEdgeColorTitle = tr("Body Edge Color");
  connect(bodyEdgeColorButton, &QPushButton::clicked, host,
          [host, chosenEdgeColor, showBodyEdgeColor, applyBodyEdgeLook, saved, bodyEdgeColorTitle,
           live = window != nullptr] {
            const QColor picked = dialogColor(*chosenEdgeColor, host, bodyEdgeColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenEdgeColor = QColor(picked.rgb()); // opaque
            showBodyEdgeColor();
            qDebug().noquote() << QStringLiteral("Preferences body edge color chosen: %1")
                                      .arg(chosenEdgeColor->name());
            if (live) {
              applyBodyEdgeLook();
              saved();
            }
          });
  if (window != nullptr) {
    connect(bodyEdgeWidth, &QComboBox::currentIndexChanged, host, saving(applyBodyEdgeLook));
    connect(ignoreAppearances, &QCheckBox::toggled, host, saving(applyBodyEdgeLook));
  } else {
    connect(dialog.get(), &QDialog::accepted, bodyEdgeWidth, applyBodyEdgeLook);
  }
  auto* bodyEdgeColorLabel = new QLabel(tr("Body edge color:"));
  bodyEdgeColorLabel->setBuddy(bodyEdgeColorButton);
  auto* bodyEdgeWidthLabel = new QLabel(tr("Body edge width:"));
  bodyEdgeWidthLabel->setBuddy(bodyEdgeWidth);
  auto* bodyEdgeRow = new QHBoxLayout;
  bodyEdgeRow->addWidget(bodyEdgeColorButton);
  bodyEdgeRow->addSpacing(12);
  bodyEdgeRow->addWidget(bodyEdgeWidthLabel);
  bodyEdgeRow->addWidget(bodyEdgeWidth);
  if (window == nullptr) {
    // The width chosen as a picture beside its list (mitcad#8166).
    auto* bodyEdgeSample = new LineSample(tr("Picture of the body edge width"));
    const auto showBodyEdgeSample = [bodyEdgeWidth, bodyEdgeSample] {
      const double ratio = bodyEdgeSample->devicePixelRatioF();
      const BodyEdgeWidth width =
          bodyEdgeWidthFromId(bodyEdgeWidth->currentData().toString()).value_or(BodyEdgeWidth::Thin);
      bodyEdgeSample->showLine(bodyEdgeDevicePixels(width, ratio) / ratio);
    };
    showBodyEdgeSample();
    connect(bodyEdgeWidth, &QComboBox::currentIndexChanged, bodyEdgeSample, showBodyEdgeSample);
    bodyEdgeRow->addWidget(bodyEdgeSample);
  }
  // Selected face color (mitcad#4295) after them, on the shortest row of
  // the view's colours: the background's row and the custom colours' are
  // full, and a row of its own would make the page taller. No mnemonic: no
  // letter of its label is free on this page.
  auto* faceColorLabel = new QLabel(tr("Selected face color:"));
  faceColorLabel->setBuddy(faceColorButton);
  bodyEdgeRow->addSpacing(12);
  bodyEdgeRow->addWidget(faceColorLabel);
  bodyEdgeRow->addWidget(faceColorButton);
  bodyEdgeRow->addStretch(1);
  display->addRow(bodyEdgeColorLabel, bodyEdgeRow);
  control(display, ignoreAppearances); // mitcad#5819
  // The render device (mitcad#50): a setting of this machine, not of the
  // design. The worker lists its devices; GPUs come after the automatic
  // choice and the CPU.
  QComboBox* renderDevice = nullptr;
  if (m_render != nullptr) {
    renderDevice = new QComboBox;
    renderDevice->setObjectName(QStringLiteral("renderDevice"));
    // The devices' names come from the system: a long one neither widens
    // Preferences nor sets its minimum width (mitcad#690).
    renderDevice->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    renderDevice->setMinimumContentsLength(32);
    display->addRow(tr("Render device:"), renderDevice);
    // No GPU listed (mitcad#5527), or a GPU type skipped because its driver
    // failed (mitcad#8167): why, in a note under the list, as the other
    // notes of Preferences are (word-wrapped, so that it never widens the
    // page); its row hidden while there is nothing to say.
    auto* renderDeviceNote = new QLabel;
    renderDeviceNote->setObjectName(QStringLiteral("renderDeviceNote"));
    renderDeviceNote->setWordWrap(true);
    setRoleStyleSheet(renderDeviceNote, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6413)
    display->addRow(QString(), renderDeviceNote);
    display->setRowVisible(renderDeviceNote, false);
    // The worker's devices, or the shipped one's when a picked worker does
    // not list them (mitcad#1332). The choice shown is the saved one, or
    // what was chosen while the devices were listed.
    const auto showDevices = [renderDevice, renderDeviceNote,
                              renderer = m_viewer.glRenderer()](const render::RenderDeviceList& listed) {
      const QSignalBlocker blocker(renderDevice); // the choice stays: no change
      const QString shownChoice = renderDevice->count() > 0 ? renderDevice->currentData().toString()
                                                            : render::renderDeviceChoice();
      renderDevice->clear();
      const QList<render::RenderDevice>& devices = listed.devices;
      // Automatic names the device it renders on among the listed ones
      // (mitcad#5527, chooseDevice's order); a long name is cut by the
      // list's size policy above.
      const QString automatic = listed.automaticText();
      renderDevice->addItem(automatic.isEmpty() ? tr("Automatic (the best GPU, else the CPU)") : automatic,
                            QStringLiteral("auto"));
      for (const render::RenderDevice& device : devices) {
        renderDevice->addItem(device.choiceText(),
                              device.type == QLatin1String("CPU") ? QStringLiteral("cpu") : device.id);
        renderDevice->setItemData(renderDevice->count() - 1,
                                  device.denoiserAvailable ? tr("Supports rendering and denoising on this device")
                                                           : tr("Renders on this device; uses CPU denoising"),
                                  Qt::ToolTipRole);
      }
      if (devices.isEmpty()) {
        renderDevice->addItem(tr("CPU"), QStringLiteral("cpu"));
        qWarning().noquote() << QStringLiteral("Render devices not listed: %1").arg(logname::text(listed.error));
      }
      if (renderDevice->findData(shownChoice) < 0) {
        // A device of an earlier run that is not there now: kept until
        // another is chosen (the worker renders on the CPU meanwhile).
        renderDevice->addItem(tr("Not found: %1").arg(shownChoice), shownChoice);
      }
      renderDevice->setCurrentIndex(renderDevice->findData(shownChoice));
      const QString noGpu = listed.noGpuReason(renderer);
      renderDevice->setToolTip(noGpu.isEmpty() ? tr("Where the Rendered view and Render Image render; the CPU "
                                                    "takes over when a GPU fails")
                                               : noGpu);
      renderDeviceNote->setText(noGpu.isEmpty() ? QString() : listed.noGpuNote(renderer));
      // In the form that holds the note now: composePreferencePages moves
      // the row to its page (mitcad#5812), also before a list read off the
      // UI thread arrives.
      QWidget* noteHolder = renderDeviceNote->parentWidget();
      if (auto* noteForm = qobject_cast<QFormLayout*>(noteHolder != nullptr ? noteHolder->layout() : nullptr)) {
        noteForm->setRowVisible(renderDeviceNote, !noGpu.isEmpty());
      }
      QStringList labels;
      for (int i = 0; i < renderDevice->count(); ++i) {
        labels << renderDevice->itemData(i).toString();
      }
      qDebug().noquote() << QStringLiteral("Preferences: render devices %1").arg(labels.join(QStringLiteral(", ")));
      qDebug().noquote() << QStringLiteral("Preferences: render device automatic item \"%1\"; note \"%2\"")
                                .arg(renderDevice->itemText(0), noGpu.isEmpty() ? QString() : listed.noGpuNote(renderer));
    };
    // Listed once per run: the worker is started only the first time, off
    // the UI thread (mitcad#5518: finding the GPUs loads their drivers, and
    // a real-time scanner checks the worker's start). Meanwhile the saved
    // choice shows, a device's as "Looking…".
    const render::RenderDeviceList listedBefore = render::RenderClient::deviceList(false);
    if (!listedBefore.devices.isEmpty()) {
      showDevices(listedBefore);
    } else {
      const QString savedChoice = render::renderDeviceChoice();
      renderDevice->addItem(tr("Automatic (the best GPU, else the CPU)"), QStringLiteral("auto"));
      renderDevice->addItem(tr("CPU"), QStringLiteral("cpu"));
      if (renderDevice->findData(savedChoice) < 0) {
        renderDevice->addItem(tr("Looking…"), savedChoice);
      }
      renderDevice->setCurrentIndex(renderDevice->findData(savedChoice));
      renderDevice->setToolTip(tr("Where the Rendered view and Render Image render; the CPU takes over when a GPU "
                                  "fails"));
      runBackgroundCheck(
          renderDevice, QStringLiteral("Preferences render devices"),
          [worker = render::RenderClient::workerChoice(), shipped = render::shippedWorkerExecutable()] {
            return render::RenderClient::deviceListOf(worker, shipped);
          },
          [showDevices](const render::RenderDeviceList& listed) { showDevices(listed); });
    }
  }
  // The render worker (mitcad#1332): the shipped mitcad-render, or one the
  // user built for this machine, such as an OptiX worker (docs/rendering.md
  // "Building an OptiX worker yourself"). A setting of the machine, kept in
  // the user's settings (render/worker); MITCAD_RENDER_WORKER overrides it.
  QComboBox* renderWorker = nullptr;
  if (m_render != nullptr) {
    renderWorker = new QComboBox;
    renderWorker->setObjectName(QStringLiteral("renderWorker"));
    renderWorker->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    renderWorker->setMinimumContentsLength(32);
    renderWorker->addItem(tr("Shipped (%1)").arg(QString::fromLatin1(render::kWorkerName)), QString());
    const QString picked = render::pickedWorker();
    if (!picked.isEmpty()) {
      renderWorker->addItem(QDir::toNativeSeparators(picked), picked);
      renderWorker->setItemData(1, picked, Qt::ToolTipRole);
      renderWorker->setCurrentIndex(1);
    }
    // The last item opens a file dialog; it is never the choice itself.
    renderWorker->addItem(tr("Choose a Worker…"));
    renderWorker->setToolTip(tr("The shipped worker, or one you built; the shaded 3D view, Section Analysis and sketches never "
                                "use it"));
    const auto shown = std::make_shared<int>(renderWorker->currentIndex());
    connect(renderWorker, &QComboBox::activated, host, [host, renderWorker, shown](int index) {
      if (index != renderWorker->count() - 1) {
        *shown = index;
        return;
      }
      // After the list has closed.
      QTimer::singleShot(0, renderWorker, [host, renderWorker, shown] {
        const QString start = dialogStartFolder(DialogGroup::Program, QString());
        const QString file = dialogOpenFileName(host, tr("Render Worker"), start);
        if (file.isEmpty()) {
          renderWorker->setCurrentIndex(*shown);
          return;
        }
        rememberDialogFolder(DialogGroup::Program, file);
        const QString path = QDir::fromNativeSeparators(file);
        if (renderWorker->count() == 3) {
          renderWorker->setItemText(1, QDir::toNativeSeparators(path));
          renderWorker->setItemData(1, path);
        } else {
          renderWorker->insertItem(1, QDir::toNativeSeparators(path), path);
        }
        renderWorker->setItemData(1, path, Qt::ToolTipRole);
        *shown = 1;
        renderWorker->setCurrentIndex(1);
        qDebug().noquote() << QStringLiteral("Preferences: render worker file %1").arg(path);
      });
    });
    display->addRow(tr("Render worker:"), renderWorker);
    // What the two settings above are for, and what they are not (mitcad#6956:
    // the page read as if the whole 3D view waited for a CUDA GPU).
    auto* renderUseNote = new QLabel(tr("Both are for the Rendered view and Render Image only."));
    renderUseNote->setObjectName(QStringLiteral("renderUseNote"));
    renderUseNote->setWordWrap(true);
    setRoleStyleSheet(renderUseNote, ColorRole::TextSecondary);
    display->addRow(QString(), renderUseNote);
    qDebug().noquote() << QStringLiteral("Preferences: render settings note \"%1\"").arg(renderUseNote->text());
    qDebug().noquote() << QStringLiteral("Preferences: render worker shown %1")
                              .arg(picked.isEmpty() ? QStringLiteral("shipped") : picked);
  }
  // MitCad's own theme (mitcad#1330): the desktop's colour scheme, or Light
  // or Dark whatever it is; applied at once, without a restart, in both
  // frontends (framework/AppTheme). The 3D view's background stays its own
  // setting above.
  auto* themeChoice = new QComboBox;
  themeChoice->setObjectName(QStringLiteral("preferencesTheme"));
  themeChoice->addItem(tr("System"), themeChoiceName(ThemeChoice::System));
  themeChoice->addItem(tr("Light"), themeChoiceName(ThemeChoice::Light));
  themeChoice->addItem(tr("Dark"), themeChoiceName(ThemeChoice::Dark));
  themeChoice->setCurrentIndex(themeChoice->findData(themeChoiceName(themePreference())));
  themeChoice->setToolTip(tr("The colors of MitCad's panels, cards and dialogs: the desktop's, or always light or "
                             "dark"));
  // Brightness in Dark (mitcad#3285, GitHub mitcad/Mitcad#1114,
  // view/ShadedBrightnessPreference.hpp): how brightly the 3D view lights
  // the shaded bodies while the theme is dark (Dark, or System on a dark
  // desktop), 40 to 100 % of the light theme's lighting, 75 % by default.
  // On the Theme row it belongs to, so that the page grows no taller (it
  // fits a 1366 x 768 screen). The view takes a change at once while
  // the theme is dark (put back when the dialog is cancelled); saved when
  // the dialog is accepted, at once in the Settings window, and every open
  // window lit with it (ShadedBrightnessNotifier). No mnemonic: no letter
  // of its label is free on this page.
  auto* darkBrightness = new QSpinBox;
  darkBrightness->setObjectName(QStringLiteral("preferencesDarkBrightness"));
  darkBrightness->setRange(kMinShadedBrightness, kMaxShadedBrightness);
  darkBrightness->setSingleStep(5);
  darkBrightness->setSuffix(tr(" %"));
  darkBrightness->setValue(savedDarkShadedBrightness());
  // A typed value is taken when it is complete, not at each digit.
  darkBrightness->setKeyboardTracking(false);
  darkBrightness->setToolTip(
      tr("How brightly the 3D view lights shaded bodies in the dark theme; 100 % is the light theme's"));
  themeChoice->ensurePolished();
  darkBrightness->ensurePolished();
  darkBrightness->setMaximumHeight(
      std::max(themeChoice->sizeHint().height(), themeChoice->minimumSizeHint().height()));
  auto* darkBrightnessLabel = new QLabel(tr("Brightness in Dark:"));
  darkBrightnessLabel->setBuddy(darkBrightness);
  connect(darkBrightness, &QSpinBox::valueChanged, host, [this](int percent) { applyShadedBrightness(percent); });
  const auto applyDarkBrightness = [darkBrightness] {
    const int percent = darkBrightness->value();
    if (saveDarkShadedBrightness(percent)) {
      qDebug().noquote() << QStringLiteral("Preferences: brightness in dark %1%").arg(percent);
    }
  };
  if (window != nullptr) {
    connect(darkBrightness, &QSpinBox::valueChanged, host, saving(applyDarkBrightness));
  } else {
    connect(dialog.get(), &QDialog::accepted, darkBrightness, applyDarkBrightness);
  }
  // The size of the whole UI (mitcad#1495, GitHub mitcad/Mitcad#194): Qt's
  // scale factor at the next start (framework/InterfaceSize). Saved when
  // the dialog is accepted, at once in the Settings window.
  auto* interfaceSize = new QComboBox;
  interfaceSize->setObjectName(QStringLiteral("preferencesInterfaceSize"));
  for (const int percent : kInterfaceSizes) {
    interfaceSize->addItem(tr("%1%").arg(percent), percent);
  }
  interfaceSize->setCurrentIndex(std::max(0, interfaceSize->findData(savedInterfaceSize())));
  interfaceSize->setToolTip(tr("Makes icons, texts, panels and the toolbar larger together"));
  auto* interfaceSizeNote = new QLabel(tr("Takes effect when MitCad starts again."));
  interfaceSizeNote->setObjectName(QStringLiteral("interfaceSizeNote"));
  setRoleStyleSheet(interfaceSizeNote, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6413)
  // The theme and the interface size, both about how MitCad's own UI looks,
  // in one row (mitcad#1751: Preferences fits a 1366 x 768 screen with the
  // focal lengths' row of mitcad#1717); Alt+I still reaches the size
  // through its label.
  auto* interfaceSizeLabel = new QLabel(tr("&Interface size:"));
  interfaceSizeLabel->setBuddy(interfaceSize);
  auto* interfaceSizeRow = new QHBoxLayout;
  interfaceSizeRow->addWidget(themeChoice);
  interfaceSizeRow->addSpacing(12);
  interfaceSizeRow->addWidget(darkBrightnessLabel);
  interfaceSizeRow->addWidget(darkBrightness);
  interfaceSizeRow->addSpacing(12);
  interfaceSizeRow->addWidget(interfaceSizeLabel);
  interfaceSizeRow->addWidget(interfaceSize);
  interfaceSizeRow->addWidget(interfaceSizeNote, 1);
  // A label of its own: a row of a layout gets no buddy from the form.
  auto* themeLabel = new QLabel(tr("&Theme:"));
  themeLabel->setBuddy(themeChoice);
  display->addRow(themeLabel, interfaceSizeRow);
  const auto saveInterfaceSizeChoice = [interfaceSize] {
    const int percent = interfaceSize->currentData().toInt();
    if (saveInterfaceSize(percent)) {
      qDebug().noquote() << QStringLiteral("Preferences: interface size %1% (at the next start)").arg(percent);
    }
  };
  if (window != nullptr) {
    connect(interfaceSize, &QComboBox::currentIndexChanged, host, saving(saveInterfaceSizeChoice));
  } else {
    connect(dialog.get(), &QDialog::accepted, interfaceSize, saveInterfaceSizeChoice);
  }
  // Text size and Icon size on top of Interface size, and the application
  // font's family (mitcad#1556, GitHub mitcad/Mitcad#207): 80 to 200 % in
  // steps of 5 %, at the next start (framework/UiSizes). Saved when the
  // dialog is accepted, at once in the Settings window.
  const QString nextStart = tr("Takes effect when MitCad starts again.");
  // A slider in steps of 5 % with its value after it, in the row. Text size
  // and Icon size share one row, so that the page stays low enough for a
  // 1366 x 768 screen (tools/ui-preferences-test.sh).
  auto* sizesRow = new QHBoxLayout;
  const auto addSizeTo = [](QHBoxLayout* intoRow, const QString& sliderName, const QString& tipText, int startPercent) {
    auto* sizeSlider = new QSlider(Qt::Horizontal);
    sizeSlider->setObjectName(sliderName);
    sizeSlider->setRange(kUiSizeMinimum / kUiSizeStep, kUiSizeMaximum / kUiSizeStep);
    sizeSlider->setSingleStep(1);
    sizeSlider->setPageStep(25 / kUiSizeStep);
    sizeSlider->setValue(startPercent / kUiSizeStep);
    sizeSlider->setToolTip(tipText);
    auto* sizeValue = new QLabel;
    sizeValue->setObjectName(sliderName + QStringLiteral("Value"));
    sizeValue->setMinimumWidth(sizeValue->fontMetrics().horizontalAdvance(tr("%1%").arg(kUiSizeMaximum)) + 4);
    const auto showSize = [sizeValue](int sizeSteps) { sizeValue->setText(tr("%1%").arg(sizeSteps * kUiSizeStep)); };
    showSize(sizeSlider->value());
    QObject::connect(sizeSlider, &QSlider::valueChanged, sizeValue, showSize);
    intoRow->addWidget(sizeSlider, 1);
    intoRow->addWidget(sizeValue);
    return sizeSlider;
  };
  const auto addSize = [sizesRow, addSizeTo](const QString& sliderName, const QString& tipText, int startPercent) {
    return addSizeTo(sizesRow, sliderName, tipText, startPercent);
  };
  QSlider* textSize = addSize(QStringLiteral("preferencesTextSize"),
                              tr("Makes texts smaller or larger, on top of the Interface size"), savedTextSize());
  sizesRow->addSpacing(12);
  auto* iconSizeLabel = new QLabel(tr("Ico&n size:"));
  sizesRow->addWidget(iconSizeLabel);
  QSlider* iconSize = addSize(QStringLiteral("preferencesIconSize"),
                              tr("Makes icons smaller or larger, on top of the Interface size"), savedIconSize());
  iconSizeLabel->setBuddy(iconSize);
  auto* textSizeLabel = new QLabel(tr("Te&xt size:"));
  textSizeLabel->setBuddy(textSize);
  display->addRow(textSizeLabel, sizesRow);
  // Command panel icon size (mitcad#7665): the icons of a command's panel at
  // a size of their own, without the toolbar's. Same as Icon size until one
  // is chosen; the slider then stands at Icon size. No mnemonic: every
  // letter of its label is taken on this page.
  const int savedPanelIcons = savedPanelIconSize();
  auto* panelIconRow = new QHBoxLayout;
  auto* panelIconSame = new QCheckBox(tr("Same as Icon size"));
  panelIconSame->setObjectName(QStringLiteral("preferencesPanelIconSame"));
  panelIconSame->setChecked(savedPanelIcons == kPanelIconSizeUnset);
  panelIconSame->setToolTip(tr("Off: the icons in the command panel get a size of their own"));
  panelIconRow->addWidget(panelIconSame);
  QSlider* panelIconSlider =
      addSizeTo(panelIconRow, QStringLiteral("preferencesPanelIconSize"),
                tr("Makes the icons in the command panel smaller or larger, not those of the toolbar"),
                savedPanelIcons == kPanelIconSizeUnset ? savedIconSize() : savedPanelIcons);
  panelIconSlider->setEnabled(!panelIconSame->isChecked());
  auto* panelIconSizeLabel = new QLabel(tr("Command panel icon size:"));
  panelIconSizeLabel->setBuddy(panelIconSlider);
  display->addRow(panelIconSizeLabel, panelIconRow);
  connect(panelIconSame, &QCheckBox::toggled, panelIconSlider, [panelIconSlider, iconSize](bool same) {
    panelIconSlider->setEnabled(!same);
    if (same) {
      panelIconSlider->setValue(iconSize->value());
    }
  });
  connect(iconSize, &QSlider::valueChanged, panelIconSlider, [panelIconSlider, panelIconSame](int sizeSteps) {
    if (panelIconSame->isChecked()) {
      panelIconSlider->setValue(sizeSteps);
    }
  });
  // The font: the system's, or an installed family.
  const QString savedFamily = savedFontFamily();
  auto* systemFont = new QCheckBox(tr("System"));
  systemFont->setObjectName(QStringLiteral("preferencesSystemFont"));
  systemFont->setChecked(savedFamily.isEmpty());
  systemFont->setToolTip(tr("Uses the system's font for the interface"));
  auto* fontFamily = new QFontComboBox;
  fontFamily->setObjectName(QStringLiteral("preferencesFontFamily"));
  fontFamily->setCurrentFont(QFont(savedFamily.isEmpty() ? QApplication::font().family() : savedFamily));
  fontFamily->setEnabled(!systemFont->isChecked());
  fontFamily->setToolTip(tr("The font of MitCad's texts, at the Text size"));
  connect(systemFont, &QCheckBox::toggled, fontFamily,
          [fontFamily](bool useSystem) { fontFamily->setEnabled(!useSystem); });
  auto* fontNote = new QLabel(nextStart);
  setRoleStyleSheet(fontNote, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6413)
  auto* fontRow = new QHBoxLayout;
  fontRow->addWidget(systemFont);
  fontRow->addWidget(fontFamily, 1);
  fontRow->addWidget(fontNote);
  auto* fontLabel = new QLabel(tr("&Font:"));
  fontLabel->setBuddy(fontFamily);
  display->addRow(fontLabel, fontRow);
  const auto saveTextSizeChoice = [textSize] {
    const int percent = textSize->value() * kUiSizeStep;
    if (saveTextSize(percent)) {
      qDebug().noquote() << QStringLiteral("Preferences: text size %1% (at the next start)").arg(percent);
    }
  };
  const auto saveIconSizeChoice = [iconSize] {
    const int percent = iconSize->value() * kUiSizeStep;
    if (saveIconSize(percent)) {
      qDebug().noquote() << QStringLiteral("Preferences: icon size %1% (at the next start)").arg(percent);
    }
  };
  const auto savePanelIconSizeChoice = [panelIconSame, panelIconSlider] {
    const int percent = panelIconSame->isChecked() ? kPanelIconSizeUnset : panelIconSlider->value() * kUiSizeStep;
    if (savePanelIconSize(percent)) {
      qDebug().noquote() << QStringLiteral("Preferences: command panel icon size %1 (at the next start)")
                                .arg(percent == kPanelIconSizeUnset ? QStringLiteral("the Icon size")
                                                                    : QStringLiteral("%1%").arg(percent));
    }
  };
  const auto saveFontChoice = [systemFont, fontFamily] {
    const QString family = systemFont->isChecked() ? QString() : fontFamily->currentFont().family();
    if (saveFontFamily(family)) {
      qDebug().noquote() << QStringLiteral("Preferences: font %1 (at the next start)")
                                .arg(family.isEmpty() ? QStringLiteral("the system's") : family);
    }
  };
  if (window != nullptr) {
    connect(textSize, &QSlider::valueChanged, host, saving(saveTextSizeChoice));
    connect(iconSize, &QSlider::valueChanged, host, saving(saveIconSizeChoice));
    connect(panelIconSame, &QCheckBox::toggled, host, saving(savePanelIconSizeChoice));
    connect(panelIconSlider, &QSlider::valueChanged, host, saving(savePanelIconSizeChoice));
    connect(systemFont, &QCheckBox::toggled, host, saving(saveFontChoice));
    connect(fontFamily, &QFontComboBox::currentFontChanged, host, saving(saveFontChoice));
  } else {
    connect(dialog.get(), &QDialog::accepted, textSize, saveTextSizeChoice);
    connect(dialog.get(), &QDialog::accepted, iconSize, saveIconSizeChoice);
    connect(dialog.get(), &QDialog::accepted, panelIconSlider, savePanelIconSizeChoice);
    connect(dialog.get(), &QDialog::accepted, fontFamily, saveFontChoice);
  }
  // The window's layout (mitcad#419), for the next starts: Docked or
  // Floating, the platform's until one is chosen. Not in the native macOS
  // frontend, which has its own.
  QComboBox* layoutChoice = nullptr;
  // The timeline as the strip at the bottom or the History list under the
  // Browser (mitcad#2427, GitHub mitcad/Mitcad#581), beside the Layout (the
  // page fits a 768 px high screen): applied to every window when the
  // dialog is accepted, at once in the Settings window.
  auto* timelineChoice = new QComboBox;
  timelineChoice->setObjectName(QStringLiteral("timelinePresentation"));
  timelineChoice->addItem(tr("Strip"), timelinePresentationId(TimelinePresentation::Strip));
  timelineChoice->addItem(tr("History list"), timelinePresentationId(TimelinePresentation::HistoryList));
  timelineChoice->setCurrentIndex(
      std::max(0, timelineChoice->findData(timelinePresentationId(timelinePresentation()))));
  timelineChoice->setToolTip(tr("Strip: icons at the bottom; History list: named rows under the Browser"));
  auto* timelineLabel = new QLabel(tr("Timeline:"));
  timelineLabel->setBuddy(timelineChoice);
  // The Browser rows' spacing (mitcad#2513, GitHub mitcad/Mitcad#675), on
  // the same row (the page fits a 768 px high screen): Compact, Standard
  // (the default, the rows as they always were) or Comfortable, in both
  // layouts; applied to every window's Browser when the dialog is accepted,
  // at once in the Settings window. No mnemonic: every letter of its label
  // is taken on this page.
  auto* rowSpacingChoice = new QComboBox;
  rowSpacingChoice->setObjectName(QStringLiteral("browserRowSpacing"));
  rowSpacingChoice->addItem(tr("Compact"), browserRowSpacingId(BrowserRowSpacing::Compact));
  rowSpacingChoice->addItem(tr("Standard"), browserRowSpacingId(BrowserRowSpacing::Standard));
  rowSpacingChoice->addItem(tr("Comfortable"), browserRowSpacingId(BrowserRowSpacing::Comfortable));
  rowSpacingChoice->setCurrentIndex(
      std::max(0, rowSpacingChoice->findData(browserRowSpacingId(browserRowSpacing()))));
  rowSpacingChoice->setToolTip(tr("Compact: more Browser rows in sight; Comfortable: roomier rows"));
  auto* rowSpacingLabel = new QLabel(tr("Browser row spacing:"));
  rowSpacingLabel->setBuddy(rowSpacingChoice);
  // The History list rows' spacing (mitcad#4121, GitHub
  // mitcad/Mitcad#1384), beside the Browser's on the same row (the page
  // fits a 768 px high screen): the same three choices for the History
  // list's rows alone, applied to every window's History list when the
  // dialog is accepted, at once in the Settings window. No mnemonic, as the
  // Browser's.
  auto* historySpacingChoice = new QComboBox;
  historySpacingChoice->setObjectName(QStringLiteral("historyRowSpacing"));
  historySpacingChoice->addItem(tr("Compact"), browserRowSpacingId(BrowserRowSpacing::Compact));
  historySpacingChoice->addItem(tr("Standard"), browserRowSpacingId(BrowserRowSpacing::Standard));
  historySpacingChoice->addItem(tr("Comfortable"), browserRowSpacingId(BrowserRowSpacing::Comfortable));
  historySpacingChoice->setCurrentIndex(
      std::max(0, historySpacingChoice->findData(browserRowSpacingId(historyRowSpacing()))));
  historySpacingChoice->setToolTip(tr("Compact: more History list rows in sight; Comfortable: roomier rows"));
  auto* historySpacingLabel = new QLabel(tr("History list row spacing:"));
  historySpacingLabel->setBuddy(historySpacingChoice);
  // Show hints in the message band (mitcad#4535, GitHub mitcad/Mitcad#1486),
  // in a row of its own under the Layout's row (mitcad#4770: at its end it made
  // the Display pane wider than a 1366 x 768 screen on macOS): on by default; off,
  // the Floating layout's message band leaves hints out
  // (MessageLog::setHintsShown) and View › Message History still lists
  // them; the Docked status bar's line is not affected. Saved when the
  // dialog is accepted, at once in the Settings window; every window
  // follows at once (MessageBandHintsNotifier). No mnemonic: every letter
  // of its label is taken on this page.
  auto* bandHints = new QCheckBox(tr("Show hints in the message band"));
  bandHints->setObjectName(QStringLiteral("messageBandHints"));
  bandHints->setChecked(savedMessageBandHints());
  bandHints->setToolTip(tr("Off: the Floating layout's band leaves hints out; View › Message History lists them"));
  const auto applyBandHints = [bandHints] {
    if (saveMessageBandHints(bandHints->isChecked())) {
      qDebug().noquote() << QStringLiteral("Preferences: message band hints %1")
                                .arg(bandHints->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"));
    }
  };
  if (window != nullptr) {
    connect(bandHints, &QCheckBox::toggled, host, saving(applyBandHints));
  } else {
    connect(dialog.get(), &QDialog::accepted, bandHints, applyBandHints);
  }
  // Keep messages in the band (mitcad#6253): how long the message band
  // shows a message in full, 6 s (a warning 10 s) by default
  // (MessageLog::lifetime); an error and a message with a button keep their
  // own rule. Saved when the dialog is accepted, at once in the Settings
  // window; every window and frontend follows at once
  // (MessageBandTimeNotifier). No mnemonic: every letter of its label is
  // taken on this page.
  auto* bandTime = new QComboBox;
  bandTime->setObjectName(QStringLiteral("messageBandTime"));
  for (const MessageBandTime time : {MessageBandTime::Standard, MessageBandTime::Long, MessageBandTime::UntilClosed}) {
    bandTime->addItem(messageBandTimeText(time), messageBandTimeId(time));
  }
  bandTime->setCurrentIndex(std::max(0, bandTime->findData(messageBandTimeId(savedMessageBandTime()))));
  bandTime->setToolTip(tr("How long the Floating layout's band shows a message or a hint before it fades"));
  auto* bandTimeLabel = new QLabel(tr("Keep messages in the band:"));
  bandTimeLabel->setBuddy(bandTime);
  const auto applyBandTime = [bandTime] {
    const MessageBandTime chosen = messageBandTimeFromId(bandTime->currentData().toString());
    if (saveMessageBandTime(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: message band time %1").arg(messageBandTimeId(chosen));
    }
  };
  if (window != nullptr) {
    connect(bandTime, &QComboBox::currentIndexChanged, host, saving(applyBandTime));
  } else {
    connect(dialog.get(), &QDialog::accepted, bandTime, applyBandTime);
  }
  if (layoutChoosable()) {
    layoutChoice = new QComboBox;
    layoutChoice->setObjectName(QStringLiteral("layout"));
    layoutChoice->addItem(tr("Docked"), int(ChromeStyle::Docked));
    layoutChoice->addItem(tr("Floating"), int(ChromeStyle::Floating));
    layoutChoice->setCurrentIndex(layoutChoice->findData(int(layoutPreference().value_or(defaultChromeStyle()))));
    layoutChoice->setToolTip(tr("Docked: panels in docks around the 3D view; Floating: cards over it"));
    auto* layoutRow = new QHBoxLayout;
    layoutRow->addWidget(layoutChoice);
    layoutRow->addSpacing(12);
    layoutRow->addWidget(timelineLabel);
    layoutRow->addWidget(timelineChoice);
    layoutRow->addSpacing(12);
    layoutRow->addWidget(rowSpacingLabel);
    layoutRow->addWidget(rowSpacingChoice);
    layoutRow->addSpacing(12);
    layoutRow->addWidget(historySpacingLabel);
    layoutRow->addWidget(historySpacingChoice);
    layoutRow->addStretch(1);
    auto* layoutLabel = new QLabel(tr("&Layout:"));
    layoutLabel->setBuddy(layoutChoice);
    display->addRow(layoutLabel, layoutRow);
  } else {
    auto* timelineRow = new QHBoxLayout;
    timelineRow->addWidget(timelineChoice);
    timelineRow->addSpacing(12);
    timelineRow->addWidget(rowSpacingLabel);
    timelineRow->addWidget(rowSpacingChoice);
    timelineRow->addSpacing(12);
    timelineRow->addWidget(historySpacingLabel);
    timelineRow->addWidget(historySpacingChoice);
    timelineRow->addStretch(1);
    display->addRow(timelineLabel, timelineRow);
  }
  // Where a sketch's work steps show (mitcad#5214, GitHub
  // mitcad/Mitcad#1705), on the row of the message band's hints (the page
  // fits a 768 px high screen): in the timeline's place while a sketch is
  // edited (the default, as it always was), or above the timeline, which
  // stays in sight with the edited sketch marked, and above a sketch's cell
  // or row outside sketch mode. Applied to every window when the dialog is
  // accepted, at once in the Settings window. No mnemonic: every letter of
  // its label is taken on this page.
  auto* stepsChoice = new QComboBox;
  stepsChoice->setObjectName(QStringLiteral("sketchStepsPlace"));
  stepsChoice->addItem(tr("In place of the timeline"), sketchStepsPlaceId(SketchStepsPlace::InPlace));
  stepsChoice->addItem(tr("Above the timeline"), sketchStepsPlaceId(SketchStepsPlace::Above));
  stepsChoice->setCurrentIndex(std::max(0, stepsChoice->findData(sketchStepsPlaceId(sketchStepsPlace()))));
  stepsChoice->setToolTip(tr("Above the timeline: the timeline stays in sight while a sketch is edited"));
  auto* stepsLabel = new QLabel(tr("Sketch steps:"));
  stepsLabel->setBuddy(stepsChoice);
  {
    if (window != nullptr) {
      // macOS sizes a check box a few pixels short of its text.
      bandHints->ensurePolished();
      bandHints->setMinimumWidth(bandHints->sizeHint().width() + 8);
    }
    auto* hintsRow = new QHBoxLayout;
    hintsRow->addWidget(bandHints);
    hintsRow->addSpacing(12);
    hintsRow->addWidget(stepsLabel);
    hintsRow->addWidget(stepsChoice);
    hintsRow->addStretch(1);
    if (window != nullptr) {
      display->addRow(QString(), hintsRow);
    } else {
      display->addRow(hintsRow);
    }
    // How long the band keeps a message (mitcad#6253), in a row of its own
    // under its hints: beside them the row would be the page's widest on
    // macOS (mitcad#4770), and in the form's label column its label would
    // widen every row.
    auto* bandTimeRow = new QHBoxLayout;
    bandTimeRow->addWidget(bandTimeLabel);
    bandTimeRow->addWidget(bandTime);
    bandTimeRow->addStretch(1);
    if (window != nullptr) {
      display->addRow(QString(), bandTimeRow);
    } else {
      display->addRow(bandTimeRow);
    }
  }
  const auto applyStepsPlace = [stepsChoice] {
    const SketchStepsPlace chosen = sketchStepsPlaceFromId(stepsChoice->currentData().toString());
    if (chosen != sketchStepsPlace()) {
      qDebug().noquote() << QStringLiteral("Preferences: sketch steps %1")
                                .arg(chosen == SketchStepsPlace::Above ? QStringLiteral("above")
                                                                       : QStringLiteral("in place"));
    }
    setSketchStepsPlace(chosen);
  };
  if (window != nullptr) {
    connect(stepsChoice, &QComboBox::currentIndexChanged, host, saving(applyStepsPlace));
  } else {
    connect(dialog.get(), &QDialog::accepted, stepsChoice, applyStepsPlace);
  }
  // Drag the Timeline out by its edge (mitcad#6989), in a row of its own in
  // the page's Timeline section: on by default; off, a drag on the edge of
  // the Floating layout's strip leaves it at the bottom, and View › Panels ›
  // Timeline in Separate Window still puts it in its window. Applied to
  // every window when the dialog is accepted, at once in the Settings
  // window. No mnemonic, as the section's other rows.
  auto* dragOut = new QCheckBox(tr("Drag the Timeline out by its edge"));
  dragOut->setObjectName(QStringLiteral("timelineDragOut"));
  dragOut->setChecked(timelineDragOut());
  dragOut->setToolTip(tr("Off: the Floating layout's strip stays at the bottom when its edge is dragged"));
  {
    if (window != nullptr) {
      // macOS sizes a check box a few pixels short of its text.
      dragOut->ensurePolished();
      dragOut->setMinimumWidth(dragOut->sizeHint().width() + 8);
    }
    auto* dragOutRow = new QHBoxLayout;
    dragOutRow->addWidget(dragOut);
    dragOutRow->addStretch(1);
    if (window != nullptr) {
      display->addRow(QString(), dragOutRow);
    } else {
      display->addRow(dragOutRow);
    }
  }
  const auto applyDragOut = [dragOut] {
    const bool on = dragOut->isChecked();
    if (on != timelineDragOut()) {
      qDebug().noquote() << QStringLiteral("Preferences: timeline drag-out %1")
                                .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
    }
    setTimelineDragOut(on);
  };
  if (window != nullptr) {
    connect(dragOut, &QCheckBox::toggled, host, saving(applyDragOut));
  } else {
    connect(dialog.get(), &QDialog::accepted, dragOut, applyDragOut);
  }
  const auto applyRowSpacing = [rowSpacingChoice] {
    const BrowserRowSpacing chosen = browserRowSpacingFromId(rowSpacingChoice->currentData().toString());
    if (chosen != browserRowSpacing()) {
      qDebug().noquote() << QStringLiteral("Preferences: browser row spacing %1").arg(browserRowSpacingId(chosen));
    }
    setBrowserRowSpacing(chosen);
  };
  if (window != nullptr) {
    connect(rowSpacingChoice, &QComboBox::currentIndexChanged, host, saving(applyRowSpacing));
  } else {
    connect(dialog.get(), &QDialog::accepted, rowSpacingChoice, applyRowSpacing);
  }
  const auto applyHistorySpacing = [historySpacingChoice] {
    const BrowserRowSpacing chosen = browserRowSpacingFromId(historySpacingChoice->currentData().toString());
    if (chosen != historyRowSpacing()) {
      qDebug().noquote() << QStringLiteral("Preferences: history list row spacing %1").arg(browserRowSpacingId(chosen));
    }
    setHistoryRowSpacing(chosen);
  };
  if (window != nullptr) {
    connect(historySpacingChoice, &QComboBox::currentIndexChanged, host, saving(applyHistorySpacing));
  } else {
    connect(dialog.get(), &QDialog::accepted, historySpacingChoice, applyHistorySpacing);
  }
  const auto applyTimelinePresentation = [timelineChoice] {
    const TimelinePresentation chosen = timelinePresentationFromId(timelineChoice->currentData().toString());
    if (chosen != timelinePresentation()) {
      qDebug().noquote() << QStringLiteral("Preferences: timeline %1").arg(timelinePresentationId(chosen));
    }
    setTimelinePresentation(chosen);
  };
  if (window != nullptr) {
    connect(timelineChoice, &QComboBox::currentIndexChanged, host, saving(applyTimelinePresentation));
  } else {
    connect(dialog.get(), &QDialog::accepted, timelineChoice, applyTimelinePresentation);
  }
  // The quick-access group (mitcad#1189), beside the Layout: shown by
  // default; unchecked, it is not shown in either layout (nor in the AppKit
  // toolbar), and its choice of commands stays for when it is shown again.
  auto* quickAccess = new QCheckBox(tr("Show &quick-access toolbar"));
  quickAccess->setObjectName(QStringLiteral("quickAccessVisible"));
  quickAccess->setChecked(QuickAccessSettings::loadVisible());
  quickAccess->setToolTip(tr("The buttons of the commands you chose, after the workspace tabs"));
  // Toolbar labels (mitcad#1936, GitHub mitcad/Mitcad#356) on the same row,
  // both about the toolbar (Preferences fits a 768 px high screen): the
  // icons only, or a short label under each icon, applied to every window's
  // ribbon when the dialog is accepted, at once in the Settings window. No
  // mnemonic: every letter of its label is taken on this page.
  auto* ribbonLabels = new QComboBox;
  ribbonLabels->setObjectName(QStringLiteral("ribbonLabels"));
  ribbonLabels->addItem(tr("Icons only"), ribbonLabelsId(RibbonLabels::IconsOnly));
  ribbonLabels->addItem(tr("Labels under icons"), ribbonLabelsId(RibbonLabels::UnderIcons));
  ribbonLabels->setCurrentIndex(ribbonLabels->findData(ribbonLabelsId(savedRibbonLabels())));
  ribbonLabels->setToolTip(tr("Shows a short name under the icon of each toolbar button"));
  auto* ribbonLabelsLabel = new QLabel(tr("Toolbar labels:"));
  ribbonLabelsLabel->setBuddy(ribbonLabels);
  // Restore Default Layout (mitcad#1951): the user's changes to where the
  // commands sit (the command layout's user layer) and the toolbar's pins
  // removed, at once in every window; the Docked layout's panels too, their
  // kept arrangement forgotten (mitcad#2070).
  auto* restoreLayout = new QPushButton(tr("Restore Default Layout"));
  restoreLayout->setObjectName(QStringLiteral("restoreDefaultLayout"));
  restoreLayout->setToolTip(
      tr("Puts the toolbar, menus, Timeline and Docked layout's panels back in their default places"));
  restoreLayout->setAutoDefault(false);
  connect(restoreLayout, &QPushButton::clicked, restoreLayout, [] {
    CommandLayoutStore::instance().restoreDefault();
    if (WindowManager* manager = WindowManager::instance()) {
      manager->restoreDefaultDocks();
    }
    qDebug().noquote() << QStringLiteral("Preferences: layout restored to the default");
  });
  auto* toolbarRow = new QHBoxLayout;
  toolbarRow->addWidget(quickAccess);
  toolbarRow->addSpacing(12);
  toolbarRow->addWidget(ribbonLabelsLabel);
  toolbarRow->addWidget(ribbonLabels);
  toolbarRow->addSpacing(12);
  toolbarRow->addWidget(restoreLayout);
  toolbarRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    quickAccess->ensurePolished();
    quickAccess->setMinimumWidth(quickAccess->sizeHint().width() + 8);
  }
  control(display, toolbarRow);
  // Panel layouts (mitcad#3634, GitHub mitcad/Mitcad#1232,
  // view/PanelLayoutsPreference.hpp): the captured arrangements of the
  // Docked panels, the default one for new designs; each button acts at
  // once. Only in the Docked layout, whose panels it captures. No mnemonic:
  // every letter of its label is taken on this page.
  if (chromeStyle() == ChromeStyle::Docked) {
    auto* panelLayoutsLabel = new QLabel(tr("Panel layouts:"));
    QWidget* panelLayouts = createPanelLayoutsEditor(displayBox);
    panelLayoutsLabel->setBuddy(panelLayouts->findChild<QWidget*>(QStringLiteral("panelLayoutList")));
    display->addRow(panelLayoutsLabel, panelLayouts);
  }
  const auto applyRibbonLabels = [ribbonLabels] {
    const RibbonLabels chosen =
        ribbonLabelsFromId(ribbonLabels->currentData().toString()).value_or(RibbonLabels::IconsOnly);
    if (saveRibbonLabels(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: ribbon labels %1").arg(ribbonLabelsId(chosen));
    }
  };
  if (window != nullptr) {
    connect(ribbonLabels, &QComboBox::currentIndexChanged, host, saving(applyRibbonLabels));
  } else {
    connect(dialog.get(), &QDialog::accepted, ribbonLabels, applyRibbonLabels);
  }
  const auto applyQuickAccess = [quickAccess] {
    if (QuickAccessSettings::saveVisible(quickAccess->isChecked())) {
      qDebug().noquote() << QStringLiteral("Preferences: quick-access toolbar %1")
                                .arg(quickAccess->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"));
    }
  };
  if (window != nullptr) {
    // The Settings window stays open: the group's own Hide Quick-Access
    // Toolbar unchecks it there too.
    connect(&QuickAccessNotifier::instance(), &QuickAccessNotifier::visibilityChanged, quickAccess,
            [quickAccess](bool visible) {
              const QSignalBlocker blocker(quickAccess);
              quickAccess->setChecked(visible);
            });
  }
  // The menu bar (mitcad#1620, Windows and Linux): shown by default;
  // cleared, it is hidden in either layout, a ☰ button before Undo and Redo
  // opens its menus, and Alt shows it until its menu closes (MenuBarReveal).
  // Not offered where the top bar holds the menus and the menu bar never
  // shows: Windows and Linux in both layouts (mitcad#1990, mitcad#2082), so
  // nowhere now; kept for a build without the top bar.
  // The Boost development button (mitcad#1990): shown by default, hidden
  // by its own ×; offered where the window has it (the Floating top bar of
  // Windows and Linux, the Docked toolbar), beside Show the menu bar where
  // that is offered too (Preferences fits a 768 px high screen).
  QCheckBox* boostShown = nullptr;
  if (chromeStyle() == ChromeStyle::Docked || floatingTopCards()) {
    boostShown = new QCheckBox(tr("Show the Boost development button"));
    boostShown->setObjectName(QStringLiteral("boostVisible"));
    boostShown->setChecked(BoostSettings::loadVisible());
    boostShown->setToolTip(tr("The button at the toolbar's right that supports MitCad on Ko-fi"));
    if (window != nullptr) {
      // macOS sizes a check box a few pixels short of its text (as control()).
      boostShown->ensurePolished();
      boostShown->setMinimumWidth(boostShown->sizeHint().width() + 8);
    }
    const auto applyBoost = [boostShown] {
      if (BoostSettings::saveVisible(boostShown->isChecked())) {
        qDebug().noquote() << QStringLiteral("Preferences: Boost development button %1")
                                  .arg(boostShown->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"));
      }
    };
    if (window != nullptr) {
      connect(boostShown, &QCheckBox::toggled, host, saving(applyBoost));
      // The Settings window stays open: the button's own × unchecks it
      // there too.
      connect(&BoostNotifier::instance(), &BoostNotifier::visibilityChanged, boostShown, [boostShown](bool visible) {
        const QSignalBlocker blocker(boostShown);
        boostShown->setChecked(visible);
      });
    } else {
      connect(dialog.get(), &QDialog::accepted, boostShown, applyBoost);
    }
  }
  // The Discord button (mitcad#2159): shown by default, hidden by its own
  // × apart from Boost development; offered where the window has it, on
  // Show the Boost development button's row.
  QCheckBox* discordShown = nullptr;
  if (chromeStyle() == ChromeStyle::Docked || floatingTopCards()) {
    discordShown = new QCheckBox(tr("Show the Discord button"));
    discordShown->setObjectName(QStringLiteral("discordVisible"));
    discordShown->setChecked(DiscordSettings::loadVisible());
    discordShown->setToolTip(tr("The button beside Boost development that opens MitCad's Discord server"));
    if (window != nullptr) {
      // macOS sizes a check box a few pixels short of its text (as control()).
      discordShown->ensurePolished();
      discordShown->setMinimumWidth(discordShown->sizeHint().width() + 8);
    }
    const auto applyDiscord = [discordShown] {
      if (DiscordSettings::saveVisible(discordShown->isChecked())) {
        qDebug().noquote() << QStringLiteral("Preferences: Discord button %1")
                                  .arg(discordShown->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"));
      }
    };
    if (window != nullptr) {
      connect(discordShown, &QCheckBox::toggled, host, saving(applyDiscord));
      // The Settings window stays open: the button's own × unchecks it
      // there too.
      connect(&DiscordNotifier::instance(), &DiscordNotifier::visibilityChanged, discordShown,
              [discordShown](bool visible) {
                const QSignalBlocker blocker(discordShown);
                discordShown->setChecked(visible);
              });
    } else {
      connect(dialog.get(), &QDialog::accepted, discordShown, applyDiscord);
    }
  }
  if (MenuBarSettings::offered() && !floatingTopCards()) {
    // Alt+U: Alt+E is Convergence's (mitcad#3068).
    auto* menuBarShown = new QCheckBox(tr("Show the men&u bar"));
    menuBarShown->setObjectName(QStringLiteral("menuBarVisible"));
    menuBarShown->setChecked(MenuBarSettings::loadShown());
    menuBarShown->setToolTip(tr("Off: the menus are under the ☰ button before Undo, and Alt shows them"));
    if (boostShown != nullptr || discordShown != nullptr) {
      // All on one row.
      auto* checksRow = new QHBoxLayout;
      checksRow->addWidget(menuBarShown);
      for (QCheckBox* check : {boostShown, discordShown}) {
        if (check != nullptr) {
          checksRow->addSpacing(12);
          checksRow->addWidget(check);
        }
      }
      checksRow->addStretch(1);
      control(display, checksRow);
      boostShown = nullptr;
      discordShown = nullptr;
    } else {
      control(display, menuBarShown);
    }
    const auto applyMenuBar = [menuBarShown] {
      if (MenuBarSettings::saveShown(menuBarShown->isChecked())) {
        qDebug().noquote() << QStringLiteral("Preferences: menu bar %1")
                                  .arg(menuBarShown->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"));
      }
    };
    if (window != nullptr) {
      connect(menuBarShown, &QCheckBox::toggled, host, saving(applyMenuBar));
    } else {
      connect(dialog.get(), &QDialog::accepted, menuBarShown, applyMenuBar);
    }
  }
  if (boostShown != nullptr && discordShown != nullptr) {
    // The top bar's two pills' checks on one row.
    auto* pillsRow = new QHBoxLayout;
    pillsRow->addWidget(boostShown);
    pillsRow->addSpacing(12);
    pillsRow->addWidget(discordShown);
    pillsRow->addStretch(1);
    control(display, pillsRow);
  } else if (boostShown != nullptr) {
    control(display, boostShown);
  } else if (discordShown != nullptr) {
    control(display, discordShown);
  }
#if defined(Q_OS_MACOS) && !defined(MITCAD_MAC_UI)
  // The window's own File, Edit, ... menu bar (experiment/macos-shared-qt-ui):
  // the system menu bar shows the same menus, so it is off by default.
  // Alt+U as the menu bar's elsewhere (Alt+M is Small circles', mitcad#3068).
  auto* windowMenuBar = new QCheckBox(tr("Show the men&u bar in the window"));
  windowMenuBar->setObjectName(QStringLiteral("windowMenuBarVisible"));
  windowMenuBar->setChecked(DocumentFrame::windowMenuBarShown());
  windowMenuBar->setToolTip(tr("File, Edit, View, Tools, Window and Help under the title bar too"));
  control(display, windowMenuBar);
  const auto applyWindowMenuBar = [windowMenuBar] {
    if (DocumentFrame::setWindowMenuBarShown(windowMenuBar->isChecked())) {
      qDebug().noquote() << QStringLiteral("Preferences: window menu bar %1")
                                .arg(windowMenuBar->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"));
    }
  };
  if (window != nullptr) {
    connect(windowMenuBar, &QCheckBox::toggled, host, saving(applyWindowMenuBar));
  } else {
    connect(dialog.get(), &QDialog::accepted, windowMenuBar, applyWindowMenuBar);
  }
#endif
  // The layout chosen when the window opened or last applied.
  const auto layoutApplied = std::make_shared<int>(layoutChoice != nullptr ? layoutChoice->currentData().toInt() : -1);
  // The Browser's background in the Floating layout (mitcad#419): its card,
  // or a box of its own behind each row; it applies at once. Also in the
  // Docked layout (mitcad#429), for the Floating layout's next start, so that
  // the layout and the background are chosen in one visit.
  QComboBox* browserBackground = nullptr;
  QSpinBox* browserRowsShare = nullptr;
  // Where the Browser rows' Activate radio button and Show eye are
  // (mitcad#2223): Classic (where they always were) or Right (a column at
  // the row's right edge), in every layout. On the background's row when
  // there is one, so that the page grows no higher; else on a row of their
  // own.
  const auto placeChoice = [](const char* name, BrowserControlPlace saved, const QString& tip) {
    auto* choice = new QComboBox;
    choice->setObjectName(QLatin1String(name));
    choice->addItem(tr("Classic"), browserControlPlaceId(BrowserControlPlace::Classic));
    choice->addItem(tr("Right"), browserControlPlaceId(BrowserControlPlace::Right));
    choice->setCurrentIndex(std::max(0, choice->findData(browserControlPlaceId(saved))));
    choice->setToolTip(tip);
    return choice;
  };
  QComboBox* browserActivatePlaceChoice =
      placeChoice("browserActivatePlace", browserActivatePlace(),
                  tr("Classic: the radio button after the component's name; Right: in a column at the row's right "
                     "edge"));
  QComboBox* browserEyePlaceChoice =
      placeChoice("browserEyePlace", browserEyePlace(),
                  tr("Classic: the eye before the row's icon; Right: in a column at the row's right edge"));
  auto* browserControls = new QWidget;
  {
    QHBoxLayout* controlsLayout =
        window != nullptr ? new QHBoxLayout(browserControls) : new SettingRowLayout(browserControls);
    controlsLayout->setContentsMargins(0, 0, 0, 0);
    auto* activateLabel = new QLabel(tr("Browser Activate button:"));
    activateLabel->setBuddy(browserActivatePlaceChoice);
    auto* eyeLabel = new QLabel(tr("Browser Show eye:"));
    eyeLabel->setBuddy(browserEyePlaceChoice);
    controlsLayout->addWidget(activateLabel);
    controlsLayout->addWidget(browserActivatePlaceChoice);
    controlsLayout->addSpacing(12);
    controlsLayout->addWidget(eyeLabel);
    controlsLayout->addWidget(browserEyePlaceChoice);
    controlsLayout->addStretch(1);
  }
  if (chromeStyle() == ChromeStyle::Floating || layoutChoosable()) {
    browserBackground = new QComboBox;
    browserBackground->setObjectName(QStringLiteral("browserBackground"));
    browserBackground->addItem(tr("Card"), browserBackgroundId(BrowserBackground::Card));
    browserBackground->addItem(tr("Rows"), browserBackgroundId(BrowserBackground::Rows));
    browserBackground->setCurrentIndex(
        browserBackground->findData(browserBackgroundId(savedBrowserBackground())));
    browserBackground->setToolTip(tr("Card: the Browser on a card; Rows: each row on a small box of its own"));
    // With Rows, the widest the rows grow, as a share of the view's width
    // (mitcad#1932); a longer name is elided. On the background's row, so
    // that the page grows no higher (it fills a 768 px high screen).
    browserRowsShare = new QSpinBox;
    browserRowsShare->setObjectName(QStringLiteral("browserRowsShare"));
    browserRowsShare->setRange(kMinimumBrowserRowsShare, kMaximumBrowserRowsShare);
    browserRowsShare->setSingleStep(5);
    browserRowsShare->setSuffix(QStringLiteral(" %"));
    browserRowsShare->setValue(savedBrowserRowsShare());
    browserRowsShare->setToolTip(
        tr("With Rows, the Browser widens to its longest name, up to this share of the view's width"));
    auto* browserRow = new QWidget;
    QHBoxLayout* browserRowLayout =
        window != nullptr ? new QHBoxLayout(browserRow) : new SettingRowLayout(browserRow);
    browserRowLayout->setContentsMargins(0, 0, 0, 0);
    browserRowLayout->addWidget(browserBackground);
    // Alt+R: Alt+O is Orientation cube's (mitcad#3068).
    auto* browserRowsLabel = new QLabel(tr("&Rows at most:"));
    browserRowsLabel->setBuddy(browserRowsShare);
    browserRowLayout->addSpacing(12);
    browserRowLayout->addWidget(browserRowsLabel);
    browserRowLayout->addWidget(browserRowsShare);
    browserRowLayout->addSpacing(12);
    browserRowLayout->addWidget(browserControls, 1); // mitcad#2223
    auto* browserBackgroundLabel = new QLabel(tr("&Browser background:"));
    browserBackgroundLabel->setBuddy(browserBackground);
    display->addRow(browserBackgroundLabel, browserRow);
    if (chromeStyle() != ChromeStyle::Floating) {
      // The controls' places beside it apply in every layout.
      auto* note = new QLabel(tr("The background applies in the Floating layout."));
      note->setObjectName(QStringLiteral("browserBackgroundNote"));
      setRoleStyleSheet(note, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6413)
      display->addRow(QString(), note);
    }
    if (window == nullptr) {
      // Where it is once the dialog shows (UI tests).
      QTimer::singleShot(0, browserBackground, [this, browserBackground] {
        if (browserBackground->isVisible()) {
          const QPoint at = browserBackground->mapToGlobal(browserBackground->rect().center()) -
                            m_window->mapToGlobal(QPoint(0, 0));
          qDebug().noquote() << QStringLiteral("Preferences browser background at %1,%2").arg(at.x()).arg(at.y());
        }
      });
    }
  } else {
    display->addRow(QString(), browserControls);
  }
  // Everything outside the active component as ghosts (mitcad#420): saved
  // and applied when the dialog is accepted, at once in the Settings window.
  auto* ghostInactive = new QCheckBox(tr("&Ghost inactive components"));
  ghostInactive->setObjectName(QStringLiteral("ghostInactive"));
  ghostInactive->setChecked(m_settings.ghostInactive);
  ghostInactive->setToolTip(tr("Draws everything outside the active component faded"));
  const auto applyGhostInactive = [this, ghostInactive] {
    if (ghostInactive->isChecked() == m_settings.ghostInactive) {
      return;
    }
    m_settings.ghostInactive = ghostInactive->isChecked();
    m_settings.save(ViewSettings::KeyGhostInactive);
    share(ViewSettings::KeyGhostInactive);
    m_viewer.setGhostInactive(m_settings.ghostInactive);
    qDebug().noquote()
        << QStringLiteral("Preferences: ghost inactive components %1").arg(onOff(m_settings.ghostInactive));
  };
  // Picks take the active component's items first (mitcad#420).
  // Alt+K, so that Origin planes can take Alt+P (mitcad#3068).
  auto* activePickPriority = new QCheckBox(tr("Pic&k the active component first"));
  activePickPriority->setObjectName(QStringLiteral("activePickPriority"));
  activePickPriority->setChecked(m_settings.activePickPriority);
  activePickPriority->setToolTip(
      tr("A click takes the active component's items before nearer ones of other components"));
  // The active component's header row tinted in its component's colour in
  // the Browser (mitcad#2618, GitHub mitcad/Mitcad#670), off by default:
  // saved and applied to every window's Browser when the dialog is
  // accepted, at once in the Settings window. No mnemonic: every letter of
  // its label is taken on this page.
  auto* highlightActive = new QCheckBox(tr("Highlight the active component in the Browser"));
  highlightActive->setObjectName(QStringLiteral("browserHighlightActive"));
  highlightActive->setChecked(browserHighlightActive());
  highlightActive->setToolTip(tr("Tints the active component's row in the Browser with its component color"));
  const auto applyHighlightActive = [highlightActive] {
    const bool on = highlightActive->isChecked();
    if (on != browserHighlightActive()) {
      qDebug().noquote() << QStringLiteral("Preferences: browser active highlight %1").arg(onOff(on));
    }
    setBrowserHighlightActive(on);
  };
  // The choices about the active component in one row (Preferences fits a
  // 1366 x 768 screen with Text size, Icon size and Font, mitcad#1556).
  auto* activeComponentRow = new QHBoxLayout;
  activeComponentRow->addWidget(ghostInactive);
  activeComponentRow->addSpacing(12);
  activeComponentRow->addWidget(activePickPriority);
  activeComponentRow->addSpacing(12);
  activeComponentRow->addWidget(highlightActive);
  activeComponentRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box : {ghostInactive, activePickPriority, highlightActive}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(display, activeComponentRow);
  // Global opacity (mitcad#8085, GitHub mitcad/Mitcad#2128,
  // framework/InactiveOpacity.hpp): how opaque those ghosts are, 5 to 95 %,
  // 20 % by default; a component's Individual Opacity goes before it. Saved
  // when the dialog is accepted, at once in the Settings window. No
  // mnemonic: no letter of its label is free on this page.
  auto* inactiveOpacity = new QSpinBox;
  inactiveOpacity->setObjectName(QStringLiteral("inactiveOpacity"));
  inactiveOpacity->setRange(InactiveOpacity::kMin, InactiveOpacity::kMax);
  inactiveOpacity->setSingleStep(5);
  inactiveOpacity->setSuffix(tr(" %"));
  inactiveOpacity->setValue(m_settings.inactiveOpacity);
  // A typed value is taken when it is complete, not at each digit.
  inactiveOpacity->setKeyboardTracking(false);
  inactiveOpacity->setToolTip(tr("How opaque Ghost inactive components draws every component without an Individual "
                                 "Opacity of its own"));
  auto* inactiveOpacityLabel = new QLabel(tr("Global opacity:"));
  inactiveOpacityLabel->setBuddy(inactiveOpacity);
  auto* inactiveOpacityRow = new QHBoxLayout;
  inactiveOpacityRow->addWidget(inactiveOpacity);
  inactiveOpacityRow->addStretch(1);
  display->addRow(inactiveOpacityLabel, inactiveOpacityRow);
  const auto applyInactiveOpacity = [this, inactiveOpacity] {
    const int percent = inactiveOpacity->value();
    if (percent == m_settings.inactiveOpacity) {
      return;
    }
    m_settings.inactiveOpacity = percent;
    m_settings.save(ViewSettings::KeyInactiveOpacity);
    share(ViewSettings::KeyInactiveOpacity);
    m_viewer.setInactiveOpacity(percent);
    qDebug().noquote() << QStringLiteral("Preferences: global opacity %1%").arg(percent);
  };
  if (window != nullptr) {
    connect(inactiveOpacity, &QSpinBox::valueChanged, host, saving(applyInactiveOpacity));
  } else {
    connect(dialog.get(), &QDialog::accepted, inactiveOpacity, applyInactiveOpacity);
  }
  // Component colors (mitcad#3134, GitHub mitcad/Mitcad#1072 and #263): the
  // palette every place that shows a component's colour takes (the Browser's
  // bars, the timeline's bands, the History list, the timeline's search,
  // View › Component Colors, the section caps): Default, one for each common
  // colour vision deficiency, Monochrome, Custom, or None (mitcad#4122: no
  // component colours in the Browser and the timeline); its eight colours as
  // swatches beside it, in this theme's values. A swatch clicked opens the
  // colour dialog: the colour picked makes the palette Custom, from the
  // colours shown. Saved when the dialog is accepted, at once in the
  // Settings window; every open window follows (ComponentColorsNotifier).
  // No mnemonic: every letter of its label is taken on this page.
  const auto chosenComponentColors = std::make_shared<ComponentColorsChoice>(savedComponentColors());
  auto* componentPaletteChoice = new QComboBox;
  componentPaletteChoice->setObjectName(QStringLiteral("componentPalette"));
  componentPaletteChoice->addItem(tr("Default"), componentPaletteId(ComponentPalette::Default));
  componentPaletteChoice->addItem(tr("Deuteranopia"), componentPaletteId(ComponentPalette::Deuteranopia));
  componentPaletteChoice->addItem(tr("Protanopia"), componentPaletteId(ComponentPalette::Protanopia));
  componentPaletteChoice->addItem(tr("Tritanopia"), componentPaletteId(ComponentPalette::Tritanopia));
  componentPaletteChoice->addItem(tr("Monochrome"), componentPaletteId(ComponentPalette::Monochrome));
  componentPaletteChoice->addItem(tr("Custom"), componentPaletteId(ComponentPalette::Custom));
  // None (mitcad#4122, GitHub mitcad/Mitcad#1387): no bars in the Browser
  // and the History list, no bands in the timeline, no swatches in its
  // search; View › Component Colors and the section caps take Default's.
  componentPaletteChoice->addItem(tr("None"), componentPaletteId(ComponentPalette::None));
  componentPaletteChoice->setItemData(0, tr("The colors components have always had"), Qt::ToolTipRole);
  componentPaletteChoice->setItemData(1, tr("Told apart with little or no green sensitivity, the most common"),
                                      Qt::ToolTipRole);
  componentPaletteChoice->setItemData(2, tr("Told apart with little or no red sensitivity"), Qt::ToolTipRole);
  componentPaletteChoice->setItemData(3, tr("Told apart with little or no blue sensitivity"), Qt::ToolTipRole);
  componentPaletteChoice->setItemData(4, tr("Told apart by lightness alone"), Qt::ToolTipRole);
  componentPaletteChoice->setItemData(5, tr("Eight colors of your own: click a swatch to change it"),
                                      Qt::ToolTipRole);
  componentPaletteChoice->setItemData(6, tr("No component colors in the Browser and the timeline"), Qt::ToolTipRole);
  componentPaletteChoice->setCurrentIndex(
      std::max(0, componentPaletteChoice->findData(componentPaletteId(chosenComponentColors->palette))));
  componentPaletteChoice->setToolTip(tr("The colors of the components in the Browser, the timeline and the view"));
  auto* componentColorsLabel = new QLabel(tr("Component colors:"));
  componentColorsLabel->setBuddy(componentPaletteChoice);
  auto* componentColorsRow = new QHBoxLayout;
  componentColorsRow->addWidget(componentPaletteChoice);
  componentColorsRow->addSpacing(8);
  const auto componentSwatches = std::make_shared<std::vector<QToolButton*>>();
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    auto* swatch = new QToolButton;
    swatch->setObjectName(QStringLiteral("componentColor%1").arg(i + 1));
    swatch->setAutoRaise(true);
    swatch->setToolTip(tr("Component color %1: click to choose another; the palette becomes Custom").arg(i + 1));
    componentSwatches->push_back(swatch);
    componentColorsRow->addWidget(swatch);
  }
  // Default transparency (mitcad#3250, GitHub mitcad/Mitcad#898,
  // view/TransparencyPreference.hpp): how see-through the shaded view draws
  // the bodies and components marked Transparent, 5 to 95 %, 75 % by
  // default. On the Component colors row, another look of the components,
  // and no taller than its list: a row of its own, or one of check boxes
  // only, made the page too tall for a 1366 x 768 screen (the Preferences
  // tests' 1366 x 690). Saved when the dialog is accepted, at once in the
  // Settings window; every open window draws its transparent bodies anew
  // (TransparencyNotifier). No mnemonic: no letter of its label is free on
  // this page.
  auto* transparency = new QSpinBox;
  transparency->setObjectName(QStringLiteral("preferencesTransparency"));
  transparency->setRange(kMinTransparency, kMaxTransparency);
  transparency->setSingleStep(5);
  transparency->setSuffix(tr(" %"));
  transparency->setValue(savedTransparency());
  // A typed value is taken when it is complete, not at each digit.
  transparency->setKeyboardTracking(false);
  transparency->setToolTip(tr("How see-through the bodies and components marked Transparent are drawn"));
  componentPaletteChoice->ensurePolished();
  transparency->ensurePolished();
  transparency->setMaximumHeight(std::max(componentPaletteChoice->sizeHint().height(),
                                          componentPaletteChoice->minimumSizeHint().height()));
  auto* transparencyLabel = new QLabel(tr("Default transparency:"));
  transparencyLabel->setBuddy(transparency);
  componentColorsRow->addSpacing(12);
  componentColorsRow->addWidget(transparencyLabel);
  componentColorsRow->addWidget(transparency);
  componentColorsRow->addStretch(1);
  const auto applyTransparency = [transparency] {
    const int percent = transparency->value();
    if (saveTransparency(percent)) {
      qDebug().noquote() << QStringLiteral("Preferences: default transparency %1%").arg(percent);
    }
  };
  if (window != nullptr) {
    connect(transparency, &QSpinBox::valueChanged, host, saving(applyTransparency));
  } else {
    connect(dialog.get(), &QDialog::accepted, transparency, applyTransparency);
  }
  // The colour a swatch shows: Custom's own, a pre-made palette's in this
  // theme's values.
  const auto shownComponentColor = [host, chosenComponentColors](int i) {
    const std::size_t at = static_cast<std::size_t>(i);
    if (chosenComponentColors->palette == ComponentPalette::Custom && at < chosenComponentColors->custom.size()) {
      return chosenComponentColors->custom[at];
    }
    return componentPaletteColor(chosenComponentColors->palette, i, isDarkPalette(host->palette()));
  };
  // Disabled while None is chosen (mitcad#4122): no colour of it to change;
  // they show Default's, which View › Component Colors keeps.
  const auto showComponentSwatches = [componentSwatches, shownComponentColor, chosenComponentColors] {
    const bool none = chosenComponentColors->palette == ComponentPalette::None;
    for (std::size_t i = 0; i < componentSwatches->size(); ++i) {
      (*componentSwatches)[i]->setIcon(swatchIcon(shownComponentColor(static_cast<int>(i))));
      (*componentSwatches)[i]->setEnabled(!none);
    }
  };
  showComponentSwatches();
  const auto applyComponentColors = [chosenComponentColors] {
    if (saveComponentColors(*chosenComponentColors)) {
      qDebug().noquote()
          << QStringLiteral("Preferences: component colors %1").arg(chosenComponentColors->describe());
    }
  };
  connect(componentPaletteChoice, &QComboBox::currentIndexChanged, host,
          [componentPaletteChoice, chosenComponentColors, showComponentSwatches] {
            chosenComponentColors->palette =
                componentPaletteFromId(componentPaletteChoice->currentData().toString());
            showComponentSwatches();
          });
  for (std::size_t i = 0; i < componentSwatches->size(); ++i) {
    const int slot = static_cast<int>(i);
    connect((*componentSwatches)[i], &QToolButton::clicked, host,
            [host, slot, componentPaletteChoice, chosenComponentColors, shownComponentColor, showComponentSwatches,
             applyComponentColors, saved, live = window != nullptr] {
              const QColor picked =
                  dialogColor(shownComponentColor(slot), host, tr("Component Color %1").arg(slot + 1));
              if (!picked.isValid()) {
                return;
              }
              // Custom from the colours shown, with the one picked.
              std::vector<QColor> colors;
              for (int k = 0; k < kComponentPaletteSize; ++k) {
                colors.push_back(shownComponentColor(k));
              }
              colors[static_cast<std::size_t>(slot)] = QColor(picked.rgb()); // opaque
              chosenComponentColors->custom = colors;
              chosenComponentColors->palette = ComponentPalette::Custom;
              {
                const QSignalBlocker blocker(componentPaletteChoice);
                componentPaletteChoice->setCurrentIndex(
                    componentPaletteChoice->findData(componentPaletteId(ComponentPalette::Custom)));
              }
              showComponentSwatches();
              qDebug().noquote() << QStringLiteral("Preferences component color %1 chosen: %2")
                                        .arg(slot + 1)
                                        .arg(picked.name());
              if (live) {
                applyComponentColors();
                saved();
              }
            });
  }
  display->addRow(componentColorsLabel, componentColorsRow);
  if (window != nullptr) {
    connect(componentPaletteChoice, &QComboBox::currentIndexChanged, host, saving(applyComponentColors));
  } else {
    connect(dialog.get(), &QDialog::accepted, componentPaletteChoice, applyComponentColors);
  }
  const auto applyActivePickPriority = [this, activePickPriority] {
    if (activePickPriority->isChecked() == m_settings.activePickPriority) {
      return;
    }
    m_settings.activePickPriority = activePickPriority->isChecked();
    m_settings.save(ViewSettings::KeyActivePickPriority);
    share(ViewSettings::KeyActivePickPriority);
    m_viewer.setActivePickPriority(m_settings.activePickPriority);
    qDebug().noquote()
        << QStringLiteral("Preferences: active component first in picks %1").arg(onOff(m_settings.activePickPriority));
  };
  // The navigation bar at the bottom of the view (mitcad#1086): shown by
  // default; hidden here.
  auto* navigationBar = new QCheckBox(tr("Show the na&vigation bar"));
  navigationBar->setObjectName(QStringLiteral("navigationBar"));
  navigationBar->setChecked(m_settings.navigationBar);
  navigationBar->setToolTip(tr("Look At, Fit, Visual Style, Layout Grid and Snap to Grid at the bottom of the view"));
  // On the corner dots' row (below): the page has no height for a row of
  // its own (Preferences fits a 1366 x 768 screen with Component colors,
  // mitcad#3298).
  const auto applyNavigationBar = [this, navigationBar] {
    if (navigationBar->isChecked() == m_settings.navigationBar) {
      return;
    }
    m_settings.navigationBar = navigationBar->isChecked();
    m_settings.save(ViewSettings::KeyNavigationBar);
    share(ViewSettings::KeyNavigationBar);
    qDebug().noquote() << QStringLiteral("Preferences: navigation bar %1")
                              .arg(m_settings.navigationBar ? QStringLiteral("shown") : QStringLiteral("hidden"));
    if (navigationBarChanged) {
      navigationBarChanged(m_settings.navigationBar);
    }
  };
  // The 3D view's pointer easier to see (mitcad#3368,
  // view/PointerPreference.hpp): off by default; on, the high-contrast
  // arrow and the sketch tools' high-contrast cross. On the navigation
  // bar's row, both about the view (Preferences fits a 1366 x 768 screen).
  // Saved when the dialog is accepted, at once in the Settings window;
  // every open window's view follows (PointerNotifier). No mnemonic, as
  // the page's other late additions.
  auto* highContrastPointer = new QCheckBox(tr("High-contrast pointer"));
  highContrastPointer->setObjectName(QStringLiteral("highContrastPointer"));
  highContrastPointer->setChecked(savedHighContrastPointer());
  highContrastPointer->setToolTip(tr("Draws the 3D view's pointer with a dark outline, a white edge and a blue fill"));
  const auto applyHighContrastPointer = [highContrastPointer] {
    const bool on = highContrastPointer->isChecked();
    if (saveHighContrastPointer(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: high-contrast pointer %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(highContrastPointer, &QCheckBox::toggled, host, saving(applyHighContrastPointer));
  } else {
    connect(dialog.get(), &QDialog::accepted, highContrastPointer, applyHighContrastPointer);
  }
  // The sketch editor's idle pen (mitcad#3911, mitcad#3609,
  // view/PointerPreference.hpp): off by default since mitcad#4442; off, a
  // sketch being edited keeps the view's idle arrow in the contrast
  // High-contrast pointer chooses. Beside High-contrast pointer, both about
  // the view's pointer.
  // Saved when the dialog is accepted, at once in the Settings window;
  // every open window's view follows (PointerNotifier). No mnemonic, as
  // High-contrast pointer.
  auto* sketchPenPointer = new QCheckBox(tr("Sketch pen pointer"));
  sketchPenPointer->setObjectName(QStringLiteral("sketchPenPointer"));
  sketchPenPointer->setChecked(savedSketchPenPointer());
  sketchPenPointer->setToolTip(tr("Shows a pen as the 3D view's pointer while a sketch is edited; off, the arrow"));
  const auto applySketchPenPointer = [sketchPenPointer] {
    const bool on = sketchPenPointer->isChecked();
    if (saveSketchPenPointer(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: sketch pen pointer %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(sketchPenPointer, &QCheckBox::toggled, host, saving(applySketchPenPointer));
  } else {
    connect(dialog.get(), &QDialog::accepted, sketchPenPointer, applySketchPenPointer);
  }
  // The sketch tools' precision cross (mitcad#4442, mitcad#3,
  // view/PointerPreference.hpp): off by default; off, a running sketch tool
  // (2D or 3D) and image calibration keep the view's idle arrow, the
  // tool's badges drawn beside it. Beside Sketch pen pointer, in the row
  // that has the width for it (the page has no height for a row more).
  // Saved when the dialog is accepted, at once in the Settings window;
  // every open window's view follows (PointerNotifier). No mnemonic, as
  // Sketch pen pointer.
  auto* sketchPrecisionCross = new QCheckBox(tr("Sketch precision cross"));
  sketchPrecisionCross->setObjectName(QStringLiteral("sketchPrecisionCross"));
  sketchPrecisionCross->setChecked(savedSketchPrecisionCross());
  sketchPrecisionCross->setToolTip(
      tr("Shows a precision cross as the pointer of a running sketch tool; off, the arrow"));
  const auto applySketchPrecisionCross = [sketchPrecisionCross] {
    const bool on = sketchPrecisionCross->isChecked();
    if (saveSketchPrecisionCross(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: sketch precision cross %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(sketchPrecisionCross, &QCheckBox::toggled, host, saving(applySketchPrecisionCross));
  } else {
    connect(dialog.get(), &QDialog::accepted, sketchPrecisionCross, applySketchPrecisionCross);
  }
  // Every corner of a drawing's views as a dot on the screen (mitcad#1338):
  // off by default; its dots' size beside it, enabled only while it is on.
  // Saved when the dialog is accepted, at once in the Settings window; an
  // open drawing follows at once (drawings::CornerDotsNotifier).
  const drawings::CornerDots savedDots = drawings::savedCornerDots();
  auto* cornerDots = new QCheckBox(tr("Al&ways show corners in drawings"));
  cornerDots->setObjectName(QStringLiteral("alwaysShowCorners"));
  cornerDots->setChecked(savedDots.always);
  cornerDots->setToolTip(tr("Draws every corner of a drawing's views as a dot on the screen, never printed or exported"));
  auto* cornerDotSize = new QComboBox;
  cornerDotSize->setObjectName(QStringLiteral("cornerDotSize"));
  cornerDotSize->addItem(tr("Small"), drawings::cornerDotSizeId(drawings::CornerDotSize::Small));
  cornerDotSize->addItem(tr("Medium"), drawings::cornerDotSizeId(drawings::CornerDotSize::Medium));
  cornerDotSize->addItem(tr("Large"), drawings::cornerDotSizeId(drawings::CornerDotSize::Large));
  cornerDotSize->setCurrentIndex(cornerDotSize->findData(drawings::cornerDotSizeId(savedDots.size)));
  cornerDotSize->setEnabled(savedDots.always);
  cornerDotSize->setToolTip(tr("How large the corner dots of a drawing are"));
  // The size beside its check box, in a row of its own under Show the
  // navigation bar's (mitcad#3298; mitcad#4770: all in one row made the
  // Display pane wider than a 1366 x 768 screen on macOS); Alt+Z still
  // reaches it through its label.
  auto* cornerDotSizeLabel = new QLabel(tr("Corner dot si&ze:"));
  cornerDotSizeLabel->setBuddy(cornerDotSize);
  auto* cornerDotsRow = new QHBoxLayout;
  cornerDotsRow->addWidget(navigationBar);
  cornerDotsRow->addSpacing(12);
  cornerDotsRow->addWidget(highContrastPointer);
  cornerDotsRow->addSpacing(12);
  cornerDotsRow->addWidget(sketchPenPointer);
  cornerDotsRow->addSpacing(12);
  cornerDotsRow->addWidget(sketchPrecisionCross);
  cornerDotsRow->addStretch(1);
  auto* cornerDotSizeRow = new QHBoxLayout;
  cornerDotSizeRow->addWidget(cornerDots);
  cornerDotSizeRow->addSpacing(12);
  cornerDotSizeRow->addWidget(cornerDotSizeLabel);
  cornerDotSizeRow->addWidget(cornerDotSize);
  // The established drafting rule for clicks in 2D drafting (mitcad#4739,
  // drawings/DraftSelection.hpp), off by default: MitCad's rule, as in the
  // 3D view. Beside the corner dots, the other drawings' row; saved when
  // the dialog is accepted, at once in the Settings window; read at each
  // click, so every drawing follows at once. No mnemonic: the page has no
  // letters free.
  auto* classicSelection = new QCheckBox(tr("Classic drafting selection"));
  classicSelection->setObjectName(QStringLiteral("classicDraftSelection"));
  classicSelection->setChecked(drawings::classicDraftSelection());
  classicSelection->setToolTip(
      //: %1 a modifier's name, %2 a key's name: "Shift+click removes, Esc clears".
      tr("In 2D drafting a click adds to the selection, %1+click removes, %2 clears")
          .arg(nativeModifierText(Qt::ShiftModifier), nativeKeyText(Qt::Key_Escape)));
  cornerDotSizeRow->addSpacing(12);
  cornerDotSizeRow->addWidget(classicSelection);
  cornerDotSizeRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    for (QCheckBox* box :
         {navigationBar, highContrastPointer, sketchPenPointer, sketchPrecisionCross, cornerDots, classicSelection}) {
      box->ensurePolished();
      box->setMinimumWidth(box->sizeHint().width() + 8);
    }
  }
  control(display, cornerDotsRow);
  control(display, cornerDotSizeRow);
  // The command panels' rows of icon buttons as drop-down lists of their
  // options' names (mitcad#5705, GitHub mitcad/Mitcad#1787, for Extrude;
  // every command since mitcad#7660, GitHub mitcad/Mitcad#2063;
  // framework/ChoiceDropDowns.hpp): off by default, on Design in Commands
  // (PreferencePages). Its object name and its key are those it had for
  // Extrude alone. Saved when the dialog is accepted, at once in the
  // Settings window; the open command panels follow at once
  // (ChoiceDropDownsNotifier). No mnemonic: none is free (mitcad#3068).
  auto* extrudeDropDowns = new QCheckBox(tr("Use drop-down lists for command options"));
  extrudeDropDowns->setObjectName(QStringLiteral("extrudeDropDowns"));
  extrudeDropDowns->setChecked(choiceDropDownsPreferred());
  extrudeDropDowns->setToolTip(
      tr("Command panels show choices as lists of their names instead of icon buttons"));
  control(display, extrudeDropDowns);
  const auto applyExtrudeDropDowns = [extrudeDropDowns] {
    const bool on = extrudeDropDowns->isChecked();
    if (saveChoiceDropDownsPreferred(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: drop-down lists for command options %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(extrudeDropDowns, &QCheckBox::toggled, host, saving(applyExtrudeDropDowns));
  } else {
    connect(dialog.get(), &QDialog::accepted, extrudeDropDowns, applyExtrudeDropDowns);
  }
  // A new drawing view's outline at its scale where a click puts it, and
  // Plot to Sheet's and Model Space View's lines in their frame
  // (mitcad#5931, drawings/DrawingPreferences.hpp): on by default; off,
  // only the quick placing box or frame, nothing projected for them, for a
  // computer that a large design's previews would slow. A row of its own
  // under Extrude's. Saved when the dialog is accepted, at once in the
  // Settings window; an open drawing follows at once
  // (ViewPreviewsNotifier). No mnemonic: none is free on Display.
  auto* viewPreviews = new QCheckBox(tr("Preview drawing views while placing"));
  viewPreviews->setObjectName(QStringLiteral("drawingViewPreviews"));
  viewPreviews->setChecked(drawings::viewPreviewsWhilePlacing());
  viewPreviews->setToolTip(
      tr("Shows a new drawing view at its scale where a click places it; off, only a quick box or frame"));
  control(display, viewPreviews);
  const auto applyViewPreviews = [viewPreviews] {
    const bool on = viewPreviews->isChecked();
    if (drawings::saveViewPreviewsWhilePlacing(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: preview drawing views while placing %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(viewPreviews, &QCheckBox::toggled, host, saving(applyViewPreviews));
  } else {
    connect(dialog.get(), &QDialog::accepted, viewPreviews, applyViewPreviews);
  }
  connect(cornerDots, &QCheckBox::toggled, cornerDotSize, &QWidget::setEnabled);
  const auto applyCornerDots = [cornerDots, cornerDotSize] {
    drawings::CornerDots chosen;
    chosen.always = cornerDots->isChecked();
    chosen.size = drawings::cornerDotSizeFromId(cornerDotSize->currentData().toString())
                      .value_or(drawings::CornerDotSize::Medium);
    if (drawings::saveCornerDots(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: always show corners in drawings %1, dot size %2")
                                .arg(onOff(chosen.always), drawings::cornerDotSizeId(chosen.size));
    }
  };
  if (window != nullptr) {
    connect(cornerDots, &QCheckBox::toggled, host, saving(applyCornerDots));
    connect(cornerDotSize, &QComboBox::currentIndexChanged, host, saving(applyCornerDots));
  } else {
    connect(dialog.get(), &QDialog::accepted, cornerDots, applyCornerDots);
  }
  const auto applyClassicSelection = [classicSelection] {
    const bool on = classicSelection->isChecked();
    if (drawings::saveClassicDraftSelection(on)) {
      qDebug().noquote() << QStringLiteral("Preferences: classic drafting selection %1").arg(onOff(on));
    }
  };
  if (window != nullptr) {
    connect(classicSelection, &QCheckBox::toggled, host, saving(applyClassicSelection));
  } else {
    connect(dialog.get(), &QDialog::accepted, classicSelection, applyClassicSelection);
  }
  // The backgrounds of 2D drafting (mitcad#5227, drawings/DraftBackground.hpp):
  // Model space background, Sheet paper and Around the sheet, each a choice
  // of its default (Follow the theme; White for the paper) or Custom with
  // its color button beside it, enabled only for Custom, as View
  // background's Custom Background and its colors are. Three rows under
  // Classic drafting selection's, the drawings' other row (the page
  // scrolls). Saved when the dialog is accepted, at once in the Settings
  // window; every open drawing paints its drafting areas again
  // (DraftBackgroundsNotifier). No mnemonics: the page has no letters free.
  struct DraftBackgroundRow {
    QComboBox* choice = nullptr;
    QPushButton* button = nullptr;
    std::shared_ptr<QColor> color;
  };
  const drawings::DraftBackgrounds keptDraftBackgrounds = drawings::savedDraftBackgrounds();
  const QColor themeDraftBackground = drawings::draftThemeBackground(host->palette());
  const auto draftBackgroundRow = [display](const QString& name, const QString& label, const QString& otherwise,
                                            const QString& tip, const QString& buttonTip,
                                            const std::optional<QColor>& saved, const QColor& shown) {
    DraftBackgroundRow row;
    row.choice = new QComboBox;
    row.choice->setObjectName(name);
    row.choice->addItem(otherwise, QStringLiteral("default"));
    row.choice->addItem(tr("Custom"), QStringLiteral("custom"));
    row.choice->setCurrentIndex(saved ? 1 : 0);
    row.choice->setToolTip(tip);
    row.color = std::make_shared<QColor>(QColor(saved.value_or(shown).rgb()));
    row.button = new QPushButton;
    row.button->setObjectName(name + QStringLiteral("Color"));
    row.button->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
    row.button->setToolTip(buttonTip);
    row.button->setIcon(swatchIcon(*row.color));
    row.button->setText(row.color->name());
    row.button->setEnabled(saved.has_value());
    auto* layout = new QHBoxLayout;
    layout->addWidget(row.choice);
    layout->addWidget(row.button);
    layout->addStretch(1);
    auto* rowLabel = new QLabel(label);
    rowLabel->setBuddy(row.choice);
    display->addRow(rowLabel, layout);
    return row;
  };
  const DraftBackgroundRow modelBackground = draftBackgroundRow(
      QStringLiteral("draftModelBackground"), tr("Model space background:"), tr("Follow the theme"),
      tr("What the Model tab's drawing area is drawn on: the theme's background or a color of your own"),
      tr("The color of the Model tab's drawing area"), keptDraftBackgrounds.model, themeDraftBackground);
  const DraftBackgroundRow paperBackground = draftBackgroundRow(
      QStringLiteral("draftPaper"), tr("Sheet paper:"), tr("White"),
      tr("The color of a sheet's paper on the screen; plots are always on white paper"),
      tr("The color of a sheet's paper on the screen"), keptDraftBackgrounds.paper, QColor(Qt::white));
  const DraftBackgroundRow workspaceBackground = draftBackgroundRow(
      QStringLiteral("draftWorkspaceBackground"), tr("Around the sheet:"), tr("Follow the theme"),
      tr("What a sheet lies on in the Drawing workspace: the theme's background or a color of your own"),
      tr("The color around a sheet in the Drawing workspace"), keptDraftBackgrounds.workspace,
      themeDraftBackground);
  const auto applyDraftBackgrounds = [modelBackground, paperBackground, workspaceBackground] {
    const auto chosen = [](const DraftBackgroundRow& row) -> std::optional<QColor> {
      if (row.choice->currentData().toString() == QLatin1String("custom")) {
        return QColor(row.color->rgb());
      }
      return std::nullopt;
    };
    drawings::DraftBackgrounds backgrounds;
    backgrounds.model = chosen(modelBackground);
    backgrounds.paper = chosen(paperBackground);
    backgrounds.workspace = chosen(workspaceBackground);
    if (drawings::saveDraftBackgrounds(backgrounds)) {
      // "Preferences: drafting backgrounds model #202020, paper white,
      // workspace theme".
      qDebug().noquote() << QStringLiteral("Preferences: drafting backgrounds %1").arg(backgrounds.describe());
    }
  };
  const std::pair<DraftBackgroundRow, QString> draftBackgroundRows[] = {
      {modelBackground, tr("Model Space Background")},
      {paperBackground, tr("Sheet Paper")},
      {workspaceBackground, tr("Around the Sheet")}};
  for (const auto& entry : draftBackgroundRows) {
    // Copies for the lambdas (a structured binding cannot be captured in
    // C++17).
    const DraftBackgroundRow shown = entry.first;
    const QString title = entry.second;
    connect(shown.choice, &QComboBox::currentIndexChanged, host,
            [shown, applyDraftBackgrounds, saved, live = window != nullptr] {
              shown.button->setEnabled(shown.choice->currentData().toString() == QLatin1String("custom"));
              if (live) {
                applyDraftBackgrounds();
                saved();
              }
            });
    connect(shown.button, &QPushButton::clicked, host,
            [host, shown, title, applyDraftBackgrounds, saved, live = window != nullptr] {
              const QColor picked = dialogColor(*shown.color, host, title);
              if (!picked.isValid()) {
                return;
              }
              *shown.color = QColor(picked.rgb()); // opaque
              shown.button->setIcon(swatchIcon(*shown.color));
              shown.button->setText(shown.color->name());
              qDebug().noquote() << QStringLiteral("Preferences drafting background color chosen: %1 %2")
                                        .arg(shown.choice->objectName(), shown.color->name());
              if (live) {
                applyDraftBackgrounds();
                saved();
              }
            });
  }
  if (window == nullptr) {
    connect(dialog.get(), &QDialog::accepted, modelBackground.choice, applyDraftBackgrounds);
  }
  // Warnings at cursor (mitcad#4510, GitHub mitcad/Mitcad#1576,
  // framework/PointerNotice.hpp): off by default; on, a warning or an
  // action refused while a command or a sketch is open also shows beside
  // the pointer for Show for's time, at Position of warning's place (Auto
  // also clear of the row or item the action was for), and the context
  // menus offer Show Warning History. Show for and Position of warning are
  // enabled only while it is on. One row of its own. Saved when the dialog
  // is accepted, at once in the Settings window; read when a warning comes.
  // No mnemonics: the page has no letters free for them.
  const PointerWarnings savedWarnings = savedPointerWarnings();
  auto* warningsAtCursor = new QCheckBox(tr("Warnings at cursor"));
  warningsAtCursor->setObjectName(QStringLiteral("warningsAtCursor"));
  warningsAtCursor->setChecked(savedWarnings.on);
  warningsAtCursor->setToolTip(tr("Shows warnings and refused actions beside the pointer for a moment"));
  auto* warningsTime = new QSpinBox;
  warningsTime->setObjectName(QStringLiteral("warningsAtCursorTime"));
  warningsTime->setRange(PointerWarnings::kMinMs, PointerWarnings::kMaxMs);
  warningsTime->setSingleStep(100);
  warningsTime->setSuffix(tr(" ms"));
  warningsTime->setValue(savedWarnings.ms);
  warningsTime->setEnabled(savedWarnings.on);
  warningsTime->setToolTip(tr("How long a warning shows beside the pointer"));
  auto* warningsTimeLabel = new QLabel(tr("Show for:"));
  warningsTimeLabel->setBuddy(warningsTime);
  auto* warningsPlace = new QComboBox;
  warningsPlace->setObjectName(QStringLiteral("warningsAtCursorPosition"));
  warningsPlace->addItem(tr("Close"), pointerNoticePlaceId(PointerNoticePlace::Close));
  warningsPlace->addItem(tr("Auto"), pointerNoticePlaceId(PointerNoticePlace::Auto));
  warningsPlace->setItemData(0, tr("As close to the pointer as it fits"), Qt::ToolTipRole);
  warningsPlace->setItemData(1, tr("Close to the pointer, clear of the row or item the action was for"),
                             Qt::ToolTipRole);
  warningsPlace->setCurrentIndex(warningsPlace->findData(pointerNoticePlaceId(savedWarnings.place)));
  warningsPlace->setEnabled(savedWarnings.on);
  warningsPlace->setToolTip(tr("Where a warning shows beside the pointer"));
  auto* warningsPlaceLabel = new QLabel(tr("Position of warning:"));
  warningsPlaceLabel->setBuddy(warningsPlace);
  auto* warningsRow = new QHBoxLayout;
  warningsRow->addWidget(warningsAtCursor);
  warningsRow->addSpacing(12);
  warningsRow->addWidget(warningsTimeLabel);
  warningsRow->addWidget(warningsTime);
  warningsRow->addSpacing(12);
  warningsRow->addWidget(warningsPlaceLabel);
  warningsRow->addWidget(warningsPlace);
  // Selection card (mitcad#4624, MitCad Cloud feedback report 1821): the
  // lines the selection card shows of the items selected outside a command,
  // at the end of this row (the page fits a 768 px high screen; a row of its
  // own would make it taller): a button whose menu checks Component, Body,
  // Area, Volume, Mass, Material and Totals; Mass and Material off by
  // default, the others on (the card as before, with its totals). Saved when
  // the dialog is accepted, at once in the Settings window; every window's
  // card follows at once in every layout (SelectionCardFieldsNotifier). No
  // mnemonic: the page has no letters free for one.
  const SelectionCardFields savedCardFields = savedSelectionCardFields();
  auto* cardFields = new QToolButton;
  cardFields->setObjectName(QStringLiteral("selectionCardFields"));
  cardFields->setText(tr("Lines"));
  cardFields->setPopupMode(QToolButton::InstantPopup);
  cardFields->setToolButtonStyle(Qt::ToolButtonTextOnly);
  cardFields->setToolTip(tr("Which lines the selection card shows of the selected items, and their totals"));
  auto* cardFieldsMenu = new QMenu(cardFields);
  cardFieldsMenu->setObjectName(QStringLiteral("selectionCardFieldsMenu"));
  using CardField = bool SelectionCardFields::*;
  const auto cardActions = std::make_shared<std::vector<std::pair<QAction*, CardField>>>();
  const std::pair<QString, CardField> cardFieldChoices[] = {
      {tr("Component"), &SelectionCardFields::component}, {tr("Body"), &SelectionCardFields::body},
      {tr("Area"), &SelectionCardFields::area},           {tr("Volume"), &SelectionCardFields::volume},
      {tr("Mass"), &SelectionCardFields::mass},           {tr("Material"), &SelectionCardFields::material},
      {tr("Totals"), &SelectionCardFields::totals},
  };
  for (const auto& [choiceText, choiceField] : cardFieldChoices) {
    QAction* choiceAction = cardFieldsMenu->addAction(choiceText);
    choiceAction->setCheckable(true);
    choiceAction->setChecked(savedCardFields.*choiceField);
    cardActions->emplace_back(choiceAction, choiceField);
  }
  cardFields->setMenu(cardFieldsMenu);
  auto* cardFieldsLabel = new QLabel(tr("Selection card:"));
  cardFieldsLabel->setBuddy(cardFields);
  warningsRow->addSpacing(12);
  warningsRow->addWidget(cardFieldsLabel);
  warningsRow->addWidget(cardFields);
  const auto applyCardFields = [cardActions] {
    SelectionCardFields chosen;
    for (const auto& [cardAction, cardField] : *cardActions) {
      chosen.*cardField = cardAction->isChecked();
    }
    if (saveSelectionCardFields(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: selection card %1").arg(chosen.describe());
    }
  };
  if (window != nullptr) {
    for (const auto& choice : *cardActions) {
      connect(choice.first, &QAction::toggled, host, saving(applyCardFields));
    }
  } else {
    connect(dialog.get(), &QDialog::accepted, cardFields, applyCardFields);
  }
  warningsRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    warningsAtCursor->ensurePolished();
    warningsAtCursor->setMinimumWidth(warningsAtCursor->sizeHint().width() + 8);
  }
  control(display, warningsRow);
  // The dependent controls follow the check box at once, before it is saved.
  connect(warningsAtCursor, &QCheckBox::toggled, warningsTime, &QWidget::setEnabled);
  connect(warningsAtCursor, &QCheckBox::toggled, warningsPlace, &QWidget::setEnabled);
  const auto applyWarnings = [warningsAtCursor, warningsTime, warningsPlace] {
    PointerWarnings chosen;
    chosen.on = warningsAtCursor->isChecked();
    chosen.ms = warningsTime->value();
    chosen.place =
        pointerNoticePlaceFromId(warningsPlace->currentData().toString()).value_or(PointerNoticePlace::Auto);
    if (savePointerWarnings(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: warnings at cursor %1").arg(chosen.describe());
    }
  };
  if (window != nullptr) {
    connect(warningsAtCursor, &QCheckBox::toggled, host, saving(applyWarnings));
    connect(warningsTime, &QSpinBox::editingFinished, host, saving(applyWarnings));
    connect(warningsPlace, &QComboBox::currentIndexChanged, host, saving(applyWarnings));
  } else {
    connect(dialog.get(), &QDialog::accepted, warningsAtCursor, applyWarnings);
  }
  // Small circles (mitcad#879): the view's small circles and arcs meshed by
  // their size, or every circle with the view's angle as before. Saved when
  // the dialog is accepted, at once in the Settings window; the open
  // designs' shown bodies are then meshed again (SmallCirclesNotifier).
  auto* smallCircles = new QComboBox;
  smallCircles->setObjectName(QStringLiteral("preferencesSmallCircles"));
  smallCircles->addItem(tr("Adaptive"), smallCirclesId(SmallCircles::Adaptive));
  smallCircles->addItem(tr("Full Detail"), smallCirclesId(SmallCircles::FullDetail));
  smallCircles->setCurrentIndex(smallCircles->findData(smallCirclesId(savedSmallCircles())));
  smallCircles->setItemData(0, tr("Small holes and arcs get fewer segments by their size, at least 12 a turn"),
                            Qt::ToolTipRole);
  smallCircles->setItemData(1, tr("Every circle as finely as a large one"), Qt::ToolTipRole);
  smallCircles->setToolTip(tr("How finely the 3D view draws small circles and arcs; exported meshes do not change"));
  // In a row with Origin planes (below), which the page has no height for
  // on a row of its own (Preferences fits a 1366 x 768 screen, mitcad#1748).
  // Its label keeps Alt+M (a row of a layout gets no buddy of its own).
  auto* smallCirclesRow = new QHBoxLayout;
  smallCirclesRow->addWidget(smallCircles);
  auto* smallCirclesLabel = new QLabel(tr("S&mall circles:"));
  smallCirclesLabel->setBuddy(smallCircles);
  display->addRow(smallCirclesLabel, smallCirclesRow);
  // Where the keyboard is, for the UI tests (Alt+M, then Up or Down).
  connect(qApp, &QApplication::focusChanged, smallCircles, [smallCircles](QWidget*, QWidget* now) {
    if (now == smallCircles) {
      qDebug().noquote() << QStringLiteral("Preferences small circles focused: %1")
                                .arg(smallCircles->currentData().toString());
    }
  });
  const auto applySmallCircles = [smallCircles] {
    const SmallCircles chosen =
        smallCirclesFromId(smallCircles->currentData().toString()).value_or(SmallCircles::Adaptive);
    if (saveSmallCircles(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: small circles %1").arg(smallCirclesId(chosen));
    }
  };
  if (window != nullptr) {
    connect(smallCircles, &QComboBox::currentIndexChanged, host, saving(applySmallCircles));
  } else {
    connect(dialog.get(), &QDialog::accepted, smallCircles, applySmallCircles);
  }
  // Origin planes (mitcad#1748): a size on the screen (the default) or in
  // millimetres, the Corner or the Centred style, in one row (Preferences
  // fits a 1366 x 768 screen). Saved when the dialog is accepted, at once in
  // the Settings window; every open window draws its origin anew
  // (OriginDisplayNotifier).
  const OriginDisplay savedOrigin = savedOriginDisplay();
  auto* originSize = new QComboBox;
  originSize->setObjectName(QStringLiteral("originSize"));
  originSize->addItem(tr("Screen"), originSizeId(OriginSize::Screen));
  originSize->addItem(tr("Model"), originSizeId(OriginSize::Model));
  originSize->setItemData(0, tr("The same size on the screen at any zoom"), Qt::ToolTipRole);
  originSize->setItemData(1, tr("A size in millimeters that zooms with the model"), Qt::ToolTipRole);
  originSize->setCurrentIndex(originSize->findData(originSizeId(savedOrigin.size)));
  originSize->setToolTip(tr("How large the 3D view draws the origin's planes and axes"));
  auto* originMillimetres = new QDoubleSpinBox;
  originMillimetres->setObjectName(QStringLiteral("originSizeMm"));
  originMillimetres->setDecimals(1);
  originMillimetres->setRange(kOriginMinMillimetres, kOriginMaxMillimetres);
  originMillimetres->setSingleStep(10.0);
  originMillimetres->setSuffix(tr(" mm"));
  originMillimetres->setValue(savedOrigin.millimetres);
  originMillimetres->setEnabled(savedOrigin.size == OriginSize::Model);
  originMillimetres->setToolTip(tr("The side of each origin plane with the Model size"));
  auto* originStyle = new QComboBox;
  originStyle->setObjectName(QStringLiteral("originStyle"));
  originStyle->addItem(tr("Corner"), originStyleId(OriginStyle::Corner));
  originStyle->addItem(tr("Centered"), originStyleId(OriginStyle::Centred));
  originStyle->setItemData(0, tr("Each plane from the origin into its positive quarter, with colored axes"),
                           Qt::ToolTipRole);
  originStyle->setItemData(1, tr("Each plane centered on the origin"), Qt::ToolTipRole);
  originStyle->setCurrentIndex(originStyle->findData(originStyleId(savedOrigin.style)));
  originStyle->setToolTip(tr("Where the origin's planes lie around it"));
  auto* originStyleLabel = new QLabel(tr("&Style:"));
  originStyleLabel->setBuddy(originStyle);
  // Alt+P, so that Rows at most can take Alt+R (mitcad#3068).
  auto* originLabel = new QLabel(tr("Origin &planes:"));
  originLabel->setBuddy(originSize);
  // The origin planes' names (mitcad#3284, GitHub mitcad/Mitcad#1088): a
  // name of the user's own for XY, XZ and YZ, which the Browser and the
  // commands show in every design; typed in a small dialog of their own
  // (editOriginPlaneNames). Saved when Preferences is accepted, at once in
  // the Settings window; every open window's Browser names its Origin rows
  // anew (OriginPlaneNamesNotifier). No shortcut letter: the page has none
  // free for it.
  const auto chosenPlaneNames = std::make_shared<OriginPlaneNames>(savedOriginPlaneNames());
  auto* originNames = new QPushButton(tr("Names…"));
  originNames->setObjectName(QStringLiteral("originPlaneNames"));
  originNames->setToolTip(tr("Names of your own for the XY, XZ and YZ origin planes"));
  const auto applyPlaneNames = [chosenPlaneNames] {
    if (saveOriginPlaneNames(*chosenPlaneNames)) {
      qDebug().noquote() << QStringLiteral("Preferences: origin plane names %1").arg(chosenPlaneNames->describe());
    }
  };
  connect(originNames, &QPushButton::clicked, host,
          [host, chosenPlaneNames, applyPlaneNames, saved, live = window != nullptr] {
            OriginPlaneNames typed = *chosenPlaneNames;
            if (!editOriginPlaneNames(host, typed)) {
              return;
            }
            *chosenPlaneNames = typed;
            if (live) {
              applyPlaneNames();
              saved();
            }
          });
  if (window == nullptr) {
    connect(dialog.get(), &QDialog::accepted, originNames, applyPlaneNames);
  }
  // On the Small circles row (above).
  smallCirclesRow->addSpacing(12);
  smallCirclesRow->addWidget(originLabel);
  smallCirclesRow->addWidget(originSize);
  smallCirclesRow->addWidget(originMillimetres);
  smallCirclesRow->addSpacing(8);
  smallCirclesRow->addWidget(originStyleLabel);
  smallCirclesRow->addWidget(originStyle);
  smallCirclesRow->addSpacing(8);
  smallCirclesRow->addWidget(originNames);
  smallCirclesRow->addStretch(1);
  connect(originSize, &QComboBox::currentIndexChanged, originMillimetres, [originSize, originMillimetres] {
    originMillimetres->setEnabled(originSize->currentData().toString() == originSizeId(OriginSize::Model));
  });
  const auto applyOrigin = [originSize, originMillimetres, originStyle] {
    OriginDisplay chosen;
    chosen.size = originSizeFromId(originSize->currentData().toString()).value_or(OriginSize::Screen);
    chosen.millimetres = originMillimetres->value();
    chosen.style = originStyleFromId(originStyle->currentData().toString()).value_or(OriginStyle::Corner);
    if (saveOriginDisplay(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: origin planes %1").arg(chosen.describe());
    }
  };
  if (window != nullptr) {
    connect(originSize, &QComboBox::currentIndexChanged, host, saving(applyOrigin));
    connect(originMillimetres, &QDoubleSpinBox::editingFinished, host, saving(applyOrigin));
    connect(originStyle, &QComboBox::currentIndexChanged, host, saving(applyOrigin));
  } else {
    connect(dialog.get(), &QDialog::accepted, originSize, applyOrigin);
  }
  // Plane color (mitcad#4680, GitHub mitcad/Mitcad#1616,
  // view/PlaneAndConstructionColors.hpp): one colour for the origin's and
  // the construction planes in every design, their outline drawn from it;
  // the DatumPlane fill with the DatumAxis outline by default. A row of its
  // own under Origin planes' (full: a page taller than the dialog scrolls).
  // Saved when the dialog is accepted, at once in the Settings window;
  // every open window draws its planes anew
  // (PlaneAndConstructionColorsNotifier). No mnemonic: no letter of its
  // label is free on this page.
  const auto chosenPlaneColor = std::make_shared<QColor>(shownPlaneColor());
  auto* planeColorButton = new QPushButton;
  planeColorButton->setObjectName(QStringLiteral("planeColor"));
  planeColorButton->setAutoDefault(false); // Return takes the dialog's OK, not the color dialog
  planeColorButton->setToolTip(tr("The color of the origin planes and construction planes in the view"));
  const auto showPlaneColor = [planeColorButton, chosenPlaneColor] {
    planeColorButton->setIcon(swatchIcon(*chosenPlaneColor));
    planeColorButton->setText(chosenPlaneColor->name());
  };
  showPlaneColor();
  const auto applyPlaneColor = [chosenPlaneColor] {
    if (savePlaneColor(*chosenPlaneColor)) {
      qDebug().noquote() << QStringLiteral("Preferences: plane color %1").arg(describeChosenColor(savedPlaneColor()));
    }
  };
  const QString planeColorTitle = tr("Plane Color");
  connect(planeColorButton, &QPushButton::clicked, host,
          [host, chosenPlaneColor, showPlaneColor, applyPlaneColor, saved, planeColorTitle,
           live = window != nullptr] {
            const QColor picked = dialogColor(*chosenPlaneColor, host, planeColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenPlaneColor = QColor(picked.rgb()); // opaque
            showPlaneColor();
            qDebug().noquote() << QStringLiteral("Preferences plane color chosen: %1").arg(chosenPlaneColor->name());
            if (live) {
              applyPlaneColor();
              saved();
            }
          });
  if (window == nullptr) {
    connect(dialog.get(), &QDialog::accepted, planeColorButton, applyPlaneColor);
  }
  // Screen size (mitcad#5164, view/ZoomToScale.hpp): the screen this
  // window is on measured with a ruler (editScreenCalibration), for View ›
  // Zoom to Scale…; on Plane color's row. Saved when Preferences is
  // accepted, at once in the Settings window. No mnemonic: no letter of its
  // label is free on this page.
  const auto chosenCalibrations = std::make_shared<ScreenCalibrations>(savedScreenCalibrations());
  auto* screenCalibration = new QPushButton(tr("Calibrate…"));
  screenCalibration->setObjectName(QStringLiteral("screenCalibration"));
  screenCalibration->setAutoDefault(false);
  screenCalibration->setToolTip(tr("Measure a line on this screen with a ruler, so that Zoom to Scale shows true "
                                   "sizes"));
  const auto applyCalibrations = [chosenCalibrations] {
    if (saveScreenCalibrations(*chosenCalibrations)) {
      qDebug().noquote() << QStringLiteral("Preferences: screen calibrations %1").arg(chosenCalibrations->describe());
    }
  };
  connect(screenCalibration, &QPushButton::clicked, host,
          [host, chosenCalibrations, applyCalibrations, saved, live = window != nullptr] {
            ScreenCalibrations typed = *chosenCalibrations;
            if (!editScreenCalibration(host, viewScreen(host), typed)) {
              return;
            }
            *chosenCalibrations = typed;
            if (live) {
              applyCalibrations();
              saved();
            }
          });
  if (window == nullptr) {
    connect(dialog.get(), &QDialog::accepted, screenCalibration, applyCalibrations);
  }
  auto* screenCalibrationLabel = new QLabel(tr("Screen size:"));
  screenCalibrationLabel->setBuddy(screenCalibration);
  auto* planeColorRow = new QHBoxLayout;
  planeColorRow->addWidget(planeColorButton);
  planeColorRow->addSpacing(12);
  planeColorRow->addWidget(screenCalibrationLabel);
  planeColorRow->addWidget(screenCalibration);
  planeColorRow->addStretch(1);
  auto* planeColorLabel = new QLabel(tr("Plane color:"));
  planeColorLabel->setBuddy(planeColorButton);
  display->addRow(planeColorLabel, planeColorRow);
  if (window != nullptr) {
    connect(ghostInactive, &QCheckBox::toggled, host, saving(applyGhostInactive));
    connect(activePickPriority, &QCheckBox::toggled, host, saving(applyActivePickPriority));
    connect(highlightActive, &QCheckBox::toggled, host, saving(applyHighlightActive));
    connect(navigationBar, &QCheckBox::toggled, host, saving(applyNavigationBar));
    connect(quickAccess, &QCheckBox::toggled, host, saving(applyQuickAccess));
  } else {
    connect(dialog.get(), &QDialog::accepted, ghostInactive, applyGhostInactive);
    connect(dialog.get(), &QDialog::accepted, activePickPriority, applyActivePickPriority);
    connect(dialog.get(), &QDialog::accepted, highlightActive, applyHighlightActive);
    connect(dialog.get(), &QDialog::accepted, navigationBar, applyNavigationBar);
    connect(dialog.get(), &QDialog::accepted, quickAccess, applyQuickAccess);
  }
  // Light sources (mitcad#4698, GitHub mitcad/Mitcad#1630,
  // view/ViewLighting.hpp): the modeling view's Main light, Backlight, Fill
  // light and Ambient light with a Preview, a section of its own at the end
  // of the page (the page scrolls, docs/ui-conventions.md "Preferences page
  // height"); the Preview follows Brightness in Dark as it is changed.
  std::function<void(int)> lightingBrightness;
  QWidget* lightSources = lightSourcesSection(host, dialog.get(), saved, lightingBrightness);
  control(display, lightSources);
  connect(darkBrightness, &QSpinBox::valueChanged, lightSources,
          [lightingBrightness](int percent) { lightingBrightness(percent); });
  groups.insert(QStringLiteral("display"), displayBox);

  *commit = [this, general, top, bottom, navigation, camera, cubeProjection, background,
             autosave, minutes, toleranceMillimetres, newDesignUnits, sketchPlaces, temperatureUnit, openInCurrent,
             openDesignsIn, designSwitchOrderChoice,
             quitOnLastClose, lockDesigns, idleMinutes, newDesignSave, followInitialFolder, newDesignPreset,
             newDesignName, saveNewDesigns, newDesignFolder, groundFirstComponent,
             newDesignMaterial, startAction, showSplash, warnAfterDrag,
             cacheBox, updatesBox, slicerBox, remoteBox, renderWorker,
             renderDevice, debugLog, debugLogApplied, frameRate, texturesBox, agentsBox, chatBox, fontsBox, layoutChoice,
             layoutApplied, themeChoice, languageChoice] {
    // The interface language (mitcad#1460): saved for the next starts.
    const QString language = languageChoice->currentData().toString();
    if (language != languagePreference()) {
      setLanguagePreference(language);
      qDebug().noquote() << QStringLiteral("Preferences: language %1 (at the next start; this run: %2)")
                                .arg(language.isEmpty() ? QStringLiteral("automatic") : language, interfaceLanguage());
    }
    // Font folders for sketch text (mitcad#473).
    const QStringList fontFolders = fontsBox->chosen();
    if (fontFolders != sketch::savedFontFolders()) {
      sketch::saveFontFolders(fontFolders);
      qDebug().noquote() << QStringLiteral("Preferences: font folders %1")
                                .arg(fontFolders.isEmpty() ? QStringLiteral("none")
                                                           : fontFolders.join(QStringLiteral(", ")));
    }
    // Folders for designs (mitcad#402).
    // The chat (mitcad#947); its API endpoints first, so that an API agent
    // chosen for the chat is offered.
    chatBox->saveApi();
    const agent::ChatSettings chat = chatBox->chosen();
    const agent::ChatSettings chatBefore = agent::ChatSettings::load();
    if (chat != chatBefore) {
      chat.save();
      qDebug().noquote() << QStringLiteral("Preferences: chat agent %1, approvals %2, history %3")
                                .arg(chat.agent, agent::approvalModeKey(chat.approvals), onOff(chat.history));
      if (chat.agent != chatBefore.agent) {
        emit agent::ChatNotifier::instance().agentChosen(chat.agent);
      }
    }
    const QStringList agentFolders = agentsBox->chosen();
    if (agentFolders != mcp::savedAgentFolders()) {
      mcp::saveAgentFolders(agentFolders);
      qDebug().noquote() << QStringLiteral("Preferences: agent folders %1")
                                .arg(agentFolders.isEmpty() ? QStringLiteral("none")
                                                            : agentFolders.join(QStringLiteral(", ")));
    }
    // Texture folders (mitcad#315).
    const TextureSettings textures = texturesBox->chosen();
    if (textures != TextureSettings::load()) {
      textures.save();
      qDebug().noquote() << QStringLiteral("Preferences: texture folders %1")
                                .arg(textures.folders.isEmpty() ? QStringLiteral("none")
                                                                : textures.folders.join(QStringLiteral(", ")));
    }
    // The debug log (mitcad#269), at once.
    if (debugLog->isChecked() != *debugLogApplied) {
      *debugLogApplied = debugLog->isChecked();
      DebugLog::setSettingOn(*debugLogApplied);
      qDebug().noquote() << QStringLiteral("Preferences: debug log %1").arg(onOff(*debugLogApplied));
      if (!*debugLogApplied) {
        DebugLog::instance().stop();
      } else if (!DebugLog::instance().running()) {
        QString error;
        if (!DebugLog::instance().start(QString(), QStringLiteral("Preferences"), &error)) {
          qWarning().noquote() << QStringLiteral("Debug log not started: %1").arg(logname::text(error));
        }
      }
    }
    // The frame rate line (mitcad#7962), at once in every open view.
    if (frameRate->isChecked() != frameRateShown()) {
      setFrameRateShown(frameRate->isChecked());
      qDebug().noquote() << QStringLiteral("Preferences: show frame rate %1").arg(onOff(frameRate->isChecked()));
    }
    // The keys saved and shared with the other windows (mitcad#4454): the
    // navigation as the page shows it, and of the camera, the cube's
    // projection and the background only what changed, so that a window's
    // own View › Camera or Background is not undone by an older copy.
    ViewSettings::Keys viewKeys = ViewSettings::KeyNavigation;
    m_settings.navigation = navigation->chosen();
    const auto projection = static_cast<CameraProjection>(
        std::clamp(camera->currentIndex(), 0, int(CameraProjection::PerspectiveOrthographicFaces)));
    if (m_settings.anaglyph && m_settings.perspective && projection == CameraProjection::Orthographic) {
      // Orthographic ends Anaglyph 3D, as View › Camera does (mitcad#1449);
      // apply() below switches it off.
      m_settings.anaglyph = false;
      viewKeys |= ViewSettings::KeyAnaglyph;
    }
    if (projection != m_settings.projection()) {
      m_settings.setProjection(projection); // mitcad#2473
      viewKeys |= ViewSettings::KeyProjection;
    }
    // The orientation cube's projection (mitcad#774): applied below.
    const auto cube = static_cast<CubeProjection>(cubeProjection->currentIndex());
    if (cube != m_settings.cubeProjection) {
      m_settings.cubeProjection = cube;
      viewKeys |= ViewSettings::KeyCubeProjection;
      qDebug().noquote() << QStringLiteral("Preferences: orientation cube %1").arg(cubeProjectionId(cube));
    }
    const auto chosenBackground = static_cast<ViewSettings::Background>(background->currentIndex());
    if (chosenBackground != m_settings.background || *top != m_settings.top || *bottom != m_settings.bottom) {
      m_settings.background = chosenBackground;
      m_settings.top = *top;
      m_settings.bottom = *bottom;
      viewKeys |= ViewSettings::KeyBackground;
    }
    m_settings.save(viewKeys);
    share(viewKeys);
    GeneralSettings chosen = *general;
    chosen.autosave = autosave->isChecked();
    chosen.autosaveMinutes = minutes->value();
    // In mm whatever unit the field shows it in (mitcad#2787).
    chosen.importTolerance = *toleranceMillimetres;
    if (chosen.importTolerance != general->importTolerance) {
      qDebug().noquote() << QStringLiteral("Preferences: import tolerance %1 mm")
                                .arg(QString::number(chosen.importTolerance, 'g', 6));
    }
    chosen.newDesignUnits = newDesignUnits->currentText();
    // Each unit's places for new designs (mitcad#3618).
    chosen.newDesignSketchLengthDecimals = *sketchPlaces;
    if (chosen.newDesignSketchLengthDecimals != general->newDesignSketchLengthDecimals) {
      QStringList places;
      for (const QString& unit : GeneralSettings::newDesignUnitChoices()) {
        if (chosen.newDesignSketchLengthDecimals.contains(unit)) {
          places << QStringLiteral("%1 %2").arg(chosen.sketchLengthDecimals(unit)).arg(unit);
        }
      }
      qDebug().noquote() << QStringLiteral("Preferences: default sketch length decimal places %1")
                                .arg(places.join(QStringLiteral(", ")));
    }
    chosen.temperatureUnit = temperatureUnit->currentData().toString();
    chosen.openInCurrentWindow = openInCurrent->isChecked();
    chosen.openDesignsIn = openDesignsIn->currentData().toString();
    // Ctrl+Tab's order (mitcad#4515): at once for the next switch.
    if (const QString order = designSwitchOrderChoice->currentData().toString(); order != designSwitchOrder()) {
      saveDesignSwitchOrder(order);
      qDebug().noquote() << QStringLiteral("Preferences: Ctrl+Tab switches %1").arg(designSwitchOrder());
    }
    chosen.quitOnLastClose = quitOnLastClose->isChecked();
    if (chosen.quitOnLastClose != general->quitOnLastClose) {
      qDebug().noquote() << QStringLiteral("Preferences: quit when the last design is closed %1")
                                .arg(chosen.quitOnLastClose ? QStringLiteral("on") : QStringLiteral("off"));
    }
    chosen.lockDesigns = lockDesigns->isChecked();
    if (chosen.lockDesigns != general->lockDesigns) {
      qDebug().noquote() << QStringLiteral("Preferences: lock designs outside projects %1")
                                .arg(chosen.lockDesigns ? QStringLiteral("on") : QStringLiteral("off"));
    }
    chosen.idleMinutes = idleMinutes->value();
    if (chosen.idleMinutes != general->idleMinutes) {
      qDebug().noquote() << QStringLiteral("Preferences: idle after %1 min").arg(chosen.idleMinutes);
    }
    chosen.newDesignSave = newDesignSave->currentData().toString();
    if (chosen.newDesignSave != general->newDesignSave) {
      qDebug().noquote() << QStringLiteral("Preferences: save of a new design %1").arg(chosen.newDesignSave);
    }
    // A name that cannot be used is not saved; the note under it says so.
    if (const QString typed = newDesignName->text().trimmed(); newDesignPatternProblem(typed).isEmpty()) {
      chosen.newDesignName = typed;
    }
    if (chosen.newDesignName != general->newDesignName) {
      qDebug().noquote() << QStringLiteral("Preferences: name of a new design %1")
                                .arg(chosen.newDesignName.isEmpty() ? QStringLiteral("none")
                                                                    : logname::design(chosen.newDesignName));
    }
    chosen.saveNewDesigns = saveNewDesigns->isChecked();
    const QString newFolder = newDesignFolder->text().trimmed();
    chosen.newDesignFolder = newFolder.isEmpty() ? QString() : QDir::cleanPath(QDir::fromNativeSeparators(newFolder));
    if (chosen.saveNewDesigns != general->saveNewDesigns || chosen.newDesignFolder != general->newDesignFolder) {
      qDebug().noquote() << QStringLiteral("Preferences: save new designs at once %1, in %2")
                                .arg(onOff(chosen.saveNewDesigns),
                                     chosen.newDesignFolder.isEmpty() ? QStringLiteral("no folder")
                                                                      : chosen.newDesignFolder);
    }
    chosen.followInitialFolder = followInitialFolder->isChecked();
    if (chosen.followInitialFolder != general->followInitialFolder) {
      qDebug().noquote() << QStringLiteral("Preferences: follow the initial folder %1")
                                .arg(chosen.followInitialFolder ? QStringLiteral("on") : QStringLiteral("off"));
    }
    chosen.newDesignPreset = newDesignPreset->currentData().toString();
    if (chosen.newDesignPreset != general->newDesignPreset) {
      qDebug().noquote() << QStringLiteral("Preferences: default design preset %1").arg(chosen.newDesignPreset);
    }
    chosen.groundFirstComponent = groundFirstComponent->isChecked();
    const bool groundFirstChanged = chosen.groundFirstComponent != general->groundFirstComponent;
    if (groundFirstChanged) {
      qDebug().noquote() << QStringLiteral("Preferences: ground first component %1")
                                .arg(chosen.groundFirstComponent ? QStringLiteral("on") : QStringLiteral("off"));
    }
    // Default material (mitcad#6570): one the box was not changed from
    // stays as it is saved now, as the Materials manager may have set
    // another while the Settings window is open.
    const QString materialSaved = savedNewDesignMaterial();
    chosen.newDesignMaterial = newDesignMaterial->chosen();
    if (chosen.newDesignMaterial == general->newDesignMaterial) {
      chosen.newDesignMaterial = materialSaved;
      newDesignMaterial->showSaved(materialSaved);
    }
    const bool newDesignMaterialChanged = chosen.newDesignMaterial != materialSaved;
    if (newDesignMaterialChanged) {
      qDebug().noquote() << QStringLiteral("Preferences: default material %1").arg(chosen.newDesignMaterial);
    }
    chosen.startAction = startAction->currentData().toString();
    if (chosen.startAction != general->startAction) {
      qDebug().noquote() << QStringLiteral("Preferences: start action %1").arg(chosen.startAction);
    }
    chosen.showSplash = showSplash->isChecked();
    if (chosen.showSplash != general->showSplash) {
      qDebug().noquote() << QStringLiteral("Preferences: splash screen at startup %1").arg(onOff(chosen.showSplash));
    }
    // Warn after dragging a component (mitcad#6028): read at each release.
    chosen.warnAfterDrag = warnAfterDrag->isChecked();
    if (chosen.warnAfterDrag != general->warnAfterDrag) {
      qDebug().noquote() << QStringLiteral("Preferences: warn after dragging a component %1")
                                .arg(onOff(chosen.warnAfterDrag));
    }
    chosen.save();
    // The next new design takes it (mitcad#1036), and an untitled design
    // nothing is made in yet (newDesignUnitsChanged, mitcad#1452); any
    // other open design keeps its units.
    if (chosen.newDesignUnits != general->newDesignUnits) {
      qDebug().noquote() << QStringLiteral("Preferences: default units for new designs %1").arg(chosen.newDesignUnits);
    }
    if (chosen.temperatureUnit != general->temperatureUnit) {
      qDebug().noquote() << QStringLiteral("Preferences: temperature unit %1").arg(chosen.temperatureUnit);
      applyTemperaturePreference();
    }
    // Ground first component (mitcad#6033): the model's commands follow it
    // from now on; no open design changes.
    if (groundFirstChanged) {
      applyGroundFirstComponent();
    }
    const VersionSettings author = remoteBox->chosenAuthor();
    author.save();
    qDebug().noquote() << QStringLiteral("Preferences: versions by git's user, else %1")
                              .arg(author.complete() ? author.author() : QStringLiteral("nobody"));
    const CacheSettings cache = cacheBox->chosen();
    cache.save();
    qDebug().noquote() << QStringLiteral("Preferences: results on disk %1, at most %2 MB; in memory at most %3 MB")
                              .arg(onOff(cache.disk))
                              .arg(cache.diskMegabytes)
                              .arg(cache.memoryMegabytes);
    const UpdateSettings updates = updatesBox->chosen();
    updates.save();
    qDebug().noquote() << QStringLiteral("Preferences: update checks %1, channel %2")
                              .arg(onOff(updates.automatic),
                                   updates.channel == UpdateSettings::Channel::Prerelease
                                       ? QStringLiteral("prerelease")
                                       : QStringLiteral("stable"));
    PrintSettings print = PrintSettings::load();
    // A slicer chosen here is what Send to Slicer opens on next; left as
    // it was, a remembered Folder only stays (mitcad#1726).
    if (const Slicer printSlicer = slicerBox->chosen(); printSlicer != print.slicer) {
      print.slicer = printSlicer;
      print.folderOnly = false;
    }
    print.save();
    qDebug().noquote() << QStringLiteral("Preferences: slicer %1")
                              .arg(print.slicer.isValid() ? print.slicer.describe() : QStringLiteral("automatic"));
    const RemoteSettings remote = remoteBox->chosen();
    remote.save();
    qDebug().noquote() << QStringLiteral("Preferences: git %1, remote checks %2, each version sent %3, live updates "
                                         "%4, default broker %5")
                              .arg(remote.git.isEmpty() ? QStringLiteral("found automatically") : remote.git,
                                   remote.checkMinutes > 0 ? QStringLiteral("every %1 min").arg(remote.checkMinutes)
                                                           : QStringLiteral("never"),
                                   onOff(remote.autoPush), onOff(remote.allowLive),
                                   remote.defaultBroker.isEmpty() ? QStringLiteral("none") : remote.defaultBroker);
    if (renderDevice != nullptr && renderDevice->currentData().toString() != render::renderDeviceChoice()) {
      render::setRenderDeviceChoice(renderDevice->currentData().toString());
      qDebug().noquote() << QStringLiteral("Preferences: render device %1").arg(render::renderDeviceChoice());
      if (m_render != nullptr) {
        m_render->deviceChanged();
      }
    }
    // The render worker (mitcad#1332); the dialog's item is not a choice.
    if (renderWorker != nullptr && renderWorker->currentIndex() != renderWorker->count() - 1) {
      const QString worker = renderWorker->currentData().toString();
      if (worker != render::pickedWorker()) {
        render::setPickedWorker(worker);
        qDebug().noquote() << QStringLiteral("Preferences: render worker %1")
                                  .arg(worker.isEmpty() ? QStringLiteral("shipped") : worker);
        if (m_render != nullptr) {
          m_render->workerChanged();
        }
      }
    }
    apply();
    if (generalChanged) {
      generalChanged();
    }
    // An untitled design nothing is made in yet starts again with Ground
    // first component too (mitcad#6033).
    if (newDesignUnitsChanged && (chosen.newDesignUnits != general->newDesignUnits || groundFirstChanged)) {
      newDesignUnitsChanged();
    }
    if (newDesignMaterialChanged) {
      emit NewDesignMaterialNotifier::instance().changed(); // mitcad#6570
    }
    *general = chosen;
    qDebug().noquote() << QStringLiteral("Preferences: navigation %1, zoom to cursor %2, reverse zoom %3, "
                                         "orbit style %4, %5, %6")
                              .arg(QLatin1String(schemeEntry(m_settings.navigation.scheme).id),
                                   onOff(m_settings.navigation.zoomToCursor),
                                   onOff(m_settings.navigation.reverseZoom),
                                   QLatin1String(orbitStyleId(m_settings.navigation.orbitStyle)),
                                   cameraProjectionText(m_settings.projection()),
                                   chosen.autosave ? QStringLiteral("autosave every %1 min").arg(chosen.autosaveMinutes)
                                                   : QStringLiteral("autosave off"));
    // The theme (mitcad#1330): saved and applied at once.
    const ThemeChoice theme = themeChoiceFromName(themeChoice->currentData().toString());
    if (theme != themePreference()) {
      setThemePreference(theme);
      qDebug().noquote() << QStringLiteral("Preferences: theme %1").arg(themeChoiceName(theme));
      applyThemePreference(theme);
    }
    // The window's layout (mitcad#419): saved for the next starts; one other
    // than the window's asks whether to restart now, once the dialog is gone,
    // in the one question about every preference read only at a start
    // (mitcad#3008, askStartupRestart; the Settings window's Restart Now).
    if (layoutChoice != nullptr && layoutChoice->currentData().toInt() != *layoutApplied) {
      *layoutApplied = layoutChoice->currentData().toInt();
      const ChromeStyle chosenLayout = static_cast<ChromeStyle>(*layoutApplied);
      setLayoutPreference(chosenLayout);
      // Against the preference this run started with, as the question
      // compares (a --chrome of this run is no change waiting).
      const bool restart = chromeStyleName(chosenLayout) != startupPreferencesInEffect().layout;
      qDebug().noquote() << QStringLiteral("Layout preference: %1 (%2)")
                                .arg(chromeStyleName(chosenLayout),
                                     restart ? QStringLiteral("restart asked") : QStringLiteral("in use"));
    }
  };
  if (browserBackground != nullptr) {
    // The Browser's background (mitcad#419), with the rest: saved and
    // applied at once when it changed.
    *commit = [rest = *commit, browserBackground] {
      rest();
      const BrowserBackground chosen = browserBackground->currentData().toString() == QLatin1String("rows")
                                           ? BrowserBackground::Rows
                                           : BrowserBackground::Card;
      if (chosen != savedBrowserBackground()) {
        qDebug().noquote() << QStringLiteral("Preferences: browser background %1").arg(browserBackgroundId(chosen));
        saveBrowserBackground(chosen);
      }
    };
    connect(browserBackground, &QComboBox::currentIndexChanged, host, changed);
  }
  if (browserRowsShare != nullptr) {
    // The share of the view the Browser's rows take at most (mitcad#1932),
    // with the rest: saved and applied at once when it changed.
    *commit = [rest = *commit, browserRowsShare] {
      rest();
      const int chosen = browserRowsShare->value();
      if (chosen != savedBrowserRowsShare()) {
        qDebug().noquote() << QStringLiteral("Preferences: browser rows at most %1%").arg(chosen);
        saveBrowserRowsShare(chosen);
      }
    };
    connect(browserRowsShare, &QSpinBox::valueChanged, host, changed);
  }
  // The Browser rows' Activate radio button and Show eye (mitcad#2223), with
  // the rest: saved when they changed, and every window's rows follow at
  // once.
  *commit = [rest = *commit, browserActivatePlaceChoice, browserEyePlaceChoice] {
    rest();
    const BrowserControlPlace activate = browserControlPlaceFromId(browserActivatePlaceChoice->currentData().toString());
    const BrowserControlPlace eye = browserControlPlaceFromId(browserEyePlaceChoice->currentData().toString());
    if (activate != browserActivatePlace()) {
      qDebug().noquote()
          << QStringLiteral("Preferences: browser activate button %1").arg(browserControlPlaceId(activate));
      setBrowserActivatePlace(activate);
    }
    if (eye != browserEyePlace()) {
      qDebug().noquote() << QStringLiteral("Preferences: browser show eye %1").arg(browserControlPlaceId(eye));
      setBrowserEyePlace(eye);
    }
  };
  connect(browserActivatePlaceChoice, &QComboBox::currentIndexChanged, host, changed);
  connect(browserEyePlaceChoice, &QComboBox::currentIndexChanged, host, changed);

  // The pages (mitcad#5812): each row of the forms above moved to its page
  // and section (view/PreferencePages), each page under its header; from
  // here on `groups` holds the pages' bodies by their ids.
  groups = composePreferencePages(groups, window != nullptr);

  // Restore Defaults (mitcad#1887, GitHub mitcad/Mitcad#357): beside OK in
  // the dialog, at the left of the Settings window's footer. Its menu puts
  // the page shown (`shownPage`, a row of preferencePages()) or every page
  // back to its defaults after a question (confirmRestoreDefaults);
  // `restore` then does it and shows the pages again.
  const auto restoreDefaultsButton = [this](const std::function<int()>& shownPage,
                                            const std::function<void(const QStringList&, bool)>& restore) {
    auto* button = new QPushButton(tr("Restore Defaults"));
    button->setObjectName(QStringLiteral("preferencesRestoreDefaults"));
    button->setAutoDefault(false); // Return keeps taking OK
    button->setToolTip(tr("Puts the settings of this page, or of all pages, back to their defaults"));
    auto* menu = new QMenu(button);
    menu->setObjectName(QStringLiteral("preferencesRestoreDefaultsMenu"));
    QAction* currentGroup = menu->addAction(QString());
    QAction* allSettings = menu->addAction(tr("All Settings"));
    connect(button, &QPushButton::clicked, menu, [button, menu, currentGroup, shownPage] {
      const int row = std::clamp(shownPage(), 0, int(preferencePages().size()) - 1);
      currentGroup->setText(
          tr("Current Group (%1)").arg(QCoreApplication::translate("View", preferencePages()[row].name)));
      currentGroup->setData(row);
      // A popup, not exec(): nothing waits on the menu.
      menu->popup(button->mapToGlobal(QPoint(0, button->height())));
    });
    // The question once the menu has closed.
    connect(currentGroup, &QAction::triggered, button, [this, button, currentGroup, restore] {
      const int row = currentGroup->data().toInt();
      QTimer::singleShot(0, button, [this, button, row, restore] {
        const QString name = QCoreApplication::translate("View", preferencePages()[row].name);
        if (confirmRestoreDefaults(button->window(), name)) {
          restore({QLatin1String(preferencePages()[row].id)}, false);
        }
      });
    });
    connect(allSettings, &QAction::triggered, button, [this, button, restore] {
      QTimer::singleShot(0, button, [this, button, restore] {
        if (confirmRestoreDefaults(button->window(), QString())) {
          QStringList every;
          for (const PreferencePage& entry : preferencePages()) {
            every << QLatin1String(entry.id);
          }
          restore(every, true);
        }
      });
    });
    return button;
  };
  // Export Settings… and Import Settings… (mitcad#1889, GitHub
  // mitcad/Mitcad#357) beside Restore Defaults: `run` takes what Preferences
  // shows as OK does, then exports or imports (`importing`) and shows
  // Preferences again.
  const auto transferButton = [](bool importing, const std::function<void(bool importing)>& run) {
    auto* button = new QPushButton(importing ? tr("Import Settings…") : tr("Export Settings…"));
    button->setObjectName(importing ? QStringLiteral("preferencesImportSettings")
                                    : QStringLiteral("preferencesExportSettings"));
    button->setAutoDefault(false); // Return keeps taking OK
    button->setToolTip(importing ? tr("Takes the settings from a file saved on this or another computer")
                                 : tr("Saves the settings to a file to take to another computer"));
    QObject::connect(button, &QPushButton::clicked, button, [importing, run] { run(importing); });
    return button;
  };

  // What an organization's settings profile locks, on every page
  // (mitcad#1959).
  const QStringList syncLocks = cloudAvailable() ? SettingsSync::instance().locks() : QStringList();
  const QString syncLocksOf =
      syncLocks.isEmpty() ? QString()
                          : SettingsSync::instance().state().value(QStringLiteral("organization")).toString();

  if (window != nullptr) {
    // A pane per page, under its header (composePreferencePages made the
    // whole pages' groups plain areas). The pane's margins are the
    // window's; a form that is narrower than the pane (macOS centres it)
    // stands at the left. The page list (the shared Qt UI) shows the
    // groups' headings and the pages' icons of app/icons (mitcad#5812), the
    // row of buttons (MITCAD_MAC_UI) the system's symbols.
    // The search above the page list (mitcad#2074).
    PreferencesSearchField* search = nullptr;
    if (window->pageList() != nullptr) {
      search = new PreferencesSearchField(window->pageList(), [window](int row) { window->showPane(row); });
      window->setSearchField(search);
    }
    const char* groupShown = nullptr;
    for (const PreferencePage& entry : preferencePages()) {
      if (groupShown == nullptr || QLatin1String(groupShown) != QLatin1String(entry.group)) {
        groupShown = entry.group;
        for (const PreferenceGroup& heading : preferenceGroups()) {
          if (QLatin1String(heading.id) == QLatin1String(entry.group)) {
            window->addGroupHeading(QCoreApplication::translate("View", heading.name));
          }
        }
      }
      QWidget* group = groups.value(QLatin1String(entry.id));
      auto* content = new PreferencesPageContent;
      auto* contentLayout = new QVBoxLayout(content);
      contentLayout->setContentsMargins(0, 0, 0, 0);
      const bool fills = pageFills(entry.id);
      contentLayout->addWidget(group, fills ? 1 : 0);
      if (!fills) contentLayout->addStretch(1);
      showSettingLocks(content, contentLayout, syncLocks, syncLocksOf);
      const QIcon icon =
          window->pageList() != nullptr
              ? themeIcon(QLatin1String(entry.icon))
              : mac::symbolIcon(QLatin1String(entry.symbol), mac::symbolIcon(QLatin1String(entry.otherSymbol)));
      // In a scroll area of its own, as the dialog's pages (mitcad#4770: the
      // Sketch pane made the window 826 high on macOS): the window opens
      // no higher than kPreferencesFitHeight, a taller pane scrolls up and
      // down (SettingsWindow::setMostHeight).
      window->addPane(QCoreApplication::translate("View", entry.name), icon, new PreferencesPageScroll(content));
      if (search != nullptr) {
        // Lists of commands are found by their labels only (mitcad#3282).
        preferencesSearchSkipCommandLists(content, [this](const QString& id) { return m_registry.find(id) != nullptr; });
        search->addPage(content, QCoreApplication::translate("View", entry.name), pageKeywords(entry));
      }
    }
    window->setMostHeight(kPreferencesFitHeight);
    // No OK: a change is made when it is made. The text boxes when they are
    // left, and what is typed in one when the window closes.
    connect(camera, &QComboBox::currentIndexChanged, host, changed);
    connect(cubeProjection, &QComboBox::currentIndexChanged, host, changed);
    connect(background, &QComboBox::currentIndexChanged, host, changed);
    if (renderDevice != nullptr) {
      connect(renderDevice, &QComboBox::currentIndexChanged, host, changed);
    }
    if (renderWorker != nullptr) {
      connect(renderWorker, &QComboBox::currentIndexChanged, host, changed);
    }
    if (layoutChoice != nullptr) {
      connect(layoutChoice, &QComboBox::currentIndexChanged, host, changed);
    }
    connect(themeChoice, &QComboBox::currentIndexChanged, host, changed);
    connect(languageChoice, &QComboBox::currentIndexChanged, host, changed);
    for (QCheckBox* box : {autosave, debugLog, frameRate}) {
      connect(box, &QCheckBox::toggled, host, changed);
    }
    connect(minutes, &QSpinBox::valueChanged, host, changed);
    connect(importTolerance, &QDoubleSpinBox::valueChanged, host, changed);
    connect(newDesignUnits, &QComboBox::currentIndexChanged, host, changed);
    connect(sketchLengthDecimals, &QSpinBox::valueChanged, host, changed);
    connect(temperatureUnit, &QComboBox::currentIndexChanged, host, changed);
    connect(openInCurrent, &QCheckBox::toggled, host, changed);
    connect(openDesignsIn, &QComboBox::currentIndexChanged, host, changed);
    connect(designSwitchOrderChoice, &QComboBox::currentIndexChanged, host, changed);
    connect(quitOnLastClose, &QCheckBox::toggled, host, changed);
    connect(lockDesigns, &QCheckBox::toggled, host, changed);
    connect(idleMinutes, &QSpinBox::valueChanged, host, changed);
    connect(newDesignSave, &QComboBox::currentIndexChanged, host, changed);
    connect(newDesignName, &QLineEdit::editingFinished, host, changed);
    connect(saveNewDesigns, &QCheckBox::toggled, host, changed);
    connect(newDesignFolder, &QLineEdit::editingFinished, host, changed);
    connect(followInitialFolder, &QCheckBox::toggled, host, changed);
    connect(newDesignPreset, &QComboBox::currentIndexChanged, host, changed);
    connect(groundFirstComponent, &QCheckBox::toggled, host, changed);
    connect(newDesignMaterial, &QComboBox::currentIndexChanged, host, changed);
    connect(startAction, &QComboBox::currentIndexChanged, host, changed);
    connect(showSplash, &QCheckBox::toggled, host, changed);
    connect(warnAfterDrag, &QCheckBox::toggled, host, changed);
    connect(cacheBox, &CachePreferencesBox::changed, host, changed);
    connect(texturesBox, &TexturePreferencesBox::changed, host, changed);
    connect(agentsBox, &mcp::AgentPreferencesBox::changed, host, changed);
    connect(chatBox, &agent::ChatPreferencesBox::changed, host, changed);
    connect(fontsBox, &sketch::FontPreferencesBox::changed, host, changed);
    // Saved by the box itself (mitcad#2322): the window's saved note.
    if (mitcadCloudBox != nullptr) {
      connect(mitcadCloudBox, &CloudPreferencesBox::changed, host, saved);
    }
    if (linksBox != nullptr) {
      connect(linksBox, &LinkPreferencesBox::changed, host, saved);
    }
    if (syncBox != nullptr) {
      connect(syncBox, &SyncPreferencesBox::changed, host, saved);
    }
    *applySynced = [this, window, storedBefore] {
      m_settingsWindow = nullptr;
      window->close();
      QTimer::singleShot(0, this, [this, storedBefore] {
        SettingsSync::instance().dropNewDefaults(storedBefore);
        SettingsSync::instance().takeNow();
        showPreferences(QStringLiteral("sync"));
      });
    };
    // The boxes of the other pages tell no change of their own: their
    // controls do.
    for (QWidget* box : std::initializer_list<QWidget*>{updatesBox, slicerBox, remoteBox}) {
      for (auto* check : box->findChildren<QCheckBox*>()) {
        connect(check, &QCheckBox::toggled, host, changed);
      }
      for (auto* combo : box->findChildren<QComboBox*>()) {
        connect(combo, &QComboBox::currentIndexChanged, host, changed);
      }
      for (auto* spin : box->findChildren<QSpinBox*>()) {
        connect(spin, &QSpinBox::valueChanged, host, changed);
      }
      for (auto* edit : box->findChildren<QLineEdit*>()) {
        connect(edit, &QLineEdit::editingFinished, host, changed);
      }
    }
    // Restore Defaults: what is typed is taken as the window closes, then
    // the pages are reset and a new window shows them on the same pane.
    window->addFooterButton(restoreDefaultsButton(
        [window] { return window->currentPane(); },
        [this, window](const QStringList& ids, bool all) {
          const int pane = std::clamp(window->currentPane(), 0, int(preferencePages().size()) - 1);
          const QString shownId = QLatin1String(preferencePages()[pane].id);
          m_settingsWindow = nullptr;
          window->close();
          restorePreferenceDefaults(ids, all);
          QTimer::singleShot(0, this, [this, shownId] { showPreferences(shownId); });
        }));
    // Export and Import Settings: the window closes as for Restore
    // Defaults, then the file is written or read, and a new window shows
    // the settings on the same pane.
    const auto transfer = [this, window](bool importing) {
      const int pane = std::clamp(window->currentPane(), 0, int(preferencePages().size()) - 1);
      const QString shownId = QLatin1String(preferencePages()[pane].id);
      QWidget* const parent = m_window;
      m_settingsWindow = nullptr;
      window->close();
      QTimer::singleShot(0, this, [this, parent, importing, shownId] {
        if (importing) {
          importSettings(parent);
        } else {
          exportSettings(parent);
        }
        showPreferences(shownId);
      });
    };
    window->addFooterButton(transferButton(false, transfer));
    window->addFooterButton(transferButton(true, transfer));
    // Restart Now (mitcad#3008): the window has no OK to ask after, so a
    // preference read only at a start changed here to other than this run's
    // shows this button instead of a question, for as long as the change
    // waits. A slider moved step by step asks nothing in between; a change
    // put back to this run's value hides it again; another setting alone
    // does not show it. It closes the window and restarts as the dialog's
    // question does (restartRequested: a design with unsaved changes is
    // saved or asked about first, Cancel keeps MitCad open).
    auto* restartNow = new QPushButton(tr("Restart Now"));
    restartNow->setObjectName(QStringLiteral("settingsRestartNow"));
    restartNow->setToolTip(tr("Restarts MitCad so that the changed settings take effect"));
    restartNow->setVisible(false);
    const QPointer<QPushButton> restartButton(restartNow);
    *restartShown = [restartButton, startupBefore] {
      if (!restartButton) {
        return;
      }
      const StartupPreferences now = savedStartupPreferences();
      const bool wanted = startupRestartWanted(startupPreferencesInEffect(), *startupBefore, now);
      if (wanted == !restartButton->isHidden()) {
        return;
      }
      restartButton->setVisible(wanted);
      qDebug().noquote() << (wanted ? QStringLiteral("Settings: Restart Now shown (%1 at the next start)")
                                          .arg(startupPreferenceIds(
                                              differingStartupPreferences(startupPreferencesInEffect(), now)))
                                    : QStringLiteral("Settings: Restart Now hidden"));
    };
    connect(restartNow, &QPushButton::clicked, this, [this, window] {
      qDebug().noquote() << QStringLiteral("Startup restart: now, from the Settings window (%1)")
                                .arg(startupPreferenceIds(differingStartupPreferences(startupPreferencesInEffect(),
                                                                                      savedStartupPreferences())));
      m_settingsWindow = nullptr;
      window->close();
      QTimer::singleShot(0, this, [this] {
        if (restartRequested) {
          restartRequested();
        }
      });
    });
    window->addFooterButton(restartNow);
    window->setClosedHandler([this, window, syncPage = QPointer<SyncPreferencesBox>(syncBox)] {
      // Flush only an unfinished editor; closing an unchanged window commits nothing.
      if (QWidget* editor = window->focusWidget()) editor->clearFocus();
      // The window has no OK to ask after (the dialog's question below).
      if (syncPage && syncPage->notTurnedOn()) {
        m_host.showStatus(tr("Settings sync is still off. To start it, click Turn on Sync… in Preferences › Sync."),
                          NoticeLevel::Information);
      }
    });
    window->setWindowTitle(tr("Settings"));
    window->showPane(wantedIndex);
    showDialog(window);
    if (search != nullptr) {
      search->setFocus(Qt::OtherFocusReason);
      if (!query.isEmpty()) {
        search->setText(query);
      }
    }
    showSetting(window, search);
    return;
  }

  auto* layout = new QVBoxLayout(dialog.get());
  auto* pages = new QListWidget;
  pages->setObjectName(QStringLiteral("preferencesPages"));
  auto* stack = new QStackedWidget;
  // The search above the page list (mitcad#2074); it shows a page by its
  // index, the list's row follows.
  auto* search = new PreferencesSearchField(
      pages, [pages](int page) { pages->setCurrentRow(preferencesRowOfPage(pages, page)); });
  // The pages under their groups' headings, each with its icon (mitcad#5812,
  // framework/PreferencesPageList.hpp): a page's row carries its index in
  // the stack.
  const char* groupShown = nullptr;
  for (const PreferencePage& entry : preferencePages()) {
    if (groupShown == nullptr || QLatin1String(groupShown) != QLatin1String(entry.group)) {
      groupShown = entry.group;
      for (const PreferenceGroup& heading : preferenceGroups()) {
        if (QLatin1String(heading.id) == QLatin1String(entry.group)) {
          addPreferencesHeading(pages, QCoreApplication::translate("View", heading.name));
        }
      }
    }
    auto* content = new PreferencesPageContent;
    auto* contentLayout = new QVBoxLayout(content);
    contentLayout->setContentsMargins(0, 0, 0, 0);
    const bool fills = pageFills(entry.id);
    contentLayout->addWidget(groups.value(QLatin1String(entry.id)), fills ? 1 : 0);
    if (!fills) contentLayout->addStretch(1);
    showSettingLocks(content, contentLayout, syncLocks, syncLocksOf);
    // Its rows wrap in a window narrower than they are (mitcad#8166).
    reflowPreferencesPage(content);
    // In a scroll area of its own (mitcad#3285), limited below.
    auto* scroll = new PreferencesPageScroll(content);
    scroll->setYieldsHeight(true);
    stack->addWidget(scroll);
    QListWidgetItem* item = addPreferencesPageRow(pages, QCoreApplication::translate("View", entry.name),
                                                  themeIcon(QLatin1String(entry.icon)), stack->count() - 1);
    item->setData(Qt::UserRole, QLatin1String(entry.id));
    // Lists of commands are found by their labels only (mitcad#3282).
    preferencesSearchSkipCommandLists(content, [this](const QString& id) { return m_registry.find(id) != nullptr; });
    search->addPage(content, QCoreApplication::translate("View", entry.name), pageKeywords(entry));
  }
  pages->setSpacing(2);
  // Which pages count for the window's sizes: all of them, so that the
  // window has one least size and keeps its size from page to page
  // (mitcad#8166), or, to measure a page, that one alone (`only`, its index
  // in the stack; -1 for all).
  const auto countPages = [layout, stack](int only) {
    for (int i = 0; i < stack->count(); ++i) {
      const QSizePolicy::Policy policy = only < 0 || i == only ? QSizePolicy::Preferred : QSizePolicy::Ignored;
      stack->widget(i)->setSizePolicy(policy, policy);
    }
    stack->updateGeometry();
    layout->invalidate();
    layout->activate();
  };
  connect(pages, &QListWidget::currentRowChanged, stack, [pages, stack, shown = dialog.get()](int row) {
    const int page = preferencesPageOfRow(pages, row);
    if (page < 0) {
      return;
    }
    const QSize before = shown->size();
    stack->setCurrentIndex(page);
    if (!shown->isVisible()) {
      return;
    }
    // Once the page is laid out, for UI tests: whether the window kept its
    // size, and what of the page its width or its height cuts.
    TestSync::singleShot(0, shown, [stack, shown, before, page] {
      const auto* area = qobject_cast<const QScrollArea*>(stack->currentWidget());
      if (area == nullptr || stack->currentIndex() != page) {
        return;
      }
      const QStringList cut = preferencesCutRows(*area);
      qDebug().noquote() << QStringLiteral("Preferences page fits: %1, window %2 x %3, %4, %5")
                                .arg(pageName(page))
                                .arg(shown->width())
                                .arg(shown->height())
                                .arg(shown->size() == before
                                         ? QStringLiteral("as before")
                                         : QStringLiteral("before %1 x %2").arg(before.width()).arg(before.height()),
                                     cut.isEmpty() ? QStringLiteral("every row whole")
                                                   : QStringLiteral("cut: %1").arg(cut.join(QStringLiteral("; "))));
    });
  });
  connect(pages, &QListWidget::currentRowChanged, dialog.get(), [this, pages](int row) {
    const int page = preferencesPageOfRow(pages, row);
    if (page >= 0) {
      // Preferences opens there again (until MitCad ends).
      m_preferencesPage = pages->item(row)->data(Qt::UserRole).toString();
      // The window's minimum size, the same on every page (UI tests).
      const QSize minimum = pages->window()->minimumSize();
      qDebug().noquote() << QStringLiteral("Preferences page: %1, minimum %2 x %3")
                                .arg(pageName(page))
                                .arg(minimum.width())
                                .arg(minimum.height());
    }
  });
  auto* pagesRow = new QHBoxLayout;
  auto* pagesColumn = new QVBoxLayout;
  pagesColumn->addWidget(search);
  pagesColumn->addWidget(pages, 1);
  pagesRow->addLayout(pagesColumn);
  pagesRow->addWidget(stack, 1);
  layout->addLayout(pagesRow, 1);

  // The shared commit runs last in the dialog's save, after the pages' own
  // handlers above, for OK and Apply alike.
  connect(dialog.get(), &QDialog::accepted, dialog.get(), [commit] { (*commit)(); });

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel | QDialogButtonBox::Apply);
  // What OK and Apply do before the save; false: nothing is saved now.
  const auto readyToSave = [asking = dialog.get(), pages, syncBox] {
    // Sync this computer's settings checked but not turned on asks first
    // (mitcad#6355); Cancel and Turn on Sync… stay on that page.
    if (syncBox != nullptr && syncBox->notTurnedOn()) {
      const SyncPreferencesBox::NotTurnedOn answer = syncBox->askNotTurnedOn();
      if (answer != SyncPreferencesBox::NotTurnedOn::LeaveOff) {
        for (int row = 0; row < pages->count(); ++row) {
          if (pages->item(row)->data(Qt::UserRole).toString() == QLatin1String("sync")) {
            pages->setCurrentRow(row);
          }
        }
        if (answer == SyncPreferencesBox::NotTurnedOn::TurnOn) {
          syncBox->turnOnSync();
        }
        return false;
      }
      syncBox->leaveOff();
    }
    // What is typed in the field with the keyboard, which a shortcut or
    // Return does not leave: a number field takes it as it stands, a text
    // field as when it is left; the keyboard stays there.
    QWidget* const editor = asking->focusWidget();
    if (auto* number = qobject_cast<QAbstractSpinBox*>(editor)) {
      number->interpretText();
    } else if (qobject_cast<QLineEdit*>(editor) != nullptr || qobject_cast<QComboBox*>(editor) != nullptr) {
      editor->clearFocus();
      editor->setFocus(Qt::OtherFocusReason);
    }
    return true;
  };
  connect(buttons, &QDialogButtonBox::accepted, dialog.get(), [accepting = dialog.get(), readyToSave] {
    if (readyToSave()) {
      accepting->accept();
    }
  });
  // Apply (mitcad#7750, MitCad Cloud feedback report 2681): the same save
  // with the dialog left open on its page. What it saved is what Cancel then
  // keeps. A click leaves the keyboard in the field being edited; Tab
  // reaches the button. No mnemonic: the pages have no letter free for one.
  auto* applyButton = buttons->button(QDialogButtonBox::Apply);
  applyButton->setObjectName(QStringLiteral("preferencesApply"));
  buttons->button(QDialogButtonBox::Ok)->setObjectName(QStringLiteral("preferencesOk"));
  buttons->button(QDialogButtonBox::Cancel)->setObjectName(QStringLiteral("preferencesCancel"));
  applyButton->setText(tr("Apply"));
  applyButton->setToolTip(tr("Saves the changes on all pages and keeps Preferences open"));
  applyButton->setFocusPolicy(Qt::TabFocus);
  connect(applyButton, &QPushButton::clicked, dialog.get(), [applying = dialog.get(), readyToSave] {
    if (readyToSave()) {
      emit applying->accepted();
      qDebug().noquote() << QStringLiteral("Preferences applied");
    }
  });
  connect(buttons, &QDialogButtonBox::rejected, dialog.get(), &QDialog::reject);
  // Restore Defaults (mitcad#1887): the dialog is accepted as OK accepts
  // it, so that the changes made on the other pages are saved; the pages
  // are then reset, and Preferences opens again on the same page (below).
  const auto restorePages = std::make_shared<QStringList>();
  const auto restoreAll = std::make_shared<bool>(false);
  QDialog* const restoring = dialog.get();
  buttons->addButton(restoreDefaultsButton([pages] { return preferencesCurrentPage(pages); },
                                           [restoring, restorePages, restoreAll](const QStringList& ids, bool all) {
                                             *restorePages = ids;
                                             *restoreAll = all;
                                             restoring->accept();
                                           }),
                     QDialogButtonBox::ResetRole);
  // Export and Import Settings (mitcad#1889): accepted as OK, as Restore
  // Defaults is, then the file is written or read and Preferences opens
  // again on the same page (below).
  // Sync's applied settings likewise (mitcad#1959).
  const auto transferAfterOk = std::make_shared<int>(0); // 1 export, 2 import, 3 apply the synced settings
  *applySynced = [restoring, transferAfterOk] {
    *transferAfterOk = 3;
    restoring->accept();
  };
  const auto transferChosen = [restoring, transferAfterOk](bool importing) {
    *transferAfterOk = importing ? 2 : 1;
    restoring->accept();
  };
  buttons->addButton(transferButton(false, transferChosen), QDialogButtonBox::ResetRole);
  buttons->addButton(transferButton(true, transferChosen), QDialogButtonBox::ResetRole);
  layout->addWidget(buttons);
  // Return takes OK in every platform's button order; once in the dialog,
  // which then keeps it as its default.
  buttons->button(QDialogButtonBox::Ok)->setDefault(true);
  // The page list as wide as its entries in the style and fonts the dialog
  // shows them in (mitcad#690: measured before the dialog was polished, the
  // list could clip them), with room for a scroll bar on a low screen; it
  // keeps that width when the window is made narrower.
  dialog->ensurePolished();
  // With room for a search's count ("Display (12)", mitcad#2074).
  const int entriesWidth = pages->sizeHintForColumn(0) +
                           pages->fontMetrics().horizontalAdvance(QStringLiteral(" (99)")) + 2 * pages->spacing();
  pages->setFixedWidth(entriesWidth + 2 * pages->frameWidth() +
                       pages->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, pages) +
                       pages->fontMetrics().averageCharWidth());
  pages->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  // The pages no higher than lets the window open within what a 1366 x 768
  // screen shows below a title bar and above a taskbar, 690 pixels
  // (mitcad#25; mitcad#3285: the rows the pages gained made it 700 high): a
  // taller page scrolls (PreferencesPageScroll) instead of growing the
  // window. What the window needs besides the page (the margins, the
  // buttons) is what it asks for beyond the stack's height.
  {
    const int around = std::max(0, dialog->sizeHint().height() - stack->sizeHint().height());
    for (int row = 0; row < stack->count(); ++row) {
      if (auto* scroll = dynamic_cast<PreferencesPageScroll*>(stack->widget(row))) {
        scroll->setMostHeight(kPreferencesFitHeight - around);
      }
    }
    stack->updateGeometry();
    layout->invalidate();
    layout->activate();
  }
  // The size the window opens at: the largest page's (UI tests check that it
  // fits a 1366 x 768 screen), or the one it had before it opened again after
  // Restore Defaults, Export or Import Settings (mitcad#8166).
  const QSize size = sizeBefore.isValid() ? sizeBefore : dialog->sizeHint();
  // What the window asks for with each page alone (mitcad#1751), so that
  // a UI test names the page that would not fit a 1366 x 768 screen.
  for (int row = 0; row < stack->count(); ++row) {
    countPages(row);
    const QSize asked = dialog->sizeHint();
    qDebug().noquote() << QStringLiteral("Preferences page size: %1, %2 x %3")
                              .arg(pageName(row))
                              .arg(asked.width())
                              .arg(asked.height());
    // Its widest form rows (mitcad#3270), so that a UI test names the row
    // that makes the page wide: "Preferences page rows: Display, labels
    // 131 px; widest 'View background:' 520, 'Camera:' 480, 'Font:' 400"
    // (a row's field, or a row that spans the form, in its size hint).
    std::vector<std::pair<int, QString>> rowWidths;
    std::vector<std::pair<int, QString>> leastWidths;
    int labelsWidth = 0;
    for (const QFormLayout* form : stack->widget(row)->findChildren<QFormLayout*>()) {
      for (int r = 0; r < form->rowCount(); ++r) {
        QLayoutItem* label = form->itemAt(r, QFormLayout::LabelRole);
        QLayoutItem* field = form->itemAt(r, QFormLayout::FieldRole);
        QLayoutItem* wide = field != nullptr ? field : form->itemAt(r, QFormLayout::SpanningRole);
        if (wide == nullptr || wide->isEmpty()) {
          continue;
        }
        QString name;
        if (label != nullptr && !label->isEmpty()) {
          labelsWidth = std::max(labelsWidth, label->sizeHint().width());
          if (const auto* text = qobject_cast<const QLabel*>(label->widget())) {
            name = text->text();
          }
        }
        if (name.isEmpty() && wide->widget() != nullptr) {
          const auto* button = qobject_cast<const QAbstractButton*>(wide->widget());
          name = button != nullptr ? button->text() : wide->widget()->objectName();
        }
        rowWidths.emplace_back(wide->sizeHint().width(), name);
        leastWidths.emplace_back(wide->minimumSize().width(), name);
      }
    }
    std::sort(rowWidths.begin(), rowWidths.end(),
              [](const std::pair<int, QString>& a, const std::pair<int, QString>& b) { return a.first > b.first; });
    QStringList widest;
    for (std::size_t i = 0; i < rowWidths.size() && i < 3; ++i) {
      widest << QStringLiteral("'%1' %2").arg(rowWidths[i].second).arg(rowWidths[i].first);
    }
    if (!widest.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preferences page rows: %1, labels %2 px; widest %3")
                                .arg(pageName(row))
                                .arg(labelsWidth)
                                .arg(widest.join(QStringLiteral(", ")));
    }
    // The least width the window has for this page alone, and the rows that
    // set it, so that a UI test names the page that keeps the window wide.
    QStringList rigid;
    std::stable_sort(leastWidths.begin(), leastWidths.end(),
                     [](const std::pair<int, QString>& a, const std::pair<int, QString>& b) { return a.first > b.first; });
    for (std::size_t i = 0; i < leastWidths.size() && i < 3; ++i) {
      rigid << QStringLiteral("'%1' %2").arg(leastWidths[i].second).arg(leastWidths[i].first);
    }
    qDebug().noquote() << QStringLiteral("Preferences page least: %1, %2 wide; %3")
                              .arg(pageName(row))
                              .arg(dialog->minimumSizeHint().width())
                              .arg(rigid.isEmpty() ? QStringLiteral("no form rows") : rigid.join(QStringLiteral(", ")));
  }
  countPages(-1);
  pages->setCurrentRow(preferencesRowOfPage(pages, wantedIndex));
  stack->setCurrentIndex(wantedIndex);
  // The search field has the keyboard (mitcad#2074); Down goes to the list.
  search->setFocus();
  qDebug().noquote() << QStringLiteral("Preferences opened: %1, %2 x %3")
                            .arg(pageName(wantedIndex))
                            .arg(size.width())
                            .arg(size.height());
  if (!query.isEmpty()) {
    search->setText(query);
  }
  showSetting(dialog.get(), search);
  // Never larger than the screen's available area leaves beside the
  // window's frame (mitcad#690, mitcad#8157), and still resizable, down to one
  // least size for all pages (mitcad#8166).
  QDialog* shown = dialog.get();
  fitWindowToSize(shown, size);
  // Once shown, with its frame: the frame within the available area, moved
  // there if the window system placed it partly off the screen; where it is
  // and how small it can be made, for UI tests.
  QTimer::singleShot(0, shown, [shown, pages, stack, size, entriesWidth] {
    // A frame lower than the typical one kept free above leaves the window
    // more of its size. Without a known frame, which some systems tell only
    // a moment later, that room stays free.
    if (shown->frameGeometry() != shown->geometry()) {
      fitWindowToSize(shown, size);
    } else {
      capWindowToScreen(shown);
    }
    keepWindowOnScreen(shown);
    TestSync::singleShot(100, shown, [shown] { capWindowToScreen(shown); });
    const QRect available = screenRoomOf(shown);
    const QSize frame = shown->frameGeometry().size();
    const QPoint at = shown->frameGeometry().topLeft();
    const QSize minimum = shown->minimumSize();
    const QSize maximum = shown->maximumSize();
    qDebug().noquote() << QStringLiteral("Preferences frame %1 x %2 at %3,%4 on a screen of %5 x %6 at %7,%8")
                              .arg(frame.width())
                              .arg(frame.height())
                              .arg(at.x())
                              .arg(at.y())
                              .arg(available.width())
                              .arg(available.height())
                              .arg(available.x())
                              .arg(available.y());
    qDebug().noquote() << QStringLiteral("Preferences minimum %1 x %2, %3")
                              .arg(minimum.width())
                              .arg(minimum.height())
                              .arg(maximum.width() > minimum.width() && maximum.height() > minimum.height()
                                       ? QStringLiteral("resizable")
                                       : QStringLiteral("fixed"));
    // The lowest window that shows the page without scrolling, for UI tests.
    if (const auto* scroll = dynamic_cast<const PreferencesPageScroll*>(stack->currentWidget())) {
      qDebug().noquote() << QStringLiteral("Preferences page whole at %1 high")
                                .arg(std::max(minimum.height(),
                                              shown->height() - scroll->height() + scroll->wholeHeight()));
    }
    qDebug().noquote() << QStringLiteral("Preferences page list %1 wide, its entries %2")
                              .arg(pages->viewport()->width())
                              .arg(entriesWidth);
  });
  if (renderDevice != nullptr) {
    // Where the render device's list is once the dialog shows (UI tests).
    QTimer::singleShot(0, renderDevice, [this, renderDevice] {
      if (renderDevice->isVisible()) {
        const QPoint at =
            renderDevice->mapToGlobal(renderDevice->rect().center()) - m_window->mapToGlobal(QPoint(0, 0));
        qDebug().noquote() << QStringLiteral("Preferences render device at %1,%2").arg(at.x()).arg(at.y());
      }
    });
  }
  // OK has saved everything as the dialog was accepted (above). Cancel, Escape
  // and the window's close put the previews back to what is saved: the values
  // Preferences opened with, or the last Apply's.
  const bool accepted = execDialog(dialog.get()) == QDialog::Accepted;
  if (!accepted) {
    m_viewer.setNavigation(m_settings.navigation);
    applyStereo(m_settings.stereoDepth, m_settings.stereoConvergence); // mitcad#1449
    applyFocalLengths(m_settings.focalLength, m_settings.anaglyphFocalLength); // mitcad#1717
    m_viewer.setCubeScale(m_settings.cubeSize); // mitcad#2071
    m_viewer.setCubeLabelHeight(m_settings.cubeLabelHeight); // mitcad#3131
    m_viewer.setCubeStyle(m_settings.cubeStyle); // mitcad#4774
    // The saved Anti-aliasing in every window's view (mitcad#5002).
    previewViewportAntialiasing(savedViewportAntialiasing());
    applyShadedBrightness(); // the saved Brightness in Dark (mitcad#3285)
    applyLighting();         // the saved Light sources (mitcad#4698)
  }
  // The preferences read only at a start (mitcad#3008), saved by OK or by
  // Apply: one changed to other than this run's asks once, for all of them,
  // once the dialog is gone, also when it was cancelled after an Apply
  // (mitcad#7750).
  if (startupRestartWanted(startupPreferencesInEffect(), *startupBefore, savedStartupPreferences())) {
    QTimer::singleShot(0, this, [this] { askStartupRestart(); });
  }
  if (!accepted) {
    return;
  }
  // Shown again below, at the size the user left it (mitcad#8166).
  const QSize sizeLeft = dialog->size();
  if (!restorePages->isEmpty()) {
    // Restore Defaults (above): the pages reset after the changes were
    // saved, then shown again on the page that was shown.
    restorePreferenceDefaults(*restorePages, *restoreAll);
    QTimer::singleShot(0, this, [this, sizeLeft] {
      m_preferencesSize = sizeLeft;
      showPreferences(m_preferencesPage);
    });
  } else if (*transferAfterOk == 3) {
    QTimer::singleShot(0, this, [this, storedBefore, sizeLeft] {
      SettingsSync::instance().dropNewDefaults(storedBefore);
      SettingsSync::instance().takeNow();
      m_preferencesSize = sizeLeft;
      showPreferences(QStringLiteral("sync"));
    });
  } else if (*transferAfterOk != 0) {
    // Export or Import Settings (above), once the changes were saved.
    const bool importing = *transferAfterOk == 2;
    QTimer::singleShot(0, this, [this, importing, sizeLeft] {
      if (importing) {
        importSettings(m_window);
      } else {
        exportSettings(m_window);
      }
      m_preferencesSize = sizeLeft;
      showPreferences(m_preferencesPage);
    });
  }
}

void ViewController::askStartupRestart() {
  const StartupPreferences saved = savedStartupPreferences();
  const std::vector<StartupPreference> waiting = differingStartupPreferences(startupPreferencesInEffect(), saved);
  if (waiting.empty()) {
    // This run's again since it was asked for: Restore Defaults right after
    // OK (mitcad#1887).
    qDebug().noquote() << QStringLiteral("Startup restart: not asked, the settings are this run's again");
    return;
  }
  const bool layoutWaits = std::find(waiting.begin(), waiting.end(), StartupPreference::Layout) != waiting.end();
  const ChromeStyle chosenLayout =
      saved.layout == chromeStyleName(ChromeStyle::Docked) ? ChromeStyle::Docked : ChromeStyle::Floating;
  QString text;
  if (waiting.size() == 1 && layoutWaits) {
    const QString name = chosenLayout == ChromeStyle::Floating ? tr("Floating") : tr("Docked");
    text = tr("The %1 layout takes effect when MitCad starts again. Restart now?").arg(name);
  } else {
    QStringList names;
    for (const StartupPreference preference : waiting) {
      switch (preference) {
      case StartupPreference::Language:
        names << tr("Language");
        break;
      case StartupPreference::InterfaceSize:
        names << tr("Interface size");
        break;
      case StartupPreference::TextSize:
        names << tr("Text size");
        break;
      case StartupPreference::IconSize:
        names << tr("Icon size");
        break;
      case StartupPreference::PanelIconSize:
        names << tr("Command panel icon size");
        break;
      case StartupPreference::Font:
        names << tr("Font");
        break;
      case StartupPreference::Layout:
        names << tr("Layout");
        break;
      }
    }
    text = names.size() == 1
               ? tr("%1 takes effect when MitCad starts again. Restart now?").arg(names.first())
               : tr("These changes take effect when MitCad starts again: %1. Restart now?")
                     .arg(names.join(QStringLiteral(", ")));
  }
  qDebug().noquote() << QStringLiteral("Startup restart: asked for %1").arg(startupPreferenceIds(waiting));
  QMessageBox box(QMessageBox::Question, tr("Restart MitCad"), text, QMessageBox::Yes | QMessageBox::No, m_window);
  box.setInformativeText(tr("A design with unsaved changes is saved or asked about first, as when MitCad quits."));
  box.button(QMessageBox::Yes)->setText(tr("&Restart Now"));
  box.button(QMessageBox::No)->setText(tr("&Later"));
  box.setDefaultButton(QMessageBox::Yes);
  box.setEscapeButton(QMessageBox::No);
  prepareModal(&box);
  const bool now = execDialog(&box) == QMessageBox::Yes;
  qDebug().noquote() << QStringLiteral("Startup restart: %1")
                            .arg(now ? QStringLiteral("now")
                                     : QStringLiteral("later (%1 at the next start)").arg(startupPreferenceIds(waiting)));
  if (layoutWaits) {
    // The layout's own line, as before the other preferences joined it
    // (tools/ui-chrome-layout-test.sh).
    qDebug().noquote() << QStringLiteral("Layout restart: %1")
                              .arg(now ? QStringLiteral("now")
                                       : QStringLiteral("later (%1 at the next start)")
                                             .arg(chromeStyleName(chosenLayout)));
  }
  if (now && restartRequested) {
    restartRequested();
  }
}

void ViewController::showShortcutOverview() {
  QDialog dialog(m_window);
  dialog.setWindowTitle(tr("Keyboard and Mouse Overview"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* filter = new QLineEdit;
  filter->setObjectName(QStringLiteral("shortcutOverviewFilter"));
  filter->setPlaceholderText(tr("Search"));
  filter->setClearButtonEnabled(true);
  mac::styleSearchField(filter);
  layout->addWidget(filter);
  auto* tree = new QTreeWidget;
  panel::setCompactIndentation(tree, panel::Indent::GroupedList);
  tree->setObjectName(QStringLiteral("shortcutOverviewTable"));
  tree->setColumnCount(2);
  tree->setHeaderLabels({tr("Keys or mouse"), tr("Does")});
  // Group captions span both columns, so they do not steal the action
  // column's width. Both columns keep their content widths; a small window
  // scrolls horizontally instead of reducing actions to a few letters.
  tree->header()->setStretchLastSection(false);
  tree->header()->setSectionResizeMode(QHeaderView::ResizeToContents);
  tree->setRootIsDecorated(true);
  layout->addWidget(tree);

  // The rows by group (the mouse, the fixed keys, the commands with keys
  // by tab and group), the same in the window and on its cheat sheet
  // (mitcad#2095).
  QVector<OverviewGroup> groups;
  OverviewGroup mouse{tr("Mouse (%1)").arg(navigationName(m_settings.navigation)), {}};
  for (const auto& [keys, what] : mouseRows(m_settings.navigation)) {
    mouse.rows.append({keys, what, QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
  }
  // The default mapping on Windows and Linux (mitcad#3794): a touchpad's
  // two-finger scroll that the view recognizes pans; one it cannot tell
  // from a wheel's zooms as the wheel does.
  if (navigationPansRecognizedTouchpad(m_settings.navigation.scheme)) {
    mouse.rows.append({tr("Two-finger scroll on a recognized touchpad"), navigationActionText(NavigationAction::Pan),
                       QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
  }
  // Middle click accepts (mitcad#4136), while it is on.
  if (m_settings.navigation.middleClickAccepts) {
    mouse.rows.append({tr("Middle click in a command or a sketch tool"),
                       tr("OK, as Enter; a double-click after it does nothing more"),
                       QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
  }
  // The F preset's middle double-click fits (mitcad#3138): its own row says
  // so, the row of every other scheme is left out.
  const bool doubleClickFits = navigationMiddleDoubleClickFits(m_settings.navigation);
  const bool doubleClickFitsOnEmpty = navigationMiddleDoubleClickFitsOnEmpty(m_settings.navigation);
  for (const auto& [keys, what] :
       QVector<QPair<QString, QString>>{{tr("Left click"), tr("Select; %1 or Shift adds or removes").arg(ctrlKey())},
                                        // mitcad#8142: in every scheme.
                                        {tr("%1 + left click").arg(altKey()),
                                         tr("Select the whole body; with %1, add or remove it").arg(ctrlKey())},
                                        {tr("%1 + Shift + left click").arg(altKey()),
                                         tr("Select the component that holds the body; with %1, add or remove it")
                                             .arg(ctrlKey())},
                                        {tr("Left drag to the right"), tr("Select what lies inside")},
                                        {tr("Left drag to the left"), tr("Select what the window crosses")},
                                        {tr("Right click"), tr("The commands that fit the selection")},
                                        // mitcad#5212: a mouse wheel's, outside commands and sketches.
                                        {tr("%1 + Shift + mouse wheel").arg(ctrlKey()),
                                         tr("Select Parent (up) or Select Child (down) of the selection")},
                                        // mitcad#2663: as Home does.
                                        {tr("Middle double-click"), tr("Home view (in every scheme)")},
                                        {tr("Trackpad: pinch"), tr("Zoom (in every scheme)")},
                                        {tr("Trackpad: two-finger rotation"), tr("Roll the view (in every scheme)")},
                                        {tr("Trackpad: two-finger double tap"), tr("Fit (in every scheme)")},
                                        {tr("Orientation cube: click"), tr("Turn to a face, edge or corner")},
                                        {tr("Orientation cube: drag"), tr("Orbit")},
                                        // mitcad#3794: in every scheme.
                                        {tr("Orientation cube: drag its Pan button"), tr("Pan (in every scheme)")},
                                        {tr("Orientation cube: drag its Zoom button up or down"),
                                         tr("Zoom (in every scheme)")}}) {
    if (doubleClickFits && keys == tr("Middle double-click")) {
      continue;
    }
    // CA's double-click shows the home view only on the model (mitcad#3397;
    // its row in empty space comes with the scheme's rows).
    if (doubleClickFitsOnEmpty && keys == tr("Middle double-click")) {
      mouse.rows.append({tr("Middle double-click on the model"), tr("Home view"),
                         QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
      continue;
    }
    mouse.rows.append({keys, what, QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
  }
  groups.append(mouse);
  // Ctrl is Cmd on macOS, where Backspace (the delete key) deletes too.
  const QString fileKeys =
      QStringList{QKeySequence(QKeySequence::Open).toString(QKeySequence::NativeText),
                  QKeySequence(QKeySequence::Save).toString(QKeySequence::NativeText),
                  QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_S).toString(QKeySequence::NativeText)}
          .join(QStringLiteral(", "));
  // Copy and Paste outside sketches (mitcad#6585).
  const QString clipboardKeys = QStringList{QKeySequence(QKeySequence::Copy).toString(QKeySequence::NativeText),
                                            QKeySequence(QKeySequence::Paste).toString(QKeySequence::NativeText)}
                                    .join(QStringLiteral(", "));
#ifdef Q_OS_MACOS
  const QString deleteKeys = tr("Delete, Backspace");
#else
  const QString deleteKeys = tr("Delete");
#endif
  OverviewGroup fixedKeys{tr("Keys"), {}};
  for (const auto& [key, what] :
       QVector<QPair<QString, QString>>{{tr("Enter"), tr("OK: finish the command, or the typed value")},
                                        {tr("Esc"), tr("Cancel the command, step back in a sketch tool, clear the selection")},
                                        {tr("Tab"), tr("The next value box of a sketch tool")},
                                        {deleteKeys, tr("Delete the selection")},
                                        {tr("F2"), tr("Rename in the Browser or history; Enter activates")},
                                        {fileKeys, tr("Open, Save, Save As")},
                                        {clipboardKeys, tr("Copy and paste the selected components, bodies or sketch")}}) {
    fixedKeys.rows.append({key, what, QStringLiteral("key.%1").arg(fixedKeys.rows.size()), QString()});
  }
  groups.append(fixedKeys);
  const QVector<OverviewGroup> commands = commandShortcutGroups(m_registry, [](const QString& id) {
    const LayoutPlace home = commandLayout().home(id);
    // The tab and group as the toolbar shows them, as Command Search does:
    // "Solid › Create", never the layout's keys "SOLID / CREATE" (mitcad#2096).
    return home.isEmpty() ? ViewController::tr("General")
                          : QStringLiteral("%1 › %2").arg(displayName(home.tab), displayName(home.group));
  });
  int count = 0;
  for (const OverviewGroup& group : commands) {
    count += static_cast<int>(group.rows.size());
    groups.append(group);
  }
  // Shift with the step that adds a sketch constraint or dimension
  // (mitcad#2090): the one item that blocks it replaced at once, under the
  // constraints' group.
  if (const LayoutPlace constraints = commandLayout().home(QStringLiteral("sketch.constraint.horizontal_vertical"));
      !constraints.isEmpty()) {
    const QString caption =
        QStringLiteral("%1 › %2").arg(displayName(constraints.tab), displayName(constraints.group));
    auto it = std::find_if(groups.begin(), groups.end(),
                           [&caption](const OverviewGroup& group) { return group.caption == caption; });
    if (it == groups.end()) {
      groups.append(OverviewGroup{caption, {}});
      it = groups.end() - 1;
    }
    it->rows.append({tr("Shift + the click that adds a constraint"),
                     tr("Replace the one constraint or dimension that blocks it"),
                     QStringLiteral("sketch.replace.click"), QString()});
    //: %1 a shortcut, such as Shift+Enter.
    it->rows.append({tr("%1 in a dimension's value").arg(nativeKeyText(Qt::SHIFT | Qt::Key_Return)),
                     tr("Add the dimension, replacing the one item that blocks it"),
                     QStringLiteral("sketch.replace.enter"), QString()});
  }
  for (const OverviewGroup& group : std::as_const(groups)) {
    auto* section = new QTreeWidgetItem(tree, {group.caption});
    QFont bold = section->font(0);
    bold.setBold(true);
    section->setFont(0, bold);
    section->setFirstColumnSpanned(true);
    section->setExpanded(true);
    for (const OverviewRow& entry : group.rows) {
      auto* row = new QTreeWidgetItem(section, {entry.keys, entry.does});
      for (int column = 0; column < 2; ++column) {
        row->setData(column, NativeControlIdentifierRole,
                     QStringLiteral("shortcutOverview.%1.%2").arg(entry.id).arg(column));
      }
      if (!entry.icon.isEmpty()) {
        row->setIcon(1, themeIcon(entry.icon));
      }
    }
  }
  connect(filter, &QLineEdit::textChanged, &dialog, [tree](const QString& text) {
    QStringList found;
    for (int i = 0; i < tree->topLevelItemCount(); ++i) {
      QTreeWidgetItem* top = tree->topLevelItem(i);
      int shown = 0;
      for (int j = 0; j < top->childCount(); ++j) {
        QTreeWidgetItem* row = top->child(j);
        const bool match = overviewRowMatches({row->text(0), row->text(1), QString(), QString()}, text);
        row->setHidden(!match);
        shown += match ? 1 : 0;
        if (match) {
          found.append(QStringLiteral("%1 = %2").arg(row->text(1), row->text(0)));
        }
      }
      top->setHidden(shown == 0);
    }
    // For the UI tests: a search narrow enough to read.
    if (found.size() <= 6) {
      qDebug().noquote() << QStringLiteral("Shortcut overview found: %1")
                                .arg(found.isEmpty() ? QStringLiteral("none") : found.join(QStringLiteral(" | ")));
    }
  });
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  QPushButton* edit = buttons->addButton(tr("Change Shortcuts…"), QDialogButtonBox::ActionRole);
  connect(edit, &QPushButton::clicked, &dialog, [this, &dialog] {
    dialog.accept();
    if (QAction* shortcuts = m_registry.action(QStringLiteral("tools.shortcuts"))) {
      shortcuts->trigger();
    }
  });
  // The cheat sheet (mitcad#2095): the rows the search leaves, in
  // portrait on the paper File › Print remembers when it is A4 or Letter.
  QPushButton* savePdf = buttons->addButton(tr("Save as &PDF…"), QDialogButtonBox::ActionRole);
  savePdf->setObjectName(QStringLiteral("shortcutOverviewSavePdf"));
  savePdf->setToolTip(tr("Saves the rows shown as a cheat sheet to print"));
  QPushButton* print = buttons->addButton(tr("Pr&int…"), QDialogButtonBox::ActionRole);
  print->setObjectName(QStringLiteral("shortcutOverviewPrint"));
  print->setToolTip(tr("Prints the rows shown as a cheat sheet"));
  const QString scheme = navigationName(m_settings.navigation);
  const auto sheet = [groups, filter, scheme] {
    return shortcutCheatSheet(groups, filter->text(), scheme, QDate::currentDate());
  };
  const auto pageLayout = [] {
    return QPageLayout(QPageSize(printing::listPaper(printing::savedPrintPaper(), QLocale::system().measurementSystem())),
                       QPageLayout::Portrait, QMarginsF(12, 12, 12, 12), QPageLayout::Millimeter);
  };
  const build::ListPageOptions options{true, true};
  connect(savePdf, &QPushButton::clicked, &dialog, [&dialog, sheet, pageLayout, options] {
    const QString documents = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
    const QString suggested = QDir(dialogStartFolder(DialogGroup::Export, documents)).filePath(cheatSheetFileName());
    const QString path = dialogSaveFileName(&dialog, ViewController::tr("Save Keyboard and Mouse Overview as PDF"),
                                            suggested, ViewController::tr("PDF documents (*.pdf)"));
    if (path.isEmpty()) {
      return;
    }
    rememberDialogFolder(DialogGroup::Export, path);
    const CheatSheet contents = sheet();
    const QPageLayout layout = pageLayout();
    QString error;
    int pages = 0;
    if (!build::writeListPdf(path, contents.title, contents.subtitle, contents.tables, error, layout, options, &pages)) {
      qWarning().noquote() << QStringLiteral("Shortcut overview PDF not written: %1").arg(logname::text(error));
      sheetWarning(&dialog, ViewController::tr("Save as PDF"), error);
      return;
    }
    qInfo().noquote() << QStringLiteral("Shortcut overview PDF written: %1 (%2 page(s), %3)")
                             .arg(QDir::toNativeSeparators(path))
                             .arg(pages)
                             .arg(QPageSize::key(layout.pageSize().id()));
  });
  connect(print, &QPushButton::clicked, &dialog, [&dialog, sheet, pageLayout, options] {
    const CheatSheet contents = sheet();
    const std::unique_ptr<QPrinter> made = printing::newPrinter(&dialog);
    QPrinter& printer = *made;
    printer.setDocName(contents.title);
    printer.setCreator(QStringLiteral("MitCad"));
    printer.setPageLayout(pageLayout());
    if (!printing::askPrinter(printer, &dialog, 0)) {
      return;
    }
    const int pages = build::paintListPages(printer, contents.title, contents.subtitle, contents.tables, options);
    if (pages < 0) {
      const QString error = ViewController::tr("Could not print to %1.").arg(printing::printerTarget(printer));
      qWarning().noquote() << QStringLiteral("Shortcut overview not printed: %1").arg(logname::text(error));
      sheetWarning(&dialog, ViewController::tr("Print"), error);
      return;
    }
    qInfo().noquote() << QStringLiteral("Printed %1: %2 page(s) to %3")
                             .arg(contents.title)
                             .arg(pages)
                             .arg(printing::printerTarget(printer));
  });
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  mac::styleDialogButtons(buttons);
  mac::styleListTree(tree);
  mac::styleDialog(&dialog);
  dialog.resize(560, 620);
  qDebug().noquote() << QStringLiteral("Shortcut overview: %1 command shortcuts").arg(count);
  QStringList captions;
  for (const OverviewGroup& group : std::as_const(groups)) captions.append(group.caption);
  qDebug().noquote() << QStringLiteral("Shortcut overview groups: %1").arg(captions.join(QStringLiteral(" | ")));
  prepareModal(&dialog);
  execDialog(&dialog);
}

} // namespace mitcad
