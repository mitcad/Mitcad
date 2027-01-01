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
// in the keychain, chat histories and what a chat allowed always. So do
// three lists the pages show: the saved panel layouts on Appearance, and on
// Assembly the folders searched for missing files and the circuit boards'
// 3D model folders (mitcad#6407).

#include "ViewController.hpp"

#include <QDebug>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QTemporaryDir>
#include <QtLogging>

#include "../DocumentFrame.hpp"
#include "../notebook/NotebookSharing.hpp"
#include "../agent/ChatSettings.hpp"
#include "../browser/ActivateQuestion.hpp"
#include "../commands/JointNaming.hpp"
#include "../browser/BrowserBackground.hpp"
#include "../cloud/CloudLinkData.hpp"
#include "../cloud/LinkScheme.hpp"
#include "../browser/BrowserPreferences.hpp"
#include "../framework/ExtrudeStartPreference.hpp"
#include "../framework/DefaultDistance.hpp"
#include "../framework/DesignSwitch.hpp"
#include "../framework/DocumentSession.hpp"
#include "../browser/JointHolderQuestion.hpp"
#include "../browser/GroundedWarning.hpp"
#include "../drawings/DrawingPreferences.hpp"
#include "../drawings/DraftSelection.hpp"
#include "../drawings/DraftBackground.hpp"
#include "../files/Print3d.hpp"
#include "../files/NewDesignMaterial.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/AppTheme.hpp"
#include "../framework/ChoiceDropDowns.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/ToolVariants.hpp" // mitcad#5804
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
#include "../framework/RibbonLabels.hpp"
#include "../framework/UiSizes.hpp"
#include "../library/SupplierShops.hpp"
#include "../materials/TextureSource.hpp"
#include "../mcp/AgentFolders.hpp"
#include "../print/MaterialProperties.hpp"
#include "../render/RenderDevice.hpp"
#include "../render/RenderMode.hpp"
#include "../render/RenderWorkerChoice.hpp"
#include "../simulate/SimulationPreferences.hpp"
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
#include "FrameRateLine.hpp"
#include "VersionWatermark.hpp"
#include "../framework/MessageBandHints.hpp"
#include "../framework/MessageBandTime.hpp"
#include "../framework/SelectionCardFields.hpp"
#include "../framework/Command.hpp"
#include "PreferencePages.hpp"
#include "QuickSnapshot.hpp"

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
               "places, saved panel layouts, the folders searched for missing files, circuit boards' "
               "3D model folders, API keys, chat histories, and keyboard shortcuts, which Keyboard "
               "Shortcuts resets on its own.");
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
  // A setting of the forms that view/PreferencePages places goes back with
  // the page that shows its row now (mitcad#5812), named by the row's key.
  // `others` names the other rows of the same page that the same reset puts
  // back: the unit test preference_restore_rows reads these names here, and
  // fails for a row of the placement table that no reset names (mitcad#6407).
  const auto resetsRow = [&pages](const char* key, auto... others) {
    (static_cast<void>(others), ...);
    return pages.contains(preferencePageOfRow(QLatin1String(key)));
  };
  const ViewSettings fresh = ViewSettings::defaults();

  if (resetsRow("preferencesLanguage")) {
    setLanguagePreference(QString()); // Automatic
  }
  {
    // The general settings of the pages reset, each row's own.
    const GeneralSettings before = GeneralSettings::load();
    const GeneralSettings defaults{};
    GeneralSettings general = before;
    bool any = false;
    const auto reset = [&any, &resetsRow](const char* key, auto& value, const auto& wanted) {
      if (resetsRow(key)) {
        value = wanted;
        any = true;
      }
    };
    reset("text:&Save recovery data every", general.autosave, defaults.autosave);
    reset("text:&Save recovery data every", general.autosaveMinutes, defaults.autosaveMinutes);
    reset("importTolerance", general.importTolerance, defaults.importTolerance);
    reset("newDesignUnits", general.newDesignUnits, defaults.newDesignUnits);
    reset("preferencesSketchLengthDecimals", general.newDesignSketchLengthDecimals,
          defaults.newDesignSketchLengthDecimals);
    reset("temperatureUnit", general.temperatureUnit, defaults.temperatureUnit);
    reset("openInCurrentWindow", general.openInCurrentWindow, defaults.openInCurrentWindow);
    reset("openDesignsIn", general.openDesignsIn, defaults.openDesignsIn);
    reset("quitOnLastClose", general.quitOnLastClose, defaults.quitOnLastClose);
    reset("lockDesigns", general.lockDesigns, defaults.lockDesigns);
    reset("idleMinutes", general.idleMinutes, defaults.idleMinutes);
    reset("newDesignSave", general.newDesignSave, defaults.newDesignSave);
    // Name of a new design: none; Save new designs at once in: off, no
    // folder (mitcad#8218).
    reset("newDesignName", general.newDesignName, defaults.newDesignName);
    reset("saveNewDesigns", general.saveNewDesigns, defaults.saveNewDesigns);
    reset("saveNewDesigns", general.newDesignFolder, defaults.newDesignFolder);
    // Follow the initial folder (mitcad#7912): off.
    reset("followInitialFolder", general.followInitialFolder, defaults.followInitialFolder);
    reset("newDesignPreset", general.newDesignPreset, defaults.newDesignPreset);
    // Ground first component (mitcad#6033), beside the preset (mitcad#6108).
    reset("groundFirstComponent", general.groundFirstComponent, defaults.groundFirstComponent);
    // Default material (mitcad#6570): Steel.
    reset("newDesignMaterial", general.newDesignMaterial, defaults.newDesignMaterial);
    reset("preferencesStartAction", general.startAction, defaults.startAction);
    reset("preferencesShowSplash", general.showSplash, defaults.showSplash);
    // Warn after dragging a component (mitcad#6028), on Assembly's page.
    reset("warnAfterDrag", general.warnAfterDrag, defaults.warnAfterDrag);
    if (any) {
      general.save();
      if (general.temperatureUnit != before.temperatureUnit) {
        applyTemperaturePreference();
      }
      // Ground first component off again (mitcad#6033).
      const bool groundFirstChanged = general.groundFirstComponent != before.groundFirstComponent;
      if (groundFirstChanged) {
        applyGroundFirstComponent();
      }
      if (generalChanged) {
        generalChanged();
      }
      if (newDesignUnitsChanged && (general.newDesignUnits != before.newDesignUnits || groundFirstChanged)) {
        newDesignUnitsChanged();
      }
      if (general.newDesignMaterial != before.newDesignMaterial) {
        emit NewDesignMaterialNotifier::instance().changed(); // mitcad#6570
      }
    }
  }
  if (resetsRow("designSwitchOrder")) {
    saveDesignSwitchOrder(designSwitchOrderRecent()); // read at the next Ctrl+Tab
  }
  if (resetsRow("preferencesQuickSnapshotFormat")) {
    setQuickSnapshotFormat(QStringLiteral("png")); // read at the next Quick Snapshot
  }
  if (resetsRow("askActivateComponent")) {
    resetAskToActivateComponent();
  }
  if (resetsRow("viewClickAddsToSelection")) {
    saveViewClickAddsToSelection(false); // mitcad#3242
  }
  if (resetsRow("showVersionInView")) {
    setVersionWatermarkShown(true);
  }
  if (resetsRow("browserConsumeSketches")) {
    setBrowserConsumeSketches(false);
  }
  if (resetsRow("browserSketchButtons", "browserSketchButtonClick")) {
    // No sketch buttons on feature rows, a double-click opening (mitcad#3199).
    setBrowserSketchButtons(false);
    setBrowserSketchButtonClick(SketchButtonClick::Double);
  }
  if (resetsRow("browserSketchButtonEyes")) {
    setBrowserSketchButtonEyes(false); // mitcad#7398
  }
  if (resetsRow("preferencesExtrudeStart")) {
    saveExtrudeStart(NewFeatureOperation::Automatic);
  }
  if (resetsRow("preferencesDefaultDistance")) {
    saveDefaultDistance(0.0, QStringLiteral("mm")); // Off (mitcad#3245)
  }
  if (resetsRow("sortMenus")) {
    saveSortMenus(false); // the layout's order (mitcad#3260)
  }
  if (resetsRow("ctrlHidesPreview")) {
    saveCtrlHidesPreview(true); // Ctrl held hides the preview (mitcad#4357)
  }
