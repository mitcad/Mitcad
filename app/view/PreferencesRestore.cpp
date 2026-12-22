// SPDX-License-Identifier: MIT
// Preferences › Restore Defaults (mitcad#1887, GitHub mitcad/Mitcad#357;
// app/COMMANDS.md "Restoring the defaults"): the settings of the page shown
// or of every page back to their defaults, after a question that says what
// is reset and what is kept. Each setting goes back through the function
// that saves it, so that what follows a change in Preferences (the view,
// the open windows' notifiers, the theme, the debug log) follows this one
// too; a setting whose default depends on the environment (the UI tests'
// variables) is removed instead. What no page shows stays as it is:
// recent files, library sources and fetched libraries, favourites, window
// geometry, keyboard shortcuts (Keyboard Shortcuts resets them), API keys
// in the keychain, chat histories and what a chat allowed always.

#include "ViewController.hpp"

#include <QDebug>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QTemporaryDir>
#include <QtLogging>

#include "../DocumentFrame.hpp"
#include "../agent/ChatSettings.hpp"
#include "../browser/ActivateQuestion.hpp"
#include "../browser/BrowserBackground.hpp"
#include "../cloud/CloudLinkData.hpp"
#include "../cloud/LinkScheme.hpp"
#include "../browser/BrowserPreferences.hpp"
#include "../framework/ExtrudeStartPreference.hpp"
#include "../framework/DefaultDistance.hpp"
#include "../browser/JointHolderQuestion.hpp"
#include "../drawings/DrawingPreferences.hpp"
#include "../drawings/DraftSelection.hpp"
#include "../drawings/DraftBackground.hpp"
#include "../files/Print3d.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/AppTheme.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/CompactView.hpp"
#include "CubePlace.hpp"
#include "../framework/DebugLog.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/InterfaceSize.hpp"
#include "../framework/Language.hpp"
#include "../framework/MenuBarReveal.hpp"
#include "../framework/MenuSort.hpp"
#include "../framework/PreviewHold.hpp"
#include "../framework/BoostButton.hpp"
#include "../framework/DiscordButton.hpp"
#include "../framework/QuickAccess.hpp"
#include "../framework/ResultCache.hpp"
#include "../framework/UiSizes.hpp"
#include "../library/SupplierShops.hpp"
#include "../materials/TextureSource.hpp"
#include "../mcp/AgentFolders.hpp"
#include "../print/MaterialProperties.hpp"
#include "../render/RenderDevice.hpp"
#include "../render/RenderMode.hpp"
#include "../render/RenderWorkerChoice.hpp"
#include "../sketch/FontFiles.hpp"
#include "../sketch/SketchPreferences.hpp"
#include "../update/UpdateSettings.hpp"
#include "Comments.hpp"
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
#include "../framework/PointerNotice.hpp"
#include "HiddenEdgeStylePreference.hpp"
#include "ViewportAntialiasingPreference.hpp"
#include "ScreenScale.hpp"
#include "BodyEdgeLook.hpp"
#include "PlaneAndConstructionColors.hpp"
#include "ClickSelection.hpp"
#include "ShadedBrightnessPreference.hpp"
#include "ViewLighting.hpp"
#include "VersionWatermark.hpp"
#include "../framework/MessageBandHints.hpp"
#include "../framework/SelectionCardFields.hpp"

