// SPDX-License-Identifier: MIT
#include "ViewController.hpp"
#include "NavigationPreferences.hpp"
#include "GridSpacing.hpp"
#include "DefaultView.hpp"
#include "FaceProjection.hpp"
#include "ViewCubeLabel.hpp"
#include "../platform/SpaceMouseDevice.hpp"

#include <algorithm>
#include <cmath>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <memory>
#include <utility>
#include <vector>

#include <QAction>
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
#include <QTreeWidget>
#include <QUrl>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/BrowserBackground.hpp"
#include "../browser/DocumentHost.hpp"
#include "../drawings/DrawingPreferences.hpp"
#include "../build/ListPages.hpp"
#include "../printing/PaperPrint.hpp"
#include "../framework/CommandLayout.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/Ribbon.hpp"
#include "../platform/NativeDialogs.hpp"
#include "../framework/AppSettings.hpp"
#include "../files/BoardModelFolders.hpp"
#include "../files/IamMissingFiles.hpp"
#include "../files/NewDesignSave.hpp"
#include "../framework/AppTheme.hpp"
#include "../framework/BoostButton.hpp"
#include "../framework/DiscordButton.hpp"
#include "../framework/Language.hpp"
#include "../print/MaterialProperties.hpp"
#include "../framework/CachePreferences.hpp"
#include "../framework/InterfaceSize.hpp"
#include "../framework/MenuBarReveal.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/DebugLog.hpp"
#include "../framework/Icons.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PreferencesPageLayout.hpp"
#include "../framework/PreferencesSearch.hpp"
#include "../framework/CommandSearch.hpp"
#include "../framework/CompactView.hpp"
#include "../framework/SettingsWindow.hpp"
#include "../framework/StartupPreferences.hpp"
#include "../framework/Theme.hpp"
#include "../platform/MacChrome.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/QuickAccess.hpp"
#include "../framework/RibbonLabels.hpp"
#include "../DocumentFrame.hpp"
#include "../WindowManager.hpp"
// 3D Print's slicer (mitcad#13).
#include "../files/Print3d.hpp"
#include "../update/UpdatePreferences.hpp"
// Remote repositories' git program (P12 remote).
#include "../files/RemotePreferences.hpp"
// MitCad Cloud on or off (mitcad#2322).
#include "../cloud/CloudConsent.hpp"
#include "../cloud/CloudPreferences.hpp"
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
// The Suppliers page: the shops of the product links (mitcad#950).
#include "../library/SupplierPreferences.hpp"
// Preferences › AI Assistants › Agents may resolve comments (mitcad#1119).
#include "Comments.hpp"
// General: ask to activate the component of a picked face (mitcad#960).
#include "../browser/ActivateQuestion.hpp"
// Preferences › General › Show used sketches under their features (mitcad#1699).
#include "../browser/BrowserPreferences.hpp"
// Preferences › Assembly › When the picks are in another component than
// the active one (mitcad#1856).
#include "../browser/JointHolderQuestion.hpp"
// General: show the version in the view (mitcad#1209).
#include "VersionWatermark.hpp"
#include "OriginPreference.hpp"
#include "SelectionLook.hpp"
#include "ShortcutOverview.hpp"
#include "SmallCirclesPreference.hpp"
// General: the operation a new Extrude starts with (mitcad#2164).
#include "../framework/ExtrudeStartPreference.hpp"