#ifdef MITCAD_MACOS_NATIVE_UI
  if (resetsRow("nativeMacInterface")) {
    setNativeUiPreference(false);
  }
#endif

  // The view settings' keys reset: only they are saved, and every open
  // window takes them (mitcad#4454).
  ViewSettings::Keys viewKeys = 0u;
  if (resets("navigation")) {
    m_settings.navigation = fresh.navigation;
    viewKeys |= ViewSettings::KeyNavigation;
  }
  const bool navigationBarWas = m_settings.navigationBar;
  if (resetsRow("preferencesCamera")) {
    viewKeys |= ViewSettings::KeyProjection | ViewSettings::KeySketchesThroughBodies |
                ViewSettings::KeySelectionThroughBodies;
    if (m_settings.anaglyph && m_settings.perspective && !fresh.perspective) {
      // Orthographic ends Anaglyph 3D, as View › Camera does (mitcad#1449).
      m_settings.anaglyph = false;
      viewKeys |= ViewSettings::KeyAnaglyph;
    }
    m_settings.perspective = fresh.perspective;
    m_settings.orthographicFaces = fresh.orthographicFaces; // mitcad#2473
    m_settings.sketchesThroughBodies = fresh.sketchesThroughBodies; // mitcad#1931
    m_settings.selectionThroughBodies = fresh.selectionThroughBodies; // mitcad#1956
  }
  if (resetsRow("preferencesCubeProjection")) {
    viewKeys |= ViewSettings::KeyCubeProjection | ViewSettings::KeyCubeSize | ViewSettings::KeyCubeLabelHeight |
                ViewSettings::KeyCubeStyle;
    m_settings.cubeProjection = fresh.cubeProjection;
    m_settings.cubeSize = fresh.cubeSize; // mitcad#2071
    m_settings.cubeLabelHeight = fresh.cubeLabelHeight; // mitcad#3131
    m_settings.cubeStyle = fresh.cubeStyle; // mitcad#4774
    saveCubePlace(CubePlace{}); // mitcad#3347: the upper right corner, every view follows
  }
  if (resetsRow("preferencesOrientationCube")) {
    viewKeys |= ViewSettings::KeyOrientationCube; // mitcad#5428
    m_settings.orientationCube = fresh.orientationCube; // shown again
  }
  if (resetsRow("preferencesFocalLength", "preferencesFocalLengthSlider", "preferencesAnaglyphFocalLength",
                "preferencesAnaglyphFocalLengthSlider")) {
    viewKeys |= ViewSettings::KeyFocalLengths;
    m_settings.focalLength = fresh.focalLength;
    m_settings.anaglyphFocalLength = fresh.anaglyphFocalLength;
  }
  if (resetsRow("preferencesStereoDepth", "preferencesStereoConvergence")) {
    viewKeys |= ViewSettings::KeyStereo;
    m_settings.stereoDepth = fresh.stereoDepth;
    m_settings.stereoConvergence = fresh.stereoConvergence;
  }
  if (resetsRow("preferencesBackground", "text:Custom top:", "text:Custom bottom:")) {
    viewKeys |= ViewSettings::KeyBackground;
    m_settings.background = fresh.background;
    m_settings.top = fresh.top;
    m_settings.bottom = fresh.bottom;
  }
  if (resetsRow("ghostInactive")) {
    viewKeys |= ViewSettings::KeyGhostInactive;
    m_settings.ghostInactive = fresh.ghostInactive;
  }
  if (resetsRow("inactiveOpacity")) {
    viewKeys |= ViewSettings::KeyInactiveOpacity; // mitcad#8085
    m_settings.inactiveOpacity = fresh.inactiveOpacity;
  }
  if (resetsRow("activePickPriority")) {
    viewKeys |= ViewSettings::KeyActivePickPriority;
    m_settings.activePickPriority = fresh.activePickPriority;
  }
  if (resetsRow("navigationBar")) {
    viewKeys |= ViewSettings::KeyNavigationBar;
    m_settings.navigationBar = fresh.navigationBar;
  }
  if (resetsRow("preferencesCompactView")) {
    saveCompactView(false); // mitcad#3093: every window's Floating layout follows
  }
  if (viewKeys != 0u) {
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

  // The settings Display held before mitcad#5812, each with the page of
  // its row now.
  if (resetsRow("selectionColor", "selectedLineWidth", "selectedFaceColor")) {
    saveSelectionLook(SelectionLook()); // Selection color, Selected line width and face color
  }
  if (resetsRow("hoverColor")) {
    saveHoverColor(defaultHoverColor()); // mitcad#3270
  }
  if (resetsRow("renderDevice") && render::renderDeviceChoice() != QLatin1String("auto")) {
    render::setRenderDeviceChoice(QStringLiteral("auto"));
    if (m_render != nullptr) {
      m_render->deviceChanged();
    }
  }
  if (resetsRow("renderWorker") && !render::pickedWorker().isEmpty()) {
    render::setPickedWorker(QString()); // the shipped worker
    if (m_render != nullptr) {
      m_render->workerChanged();
    }
  }
  if (resetsRow("preferencesTheme") && themePreference() != ThemeChoice::System) {
    setThemePreference(ThemeChoice::System);
    applyThemePreference(ThemeChoice::System);
  }
  // At the next start, as when they are chosen.
  if (resetsRow("preferencesInterfaceSize")) {
    saveInterfaceSize(kDefaultInterfaceSize);
  }
  if (resetsRow("preferencesTextSize", "preferencesIconSize")) {
    saveTextSize(kDefaultUiSize);
    saveIconSize(kDefaultUiSize);
  }
  if (resetsRow("preferencesPanelIconSame", "preferencesPanelIconSize")) {
    savePanelIconSize(kPanelIconSizeUnset); // Icon size's again (mitcad#7665)
  }
  if (resetsRow("preferencesSystemFont", "preferencesFontFamily")) {
    saveFontFamily(QString());
  }
  if (resetsRow("layout")) {
    clearLayoutPreference();
  }
  if (resetsRow("quickAccessVisible")) {
    QuickAccessSettings::saveVisible(true);
  }
  if (resetsRow("ribbonLabels")) {
    saveRibbonLabels(defaultRibbonLabels()); // every window's toolbar follows
  }
  if (resetsRow("messageBandHints")) {
    saveMessageBandHints(true); // mitcad#4535: every window's band follows
  }
  if (resetsRow("messageBandTime")) {
    saveMessageBandTime(MessageBandTime::Standard); // mitcad#6253: 6 s, every window's band follows
  }
  if (resetsRow("selectionCardFields")) {
    saveSelectionCardFields(SelectionCardFields()); // mitcad#4624: every window's selection card follows
  }
  if (resetsRow("boostVisible")) {
    BoostSettings::saveVisible(true);
  }
  if (resetsRow("discordVisible")) {
    DiscordSettings::saveVisible(true);
  }
  if (resetsRow("menuBarVisible") && MenuBarSettings::offered()) {
    MenuBarSettings::saveShown(true);
  }
#if defined(Q_OS_MACOS) && !defined(MITCAD_MAC_UI)
  if (resetsRow("windowMenuBarVisible")) {
    DocumentFrame::setWindowMenuBarShown(false);
  }
#endif
  if (resetsRow("browserBackground", "browserRowsShare")) {
    // No choice saved: the default (Rows, mitcad#2144) applies, and a later
    // default too.
    clearBrowserBackground();
    saveBrowserRowsShare(kDefaultBrowserRowsShare);
  }
  if (resetsRow("browserActivatePlace", "browserEyePlace")) {
    // The Browser rows' controls where they always were (mitcad#2223).
    setBrowserActivatePlace(BrowserControlPlace::Classic);
    setBrowserEyePlace(BrowserControlPlace::Classic);
  }
  if (resetsRow("timelinePresentation")) {
    // The timeline as the strip at the bottom (mitcad#2427).
    setTimelinePresentation(TimelinePresentation::Strip);
  }
  if (resetsRow("browserRowSpacing")) {
    // The Browser rows as they always were (mitcad#2513).
    setBrowserRowSpacing(BrowserRowSpacing::Standard);
  }
  if (resetsRow("historyRowSpacing")) {
    // The History list's rows as they always were (mitcad#4121).
    setHistoryRowSpacing(BrowserRowSpacing::Standard);
  }
  if (resetsRow("sketchStepsPlace")) {
    // A sketch's work steps in the timeline's place (mitcad#5214).
    setSketchStepsPlace(SketchStepsPlace::InPlace);
  }
  if (resetsRow("timelineDragOut")) {
    // The Timeline strip dragged out by its edge again (mitcad#6989).
    setTimelineDragOut(true);
  }
  if (resetsRow("browserHighlightActive")) {
    // No highlight of the active component's row (mitcad#2618).
    setBrowserHighlightActive(false);
  }
  if (resetsRow("browserShowDesignPolicy")) {
    // The design policy's badges in the Browser (mitcad#4042).
    setBrowserShowDesignPolicy(false);
  }
  if (resetsRow("componentPalette")) {
    // The Default component colors (mitcad#3134); Custom's colours stay for
    // the next time Custom is chosen.
    ComponentColorsChoice colors = savedComponentColors();
    colors.palette = ComponentPalette::Default;
    saveComponentColors(colors);
  }
  if (resetsRow("alwaysShowCorners", "cornerDotSize")) {
    drawings::saveCornerDots(drawings::CornerDots());
  }
  if (resetsRow("classicDraftSelection")) {
    drawings::saveClassicDraftSelection(false); // MitCad's click rule (mitcad#4739)
  }
  if (resetsRow("draftModelBackground", "draftPaper", "draftWorkspaceBackground")) {
    // The drafting areas on the theme's backgrounds, the paper white
    // (mitcad#5227): every open drawing follows.
    drawings::saveDraftBackgrounds(drawings::DraftBackgrounds());
  }
  if (resetsRow("drawingViewPreviews")) {
    drawings::saveViewPreviewsWhilePlacing(true); // every open drawing follows
  }
  if (resetsRow("extrudeDropDowns")) {
    // The command panels' options as icon buttons again (off by default),
    // the open panels' at once (mitcad#7660).
    saveChoiceDropDownsPreferred(false);
  }
  if (resetsRow("warningsAtCursor", "warningsAtCursorTime", "warningsAtCursorPosition")) {
    // Warnings at cursor off, 1000 ms, Auto (mitcad#4510).
    savePointerWarnings(PointerWarnings());
  }
  if (resetsRow("preferencesSmallCircles")) {
    saveSmallCircles(SmallCircles::Adaptive);
  }
  if (resetsRow("originSize")) {
    saveOriginDisplay(OriginDisplay());
    // The origin planes' built-in labels (mitcad#3284).
    saveOriginPlaneNames(OriginPlaneNames());
  }
  if (resetsRow("preferencesTransparency")) {
    // 75 %, every window's transparent bodies drawn with it (mitcad#3250).
    saveTransparency(kDefaultTransparency);
  }
  if (resetsRow("highContrastPointer")) {
    // The system's pointer in every window's view (mitcad#3368).
    saveHighContrastPointer(false);
  }
  // The system's arrow in a sketch being edited and in a sketch tool, in
  // every window's view (mitcad#3911, off by default since mitcad#4442).
  if (resetsRow("sketchPenPointer")) {
    saveSketchPenPointer(false);
  }
  if (resetsRow("sketchPrecisionCross")) {
    saveSketchPrecisionCross(false);
  }
  if (resetsRow("preferencesHiddenEdgeStyle")) {
    // Normal Dashes in every window's hidden-edge styles (mitcad#3313).
    saveHiddenEdgeStyle(HiddenEdgeStyle::NormalDashes);
  }
  if (resetsRow("preferencesViewportAntialiasing")) {
    // Auto anti-aliasing in every window's view (mitcad#5002).
    saveViewportAntialiasing(ViewportAntialiasing::Auto);
  }
  if (resetsRow("simulationGpu")) {
    simulate::setGpuAllowed(true); // the next solve follows it (mitcad#3282)
  }
  if (resetsRow("simulationGlyphs")) {
    simulate::setGlyphStyle(simulate::GlyphStyle::Lines); // in every window (mitcad#6728)
  }
  if (resetsRow("bodyEdgeColor", "preferencesBodyEdgeWidth", "preferencesBodyEdgeIgnoreAppearances")) {
    // The Edge role's colour and Thin for every window's bodies' edges
    // (mitcad#3839), the appearances' colours in the wireframe styles again
    // (Ignore body appearances in wireframe styles off, mitcad#5819).
    saveBodyEdgeLook(BodyEdgeLook());
  }
  if (resetsRow("planeColor")) {
    // The DatumPlane fill and the DatumAxis outline for every window's
    // planes (mitcad#4680).
    savePlaneColor(std::nullopt);
  }
  if (resetsRow("preferencesDarkBrightness")) {
    // 75 % in the dark theme, every window's view lit with it (mitcad#3285).
    saveDarkShadedBrightness(kDefaultDarkShadedBrightness);
  }
  if (resetsRow("preferencesLightSources")) {
    // The balanced Light sources, every window's view lit with them
    // (mitcad#4698).
    saveViewLighting(ViewLighting::defaults());
  }
  if (resetsRow("screenCalibration")) {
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
  if (resets("diagnostics")) {
    setFrameRateShown(false); // mitcad#7962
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
    agent::saveSharesWhatIWrite(false);
  }

  if (resets("fonts")) {
    sketch::saveFontFolders({});
  }

  // Sketch's settings, each with its row (mitcad#6407).
  if (resetsRow("scaleToFirstDimension")) {
    sketch::resetScaleToFirstDimension();
  }
  if (resetsRow("clickAddsToSelection")) {
    sketch::saveClickAddsToSelection(false);
  }
  if (resetsRow("escLeavesUnchangedSketch")) {
    sketch::saveEscLeavesUnchangedSketch(false);
  }
  if (resetsRow("showProfilesOnOpen")) {
    sketch::saveShowProfilesOnOpen(true);
  }
  if (resetsRow("projectFaceOnCreate")) {
    sketch::resetProjectFaceOnCreate();
  }
  if (resetsRow("hideUsedSketches")) {
    sketch::saveUsedSketchHiding(sketch::UsedSketchHiding::All); // mitcad#2393, mitcad#3414
  }
  if (resetsRow("fitOnSketchEdit")) {
    sketch::saveFitOnEdit(false); // mitcad#3214
  }
  if (resetsRow("fitOnSketchCreation")) {
    sketch::saveFitOnCreate(false); // mitcad#8197
  }
  if (resetsRow("sketchFitZoom")) {
    sketch::saveFitZoom(sketch::kDefaultFitZoom);
  }
  if (resetsRow("lookAtSketchOnOpen")) {
    sketch::resetLookAtOnOpen(); // mitcad#5163
  }
  if (resetsRow("sketchCircleDimension")) {
    sketch::saveCircleDimension(sketch::CircleDimension::Auto); // mitcad#3213
  }
  if (resetsRow("constrainedCustomStyle", "constrainedColor", "constrainedLineWidth")) {
    saveConstrainedCurveLook(ConstrainedCurveLook()); // automatic (mitcad#3201)
  }
  if (resetsRow("projectedLineWidth")) {
    saveProjectedLineWidth(ProjectedLineWidth::Thin); // mitcad#4536
  }
  if (resetsRow("sketchFadeBodies")) {
    sketch::saveFadeBodiesPercent(sketch::kDefaultFadeBodies); // mitcad#3236
  }
  if (resetsRow("showViewportSize")) {
    sketch::saveShowViewportSize(false); // mitcad#3234
  }
  if (resetsRow("hidePlanesWhileSketching")) {
    sketch::resetHidePlanesWhileSketching(); // mitcad#3315
  }
  if (resetsRow("showSketchPoints")) {
    sketch::saveShowSketchPoints(false); // mitcad#3625
  }
  if (resetsRow("showCenterPoints")) {
    sketch::saveShowCenterPoints(true); // mitcad#4705
  }
  if (resetsRow("showAutoselectAfterSketching")) {
    sketch::saveShowAutoselectAfterSketching(true); // mitcad#3797
  }
  if (resetsRow("linkProjectedGeometry")) {
    sketch::saveLinkProjectionsByDefault(true); // mitcad#3836
  }
  if (resetsRow("addConstraintsWhileDrawing")) {
    sketch::resetAddConstraintsWhileDrawing(); // mitcad#4341
  }
  if (resetsRow("profileFillColor", "profileFillOpacity")) {
    saveProfileFillLook(ProfileFillLook()); // the role's colour at 40 % (mitcad#4496)
  }
  if (resetsRow("keepSelectionAfterConstraint")) {
    sketch::saveKeepSelectionAfterConstraint(true); // mitcad#4537
  }
  if (resetsRow("constructionColor")) {
    saveConstructionCurveColor(std::nullopt); // the SketchConstruction orange (mitcad#4680)
  }
  if (resetsRow("sketchHintPauseKey")) {
    sketch::saveHintPauseKey(sketch::HintPauseKey::AltOrShift); // mitcad#4771
  }
  if (resetsRow("sketchSnapToAlignmentGuides")) {
    sketch::saveSnapToAlignmentGuides(true); // mitcad#5755
  }
  if (resetsRow("darkValueFields")) {
    sketch::saveDarkValueFields(false); // mitcad#5162
  }
  if (resetsRow("sketchValueFieldCharacters")) {
    sketch::resetValueFieldCharacters(); // as wide as always (mitcad#5161)
  }
  if (resetsRow("hideFinishedConstruction")) {
    sketch::saveHideFinishedConstruction(false); // mitcad#5841
  }
  // From the Sketch Palette (mitcad#5804): Dimension text shows values, and
  // the tool families' variants are neither remembered nor shared.
  if (resetsRow("sketchDimensionText")) {
    sketch::saveDimensionText(sketch::DimensionTextChoice::Value);
  }
  if (resetsRow("sketchRememberVariants")) {
    ToolVariants::instance().setRemember(false);
  }
  if (resetsRow("sketchShareVariants")) {
    ToolVariants::instance().setSync(false);
  }
  if (resetsRow("projectBodyReferencesAsConstruction")) {
    sketch::saveProjectBodyReferencesAsConstruction(false); // mitcad#5897, tells the palettes
  }
  {
    // How new designs' sketch lengths and angles are shown (mitcad#3618).
    const SketchNumberSettings before = SketchNumberSettings::load();
    const SketchNumberSettings defaults{};
    SketchNumberSettings numbers = before;
    if (resetsRow("preferencesTrimSketchLengths")) {
      numbers.lengthTrim = defaults.lengthTrim;
    }
    if (resetsRow("preferencesSketchAngleDecimals")) {
      numbers.angleDecimals = defaults.angleDecimals;
    }
    if (resetsRow("preferencesTrimSketchAngles")) {
      numbers.angleTrim = defaults.angleTrim;
    }
    if (numbers != before) {
      numbers.save();
    }
  }

  if (resets("suppliers")) {
    ShopSettings::reset();
  }

  // Assembly's settings, each with its row. The folders searched for missing
  // files and the circuit boards' 3D model folders are this computer's paths,
  // not settings with a default: they stay, and the question says so.
  if (resetsRow("preferencesJointComponent")) {
    saveJointHolderPreference(JointHolderChoice::Ask);
  }
  if (resetsRow("preferencesKindNaming")) {
    // Joints and motion links not named after their type (mitcad#5485),
    // read by the next Joint and Motion Link.
    for (const KindNaming which : {KindNaming::Joints, KindNaming::MotionLinks}) {
      setNamesByType(which, false);
      setNamesFollowType(which, false);
    }
  }
  if (resetsRow("preferencesComponentActivationAction")) {
    // The Browser's rows as they are on a switch of the active component
    // (mitcad#3417).
    setComponentActivationAction(ComponentActivationAction::None);
  }
  if (resetsRow("preferencesLinkedRowEditInPlace", "preferencesLinkedRowAndGroundedRow")) {
    // A linked component's row with its Activate radio button disabled
    // (mitcad#3617).
    setBrowserLinkedRowEditInPlace(false);
  }
  if (resetsRow("preferencesWarnNoGroundedComponent")) {
    // No warning at open about a design without a grounded component
    // (mitcad#6027).
    setWarnNoGroundedComponent(false);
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