namespace mitcad {

ViewSettings ViewSettings::defaults() {
  // load() from a store with nothing in it: the platform's defaults
  // (Automatic background and the trackpad scheme on macOS) as a fresh
  // installation has them.
  const QTemporaryDir folder;
  if (!folder.isValid()) {
    return ViewSettings();
  }
  const QSettings empty(folder.filePath(QStringLiteral("defaults.ini")), QSettings::IniFormat);
  return load(empty);
}

bool ViewController::confirmRestoreDefaults(QWidget* parent, const QString& pageName) {
  const bool all = pageName.isEmpty();
  const QString question = all ? tr("Restore the defaults of all settings?")
                               : tr("Restore the defaults of the %1 settings?").arg(pageName);
  QString detail = all ? tr("Every setting in Preferences goes back to its default.")
                       : tr("The settings on the %1 page go back to their defaults. The other pages keep "
                            "their settings, and changes made on them are saved.")
                             .arg(pageName);
  detail += QStringLiteral("\n\n");
  detail += tr("Kept: recent files, library sources and fetched libraries, favorites, window sizes and "
               "places, API keys, chat histories, and keyboard shortcuts, which Keyboard Shortcuts "
               "resets on its own.");
  QMessageBox box(QMessageBox::Question, tr("Restore Defaults"), question, QMessageBox::NoButton, parent);
  box.setObjectName(QStringLiteral("restoreDefaultsQuestion"));
  box.setInformativeText(detail);
  QPushButton* restore = box.addButton(tr("&Restore Defaults"), QMessageBox::AcceptRole);
  QPushButton* cancel = box.addButton(QMessageBox::Cancel);
  // Enter alone does not reset anything.
  box.setDefaultButton(cancel);
  box.setEscapeButton(cancel);
  prepareModal(&box);
  qDebug().noquote() << QStringLiteral("Preferences restore defaults asked: %1 %2")
                            .arg(question, QString(detail).replace(QLatin1Char('\n'), QLatin1Char(' ')));
  execDialog(&box);
  const bool yes = box.clickedButton() == restore;
  if (!yes) {
    qDebug().noquote() << QStringLiteral("Preferences restore defaults canceled");
  }
  return yes;
}

void ViewController::restorePreferenceDefaults(const QStringList& pages, bool all) {
  const auto resets = [&pages](const char* id) { return pages.contains(QLatin1String(id)); };
  const ViewSettings fresh = ViewSettings::defaults();

  if (resets("general")) {
    setLanguagePreference(QString()); // Automatic
    const GeneralSettings before = GeneralSettings::load();
    const GeneralSettings general{};
    general.save();
    if (general.temperatureUnit != before.temperatureUnit) {
      applyTemperaturePreference();
    }
    if (generalChanged) {
      generalChanged();
    }
    if (newDesignUnitsChanged && general.newDesignUnits != before.newDesignUnits) {
      newDesignUnitsChanged();
    }
    resetAskToActivateComponent();
    saveViewClickAddsToSelection(false); // mitcad#3242
    setVersionWatermarkShown(true);
    setBrowserConsumeSketches(false);
    // No sketch buttons on feature rows, a double-click opening (mitcad#3199).
    setBrowserSketchButtons(false);
    setBrowserSketchButtonClick(SketchButtonClick::Double);
    saveExtrudeStart(NewFeatureOperation::Automatic);
    saveDefaultDistance(0.0, QStringLiteral("mm")); // Off (mitcad#3245)
    saveSortMenus(false); // the layout's order (mitcad#3260)
    saveCtrlHidesPreview(true); // Ctrl held hides the preview (mitcad#4357)
#ifdef MITCAD_MACOS_NATIVE_UI
    setNativeUiPreference(false);
#endif
  }

  // The view settings' keys reset: only they are saved, and every open
  // window takes them (mitcad#4454).
  ViewSettings::Keys viewKeys = 0u;
  if (resets("navigation")) {
    m_settings.navigation = fresh.navigation;
    viewKeys |= ViewSettings::KeyNavigation;
  }
  const bool navigationBarWas = m_settings.navigationBar;
  if (resets("display")) {
    viewKeys |= ViewSettings::KeyProjection | ViewSettings::KeyCubeProjection | ViewSettings::KeyCubeSize |
                ViewSettings::KeyCubeLabelHeight | ViewSettings::KeyFocalLengths | ViewSettings::KeyStereo |
                ViewSettings::KeyBackground | ViewSettings::KeyGhostInactive | ViewSettings::KeyActivePickPriority |
                ViewSettings::KeyNavigationBar | ViewSettings::KeySketchesThroughBodies |
                ViewSettings::KeySelectionThroughBodies | ViewSettings::KeyCubeStyle |
                ViewSettings::KeyOrientationCube; // mitcad#5428
    if (m_settings.anaglyph && m_settings.perspective && !fresh.perspective) {
      // Orthographic ends Anaglyph 3D, as View › Camera does (mitcad#1449).
      m_settings.anaglyph = false;
      viewKeys |= ViewSettings::KeyAnaglyph;
    }
    m_settings.perspective = fresh.perspective;
    m_settings.orthographicFaces = fresh.orthographicFaces; // mitcad#2473
    m_settings.cubeProjection = fresh.cubeProjection;
    m_settings.cubeSize = fresh.cubeSize; // mitcad#2071
    m_settings.cubeLabelHeight = fresh.cubeLabelHeight; // mitcad#3131
    m_settings.cubeStyle = fresh.cubeStyle; // mitcad#4774
    m_settings.orientationCube = fresh.orientationCube; // mitcad#5428: shown again
    m_settings.focalLength = fresh.focalLength;
    m_settings.anaglyphFocalLength = fresh.anaglyphFocalLength;
    m_settings.stereoDepth = fresh.stereoDepth;
    m_settings.stereoConvergence = fresh.stereoConvergence;
    m_settings.background = fresh.background;
    m_settings.top = fresh.top;
    m_settings.bottom = fresh.bottom;
    m_settings.ghostInactive = fresh.ghostInactive;
    m_settings.activePickPriority = fresh.activePickPriority;
    m_settings.navigationBar = fresh.navigationBar;
    m_settings.sketchesThroughBodies = fresh.sketchesThroughBodies; // mitcad#1931
    m_settings.selectionThroughBodies = fresh.selectionThroughBodies; // mitcad#1956
    saveCompactView(false); // mitcad#3093: every window's Floating layout follows
    saveCubePlace(CubePlace{}); // mitcad#3347: the upper right corner, every view follows
  }
  if (resets("navigation") || resets("display")) {
    m_settings.save(viewKeys);
    share(viewKeys);
    apply(); // the navigation, camera, lenses, cube, background, ghosts and picks
    if (m_render != nullptr) {
      m_render->redisplay(); // a rendered frame over the new background
    }
    emit displaySettingsChanged();
    if (m_settings.navigationBar != navigationBarWas && navigationBarChanged) {
      navigationBarChanged(m_settings.navigationBar);
    }
  }

  if (resets("display")) {
    saveSelectionLook(SelectionLook());
    saveHoverColor(defaultHoverColor()); // mitcad#3270
    if (render::renderDeviceChoice() != QLatin1String("auto")) {
      render::setRenderDeviceChoice(QStringLiteral("auto"));
      if (m_render != nullptr) {
        m_render->deviceChanged();
      }
    }
    if (!render::pickedWorker().isEmpty()) {
      render::setPickedWorker(QString()); // the shipped worker
      if (m_render != nullptr) {
        m_render->workerChanged();
      }
    }
    if (themePreference() != ThemeChoice::System) {
      setThemePreference(ThemeChoice::System);
      applyThemePreference(ThemeChoice::System);
    }
    // At the next start, as when they are chosen.
    saveInterfaceSize(kDefaultInterfaceSize);
    saveTextSize(kDefaultUiSize);
    saveIconSize(kDefaultUiSize);
    saveFontFamily(QString());
    clearLayoutPreference();
    QuickAccessSettings::saveVisible(true);
    saveMessageBandHints(true); // mitcad#4535: every window's band follows
    saveSelectionCardFields(SelectionCardFields()); // mitcad#4624: every window's selection card follows
    BoostSettings::saveVisible(true);
    DiscordSettings::saveVisible(true);
    if (MenuBarSettings::offered()) {
      MenuBarSettings::saveShown(true);
    }
#if defined(Q_OS_MACOS) && !defined(MITCAD_MAC_UI)
    DocumentFrame::setWindowMenuBarShown(false);
#endif
    // No choice saved: the default (Rows, mitcad#2144) applies, and a later
    // default too.
    clearBrowserBackground();
    saveBrowserRowsShare(kDefaultBrowserRowsShare);
    // The Browser rows' controls where they always were (mitcad#2223).
    setBrowserActivatePlace(BrowserControlPlace::Classic);
    setBrowserEyePlace(BrowserControlPlace::Classic);
    // The timeline as the strip at the bottom (mitcad#2427).
    setTimelinePresentation(TimelinePresentation::Strip);
    // The Browser rows as they always were (mitcad#2513).
    setBrowserRowSpacing(BrowserRowSpacing::Standard);
    // The History list's rows as they always were (mitcad#4121).
    setHistoryRowSpacing(BrowserRowSpacing::Standard);
    // A sketch's work steps in the timeline's place (mitcad#5214).
    setSketchStepsPlace(SketchStepsPlace::InPlace);
    // No highlight of the active component's row (mitcad#2618).
    setBrowserHighlightActive(false);
    // The design policy's badges in the Browser (mitcad#4042).
    setBrowserShowDesignPolicy(false);
    // The Default component colors (mitcad#3134); Custom's colours stay for
    // the next time Custom is chosen.
    {
      ComponentColorsChoice colors = savedComponentColors();
      colors.palette = ComponentPalette::Default;
      saveComponentColors(colors);
    }
    drawings::saveCornerDots(drawings::CornerDots());
    drawings::saveClassicDraftSelection(false); // MitCad's click rule (mitcad#4739)
    // The drafting areas on the theme's backgrounds, the paper white
    // (mitcad#5227): every open drawing follows.
    drawings::saveDraftBackgrounds(drawings::DraftBackgrounds());
    // Warnings at cursor off, 1000 ms, Auto (mitcad#4510).
    savePointerWarnings(PointerWarnings());
    saveSmallCircles(SmallCircles::Adaptive);
    saveOriginDisplay(OriginDisplay());
    // The origin planes' built-in labels (mitcad#3284).
    saveOriginPlaneNames(OriginPlaneNames());
    // 75 %, every window's transparent bodies drawn with it (mitcad#3250).
    saveTransparency(kDefaultTransparency);
    // The system's pointer in every window's view (mitcad#3368).
    saveHighContrastPointer(false);
    // The system's arrow in a sketch being edited and in a sketch tool,
    // in every window's view (mitcad#3911, off by default since
    // mitcad#4442).
    saveSketchPenPointer(false);
    saveSketchPrecisionCross(false);
    // Normal Dashes in every window's hidden-edge styles (mitcad#3313).
    saveHiddenEdgeStyle(HiddenEdgeStyle::NormalDashes);
    // Auto anti-aliasing in every window's view (mitcad#5002).
    saveViewportAntialiasing(ViewportAntialiasing::Auto);
    // The Edge role's colour and Thin for every window's bodies' edges
    // (mitcad#3839), the appearances' colours in the wireframe styles again
    // (Ignore body appearances in wireframe styles off, mitcad#5819).
    saveBodyEdgeLook(BodyEdgeLook());
    // The DatumPlane fill and the DatumAxis outline for every window's
    // planes (mitcad#4680).
    savePlaneColor(std::nullopt);
    // 75 % in the dark theme, every window's view lit with it (mitcad#3285).
    saveDarkShadedBrightness(kDefaultDarkShadedBrightness);
    // The balanced Light sources, every window's view lit with them
    // (mitcad#4698).
    saveViewLighting(ViewLighting::defaults());
    // No screen calibrated: Zoom to Scale takes the system's sizes
    // (mitcad#5164).
    saveScreenCalibrations(ScreenCalibrations());
  }

  if (resets("cache")) {
    CacheSettings().save();
  }

  if (resets("cloud")) {
    // Known brokers keep their answers and sign-ins (their own Sign Out and
    // Forget).
    RemoteSettings().save();
    VersionSettings().save();
  }

  // MitCad Cloud (mitcad#2322) is the person's connection, not a setting
  // with a default: Restore Defaults leaves it on or off as it is.

  if (resets("updates")) {
    UpdateSettings updates = UpdateSettings::load();
    const UpdateSettings defaults{};
    updates.automatic = defaults.automatic;
    updates.channel = defaults.channel;
    updates.save();
  }

  if (resets("print")) {
    // The slicer only: Send to Slicer's own choices stay its.
    PrintSettings print = PrintSettings::load();
    print.slicer = Slicer();
    print.folderOnly = false;
    print.save();
  }

  if (resets("diagnostics") && DebugLog::settingOn()) {
    // Off, as the switch turned off does; a log this run was started with
    // (--debug-log) stays the run's.
    DebugLog::setSettingOn(false);
    DebugLog::instance().stop();
  }

  if (resets("textures")) {
    // The browser's resolution is Edit Appearances' own.
    TextureSettings textures = TextureSettings::load();
    const TextureSettings defaults{};
    textures.folders = defaults.folders;
    textures.allowNetwork = defaults.allowNetwork;
    textures.save();
  }

  if (resets("agents")) {
    mcp::saveAgentFolders({});
    const agent::ChatSettings before = agent::ChatSettings::load();
    const agent::ChatSettings chat{};
    chat.save();
    agent::resetAgentConnections();
    if (chat.agent != before.agent) {
      emit agent::ChatNotifier::instance().agentChosen(chat.agent);
    }
    emit agent::ChatNotifier::instance().apiSettingsChanged();
    saveAgentsMayResolveComments(false);
  }

  if (resets("fonts")) {
    sketch::saveFontFolders({});
  }

  if (resets("sketch")) {
    sketch::resetScaleToFirstDimension();
    sketch::saveClickAddsToSelection(false);
    sketch::saveEscLeavesUnchangedSketch(false);
    sketch::saveShowProfilesOnOpen(true);
    sketch::resetProjectFaceOnCreate();
    sketch::saveUsedSketchHiding(sketch::UsedSketchHiding::All); // mitcad#2393, mitcad#3414
    sketch::saveFitOnEdit(false); // mitcad#3214
    sketch::saveFitZoom(sketch::kDefaultFitZoom);
    sketch::resetLookAtOnOpen(); // mitcad#5163
    sketch::saveCircleDimension(sketch::CircleDimension::Auto); // mitcad#3213
    saveConstrainedCurveLook(ConstrainedCurveLook());           // automatic (mitcad#3201)
    saveProjectedLineWidth(ProjectedLineWidth::Thin);           // mitcad#4536
    sketch::saveFadeBodiesPercent(sketch::kDefaultFadeBodies); // mitcad#3236
    sketch::saveShowViewportSize(false); // mitcad#3234
    sketch::resetHidePlanesWhileSketching(); // mitcad#3315
    sketch::saveShowSketchPoints(false);     // mitcad#3625
    sketch::saveShowCenterPoints(true);      // mitcad#4705
    sketch::saveShowAutoselectAfterSketching(true); // mitcad#3797
    sketch::saveLinkProjectionsByDefault(true);     // mitcad#3836
    sketch::resetAddConstraintsWhileDrawing();      // mitcad#4341
    saveProfileFillLook(ProfileFillLook());         // the role's colour at 40 % (mitcad#4496)
    sketch::saveKeepSelectionAfterConstraint(true); // mitcad#4537
    saveConstructionCurveColor(std::nullopt);       // the SketchConstruction orange (mitcad#4680)
    sketch::saveHintPauseKey(sketch::HintPauseKey::AltOrShift); // mitcad#4771
    sketch::saveSnapToAlignmentGuides(true);                    // mitcad#5755
    sketch::saveDarkValueFields(false);                         // mitcad#5162
    sketch::resetValueFieldCharacters(); // as wide as always (mitcad#5161)
    sketch::saveHideFinishedConstruction(false); // mitcad#5841
  }

  if (resets("suppliers")) {
    ShopSettings::reset();
  }

  if (resets("assembly")) {
    saveJointHolderPreference(JointHolderChoice::Ask);
    // The Browser's rows as they are on a switch of the active component
    // (mitcad#3417).
    setComponentActivationAction(ComponentActivationAction::None);
    // A linked component's row with its Activate radio button disabled
    // (mitcad#3617).
    setBrowserLinkedRowEditInPlace(false);
  }

  // MitCad links (mitcad#2403): opened, and asked about first.
  if (resets("links")) {
    links::setCloudLinksOn(true);
    links::setCloudLinksAsk(true);
    // The start's question about where links open (mitcad#2450).
    links::setSchemeAsk(true);
  }

  qDebug().noquote() << QStringLiteral("Preferences: restore defaults, %1: %2")
                            .arg(all ? QStringLiteral("all settings") : QStringLiteral("current group"),
                                 pages.join(QStringLiteral(", ")));
}

} // namespace mitcad