namespace mitcad {
namespace {

const QString kGroup = QStringLiteral("view/");

struct StyleEntry {
  VisualStyle style;
  const char* id;
  const char* name;
};

const StyleEntry kStyles[] = {
    {VisualStyle::Shaded, "view.style.shaded", QT_TRANSLATE_NOOP("View", "Shaded")},
    {VisualStyle::ShadedVisibleEdges, "view.style.visible_edges",
     QT_TRANSLATE_NOOP("View", "Shaded with Visible Edges Only")},
    {VisualStyle::ShadedHiddenEdges, "view.style.hidden_edges",
     QT_TRANSLATE_NOOP("View", "Shaded with Hidden Edges")},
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
QString altKey() {
#ifdef Q_OS_MACOS
  return QStringLiteral("\u2325");
#else
  return QStringLiteral("Alt");
#endif
}

QString ctrlKey() {
#ifdef Q_OS_MACOS
  return QStringLiteral("\u2318");
#else
  return QStringLiteral("Ctrl");
#endif
}

// A scheme's name, with the keys as the platform names them.
QString schemeName(NavigationScheme scheme) {
  QString name = QCoreApplication::translate("View", schemeEntry(scheme).name);
#ifdef Q_OS_MACOS
  name.replace(QStringLiteral("Alt"), altKey()).replace(QStringLiteral("Ctrl"), ctrlKey());
#endif
  return name;
}

// The pages of Preferences (mitcad#25) in their order, each also a command
// (`tools.preferences.<id>`, "Preferences: <name>") that the command search
// finds by the page's settings.
struct PreferencePage {
  const char* id;
  const char* name;
  // Separated by spaces; an underscore is a space within a keyword, so
  // that the search finds a phrase ("quick_access_toolbar" for "quick
  // access", mitcad#1189).
  const char* keywords;
};

const PreferencePage kAllPreferencePages[] = {
    {"general", QT_TRANSLATE_NOOP("View", "General"),
     "autosave recovery activate component ask picked face units inch new design "
     "browser features used sketches consumed language tolerance import temperature fahrenheit celsius "
     "tabs windows open_designs folder version native macos extrude operation new_body join cut automatic "
     "save new_design computer project remote remember"},
    {"navigation", QT_TRANSLATE_NOOP("View", "Navigation"),
     "mouse orbit pan zoom scheme shortcuts bindings custom trackpad 3d_mouse space speed arrow key step "
     "orbit_center cursor constrained reverse smooth transitions scroll"},
    {"display", QT_TRANSLATE_NOOP("View", "Display"),
     "camera perspective orthographic orientation view cube projection follow background environment render device gpu cuda worker optix ghost inactive components pick priority layout docked floating browser background rows card "
     "focal_length lens field_of_view anaglyph stereo "
     "quick_access_toolbar quick-access toolbar theme dark light mode colour color scheme "
     "menu_bar menus hamburger origin_planes origin planes axes size screen model millimetres corner centred "
     "font text_size icon_size interface_size style toolbar_labels selection_color line_width corners dots "
     "drawings small_circles circles boost navigation_bar"},
    {"cache", QT_TRANSLATE_NOOP("View", "Cache"), "results memory disk diagnostics clear folder computed"},
    // Git remotes (the key stays "cloud" for the kept page; MitCad Cloud is
    // its own page, mitcad_cloud).
    {"cloud", QT_TRANSLATE_NOOP("View", "Git"),
     "git remote sync push fetch version control author email name mqtt live broker brokers known "
     "git_program sign_out"},
    {"updates", QT_TRANSLATE_NOOP("View", "Updates"), "release channel pre-release check start-up startup"},
    {"print", QT_TRANSLATE_NOOP("View", "3D Print"), "slicer printing open_in program"},
    // The debug log (mitcad#269).
    {"diagnostics", QT_TRANSLATE_NOOP("View", "Diagnostics"),
     "debug log logging trace problem report log_folder privacy"},
    // Texture folders for Edit Appearances (mitcad#315).
    {"textures", QT_TRANSLATE_NOOP("View", "Textures"),
     "texture folders maps materials appearance images internet online"},
    // The folders for designs, which AI assistants save to and open from
    // (mitcad#402).
    {"agents", QT_TRANSLATE_NOOP("View", "AI Assistants"),
     "mcp agent agents ai folders save open connection assistant assistants designs codex claude comments resolve "
     "chat history api key endpoint approvals timeout custom_agent"},
    // Folders of font files for sketch text (mitcad#473).
    {"fonts", QT_TRANSLATE_NOOP("View", "Fonts"), "font folders text ttf otf woff typeface"},
    // The first dimension scales the sketch (mitcad#860).
    // Click adds to the selection in sketches (mitcad#1403).
    // Esc leaves an unchanged sketch (mitcad#1623).
    // Show profiles when a sketch opens (mitcad#1670).
    // Hide a sketch when a feature uses it (mitcad#2393).
    {"sketch", QT_TRANSLATE_NOOP("View", "Sketch"),
     "sketch dimension first scale proportion drawn size click select selection add ctrl multiple "
     "esc escape leave exit finish unchanged profile profiles shade shading project edges face "
     "hide hidden show shown visible visibility used extrude feature eye"},
    // The suppliers' shops: the region of the product links and the shops
    // the Supplier filters start with (mitcad#950).
    {"suppliers", QT_TRANSLATE_NOOP("View", "Suppliers"),
     "supplier suppliers shop shops region country product link links part number filter buy"},
    // Joints whose picks lie under another component than the active one
    // (mitcad#1856). The folders searched for an assembly's missing files
    // (mitcad#2658). Circuit boards' 3D model folders (mitcad#3110).
    {"assembly", QT_TRANSLATE_NOOP("View", "Assembly"),
     "assembly joint joints rigid_group constraint component active holds picks ask "
     "missing files search folders iam import locate circuit board pcb 3d_model model variable"},
    // MitCad Cloud on or off, the account and the terms (mitcad#2322).
    {"mitcad_cloud", QT_TRANSLATE_NOOP("View", "MitCad Cloud"),
     "mitcad_cloud connect turn_on turn_off account sign_in sign_out service terms privacy feedback online "
     "upload"},
    // MitCad links: Open in MitCad on MitCad Cloud's pages (mitcad#2403).
    {"links", QT_TRANSLATE_NOOP("View", "Links"),
     "links link open_in_mitcad mitcad_cloud community web browser ask confirmation dont_ask"},
};

// The pages Preferences shows, in their order: every page, MitCad Cloud's
// and the MitCad links' only where MitCad Cloud is available
// (mitcad#2988, cloudAvailable(); fixed for the run, so that a page's row
// is the same everywhere).
const std::vector<PreferencePage>& preferencePages() {
  static const std::vector<PreferencePage> pages = [] {
    std::vector<PreferencePage> shown;
    const bool cloud = cloudAvailable();
    for (const PreferencePage& page : kAllPreferencePages) {
      const QLatin1String id(page.id);
      if (!cloud && (id == QLatin1String("mitcad_cloud") || id == QLatin1String("links"))) {
        continue;
      }
      shown.push_back(page);
    }
    return shown;
  }();
  return pages;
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
QStringList pageKeywords(const PreferencePage& page) {
  QStringList keywords = QString::fromLatin1(page.keywords).split(QLatin1Char(' '), Qt::SkipEmptyParts);
  for (QString& keyword : keywords) {
    keyword.replace(QLatin1Char('_'), QLatin1Char(' '));
  }
  return keywords;
}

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
  case NavigationScheme::MiddleOrbit:
    return {{QObject::tr("Middle drag"), QObject::tr("Orbit")},
            {QObject::tr("%1 + middle drag").arg(ctrlKey()), QObject::tr("Pan")},
            {QObject::tr("Shift + middle drag"), QObject::tr("Zoom")},
            {wheel, QObject::tr("Zoom")}};
  case NavigationScheme::RightOrbit:
    return {{QObject::tr("Right drag"), QObject::tr("Orbit")},
            {QObject::tr("Middle drag, Shift + right drag"), QObject::tr("Pan")},
            {wheel, QObject::tr("Zoom")}};
  case NavigationScheme::MiddlePan:
  case NavigationScheme::Custom:
    break;
  }
  return {{QObject::tr("Middle drag"), QObject::tr("Pan")},
          {QObject::tr("Shift + middle drag"), QObject::tr("Orbit")},
          {wheel, QObject::tr("Zoom")}};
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
      std::clamp(number("style", int(s.style)), 0, int(VisualStyle::WireframeVisibleEdges)));
  s.perspective = flag("perspective", s.perspective);
  // Perspective with Orthographic Faces (mitcad#2473): only with perspective.
  s.orthographicFaces = s.perspective && flag("orthographicFaces", s.orthographicFaces);
  s.componentColors = flag("componentColors", s.componentColors);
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
  s.navigation.constrainedOrbit = flag("constrainedOrbit", false);
  s.navigation.animate = flag("animate", true);
  loadNavigationDetails(store, s.navigation);
  s.ghostInactive = flag("ghostInactive", s.ghostInactive);
  s.activePickPriority = flag("activePickPriority", s.activePickPriority);
  s.navigationBar = flag("navigationBar", s.navigationBar); // mitcad#1086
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

void ViewSettings::save() const {
  QSettings store;
  store.setValue(kGroup + QStringLiteral("style"), int(style));
  store.setValue(kGroup + QStringLiteral("perspective"), perspective);
  store.setValue(kGroup + QStringLiteral("orthographicFaces"), orthographicFaces); // mitcad#2473
  store.setValue(kGroup + QStringLiteral("componentColors"), componentColors);
  store.setValue(kGroup + QStringLiteral("background"), int(background));
  store.setValue(kGroup + QStringLiteral("top"), top.name());
  store.setValue(kGroup + QStringLiteral("bottom"), bottom.name());
  store.setValue(kGroup + QStringLiteral("grid"), gridShown);
  store.setValue(kGroup + QStringLiteral("gridSpacing"), gridSpacing);
  store.setValue(kGroup + QStringLiteral("snapToGrid"), snapToGrid);
  store.setValue(kGroup + QStringLiteral("navigationScheme"), QLatin1String(schemeEntry(navigation.scheme).id));
  store.remove(kGroup + QStringLiteral("navigation"));
  store.setValue(kGroup + QStringLiteral("zoomToCursor"), navigation.zoomToCursor);
  store.setValue(kGroup + QStringLiteral("reverseZoom"), navigation.reverseZoom);
  store.setValue(kGroup + QStringLiteral("constrainedOrbit"), navigation.constrainedOrbit);
  store.setValue(kGroup + QStringLiteral("animate"), navigation.animate);
  saveNavigationDetails(store, navigation);
  store.setValue(kGroup + QStringLiteral("ghostInactive"), ghostInactive);
  store.setValue(kGroup + QStringLiteral("activePickPriority"), activePickPriority);
  store.setValue(kGroup + QStringLiteral("cubeProjection"), cubeProjectionId(cubeProjection));
  store.setValue(kGroup + QStringLiteral("cubeSize"), cubeSize); // mitcad#2071
  store.setValue(kGroup + QStringLiteral("cubeLabelHeight"), cubeLabelHeight); // mitcad#3131
  store.setValue(kGroup + QStringLiteral("navigationBar"), navigationBar); // mitcad#1086
  store.setValue(kGroup + QStringLiteral("anaglyph"), anaglyph);           // mitcad#1449
  store.setValue(kGroup + QStringLiteral("stereoDepth"), stereoDepth);
  store.setValue(kGroup + QStringLiteral("stereoConvergence"), stereoConvergence);
  store.setValue(kGroup + QStringLiteral("focalLength"), focalLength); // mitcad#1717
  store.setValue(kGroup + QStringLiteral("anaglyphFocalLength"), anaglyphFocalLength);
  store.setValue(kGroup + QStringLiteral("sketchesThroughBodies"), sketchesThroughBodies); // mitcad#1931
  store.setValue(kGroup + QStringLiteral("selectionThroughBodies"), selectionThroughBodies); // mitcad#1956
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

ViewController::ViewController(OcctViewer& viewer, CommandRegistry& registry, DocumentHost& host,
                               std::function<void()> lookAt, QWidget* window)
    : QObject(window), m_viewer(viewer), m_registry(registry), m_host(host),
      m_lookAt(std::move(lookAt)), m_window(window), m_settings(ViewSettings::load()) {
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
  // The automatic background (Follow System) follows the theme while
  // MitCad runs: the Theme preference, the system's light and dark modes
  // (mitcad#2145). The view hears of it more than once for one change (its
  // own palette and the application's): only a change of colours redraws.
  connect(&m_viewer, &OcctViewer::themeChanged, this, [this] {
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
  add("view.orthographic", tr("Orthographic"), "orientation-cube", [this] { setPerspective(false); },
      {QStringLiteral("camera"), QStringLiteral("parallel")});
  add("view.perspective", tr("Perspective"), "perspective", [this] { setPerspective(true); },
      {QStringLiteral("camera")});
  // Perspective, orthographic while the camera looks along one of the six
  // face directions (mitcad#2473).
  add("view.perspective_orthographic_faces", tr("Perspective with Orthographic Faces"), "perspective",
      [this] { setProjection(CameraProjection::PerspectiveOrthographicFaces); },
      {QStringLiteral("camera"), QStringLiteral("orthographic"), QStringLiteral("face"), QStringLiteral("standard view")},
      tr("Shows the view in perspective, orthographic while it looks straight at a face"));
  for (const StyleEntry& entry : kStyles) {
    const VisualStyle style = entry.style;
    add(entry.id, QCoreApplication::translate("View", entry.name), "visual-style",
        [this, style] { setStyle(style); }, {QStringLiteral("visual style"), QStringLiteral("display")});
  }
  if (m_render != nullptr) {
    add("view.rendered", tr("Rendered"), "visual-style", [this] { setRendered(!m_render->isEnabled()); },
        {QStringLiteral("render"), QStringLiteral("path tracing"), QStringLiteral("cycles"), QStringLiteral("visual style")},
        tr("Shows the visible bodies path traced (a preview of rendering)"));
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
    m_settings.save();
    syncChecks();
    qDebug() << "Component colors" << (m_settings.componentColors ? "on" : "off");
  }, {QStringLiteral("component"), QStringLiteral("color"), QStringLiteral("colour"), QStringLiteral("assembly")},
      tr("Shows each component in a distinct color"));
  // Red/cyan stereo through OCCT's stereo camera (mitcad#1449), its depth
  // and convergence in Preferences › Display.
  add("view.anaglyph", tr("Anaglyph 3D"), "perspective", [this] { setAnaglyph(!m_settings.anaglyph); },
      {QStringLiteral("stereo"), QStringLiteral("anaglyph"), QStringLiteral("3d glasses"), QStringLiteral("red cyan"),
       QStringLiteral("depth"), QStringLiteral("camera")},
      tr("Shows the view in red/cyan stereo for 3D glasses, with a perspective camera"));
  // Every shown sketch through the bodies outside sketch mode (mitcad#1931,
  // GitHub mitcad/Mitcad#355): a preference, on by default.
  add("view.sketches_through", tr("Sketches Through Bodies"), "sketch", [this] {
    m_settings.sketchesThroughBodies = !m_settings.sketchesThroughBodies;
    m_viewer.setSketchesThroughBodies(m_settings.sketchesThroughBodies);
    m_settings.save();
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
    m_settings.save();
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
  // A video or PNG frames of the camera turning about the model
  // (mitcad#2523, view/TurntableExport.cpp).
  add("view.export_turntable", tr("Export Turntable…"), "render-image", [this] { exportTurntable(); },
      {QStringLiteral("turntable"), QStringLiteral("animation"), QStringLiteral("video"), QStringLiteral("movie"),
       QStringLiteral("mp4"), QStringLiteral("webm"), QStringLiteral("frames"), QStringLiteral("spin"),
       QStringLiteral("rotate"), QStringLiteral("orbit"), QStringLiteral("360")},
      tr("Saves a video or PNG frames of the camera turning about the model"));
  // The Annotations window (mitcad#702, MainWindowAnnotations.cpp).
  add("view.annotations", tr("Annotations…"), "measure", [this] { m_host.openAnnotations(); },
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
  preferences.tooltip = tr("General, navigation, display, cache, cloud, updates and other settings");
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
    // opens General with Temperature unit highlighted.
    page.run = [this, id, command = page.id, title = page.name] {
      showPreferences(id, preferencesSearchQueryFor(takeCommandSearchText(command), title));
    };
    m_registry.add(page);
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
  for (const char* id : {"view.show_origins", "view.show_construction", "view.show_sketches"}) {
    if (QAction* kind = action(QString::fromLatin1(id))) {
      kind->setCheckable(true);
    }
  }
  checkable(QStringLiteral("view.sketches_through")); // mitcad#1931
  checkable(QStringLiteral("view.selection_through")); // mitcad#1956
  checkable(QStringLiteral("view.component_colors"));
  checkable(QStringLiteral("view.build_volume"));
  auto* backgrounds = new QActionGroup(this);
  for (const BackgroundEntry& entry : kBackgrounds) {
    checkable(QString::fromLatin1(entry.id), backgrounds);
  }
  checkable(QStringLiteral("view.grid"));
  checkable(QStringLiteral("view.snap_grid"));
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
  QColor top;
  QColor bottom;
  bool gradient = true;
  m_settings.colors(top, bottom, gradient);
  m_viewer.setBackground(top, bottom, gradient);
  m_viewer.setGrid(m_settings.gridShown, m_settings.gridSpacing);
  if (gridSnapChanged) {
    gridSnapChanged(m_settings.snapToGrid, m_settings.gridSpacing);
  }
  m_viewer.setGhostInactive(m_settings.ghostInactive); // mitcad#420
  m_viewer.setActivePickPriority(m_settings.activePickPriority);
  m_viewer.setSketchesThroughBodies(m_settings.sketchesThroughBodies); // mitcad#1931
  m_viewer.setSelectionThroughBodies(m_settings.selectionThroughBodies); // mitcad#1956
  syncChecks();
}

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
  const CameraProjection projection = m_settings.projection();
  check(QStringLiteral("view.orthographic"), projection == CameraProjection::Orthographic && !m_settings.anaglyph);
  check(QStringLiteral("view.perspective"), projection == CameraProjection::Perspective ||
                                                (projection == CameraProjection::Orthographic && m_settings.anaglyph));
  check(QStringLiteral("view.perspective_orthographic_faces"),
        projection == CameraProjection::PerspectiveOrthographicFaces);
  check(QStringLiteral("view.anaglyph"), m_settings.anaglyph);
  check(QStringLiteral("view.component_colors"), m_settings.componentColors);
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
  m_settings.style = style;
  m_settings.save();
  m_viewer.setVisualStyle(style);
  syncChecks();
  qDebug().noquote() << QStringLiteral("Visual style %1").arg(visualStyleName(style));
}

void ViewController::setPerspective(bool perspective) {
  setProjection(perspective ? CameraProjection::Perspective : CameraProjection::Orthographic);
}

void ViewController::setProjection(CameraProjection projection) {
  if (projection == CameraProjection::Orthographic && m_settings.anaglyph) {
    // Anaglyph 3D's camera is a perspective one (mitcad#1449): Orthographic
    // ends it. Perspective with Orthographic Faces (mitcad#2473) keeps it,
    // as Perspective does: the camera stays a stereo one and goes back to
    // the mode when Anaglyph 3D ends.
    setAnaglyph(false);
  }
  m_settings.setProjection(projection);
  m_settings.save();
  m_viewer.setCameraProjection(projection);
  syncChecks();
  emit displaySettingsChanged();
  qDebug().noquote() << QStringLiteral("Camera %1").arg(cameraProjectionText(projection));
}

void ViewController::setBackground(ViewSettings::Background background) {
  m_settings.background = background;
  m_settings.save();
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
  m_settings.save();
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
    m_settings.save();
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
    m_renderImage = new RenderImageDialog(m_host, m_viewer, m_window);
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
  m_settings.save();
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
  m_settings.save();
  if (gridSnapChanged) {
    gridSnapChanged(on, m_settings.gridSpacing);
  }
  syncChecks();
  qDebug().noquote() << QStringLiteral("Snap to grid %1").arg(onOff(on));
}

void ViewController::setSpaceMouseSettings(const SpaceMouseSettings& settings) {
  m_settings.navigation.spaceMouse = settings;
  m_settings.save();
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
  for (const char* id : {"view.set_home", "view.reset_home", "view.fit"}) {
    addId(id);
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Context menu Camera: %1").arg(cameraEntries.join(QStringLiteral(" | ")));
  qDebug().noquote() << QStringLiteral("Context menu Cube Size: %1").arg(sizeEntries.join(QStringLiteral(" | ")));
  execMenu(&menu, globalPosition);
}

void ViewController::setCubeSize(int percent) {
  if (!OcctViewer::isCubeScale(percent) || percent == m_settings.cubeSize) {
    return;
  }
  m_settings.cubeSize = percent;
  m_settings.save();
  m_viewer.setCubeScale(percent); // logs "Orientation cube size 125 %"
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
  m_settings.save();
  m_viewer.setGrid(m_settings.gridShown, m_settings.gridSpacing);
  if (gridSnapChanged) {
    gridSnapChanged(m_settings.snapToGrid, m_settings.gridSpacing);
  }
  qDebug().noquote() << (m_settings.gridSpacing > 0.0
                             ? QStringLiteral("Grid spacing %1").arg(gridSpacingText(m_settings.gridSpacing, unit))
                             : QStringLiteral("Grid spacing automatic"));
}

// The Preferences dialog (OK and Cancel) with a list of its pages; on macOS
// the Settings window instead: the same pages as panes, chosen in a row of
// buttons at the top, whose changes apply as they are made.
void ViewController::showPreferences(const QString& page, const QString& query) {
  const QString wanted = page.isEmpty() ? m_preferencesPage : page;
  int wantedIndex = 0;
  for (int i = 0; i < int(preferencePages().size()); ++i) {
    if (QLatin1String(preferencePages()[i].id) == wanted) {
      wantedIndex = i;
    }
  }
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
    showDialog(open);
#ifdef MITCAD_MACOS_NATIVE_UI
    if (!nativeDialogsActive())
#endif
    {
      open->raise();
      open->activateWindow();
    }
    if (auto* search = dynamic_cast<PreferencesSearchField*>(open->searchField())) {
      if (!query.isEmpty()) {
        search->setText(query);
      }
      search->setFocus(Qt::OtherFocusReason);
    }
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
  // the window as each is made.
  auto commit = std::make_shared<std::function<void()>>();
  // The preferences read only at a start as they are saved while
  // Preferences opens (mitcad#3008): a commit that changes one to other than
  // this run's asks once whether to restart (the dialog, after OK), or shows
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
  autosave->setChecked(general->autosave);
  autosave->setToolTip(tr("Unsaved changes are written to the recovery folder, from where they can be "
                          "recovered after a crash"));
  auto* minutes = new QSpinBox;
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
  // Off (the default), closing the last design leaves the window on the
  // Start page with no design open; on, it quits MitCad as closing the
  // window does (mitcad#2142, WindowManager::closeDesign).
  auto* quitOnLastClose = new QCheckBox(tr("Quit MitCad when the last design is closed"));
  quitOnLastClose->setObjectName(QStringLiteral("quitOnLastClose"));
  quitOnLastClose->setChecked(general->quitOnLastClose);
  quitOnLastClose->setToolTip(tr("Off, closing the last design shows the Start page and MitCad stays open"));
  control(generalForm, quitOnLastClose);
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
  // Create Sketch and the Construct commands on another component's face
  // ask whether to activate it (mitcad#960); the question's Don't ask
  // again turns this off. Saved when the dialog is accepted, at once in
  // the Settings window.
  auto* askActivate = new QCheckBox(tr("Ask to &activate the component of a picked face"));
  askActivate->setObjectName(QStringLiteral("askActivateComponent"));
  askActivate->setChecked(askToActivateComponent());
  askActivate->setToolTip(tr("Ask before sketching or constructing on another component's geometry"));
  control(generalForm, askActivate);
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
  // MitCad's version over the view's lower right (mitcad#1209); the
  // window title keeps it either way. Saved when the dialog is accepted, at
  // once in the Settings window; every window follows.
  auto* showVersion = new QCheckBox(tr("Show the v&ersion in the view"));
  showVersion->setObjectName(QStringLiteral("showVersionInView"));
  showVersion->setChecked(versionWatermarkShown());
  showVersion->setToolTip(tr("MitCad's version in small text at the lower right of the 3D view"));
  control(generalForm, showVersion);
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
  // The Browser's Features folder with the sketches each feature uses under
  // it (mitcad#1699), off by default. Saved when the dialog is accepted, at
  // once in the Settings window; every window's Browser follows at once.
  auto* consumeSketches = new QCheckBox(tr("Show used s&ketches under their features"));
  consumeSketches->setObjectName(QStringLiteral("browserConsumeSketches"));
  consumeSketches->setChecked(browserConsumeSketches());
  consumeSketches->setToolTip(tr("The Browser lists each component's features with the sketches they use"));
  control(generalForm, consumeSketches);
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
#ifdef MITCAD_MACOS_NATIVE_UI
  // The native macOS interface (mitcad#1056): Qt is the default; the AppKit
  // frontend is an opt-in for the next starts (--ui overrides it for a
  // run). Saved as it is changed in the Settings window.
  auto* nativeInterface = new QCheckBox(tr("&Native macOS interface (experimental)"));
  nativeInterface->setObjectName(QStringLiteral("nativeMacInterface"));
  nativeInterface->setChecked(nativeUiPreference());
  nativeInterface->setToolTip(tr("Start MitCad with an interface built from the windows and controls of macOS"));
  control(generalForm, nativeInterface);
  auto* nativeInterfaceNote = new QLabel(tr("Takes effect when MitCad starts again."));
  nativeInterfaceNote->setObjectName(QStringLiteral("nativeMacInterfaceNote"));
  nativeInterfaceNote->setEnabled(false); // the quiet colour of a hint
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
  // Automatic updates (mitcad#9).
  auto* updatesBox = new UpdatePreferencesBox;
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
  if (cloudAvailable()) {
    CloudPreferencesBox::Host cloudHost;
    cloudHost.account = cloudAccount;
    cloudHost.turnOn = cloudTurnOn;
    cloudHost.turnOff = cloudTurnOff;
    mitcadCloudBox = new CloudPreferencesBox(std::move(cloudHost));
    connect(this, &ViewController::cloudAccountChanged, mitcadCloudBox, &CloudPreferencesBox::accountChanged);
    groups.insert(QStringLiteral("mitcad_cloud"), mitcadCloudBox);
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
  debugLog->setToolTip(tr("Writes what MitCad does to a file in the log folder, so that a problem can be traced"));
  control(diagnosticsForm, debugLog);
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
  auto* logPrivacy = new QLabel(tr("Logs stay on this computer: a problem report offers the latest one, attached only "
                                   "if you choose. A log may contain file paths, design names and entity names; "
                                   "not what you type."));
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
  QWidget* commentsBox = section(tr("Comments"));
  auto* commentsForm = new QFormLayout(commentsBox);
  auto* agentsResolve = new QCheckBox(tr("A&gents may resolve comments"));
  agentsResolve->setObjectName(QStringLiteral("agentsMayResolveComments"));
  agentsResolve->setChecked(agentsMayResolveComments());
  agentsResolve->setToolTip(tr("Lets an AI agent resolve comments itself, not only mark them addressed"));
  control(commentsForm, agentsResolve);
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
  // shows: it scrolls instead of growing the window.
  auto* agentsScroll = new QScrollArea;
  agentsScroll->setObjectName(QStringLiteral("agentsPageScroll"));
  agentsScroll->setWidgetResizable(true);
  agentsScroll->setFrameShape(QFrame::NoFrame);
  agentsScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  agentsScroll->setWidget(agentsPage);
  groups.insert(QStringLiteral("agents"), agentsScroll);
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
  clickAdds->setToolTip(tr("A click adds to the selection or removes from it; Esc or empty space clears it"));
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
  // Hide a sketch when a feature uses it (mitcad#2393), on by default: off,
  // a shown sketch stays shown when a feature starts to use it.
  auto* hideUsed = new QCheckBox(tr("&Hide a sketch when a feature uses it"));
  hideUsed->setObjectName(QStringLiteral("hideUsedSketches"));
  hideUsed->setChecked(sketch::hideUsedSketches());
  hideUsed->setToolTip(tr("A shown sketch hides when a feature such as Extrude first uses it"));
  control(sketchForm, hideUsed);
  const auto applyHideUsed = [hideUsed] {
    const bool on = hideUsed->isChecked();
    if (on == sketch::hideUsedSketches()) {
      return;
    }
    sketch::saveHideUsedSketches(on);
    qDebug().noquote() << QStringLiteral("Preferences: hide a sketch when a feature uses it %1").arg(onOff(on));
  };
  if (window != nullptr) {
    connect(hideUsed, &QCheckBox::toggled, host, saving(applyHideUsed));
  } else {
    connect(dialog.get(), &QDialog::accepted, hideUsed, applyHideUsed);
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
  groups.insert(QStringLiteral("suppliers"), suppliersBox);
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
    navigationSchemes.append({entry.scheme, schemeName(entry.scheme)});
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
  auto* navigation = new NavigationPreferences(m_settings.navigation, navigationSchemes, nullptr, buttonCommands);
  navigationLayout->addWidget(navigation);
  // Lock Rotation's toggle and a device's default button change the 3D
  // mouse's settings outside the tab (mitcad#1910): its Lock rotation and
  // buttons follow, so that its next change does not undo them.
  connect(&m_viewer, &OcctViewer::navigationChanged, navigation,
          [this, navigation] { navigation->followSpaceMouse(m_viewer.navigation().spaceMouse); });
  navigation->changed = [this, navigation, window, saved] {
    const NavigationSettings chosen = navigation->chosen();
    m_viewer.setNavigation(chosen);
    if (window != nullptr) {
      m_settings.navigation = chosen;
      m_settings.save();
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
  // Compact view) have no free letter.
  QWidget* displayBox = section(tr("Display"));
  auto* display = new QFormLayout(displayBox);
  auto* camera = new QComboBox;
  camera->setObjectName(QStringLiteral("preferencesCamera"));
  // In CameraProjection's order (Perspective with Orthographic Faces,
  // mitcad#2473, last).
  camera->addItems({tr("Orthographic"), tr("Perspective"), tr("Perspective with Orthographic Faces")});
  camera->setCurrentIndex(int(m_settings.projection()));
  // The orientation cube's projection (mitcad#774), in CubeProjection's
  // order, beside the camera's in one row (Preferences fits a 1366 x 768
  // screen with Text size, Icon size and Font, mitcad#1556); Alt+O still
  // reaches it through its label.
  auto* cubeProjection = new QComboBox;
  cubeProjection->setObjectName(QStringLiteral("preferencesCubeProjection"));
  cubeProjection->addItems({tr("Follow the View"), tr("Orthographic"), tr("Perspective")});
  cubeProjection->setCurrentIndex(int(m_settings.cubeProjection));
  auto* cubeProjectionLabel = new QLabel(tr("&Orientation cube:"));
  cubeProjectionLabel->setBuddy(cubeProjection);
  auto* cameraRow = new QHBoxLayout;
  cameraRow->addWidget(camera);
  cameraRow->addSpacing(12);
  cameraRow->addWidget(cubeProjectionLabel);
  cameraRow->addWidget(cubeProjection);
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
  cameraRow->addSpacing(6);
  cameraRow->addWidget(cubeSizeLabel);
  cameraRow->addWidget(cubeSize);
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
  cubeLabelHeight->setToolTip(tr("The height of the names on the orientation cube's faces; their width stays"));
  // No mnemonic of its own: every letter of "Label height" is taken on the
  // page (only J is free).
  auto* cubeLabelHeightLabel = new QLabel(tr("Label height:"));
  cubeLabelHeightLabel->setBuddy(cubeLabelHeight);
  cameraRow->addSpacing(6);
  cameraRow->addWidget(cubeLabelHeightLabel);
  cameraRow->addWidget(cubeLabelHeight);
  // Compact view (mitcad#3093, GitHub mitcad/Mitcad#916), beside the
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
  compactView->setToolTip(tr("Moves the command search left and the orientation cube up beside the tabs"));
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    compactView->ensurePolished();
    compactView->setMinimumWidth(compactView->sizeHint().width() + 8);
  }
  cameraRow->addSpacing(12);
  cameraRow->addWidget(compactView);
  cameraRow->addStretch(1);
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
  connect(cubeSize, &QComboBox::currentIndexChanged, host,
          [this, cubeSize] { m_viewer.setCubeScale(cubeSize->currentData().toInt()); });
  // Whether it saved anything: only a change shows the saved note.
  const auto saveCubeSize = [this, cubeSize]() -> bool {
    const int percent = cubeSize->currentData().toInt();
    if (percent == m_settings.cubeSize) {
      return false;
    }
    m_settings.cubeSize = percent;
    m_settings.save();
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
    m_settings.save();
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
    m_settings.save();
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
    m_settings.save();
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
  const auto applySelectionLook = [chosenSelectionColor, lineWidth] {
    SelectionLook chosen;
    chosen.color = *chosenSelectionColor;
    chosen.width = selectedLineWidthFromId(lineWidth->currentData().toString()).value_or(SelectedLineWidth::Normal);
    if (saveSelectionLook(chosen)) {
      qDebug().noquote() << QStringLiteral("Preferences: selection %1").arg(chosen.describe());
    }
  };
  const QString selectionColorTitle = tr("Selection Color");
  connect(selectionColorButton, &QPushButton::clicked, host,
          [host, chosenSelectionColor, showSelectionColor, applySelectionLook, saved, selectionColorTitle,
           live = window != nullptr] {
            const QColor picked = dialogColor(*chosenSelectionColor, host, selectionColorTitle);
            if (!picked.isValid()) {
              return;
            }
            *chosenSelectionColor = QColor(picked.rgb()); // opaque
            showSelectionColor();
            qDebug().noquote() << QStringLiteral("Preferences selection color chosen: %1")
                                      .arg(chosenSelectionColor->name());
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
  auto* selectionColorLabel = new QLabel(tr("Selection &color:"));
  selectionColorLabel->setBuddy(selectionColorButton);
  auto* lineWidthLabel = new QLabel(tr("Selected line width:"));
  lineWidthLabel->setBuddy(lineWidth);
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
  // Both custom colours in one row, as Anaglyph 3D's two values: the page
  // keeps Preferences within a 1366 x 768 screen.
  auto* customRow = new QHBoxLayout;
  auto* customBottomLabel = new QLabel(tr("Custom bottom:"));
  customBottomLabel->setBuddy(bottomButton);
  customRow->addWidget(topButton);
  customRow->addSpacing(12);
  customRow->addWidget(customBottomLabel);
  customRow->addWidget(bottomButton);
  customRow->addStretch(1);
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
    renderDevice->addItem(tr("Automatic (the best GPU, else the CPU)"), QStringLiteral("auto"));
    QString error;
    const render::WorkerChoice worker = render::RenderClient::workerChoice();
    QList<render::RenderDevice> devices = render::renderDevices(worker.path, error);
    if (devices.isEmpty() && worker.picked) {
      // A picked worker that does not list its devices (mitcad#1332): the
      // shipped one's, which renders instead.
      qWarning().noquote() << QStringLiteral("Render devices of %1 not listed: %2").arg(worker.path, error);
      devices = render::renderDevices(render::shippedWorkerExecutable(), error);
    }
    for (const render::RenderDevice& device : devices) {
      renderDevice->addItem(device.type == QLatin1String("CPU") ? tr("CPU: %1").arg(device.label()) : device.label(),
                            device.type == QLatin1String("CPU") ? QStringLiteral("cpu") : device.id);
      renderDevice->setItemData(renderDevice->count() - 1,
                                device.denoiserAvailable ? tr("Supports rendering and denoising on this device")
                                                         : tr("Renders on this device; uses CPU denoising"),
                                Qt::ToolTipRole);
    }
    if (devices.isEmpty()) {
      renderDevice->addItem(tr("CPU"), QStringLiteral("cpu"));
      qWarning().noquote() << QStringLiteral("Render devices not listed: %1").arg(error);
    }
    const QString chosen = render::renderDeviceChoice();
    if (renderDevice->findData(chosen) < 0) {
      // A device of an earlier run that is not there now: kept until another
      // is chosen (the worker renders on the CPU meanwhile).
      renderDevice->addItem(tr("Not found: %1").arg(chosen), chosen);
    }
    renderDevice->setCurrentIndex(renderDevice->findData(chosen));
    renderDevice->setToolTip(tr("Where the rendered view and Render Image render; the CPU takes over when a "
                                "GPU fails"));
    display->addRow(tr("Render device:"), renderDevice);
    QStringList labels;
    for (int i = 0; i < renderDevice->count(); ++i) {
      labels << renderDevice->itemData(i).toString();
    }
    qDebug().noquote() << QStringLiteral("Preferences: render devices %1").arg(labels.join(QStringLiteral(", ")));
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
    renderWorker->setToolTip(tr("The renderer program; a worker you built runs instead of the shipped one"));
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
  interfaceSizeNote->setEnabled(false); // the quiet colour of a hint
  // The theme and the interface size, both about how MitCad's own UI looks,
  // in one row (mitcad#1751: Preferences fits a 1366 x 768 screen with the
  // focal lengths' row of mitcad#1717); Alt+I still reaches the size
  // through its label.
  auto* interfaceSizeLabel = new QLabel(tr("&Interface size:"));
  interfaceSizeLabel->setBuddy(interfaceSize);
  auto* interfaceSizeRow = new QHBoxLayout;
  interfaceSizeRow->addWidget(themeChoice);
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
  const auto addSize = [sizesRow](const QString& sliderName, const QString& tipText, int startPercent) {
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
    sizesRow->addWidget(sizeSlider, 1);
    sizesRow->addWidget(sizeValue);
    return sizeSlider;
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
  fontNote->setEnabled(false);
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
    connect(systemFont, &QCheckBox::toggled, host, saving(saveFontChoice));
    connect(fontFamily, &QFontComboBox::currentFontChanged, host, saving(saveFontChoice));
  } else {
    connect(dialog.get(), &QDialog::accepted, textSize, saveTextSizeChoice);
    connect(dialog.get(), &QDialog::accepted, iconSize, saveIconSizeChoice);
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
    timelineRow->addStretch(1);
    display->addRow(timelineLabel, timelineRow);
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
      tr("Puts the toolbar, the menus and the Docked layout's panels back in their default places"));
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
    auto* controlsLayout = new QHBoxLayout(browserControls);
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
    auto* browserRowLayout = new QHBoxLayout(browserRow);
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
      note->setEnabled(false); // the quiet colour of a hint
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
    m_settings.save();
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
  const auto applyActivePickPriority = [this, activePickPriority] {
    if (activePickPriority->isChecked() == m_settings.activePickPriority) {
      return;
    }
    m_settings.activePickPriority = activePickPriority->isChecked();
    m_settings.save();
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
  control(display, navigationBar);
  const auto applyNavigationBar = [this, navigationBar] {
    if (navigationBar->isChecked() == m_settings.navigationBar) {
      return;
    }
    m_settings.navigationBar = navigationBar->isChecked();
    m_settings.save();
    qDebug().noquote() << QStringLiteral("Preferences: navigation bar %1")
                              .arg(m_settings.navigationBar ? QStringLiteral("shown") : QStringLiteral("hidden"));
    if (navigationBarChanged) {
      navigationBarChanged(m_settings.navigationBar);
    }
  };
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
  // The size beside its check box, in one row (Preferences fits a 1366 x 768
  // screen); Alt+Z still reaches it through its label.
  auto* cornerDotSizeLabel = new QLabel(tr("Corner dot si&ze:"));
  cornerDotSizeLabel->setBuddy(cornerDotSize);
  auto* cornerDotsRow = new QHBoxLayout;
  cornerDotsRow->addWidget(cornerDots);
  cornerDotsRow->addSpacing(12);
  cornerDotsRow->addWidget(cornerDotSizeLabel);
  cornerDotsRow->addWidget(cornerDotSize);
  cornerDotsRow->addStretch(1);
  if (window != nullptr) {
    // macOS sizes a check box a few pixels short of its text (as control()).
    cornerDots->ensurePolished();
    cornerDots->setMinimumWidth(cornerDots->sizeHint().width() + 8);
  }
  control(display, cornerDotsRow);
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
  // On the Small circles row (above).
  smallCirclesRow->addSpacing(12);
  smallCirclesRow->addWidget(originLabel);
  smallCirclesRow->addWidget(originSize);
  smallCirclesRow->addWidget(originMillimetres);
  smallCirclesRow->addSpacing(8);
  smallCirclesRow->addWidget(originStyleLabel);
  smallCirclesRow->addWidget(originStyle);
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
  groups.insert(QStringLiteral("display"), displayBox);

  *commit = [this, general, top, bottom, navigation, camera, cubeProjection, background,
             autosave, minutes, toleranceMillimetres, newDesignUnits, temperatureUnit, openInCurrent, openDesignsIn,
             quitOnLastClose, newDesignSave,
             cacheBox, updatesBox, slicerBox, remoteBox, renderWorker,
             renderDevice, debugLog, debugLogApplied, texturesBox, agentsBox, chatBox, fontsBox, layoutChoice,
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
          qWarning().noquote() << QStringLiteral("Debug log not started: %1").arg(error);
        }
      }
    }
    m_settings.navigation = navigation->chosen();
    const auto projection = static_cast<CameraProjection>(
        std::clamp(camera->currentIndex(), 0, int(CameraProjection::PerspectiveOrthographicFaces)));
    if (m_settings.anaglyph && m_settings.perspective && projection == CameraProjection::Orthographic) {
      // Orthographic ends Anaglyph 3D, as View › Camera does (mitcad#1449);
      // apply() below switches it off.
      m_settings.anaglyph = false;
    }
    m_settings.setProjection(projection); // mitcad#2473
    // The orientation cube's projection (mitcad#774): applied below.
    const auto cube = static_cast<CubeProjection>(cubeProjection->currentIndex());
    if (cube != m_settings.cubeProjection) {
      m_settings.cubeProjection = cube;
      qDebug().noquote() << QStringLiteral("Preferences: orientation cube %1").arg(cubeProjectionId(cube));
    }
    m_settings.background = static_cast<ViewSettings::Background>(background->currentIndex());
    m_settings.top = *top;
    m_settings.bottom = *bottom;
    m_settings.save();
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
    chosen.temperatureUnit = temperatureUnit->currentData().toString();
    chosen.openInCurrentWindow = openInCurrent->isChecked();
    chosen.openDesignsIn = openDesignsIn->currentData().toString();
    chosen.quitOnLastClose = quitOnLastClose->isChecked();
    if (chosen.quitOnLastClose != general->quitOnLastClose) {
      qDebug().noquote() << QStringLiteral("Preferences: quit when the last design is closed %1")
                                .arg(chosen.quitOnLastClose ? QStringLiteral("on") : QStringLiteral("off"));
    }
    chosen.newDesignSave = newDesignSave->currentData().toString();
    if (chosen.newDesignSave != general->newDesignSave) {
      qDebug().noquote() << QStringLiteral("Preferences: save of a new design %1").arg(chosen.newDesignSave);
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
    if (newDesignUnitsChanged && chosen.newDesignUnits != general->newDesignUnits) {
      newDesignUnitsChanged();
    }
    *general = chosen;
    qDebug().noquote() << QStringLiteral("Preferences: navigation %1, zoom to cursor %2, reverse zoom %3, "
                                         "constrained orbit %4, %5, %6")
                              .arg(QLatin1String(schemeEntry(m_settings.navigation.scheme).id),
                                   onOff(m_settings.navigation.zoomToCursor),
                                   onOff(m_settings.navigation.reverseZoom),
                                   onOff(m_settings.navigation.constrainedOrbit),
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

  if (window != nullptr) {
    // A pane per page; the pane's name is the group's title, which the
    // boxes then do without. The pane's margins are the window's; a form
    // that is narrower than the pane (macOS centres it) stands at the left.
    struct PaneIcon {
      const char* id;
      const char* symbol;
      const char* other; // an older system's symbol, if the first is newer
    };
    static constexpr PaneIcon kPaneIcons[] = {
        {"general", "gearshape", ""},
        {"navigation", "hand.draw", "move.3d"},
        {"display", "display", ""},
        {"cache", "internaldrive", ""},
        {"cloud", "arrow.triangle.branch", "arrow.branch"},
        {"updates", "arrow.down.circle", ""},
        {"print", "printer", ""},
        {"diagnostics", "ladybug", "wrench"},
        {"textures", "photo.on.rectangle", "photo"},
        {"agents", "person.badge.key", "person.crop.circle"},
        {"fonts", "textformat", "textformat.alt"},
        {"sketch", "pencil.and.ruler", "pencil"},
        {"suppliers", "cart", "bag"},
        {"assembly", "gearshape.2", "gearshape"},
        {"mitcad_cloud", "checkmark.icloud", "cloud"},
        {"links", "link", ""},
    };
    // The search above the page list (mitcad#2074).
    PreferencesSearchField* search = nullptr;
    if (window->pageList() != nullptr) {
      search = new PreferencesSearchField(window->pageList(), [window](int row) { window->showPane(row); });
      window->setSearchField(search);
    }
    for (const PreferencePage& entry : preferencePages()) {
      QWidget* group = groups.value(QLatin1String(entry.id));
      if (auto* box = qobject_cast<QGroupBox*>(group)) {
        box->setTitle(QString());
        box->setFlat(true);
      }
      if (auto* form = qobject_cast<QFormLayout*>(group->layout())) {
        form->setContentsMargins(0, 0, 0, 0);
        form->setFormAlignment(Qt::AlignLeft | Qt::AlignTop);
      }
      auto* content = new PreferencesPageContent;
      auto* contentLayout = new QVBoxLayout(content);
      contentLayout->setContentsMargins(0, 0, 0, 0);
      const bool fills = pageFills(entry.id);
      contentLayout->addWidget(group, fills ? 1 : 0);
      if (!fills) contentLayout->addStretch(1);
      QIcon icon;
      for (const PaneIcon& pane : kPaneIcons) {
        if (QLatin1String(pane.id) == QLatin1String(entry.id)) {
          icon = mac::symbolIcon(QLatin1String(pane.symbol), mac::symbolIcon(QLatin1String(pane.other)));
        }
      }
      window->addPane(QCoreApplication::translate("View", entry.name), icon, content);
      if (search != nullptr) {
        search->addPage(content, QCoreApplication::translate("View", entry.name), pageKeywords(entry));
      }
    }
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
    for (QCheckBox* box : {autosave, debugLog}) {
      connect(box, &QCheckBox::toggled, host, changed);
    }
    connect(minutes, &QSpinBox::valueChanged, host, changed);
    connect(importTolerance, &QDoubleSpinBox::valueChanged, host, changed);
    connect(newDesignUnits, &QComboBox::currentIndexChanged, host, changed);
    connect(temperatureUnit, &QComboBox::currentIndexChanged, host, changed);
    connect(openInCurrent, &QCheckBox::toggled, host, changed);
    connect(openDesignsIn, &QComboBox::currentIndexChanged, host, changed);
    connect(quitOnLastClose, &QCheckBox::toggled, host, changed);
    connect(newDesignSave, &QComboBox::currentIndexChanged, host, changed);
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
    window->setClosedHandler([window] {
      // Flush only an unfinished editor; closing an unchanged window commits nothing.
      if (QWidget* editor = window->focusWidget()) editor->clearFocus();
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
    return;
  }

  auto* layout = new QVBoxLayout(dialog.get());
  auto* pages = new QListWidget;
  pages->setObjectName(QStringLiteral("preferencesPages"));
  auto* stack = new QStackedWidget;
  // The search above the page list (mitcad#2074).
  auto* search = new PreferencesSearchField(pages, [pages](int row) { pages->setCurrentRow(row); });
  for (const PreferencePage& entry : preferencePages()) {
    auto* content = new PreferencesPageContent;
    auto* contentLayout = new QVBoxLayout(content);
    contentLayout->setContentsMargins(0, 0, 0, 0);
    const bool fills = pageFills(entry.id);
    contentLayout->addWidget(groups.value(QLatin1String(entry.id)), fills ? 1 : 0);
    if (!fills) contentLayout->addStretch(1);
    stack->addWidget(content);
    auto* item = new QListWidgetItem(QCoreApplication::translate("View", entry.name), pages);
    item->setData(Qt::UserRole, QLatin1String(entry.id));
    search->addPage(content, QCoreApplication::translate("View", entry.name), pageKeywords(entry));
  }
  pages->setSpacing(2);
  // Only the page shown counts for the window's minimum size (mitcad#690):
  // the hidden ones are Ignored, as in the Settings window, so that no page
  // makes the window wider or taller than the one shown needs.
  const auto showPage = [layout, stack](int row) {
    if (row < 0) {
      return;
    }
    for (int i = 0; i < stack->count(); ++i) {
      const QSizePolicy::Policy policy = i == row ? QSizePolicy::Preferred : QSizePolicy::Ignored;
      stack->widget(i)->setSizePolicy(policy, policy);
    }
    stack->setCurrentIndex(row);
    stack->updateGeometry();
    layout->invalidate();
    layout->activate();
  };
  connect(pages, &QListWidget::currentRowChanged, stack, showPage);
  connect(pages, &QListWidget::currentRowChanged, dialog.get(), [this, pages](int row) {
    if (row >= 0) {
      // Preferences opens there again (until MitCad ends).
      m_preferencesPage = pages->item(row)->data(Qt::UserRole).toString();
      // The minimum size the page shown sets (UI tests).
      const QSize minimum = pages->window()->minimumSize();
      qDebug().noquote() << QStringLiteral("Preferences page: %1, minimum %2 x %3")
                                .arg(pageName(row))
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

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, dialog.get(), &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, dialog.get(), &QDialog::reject);
  // Restore Defaults (mitcad#1887): the dialog is accepted as OK accepts
  // it, so that the changes made on the other pages are saved; the pages
  // are then reset, and Preferences opens again on the same page (below).
  const auto restorePages = std::make_shared<QStringList>();
  const auto restoreAll = std::make_shared<bool>(false);
  QDialog* const restoring = dialog.get();
  buttons->addButton(restoreDefaultsButton([pages] { return pages->currentRow(); },
                                           [restoring, restorePages, restoreAll](const QStringList& ids, bool all) {
                                             *restorePages = ids;
                                             *restoreAll = all;
                                             restoring->accept();
                                           }),
                     QDialogButtonBox::ResetRole);
  // Export and Import Settings (mitcad#1889): accepted as OK, as Restore
  // Defaults is, then the file is written or read and Preferences opens
  // again on the same page (below).
  const auto transferAfterOk = std::make_shared<int>(0); // 1 export, 2 import
  const auto transferChosen = [restoring, transferAfterOk](bool importing) {
    *transferAfterOk = importing ? 2 : 1;
    restoring->accept();
  };
  buttons->addButton(transferButton(false, transferChosen), QDialogButtonBox::ResetRole);
  buttons->addButton(transferButton(true, transferChosen), QDialogButtonBox::ResetRole);
  layout->addWidget(buttons);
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
  // The size the window opens at: the largest page's, so that it keeps its
  // size between pages (UI tests check that it fits a 1366 x 768 screen).
  const QSize size = dialog->sizeHint();
  // What the window asks for with each page alone (mitcad#1751), so that
  // a UI test names the page that would not fit a 1366 x 768 screen.
  for (int row = 0; row < stack->count(); ++row) {
    showPage(row);
    const QSize asked = dialog->sizeHint();
    qDebug().noquote() << QStringLiteral("Preferences page size: %1, %2 x %3")
                              .arg(pageName(row))
                              .arg(asked.width())
                              .arg(asked.height());
  }
  pages->setCurrentRow(wantedIndex);
  showPage(wantedIndex);
  // The search field has the keyboard (mitcad#2074); Down goes to the list.
  search->setFocus();
  qDebug().noquote() << QStringLiteral("Preferences opened: %1, %2 x %3")
                            .arg(pageName(wantedIndex))
                            .arg(size.width())
                            .arg(size.height());
  if (!query.isEmpty()) {
    search->setText(query);
  }
  // Never larger than the screen's available area (mitcad#690), and still
  // resizable: only the page shown sets the minimum size.
  QDialog* shown = dialog.get();
  const QScreen* screen = m_window != nullptr ? m_window->screen() : shown->screen();
  if (screen != nullptr) {
    shown->resize(size.boundedTo(screen->availableGeometry().size()).expandedTo(shown->minimumSizeHint()));
  }
  // Once shown, with its frame: the frame within the available area, moved
  // there if the window system placed it partly off the screen; where it is
  // and how small it can be made, for UI tests.
  QTimer::singleShot(0, shown, [shown, pages, entriesWidth] {
    const QScreen* on = shown->screen();
    if (on == nullptr) {
      return;
    }
    const QRect available = on->availableGeometry();
    const QSize margins = shown->frameGeometry().size() - shown->size();
    const QSize fitted = shown->size().boundedTo(available.size() - margins).expandedTo(shown->minimumSize());
    if (fitted != shown->size()) {
      shown->resize(fitted);
    }
    const QSize frame = fitted + margins;
    const QPoint from = shown->frameGeometry().topLeft();
    // The frame's furthest place right and down that still shows it whole.
    const int lastX = std::max(available.left(), available.right() + 1 - frame.width());
    const int lastY = std::max(available.top(), available.bottom() + 1 - frame.height());
    const QPoint at(std::clamp(from.x(), available.left(), lastX), std::clamp(from.y(), available.top(), lastY));
    if (at != from) {
      shown->move(at);
    }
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
  if (execDialog(dialog.get()) != QDialog::Accepted) {
    m_viewer.setNavigation(m_settings.navigation);
    applyStereo(m_settings.stereoDepth, m_settings.stereoConvergence); // mitcad#1449
    applyFocalLengths(m_settings.focalLength, m_settings.anaglyphFocalLength); // mitcad#1717
    m_viewer.setCubeScale(m_settings.cubeSize); // mitcad#2071
    m_viewer.setCubeLabelHeight(m_settings.cubeLabelHeight); // mitcad#3131
    return;
  }
  (*commit)();
  // The preferences read only at a start (mitcad#3008): saved by OK above
  // (the sizes and the font as the dialog was accepted, the language and
  // the layout in the commit); one changed to other than this run's asks
  // once, for all of them, once the dialog is gone.
  if (startupRestartWanted(startupPreferencesInEffect(), *startupBefore, savedStartupPreferences())) {
    QTimer::singleShot(0, this, [this] { askStartupRestart(); });
  }
  if (!restorePages->isEmpty()) {
    // Restore Defaults (above): the pages reset after the changes were
    // saved, then shown again on the page that was shown.
    restorePreferenceDefaults(*restorePages, *restoreAll);
    QTimer::singleShot(0, this, [this] { showPreferences(m_preferencesPage); });
  } else if (*transferAfterOk != 0) {
    // Export or Import Settings (above), once the changes were saved.
    const bool importing = *transferAfterOk == 2;
    QTimer::singleShot(0, this, [this, importing] {
      if (importing) {
        importSettings(m_window);
      } else {
        exportSettings(m_window);
      }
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
  OverviewGroup mouse{tr("Mouse (%1)").arg(schemeName(m_settings.navigation.scheme)), {}};
  for (const auto& [keys, what] : mouseRows(m_settings.navigation)) {
    mouse.rows.append({keys, what, QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
  }
  for (const auto& [keys, what] :
       QVector<QPair<QString, QString>>{{tr("Left click"), tr("Select; %1 or Shift adds or removes").arg(ctrlKey())},
                                        {tr("Left drag to the right"), tr("Select what lies inside")},
                                        {tr("Left drag to the left"), tr("Select what the window crosses")},
                                        {tr("Right click"), tr("The commands that fit the selection")},
                                        // mitcad#2663: as Home does.
                                        {tr("Middle double-click"), tr("Home view (in every scheme)")},
                                        {tr("Trackpad: pinch"), tr("Zoom (in every scheme)")},
                                        {tr("Trackpad: two-finger rotation"), tr("Roll the view (in every scheme)")},
                                        {tr("Trackpad: two-finger double tap"), tr("Fit (in every scheme)")},
                                        {tr("Orientation cube: click"), tr("Turn to a face, edge or corner")},
                                        {tr("Orientation cube: drag"), tr("Orbit")}}) {
    mouse.rows.append({keys, what, QStringLiteral("mouse.%1").arg(mouse.rows.size()), QString()});
  }
  groups.append(mouse);
  // Ctrl is Cmd on macOS, where Backspace (the delete key) deletes too.
  const QString fileKeys =
      QStringList{QKeySequence(QKeySequence::Open).toString(QKeySequence::NativeText),
                  QKeySequence(QKeySequence::Save).toString(QKeySequence::NativeText),
                  QKeySequence(Qt::CTRL | Qt::SHIFT | Qt::Key_S).toString(QKeySequence::NativeText)}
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
                                        {tr("F2"), tr("Rename in the Browser or history; Return activates")},
                                        {fileKeys, tr("Open, Save, Save As")}}) {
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
    it->rows.append({tr("Shift+Enter in a dimension's value"),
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
    for (int i = 0; i < tree->topLevelItemCount(); ++i) {
      QTreeWidgetItem* top = tree->topLevelItem(i);
      int shown = 0;
      for (int j = 0; j < top->childCount(); ++j) {
        QTreeWidgetItem* row = top->child(j);
        const bool match = overviewRowMatches({row->text(0), row->text(1), QString(), QString()}, text);
        row->setHidden(!match);
        shown += match ? 1 : 0;
      }
      top->setHidden(shown == 0);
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
  const QString scheme = schemeName(m_settings.navigation.scheme);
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
      qWarning().noquote() << QStringLiteral("Shortcut overview PDF not written: %1").arg(error);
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
      qWarning().noquote() << QStringLiteral("Shortcut overview not printed: %1").arg(error);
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
