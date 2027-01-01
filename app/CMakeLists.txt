# SPDX-License-Identifier: MIT
# PrintSupport: File › Print… (mitcad#1089), its printer and print dialog.
find_package(Qt6 REQUIRED COMPONENTS Svg Network PrintSupport)

# Scheduling/activity support also serves the windowless render worker and
# CLI. Keep it independent of the QWidget-based native chrome.
if(APPLE)
  add_library(mitcad_mac_work STATIC platform/MacChrome.hpp platform/macos/MacWork.mm)
  target_include_directories(mitcad_mac_work PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
  target_link_libraries(mitcad_mac_work PUBLIC Qt6::Gui PRIVATE TKernel "-framework Foundation" mitcad_warnings)
  set_source_files_properties(platform/macos/MacWork.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
endif()

qt_add_executable(mitcad
  main.cpp
  MainWindow.cpp
  MainWindow.hpp
  DragPreviewTurn.hpp
  OcctViewer.cpp
  OcctViewer.hpp
  LayoutGrid.cpp
  LayoutGrid.hpp
  PickContext.cpp
  PickContext.hpp
  # The browser, the timeline and the parameters dialog (U3).
  browser/BrowserController.cpp
  browser/BrowserController.hpp
  browser/BrowserPanel.cpp
  browser/BrowserPanel.hpp
  # The Browser's background in the Floating layout (mitcad#419).
  browser/BrowserBackground.cpp
  browser/BrowserBackground.hpp
  # Show used sketches under their features (mitcad#1699).
  browser/BrowserPreferences.cpp
  browser/BrowserPreferences.hpp
  # The Browser's and the timeline's folds kept (mitcad#6572).
  browser/DesignFolds.cpp
  browser/DesignFolds.hpp
  browser/MainWindowDesignFolds.cpp
  browser/DocumentHost.hpp
  browser/DocumentSnapshot.cpp
  browser/DocumentSnapshot.hpp
  browser/AppearanceDialog.cpp
  browser/AppearanceDialog.hpp
  # Find in Design (mitcad#350).
  browser/FindDialog.cpp
  browser/FindDialog.hpp
  browser/FindInDesign.cpp
  browser/FindInDesign.hpp
  browser/ParametersDialog.cpp
  browser/ParametersDialog.hpp
  # Property sets of components, occurrences and bodies (mitcad#496).
  browser/PropertySetsDialog.cpp
  browser/PropertySetsDialog.hpp
  # Property forms that fill in typed properties (mitcad#3247).
  browser/PropertyFormsDialog.cpp
  browser/PropertyFormsDialog.hpp
  # Design policy of components (mitcad#220).
  browser/PolicyDialog.cpp
  browser/PolicyDialog.hpp
  browser/ReorientDialog.cpp
  browser/ReorientDialog.hpp
  # Replace Component (mitcad#2640).
  browser/ReplaceComponentDialog.cpp
  browser/ReplaceComponentDialog.hpp
  # Convert to Features: a placed library part to its own features (mitcad#1815).
  browser/ConvertToFeatures.cpp
  browser/ConvertToFeatures.hpp
  # Discard History: a component's bodies without their features (mitcad#3720).
  browser/DiscardHistory.cpp
  browser/DiscardHistory.hpp
  # File > Design Properties: the design's summary and statistics (mitcad#1088).
  browser/DesignPropertiesDialog.cpp
  browser/DesignPropertiesDialog.hpp
  # Optimize Design: the design's unused resources removed (mitcad#5143).
  browser/OptimizeDesignDialog.cpp
  browser/OptimizeDesignDialog.hpp
  browser/ComponentColors.hpp
  browser/TimelineWidget.cpp
  browser/TimelineWidget.hpp
  browser/TimelineSearch.cpp
  browser/TimelineSearch.hpp
  # The command framework (COMMANDS.md).
  framework/Appearances.cpp
  framework/Appearances.hpp
  # Preferences' Theme: System, Light or Dark (mitcad#1330).
  framework/AppTheme.cpp
  framework/AppTheme.hpp
  framework/AutoselectPanel.cpp
  framework/AutoselectPanel.hpp
  framework/ChromeStyle.cpp
  framework/ChromeStyle.hpp
  # Restarting the application (mitcad#419: the layout preference).
  framework/Restart.cpp
  framework/Restart.hpp
  framework/Command.cpp
  framework/Command.hpp
  framework/CommandItemText.cpp
  framework/CommandPresenter.hpp
  framework/CommandMessage.cpp
  framework/CommandMessage.hpp
  framework/CommandPanel.cpp
  framework/CommandPanelTabs.cpp
  framework/PanelTabRail.cpp
  framework/PanelTabRail.hpp
  framework/TabCaption.hpp
  framework/CommandPanel.hpp
  # The panel's searchable choice drop-downs, also the Make card's (mitcad#1239).
  framework/PickerComboBox.cpp
  framework/PickerComboBox.hpp
  # An inspection's answer as rows of names and values (mitcad#1010).
  framework/ResultRows.cpp
  framework/ResultRows.hpp
  framework/CutTargetsPanel.cpp
  framework/CutTargetsPanel.hpp
  framework/ShownTargets.cpp
  framework/ShownTargets.hpp
  framework/CommandRegistry.cpp
  framework/CommandRegistry.hpp
  framework/CommandSearch.cpp
  framework/CommandSearch.hpp
  framework/CommandSession.cpp
  framework/CommandSession.hpp
  framework/DocumentSession.cpp
  framework/DocumentSession.hpp
  framework/KeptAnswers.hpp
  framework/DesktopEntry.cpp
  framework/DesktopEntry.hpp
  framework/Diagnostics.hpp
  framework/EventFilterGuard.hpp
  framework/Icons.cpp
  framework/Icons.hpp
  framework/Json.hpp
  framework/ManipulatorOverlay.cpp
  framework/ManipulatorOverlay.hpp
  framework/MissingInputs.cpp
  framework/MissingInputs.hpp
  framework/ModelShapes.cpp
  framework/ModelShapes.hpp
  framework/SettingsFullScreen.cpp
  framework/SettingsFullScreen.hpp
  framework/SettingsWindow.cpp
  framework/SettingsWindow.hpp
  framework/Ribbon.cpp
  framework/Ribbon.hpp
  framework/DisabledButtonMenu.hpp
  framework/KeptCallback.hpp
  framework/HeldRows.hpp
  framework/RibbonFit.cpp
  framework/RibbonFit.hpp
  framework/Selection.cpp
  framework/Selection.hpp
  # Openings picked by their free edges (mitcad#1927).
  framework/OpeningEdges.cpp
  framework/OpeningEdges.hpp
  framework/ShortcutDialog.cpp
  framework/ShortcutDialog.hpp
  framework/ShortcutSets.cpp
  framework/ShortcutSets.hpp
  framework/ShortcutSetNameDialog.cpp
  framework/ShortcutSetNameDialog.hpp
  framework/Dialogs.cpp
  framework/Dialogs.hpp
  framework/DialogFolders.cpp
  framework/DialogFolders.hpp
  framework/FitToScreen.cpp
  framework/FitToScreen.hpp
  framework/Theme.cpp
  framework/Theme.hpp
  framework/TitleBar.cpp
  framework/TitleBar.hpp
  framework/UserText.hpp
  framework/ViewHintPlace.hpp
  # Command definitions: one registration per toolbar family (U4).
  commands/CommandFactories.hpp
  commands/Commands.hpp
  commands/CommandSupport.cpp
  commands/CommandSupport.hpp
  commands/OperationFields.cpp
  commands/OperationFields.hpp
  commands/ConstructCommands.cpp
  commands/CreateCommands.cpp
  commands/ExtrudeCommands.cpp
  commands/FaceCommands.cpp
  commands/FilletCommands.cpp
  commands/HoleCommands.cpp
  commands/InspectCommands.cpp
  # Measure's Thread row: the thread on a face or a piece of it (mitcad#4533).
  commands/ThreadOfFace.cpp
  commands/ThreadOfFace.hpp
  # Measure's face sets and a sheet's Flat Pattern rows (mitcad#5421).
  commands/MeasureSets.cpp
  commands/MeasureSets.hpp
  commands/JointCommands.cpp
  commands/ModifyCommands.cpp
  # Dragging components the joints move, animating joints (mitcad#55).
  MainWindowJoints.cpp
  # Motion studies and contact sets (mitcad#454).
  MainWindowMotion.cpp
  motion/MotionStudyDialog.cpp
  motion/MotionStudyDialog.hpp
  commands/MoveCommands.cpp
  commands/PatternCommands.cpp
  commands/PointPatternCommands.cpp
  # Table Pattern (mitcad#2691).
  commands/TablePatternCommands.cpp
  commands/PrimitiveCommands.cpp
  commands/SketchCommands.cpp
  # The sketch constraints' Shift keys (mitcad#1229).
  commands/SketchConstraintKeys.hpp
  commands/SweepCommands.cpp
  # Emboss (mitcad#458).
  commands/EmbossCommands.cpp
  # Gear (mitcad#472).
  commands/GearCommands.cpp
  # Pulley (mitcad#562).
  commands/PulleyCommands.cpp
  # Bearing (mitcad#577).
  commands/BearingCommands.cpp
  # Equal spacing in sketches (mitcad#221).
  commands/EqualSpacingCommands.cpp
  # Auto Constrain in sketches (mitcad#2019).
  commands/AutoConstrainCommands.cpp
  # Surface modelling: the SURFACE group (mitcad#455).
  commands/SurfaceCommands.cpp
  # Sketch mode (U2).
  sketch/AutoConstraint.cpp
  sketch/AutoConstraint.hpp
  sketch/BodyGeometry.cpp
  sketch/BodyGeometry.hpp
  sketch/DrawTools.cpp
  sketch/EditTools.cpp
  sketch/SketchController.cpp
  sketch/SketchController.hpp
  sketch/SketchGeometry.cpp
  sketch/SketchGeometry.hpp
  sketch/SketchModel.cpp
  sketch/SketchModel.hpp
  sketch/SketchOverlay.cpp
  sketch/SketchOverlay.hpp
  sketch/SketchPalette.cpp
  sketch/SketchPalette.hpp
  sketch/SketchSnap.cpp
  sketch/SketchSnap.hpp
  sketch/SketchTool.hpp
  sketch/ToolSupport.hpp
  # The View menu, display settings and dialogs (U5).
  view/ViewController.cpp
  view/ViewController.hpp
  view/ShortcutOverview.cpp
  view/ShortcutOverview.hpp
  # Preferences › Restore Defaults (mitcad#1887).
  view/PreferencesRestore.cpp
  # Preferences' groups, pages, sections and row placements (mitcad#5812).
  view/PreferencePages.cpp
  view/PreferencePages.hpp
  framework/PreferencesPageList.hpp
  view/ViewNavigation.hpp
  # The File menu: import and export (U6).
  files/FileDialogs.cpp
  files/FileDialogs.hpp
  files/FileFormats.cpp
  files/FileFormats.hpp
  files/F3dImport.cpp
  files/F3dImport.hpp
  files/ImportWorkerFailure.cpp
  files/ImportWorkerFailure.hpp
  # An .iam assembly's parts with their design history (mitcad#507).
  files/IamImport.cpp
  files/IamImport.hpp
  # The annotations of STEP files (mitcad#7236).
  files/StepAnnotations.cpp
  files/StepAnnotations.hpp
  files/ImportDeviations.cpp
  files/ImportDeviations.hpp
  files/MainWindowFiles.cpp
  # Background computation (P7): the worker thread, the progress dialog and
  # the main window's jobs.
  MainWindowJobs.cpp
  framework/ComputeProgress.cpp
  framework/ComputeProgress.hpp
  framework/ViewWait.cpp
  framework/ViewWait.hpp
  framework/ModelWorker.cpp
  framework/ModelWorker.hpp
  # Autosave to the recovery folder (P8) and the general settings.
  files/Autosave.cpp
  files/AutosaveFiles.cpp
  files/Autosave.hpp
  files/RecoveryFiles.cpp
  files/RecoveryFiles.hpp
  files/MainWindowAutosave.cpp
  framework/AppSettings.cpp
  framework/AppSettings.hpp
  # Recovery of autosaved work (P8c).
  files/Recovery.cpp
  files/Recovery.hpp
  # The result store on disk and its settings, the caches' diagnostics (P7d).
  framework/CacheDiagnostics.cpp
  framework/CacheDiagnostics.hpp
  framework/CachePreferences.cpp
  framework/CachePreferences.hpp
  framework/ResultCache.cpp
  framework/ResultCache.hpp
  # Saving versions in projects with version history (P12d).
  files/MainWindowVersions.cpp
  files/VersionDialogs.cpp
  files/VersionDialogs.hpp
  # The Version History window (P12e).
  files/VersionHistory.cpp
  files/VersionHistory.hpp
  # Its comparison in the interface language (mitcad#3148).
  files/VersionComparison.cpp
  files/VersionComparison.hpp
  # Help > About Mitcad.
  AboutDialog.cpp
  AboutDialog.hpp
  # Files the system asks to open (Finder, the Dock).
  files/FileOpenFilter.cpp
  files/FileOpenFilter.hpp
  # The in-process UI test driver (MITCAD_TEST_INPUT).
  framework/TestDriver.cpp
  framework/TestDriver.hpp
  # Floating chrome: the cards over the 3D view.
  framework/FloatingLayout.cpp
  framework/FloatingLayout.hpp
  framework/GlassCard.cpp
  framework/GlassCard.hpp
  framework/CardSecondPress.cpp
  framework/CardSecondPress.hpp
  # Numbers typed with a decimal comma or point (mitcad#2).
  framework/Numbers.cpp
  framework/Numbers.hpp
  # The sketch tools' precision cursor (mitcad#3).
  framework/Cursors.cpp
  framework/Cursors.hpp
  # The UI tests' sync key (mitcad#15).
  framework/TestSync.cpp
  framework/TestSync.hpp
  # The UI tests' guard against internal identifiers in visible text
  # (mitcad#1741).
  framework/VisibleTextGuard.cpp
  framework/VisibleTextGuard.hpp
  # Calls after the current event, never during a job (mitcad#888).
  framework/IdleCall.hpp
  platform/WindowsTestSync.hpp
  # Typed text in the UI tests' log (mitcad#102).
  framework/TypedTextLog.cpp
  framework/TypedTextLog.hpp
  # Automatic updates (mitcad#9).
  update/ReleaseNotesWindow.cpp
  update/ReleaseNotesWindow.hpp
  update/UpdateClient.cpp
  update/UpdateClient.hpp
  update/UpdateController.cpp
  update/UpdateController.hpp
  update/UpdateInstaller.cpp
  update/UpdateInstaller.hpp
  update/UpdateNotice.cpp
  update/UpdateNotice.hpp
  update/UpdateOffer.cpp
  update/UpdateOffer.hpp
  update/UpdatePreferences.cpp
  update/UpdatePreferences.hpp
  update/UpdateSettings.cpp
  update/UpdateSettings.hpp
  update/UpdatePlatform.hpp
  update/UpdaterChecks.hpp
  # The Linux AppImage's OpenSSL configuration (mitcad#1208).
  update/OpenSslConfiguration.cpp
  update/OpenSslConfiguration.hpp
  # The version over the 3D view's lower right (mitcad#1209).
  view/VersionWatermark.cpp
  view/VersionWatermark.hpp
  # 3D Print: bodies to a slicer (mitcad#13).
  files/MainWindowPrint.cpp
  # Plates…: the design's print plates (mitcad#1050).
  files/MainWindowPlates.cpp
  files/Print3d.cpp
  files/Print3d.hpp
  # Use the Open Slicer Window: the slicer processes it started (mitcad#1162).
  files/SlicerProcesses.cpp
  files/SlicerProcesses.hpp
  # Save As Mesh: a body's or a component's bodies to mesh files (mitcad#734).
  files/MainWindowSaveAsMesh.cpp
  files/SaveAsMesh.cpp
  files/SaveAsMesh.hpp
  # Save Component as Design: a component as a design of its own (mitcad#1057).
  files/MainWindowDesignCopy.cpp
  files/MainWindowSaveComponent.cpp
  # Remote repositories: connect, open from a remote, sync (P12 remote).
  files/RemoteController.cpp
  files/RemoteController.hpp
  files/RemoteDialogs.cpp
  files/RemoteDialogs.hpp
  files/RemotePreferences.cpp
  files/RemotePreferences.hpp
  files/RemoteTask.cpp
  files/RemoteTask.hpp
  # Local and Cloud projects: New Project, Open Project, Open from Cloud,
  # Project Settings, the project indicator (mitcad#89).
  files/CloudAddress.cpp
  files/CloudAddress.hpp
  files/CloudSection.cpp
  files/CloudSection.hpp
  files/MainWindowProjects.cpp
  files/ProjectDialogs.cpp
  files/ProjectDialogs.hpp
  files/ProjectIndicator.cpp
  files/ProjectIndicator.hpp
  files/ProjectSettings.cpp
  files/ProjectSettings.hpp
  files/Projects.cpp
  files/Projects.hpp
  # Feedback and error reports: Help > Send Feedback, crash capture, the
  # preview and the issue form (mitcad#61, mitcad#62).
  report/CrashHandler.cpp
  report/CrashHandler.hpp
  report/ReportCenter.cpp
  report/ReportCenter.hpp
  report/ReportDialogs.cpp
  report/ReportDialogs.hpp
  report/ReportText.cpp
  report/ReportText.hpp
  # Send Feedback on a Region (mitcad#2616): the overlay and the region's
  # picture from the screens.
  report/FeedbackRegion.cpp
  report/FeedbackRegion.hpp
  report/RegionPicker.cpp
  report/RegionPicker.hpp
  # Component libraries and the community library (mitcad#64, mitcad#63).
  files/Libraries.cpp
  files/Libraries.hpp
  files/LibraryPaths.cpp
  files/LibraryDialogs.cpp
  files/LibraryDialogs.hpp
  files/LibraryWindowSize.cpp
  files/LibraryWindowSize.hpp
  files/MainWindowLibraries.cpp
  # Edit locks of Cloud projects' designs and read-only windows (mitcad#89).
  files/LockController.cpp
  files/LockController.hpp
  files/MainWindowLocks.cpp
  # How long a design has been open and worked on (mitcad#6378): the user's
  # activity, which the edit lock counts too, and the two times.
  files/DesignActivity.cpp
  files/DesignActivity.hpp
  files/MainWindowWorkTime.cpp
  files/WorkTime.hpp
  # A design outside projects (mitcad#5170): its owner file, the watch of its
  # own file and the comparison before Save.
  files/DesignFileLock.cpp
  files/DesignFileLock.hpp
  files/DesignFileWatch.cpp
  files/DesignFileWatch.hpp
  files/DesignOwner.cpp
  files/DesignOwner.hpp
  files/DiskChange.cpp
  files/DiskChange.hpp
  # Qt Core only, shared with mitcad-cli's check before it replaces a
  # design (mitcad#5703).
  files/OpenToRead.cpp
  files/OpenToRead.hpp
  files/ProcessStart.cpp
  files/ProcessStart.hpp
  files/FileWorker.hpp
  files/MainWindowFileWatch.cpp
  # The Projects panel: projects, folders and designs (mitcad#145).
  projects/MainWindowProjectsPanel.cpp
  projects/ProjectsPanel.cpp
  projects/ProjectsPanel.hpp
  projects/ProjectsTree.cpp
  projects/ProjectsTree.hpp
  # The project picker: a place, a design or a project among the listed
  # projects instead of a file dialog (mitcad#174, mitcad#176).
  projects/ProjectPicker.cpp
  projects/ProjectPicker.hpp
  # Hybrid assemblies: moving the root's features into a component (mitcad#171).
  framework/HybridAssembly.cpp
  framework/MoveToComponentDialog.cpp
  framework/HybridAssembly.hpp
  # Sheet metal: its command group, browser rows and Flat Pattern export
  # (mitcad#210).
  commands/SheetCommands.cpp
  # Plastic part features (mitcad#459).
  commands/PlasticCommands.cpp
  MainWindowSheet.cpp
  # Move to... on a component occurrence: another parent (mitcad#219).
  framework/MoveOccurrenceDialog.cpp
  framework/MoveOccurrenceDialog.hpp)

# Toolbar and command icons (own drawings, MIT), rendered with Qt SVG.
file(GLOB MITCAD_ICONS RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" CONFIGURE_DEPENDS icons/*.svg)
qt_add_resources(mitcad icons PREFIX / FILES ${MITCAD_ICONS})

# The application icon (branding/mitcad.svg, rendered by tools/make-icons.sh):
# the window's icon from the PNG files, Explorer's and the taskbar's from
# mitcad.ico in the executable's resources.
file(GLOB MITCAD_APP_ICONS RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}" CONFIGURE_DEPENDS branding/png/*.png)
qt_add_resources(mitcad branding PREFIX / FILES ${MITCAD_APP_ICONS})
if(WIN32)
  target_sources(mitcad PRIVATE branding/mitcad.rc)
endif()
# Narrow strings as UTF-8 on Windows too: the paths the application hands
# the bridge and the geometry as std::string (cmake/Utf8CodePage.cmake).
mitcad_utf8_code_page(mitcad)

# Sketch selection filters: three states per category, body edges in sight
# or behind faces, Shift's wider clicks, Project's sources (mitcad#217).
target_sources(mitcad PRIVATE
  framework/SelectionScope.cpp
  framework/SelectionScope.hpp
  framework/SelectionFilterPanel.cpp
  framework/SelectionFilterPanel.hpp
  MainWindowSelection.cpp)

# The view's context menu: the commands that fit the selection in Solid,
# BUILD and Construct, those it completes first and the others under More;
# Delete for whole things and Hide (mitcad#494, mitcad#347).
target_sources(mitcad PRIVATE MainWindowContextMenu.cpp)

# Parameter names picked from the view into a feature panel's value field:
# the visible sketches' dimensions and the earlier features' values as
# labels while the field has the keyboard (mitcad#250).
target_sources(mitcad PRIVATE
  framework/CommandSessionPicks.cpp
  framework/ParameterPicker.cpp
  framework/ParameterPicker.hpp
  MainWindowParameterPicks.cpp)

# The Docked chrome's window style: raised panels, their titles, one accent
# colour; on Windows 11 the frame through DWM (mitcad#251).
target_sources(mitcad PRIVATE
  framework/WindowStyle.cpp
  framework/WindowStyle.hpp
  platform/WindowsFrame.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/WindowsFrame.cpp)
  # The UI tests' sync key on Windows (mitcad#271).
  target_sources(mitcad PRIVATE platform/windows/WindowsTestSync.cpp)
  # DwmSetWindowAttribute: dwmapi.dll is in every Windows since Vista; the
  # Windows 11 attributes are skipped at run time on older builds.
  target_link_libraries(mitcad PRIVATE dwmapi)
endif()

# Windows 10's dark app mode (mitcad#1282): Qt's own style with a dark
# palette while the app mode is dark; nothing on Windows 11 and elsewhere.
target_sources(mitcad PRIVATE platform/WindowsTheme.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/WindowsTheme.cpp)
endif()

# Which bodies a feature's preview draws and where: hidden ones stay
# hidden, placed and linked components' bodies where their occurrences put
# them (mitcad#266).
target_sources(mitcad PRIVATE
  framework/PreviewBodies.cpp
  framework/PreviewBodies.hpp)

# The Sketch Palette's warnings as links that select what they are about,
# the view panned to them (mitcad#264).
target_sources(mitcad PRIVATE
  sketch/PaletteWarnings.cpp
  sketch/PaletteWarnings.hpp
  sketch/PaletteTexts.cpp
  sketch/PaletteTexts.hpp
  sketch/SketchReveal.cpp
  view/ViewReveal.cpp
  view/ViewReveal.hpp)

# The debug log: Preferences' switch, --debug-log, its files with their
# rotation, Help > Open Log Folder (mitcad#269).
target_sources(mitcad PRIVATE
  framework/DebugLog.cpp
  framework/DebugLog.hpp
  MainWindowDebugLog.cpp)
# The scoped wait cursor of the jobs the window waits for, its log lines
# and its idle recovery (mitcad#268).
target_sources(mitcad PRIVATE
  framework/WaitCursor.cpp
  framework/WaitCursor.hpp)

target_include_directories(mitcad PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
# With an internal test build's mark (MITCAD_VERSION_SUFFIX, the top CMakeLists.txt).
target_compile_definitions(mitcad PRIVATE MITCAD_VERSION="${MITCAD_VERSION_TEXT}")
target_link_libraries(mitcad PRIVATE
  Qt6::Widgets Qt6::OpenGL Qt6::OpenGLWidgets Qt6::Svg
  mitcad_ffi mitcad_geometry
  TKService TKV3d TKOpenGl TKMesh
  mitcad_warnings)
# MainWindow.cpp and drawings/DrawingWorkspace.cpp have more sections than
# MSVC's default object format holds (C1128, mitcad#4400); only those files,
# so the rest of the cache stays valid. browser/BrowserController.cpp went
# over it too (mitcad#5985); OcctViewer.cpp, the largest app source without
# the option and still growing, has it before it does. commands/BuildCommands.cpp
# went over it on 23.12.2026; the two next largest, CAM's and the view's, have it
# before they do.
if(MSVC)
  set_source_files_properties(MainWindow.cpp drawings/DrawingWorkspace.cpp
    browser/BrowserController.cpp OcctViewer.cpp commands/BuildCommands.cpp
    cam/MainWindowCam.cpp view/ViewController.cpp
    PROPERTIES COMPILE_OPTIONS /bigobj)
endif()
# The view's meshes of large curved faces (mitcad#398): mesh.hpp's
# bounded meshing, also on the model's worker thread at the end of jobs.
target_link_libraries(mitcad PRIVATE mitcad_geometry_io)
target_sources(mitcad PRIVATE
  framework/DisplayMeshes.cpp
  framework/DisplayMeshes.hpp)
# The process's end without static destructors while a cancelled display
# meshing's face or a given-up import still runs (mitcad#936).
target_sources(mitcad PRIVATE
  framework/ProcessEnd.cpp
  framework/ProcessEnd.hpp)
# A dragged Extrude's provisional tool while its exact preview computes
# (mitcad#636): an owned copy of the tool's mesh, changed on each move.
target_sources(mitcad PRIVATE
  framework/CommandSessionProxy.cpp
  framework/DragProxy.cpp
  framework/DragProxy.hpp
  commands/ExtrudeDragProxy.cpp
  commands/ExtrudeDragProxy.hpp
  view/ProvisionalMesh.cpp)
# The view's lines from detached copies of the edges, cut finely
# (mitcad#1633): bodies, highlights, the hover, sketch curves.
target_sources(mitcad PRIVATE
  view/ViewEdges.cpp
  view/ViewEdges.hpp)
# A dragged Move/Copy's bodies or components follow the handle at once
# (mitcad#838): their meshes moved, the exact preview after the drag.
target_sources(mitcad PRIVATE
  commands/MoveDragMotion.cpp
  commands/MoveDragMotion.hpp)
# What Extrude's and Revolve's Profiles take with a click: a face alone or
# sketch items, a mixing click refused with a hint (mitcad#868).
target_sources(mitcad PRIVATE
  commands/ProfilePicks.cpp
  commands/ProfilePicks.hpp)
# A sketch's normal in the design through the occurrences it is seen at:
# Extrude's arrow in a turned component (mitcad#958).
target_sources(mitcad PRIVATE
  commands/SketchNormal.cpp
  commands/SketchNormal.hpp)
# The Hole panel's fields that follow a screw size, their marks and Reset
# to size (mitcad#903, mitcad#980).
target_sources(mitcad PRIVATE
  commands/HoleSizes.cpp
  commands/HoleSizes.hpp)

if(WIN32)
  # wglGetCurrentDC() in OcctViewer.cpp
  target_link_libraries(mitcad PRIVATE opengl32)
  # Crash reports' stacks and function names (report/CrashHandler.cpp).
  target_link_libraries(mitcad PRIVATE dbghelp)
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # The X keyboard mapping in framework/TestSync.cpp.
  find_package(X11 REQUIRED)
  if(NOT TARGET X11::xcb)
    message(FATAL_ERROR "libxcb (libxcb1-dev) is required")
  endif()
  target_link_libraries(mitcad PRIVATE X11::xcb)
endif()

if(APPLE)
  # Qt's and OCCT's OpenGL headers on macOS warn about the deprecated API.
  target_compile_definitions(mitcad PRIVATE GL_SILENCE_DEPRECATION)
endif()

if(APPLE)
  # Native macOS parts (SF Symbols, menu images) in Objective-C++.
  target_link_libraries(mitcad PRIVATE mitcad_mac_work)
  target_sources(mitcad PRIVATE platform/MacChrome.hpp platform/macos/MacChrome.mm)
  set_source_files_properties(platform/macos/MacChrome.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
  target_link_libraries(mitcad PRIVATE "-framework AppKit")
  if(MITCAD_MACOS_NATIVE_UI)
    target_link_libraries(mitcad PRIVATE "-framework UniformTypeIdentifiers" "-framework CoreGraphics")
    target_compile_definitions(mitcad PRIVATE MITCAD_MACOS_NATIVE_UI=1)
    target_sources(mitcad PRIVATE
      MainWindowNative.cpp
      platform/NativeMacWindow.hpp platform/macos/NativeMacWindow.mm
      platform/NativeForms.hpp platform/macos/NativeForms.mm
      platform/NativeDialogs.hpp platform/macos/NativeDialogs.mm
      platform/NativeBindingsCard.hpp platform/macos/NativeBindingsCard.mm
      platform/NativeInlineEditor.hpp platform/macos/NativeInlineEditor.mm
      platform/NativeTestInput.hpp platform/macos/NativeTestInput.mm
      platform/macos/NativeTableCells.hpp platform/macos/NativeTableCells.mm
      platform/macos/NativeRuleCanvas.hpp platform/macos/NativeRuleCanvas.mm
      platform/macos/NativeNavigationGuide.hpp platform/macos/NativeNavigationGuide.mm
      platform/macos/NativeColors.hpp platform/macos/NativeColors.mm)
    set_source_files_properties(
      platform/macos/NativeMacWindow.mm platform/macos/NativeForms.mm
      platform/macos/NativeDialogs.mm platform/macos/NativeTestInput.mm
      platform/macos/NativeBindingsCard.mm
      platform/macos/NativeInlineEditor.mm
      platform/macos/NativeTableCells.mm platform/macos/NativeRuleCanvas.mm
      platform/macos/NativeNavigationGuide.mm platform/macos/NativeColors.mm
      PROPERTIES COMPILE_OPTIONS -fobjc-arc)
    # The native Projects outline's name editor (mitcad#816).
    target_sources(mitcad PRIVATE platform/macos/NativeProjects.hpp platform/macos/NativeProjects.mm)
    set_source_files_properties(platform/macos/NativeProjects.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
    # Tiles and expression tools shared by forms and dialogs (mitcad#815).
    target_sources(mitcad PRIVATE platform/macos/NativeControls.hpp platform/macos/NativeControls.mm)
    set_source_files_properties(platform/macos/NativeControls.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
    # Tile grids, catalogues, split panes and utility panels of the generic
    # presenter bridge (mitcad#813, mitcad#819).
    target_sources(mitcad PRIVATE platform/macos/NativeCollection.hpp platform/macos/NativeCollection.mm)
    set_source_files_properties(platform/macos/NativeCollection.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
    # The shared layout sizing contract and dialog button order (mitcad#812, #817).
    target_sources(mitcad PRIVATE platform/macos/NativeLayout.hpp platform/macos/NativeLayout.mm)
    set_source_files_properties(platform/macos/NativeLayout.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
    # The widget tree whose change rebuilds a presenter's native controls
    # (mitcad#986): plain Qt Widgets.
    target_sources(mitcad PRIVATE platform/NativeStructure.hpp platform/NativeStructure.cpp)
    # The pickers' popover: the Material and Appearance tools' and the
    # Materials window's (mitcad#1066, mitcad#1068).
    target_sources(mitcad PRIVATE platform/NativePicker.hpp platform/macos/NativePicker.mm)
    set_source_files_properties(platform/macos/NativePicker.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
  endif()
endif()

set_target_properties(mitcad PROPERTIES WIN32_EXECUTABLE ON)
if(MSVC)
  # The main thread's stack as on Linux and macOS (8 MB) instead of the
  # linker's 1 MB: the command builders (camOperationCommand, camSetupCommand,
  # plasticCommand, ...) have frames of several hundred kilobytes (each
  # InputDef temporary its own slot), and a window opened from a nested event
  # loop (Open Linked Design from the Browser's context menu) builds them
  # deeper than the first one; at 1 MB that overflowed the stack in
  # 0.93.0-rc1. Threads started without a size of their own reserve the
  # same; it is address space only, committed as the stack grows.
  target_link_options(mitcad PRIVATE /STACK:8388608)
endif()

# Automatic updates (mitcad#9, docs/updates.md). The requests go through Qt
# Network (its TLS backends are Qt's plugins: no TLS library of Mitcad's
# own). The release keys the manifests and downloads are verified with: the
# file's lines of 64 hex digits (two while the key changes); while it has
# none (the placeholder), Mitcad makes no update request.
target_link_libraries(mitcad PRIVATE Qt6::Network)
# MCP connections target the open GUI document, using the shared protocol
# through the FFI rather than creating an invisible headless document.
target_sources(mitcad PRIVATE
  MainWindowMcp.cpp
  mcp/LocalEndpoint.cpp mcp/LocalEndpoint.hpp
  mcp/LiveServer.cpp mcp/LiveServer.hpp
  mcp/EndpointLimits.cpp mcp/EndpointLimits.hpp)
# Live MCP for debugging (mitcad#265): queries and sketch commands while a
# sketch is open, the UI's state, log and view, selections, UI commands by
# id, Save.
target_sources(mitcad PRIVATE
  MainWindowMcpUi.cpp
  framework/CommandPanelState.cpp
  framework/CommandSessionScript.cpp
  mcp/LiveErrors.hpp
  mcp/LogRing.cpp mcp/LogRing.hpp
  mcp/ModalGuard.cpp mcp/ModalGuard.hpp)
# Live MCP's Save As and Open into the folders for designs
# (mitcad#402).
target_sources(mitcad PRIVATE mcp/AgentFolders.cpp mcp/AgentFolders.hpp)
target_sources(mitcad PRIVATE
  mcp/AssistantSetup.cpp mcp/AssistantSetup.hpp
  mcp/ConnectAssistantDialog.cpp mcp/ConnectAssistantDialog.hpp
  mcp/MainWindowAssistant.cpp
  framework/TestDriverAssistant.cpp)
# The agent indicator beside the project indicator (mitcad#710).
target_sources(mitcad PRIVATE mcp/AgentIndicator.cpp mcp/AgentIndicator.hpp)
# The live MCP endpoint's listening socket: on Windows WinSock's own, with
# SO_EXCLUSIVEADDRUSE (mitcad#945).
target_sources(mitcad PRIVATE mcp/LoopbackListener.cpp mcp/LoopbackListener.hpp)
if(WIN32)
  target_link_libraries(mitcad PRIVATE ws2_32)
endif()
# The MCP Bundle contains this Qt-free launcher, which starts the installed
# CLI directly so its own runtime paths remain valid after extraction.
add_executable(mitcad-mcp-launcher mcp/AssistantLauncher.cpp)
target_link_libraries(mitcad-mcp-launcher PRIVATE mitcad_warnings)
mitcad_utf8_code_page(mitcad-mcp-launcher)
if(WIN32)
  set_target_properties(mitcad-mcp-launcher PROPERTIES MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
elseif(APPLE)
  set_target_properties(mitcad-mcp-launcher PROPERTIES RUNTIME_OUTPUT_DIRECTORY "$<TARGET_FILE_DIR:mitcad>")
endif()
add_dependencies(mitcad mitcad-mcp-launcher)
if(WIN32)
  target_sources(mitcad PRIVATE mcp/WindowsEndpointSecurity.cpp mcp/WindowsEndpointSecurity.hpp)
  # shlwapi: whether an application takes Claude Desktop's extension files
  # (ConnectAssistantDialog, mitcad#706).
  target_link_libraries(mitcad PRIVATE advapi32 shlwapi)
endif()
set(MITCAD_UPDATE_KEY_FILE "${PROJECT_SOURCE_DIR}/packaging/update-key.txt" CACHE FILEPATH
    "The public Ed25519 keys of Mitcad's releases (lines of 64 hex digits)")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${MITCAD_UPDATE_KEY_FILE}")
file(STRINGS "${MITCAD_UPDATE_KEY_FILE}" mitcad_update_key_lines REGEX "^[0-9a-fA-F]+$")
set(mitcad_update_keys "")
foreach(line IN LISTS mitcad_update_key_lines)
  string(LENGTH "${line}" length)
  if(NOT length EQUAL 64)
    message(FATAL_ERROR "${MITCAD_UPDATE_KEY_FILE}: '${line}' is not a key of 64 hex digits")
  endif()
  string(APPEND mitcad_update_keys " ${line}")
endforeach()
string(STRIP "${mitcad_update_keys}" mitcad_update_keys)
if(NOT mitcad_update_keys)
  message(STATUS "No release key in ${MITCAD_UPDATE_KEY_FILE}: no update checks")
elseif(MITCAD_VERSION_SUFFIX)
  # An internal test build (tools/cloud-test-build.md) is never updated to a
  # release.
  set(mitcad_update_keys "")
  message(STATUS "A test build (${MITCAD_VERSION_TEXT}): no update checks")
endif()
target_compile_definitions(mitcad PRIVATE MITCAD_UPDATE_KEY="${mitcad_update_keys}")
# The tests' environment variables only in a test build (mitcad#921, the
# option in the top CMakeLists.txt).
if(MITCAD_UPDATE_TEST_HOOKS)
  target_compile_definitions(mitcad PRIVATE MITCAD_UPDATE_TEST_HOOKS=1)
endif()
# Trial versions (mitcad#5973, docs/updates.md#trial-versions): the public
# keys their manifests are signed with, apart from the releases' keys, which
# never contain them; none yet, and then a trial makes no update check.
set(MITCAD_TRIAL_KEY_FILE "${PROJECT_SOURCE_DIR}/packaging/trial-key.txt" CACHE FILEPATH
    "The public Ed25519 keys of MitCad's trial versions (lines of 64 hex digits)")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${MITCAD_TRIAL_KEY_FILE}")
file(STRINGS "${MITCAD_TRIAL_KEY_FILE}" mitcad_trial_key_lines REGEX "^[0-9a-fA-F]+$")
set(mitcad_trial_keys "")
foreach(line IN LISTS mitcad_trial_key_lines)
  string(LENGTH "${line}" length)
  if(NOT length EQUAL 64)
    message(FATAL_ERROR "${MITCAD_TRIAL_KEY_FILE}: '${line}' is not a key of 64 hex digits")
  endif()
  if(line IN_LIST mitcad_update_key_lines)
    message(FATAL_ERROR "${MITCAD_TRIAL_KEY_FILE}: a trial key is also a release key of ${MITCAD_UPDATE_KEY_FILE}")
  endif()
  string(APPEND mitcad_trial_keys " ${line}")
endforeach()
string(STRIP "${mitcad_trial_keys}" mitcad_trial_keys)
if(NOT mitcad_trial_keys)
  message(STATUS "No trial key in ${MITCAD_TRIAL_KEY_FILE}: trial versions check for no updates")
endif()
target_compile_definitions(mitcad PRIVATE MITCAD_TRIAL_KEY="${mitcad_trial_keys}"
                           MITCAD_TRIAL_IDENTITY=$<BOOL:${MITCAD_TRIAL_IDENTITY}>)
# Feedback and error reports (mitcad#61, mitcad#62) go to the issue form of
# this tracker, filled in through its address and opened in the browser
# (report/ReportCenter.hpp): an issue list's address (".../issues") or a
# template with {title} and {body}. The setting reports/issueUrl overrides
# it. The default is the issue page README.md names.
set(MITCAD_ISSUE_URL "https://github.com/mitcad/Mitcad/issues" CACHE STRING
    "The issue tracker feedback and error reports open (an issue list's address, or a template with {title} and {body})")
target_compile_definitions(mitcad PRIVATE MITCAD_ISSUE_URL="${MITCAD_ISSUE_URL}")
# Help › User Guide (mitcad#1032) opens docs/user-guide.md in the public
# repository README.md names, at the release's tag v<version>. main never
# carries a release's version commit (that is made on the release's own
# branch): it keeps MITCAD_MAIN_VERSION, the version of the last release
# made on main, so a build at that version is a development build and opens
# main's guide. MITCAD_GUIDE_REF, when set, is the branch or tag instead.
set(MITCAD_MAIN_VERSION "0.18.0")
set(MITCAD_GUIDE_REF "" CACHE STRING
    "The branch or tag of the user guide that Help > User Guide opens (empty: the release's tag, main in a development build)")
if(MITCAD_GUIDE_REF)
  set(mitcad_guide_ref "${MITCAD_GUIDE_REF}")
elseif(PROJECT_VERSION VERSION_EQUAL MITCAD_MAIN_VERSION)
  set(mitcad_guide_ref "main")
else()
  set(mitcad_guide_ref "v${PROJECT_VERSION}")
endif()
target_compile_definitions(mitcad PRIVATE
  MITCAD_GUIDE_URL="https://github.com/mitcad/Mitcad/blob/${mitcad_guide_ref}/docs/user-guide.md")
# The guide's translations (mitcad#4011): docs/user-guide.<code>.md, opened
# instead in that interface language (framework/UserGuide.hpp), the English
# guide otherwise. Their codes, comma separated.
file(GLOB mitcad_guide_translations CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/../docs/user-guide.*.md")
set(mitcad_guide_languages "")
foreach(guide IN LISTS mitcad_guide_translations)
  get_filename_component(guide_name "${guide}" NAME)
  string(REGEX REPLACE "^user-guide\\.(.+)\\.md$" "\\1" guide_code "${guide_name}")
  list(APPEND mitcad_guide_languages "${guide_code}")
endforeach()
list(SORT mitcad_guide_languages)
string(REPLACE ";" "," mitcad_guide_languages "${mitcad_guide_languages}")
target_compile_definitions(mitcad PRIVATE MITCAD_GUIDE_LANGUAGES="${mitcad_guide_languages}")
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  # Mitcad's own functions by name in crash reports' stacks
  # (backtrace_symbols reads the dynamic symbol table): only the symbols
  # of its namespaces, so that nothing of a library linked in statically
  # takes the place of a shared library's.
  target_link_options(mitcad PRIVATE "LINKER:--dynamic-list=${CMAKE_CURRENT_SOURCE_DIR}/report/crash-symbols.list")
  set_property(TARGET mitcad APPEND PROPERTY LINK_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/report/crash-symbols.list")
endif()

# Live updates through an MQTT broker (mitcad#89, files/LiveController.hpp):
# the core's LiveHub, the trust and sign-in questions, the brokers' user
# names and passwords in the system's keychain through QtKeychain (linked
# statically, cmake/Keychain.cmake).
target_sources(mitcad PRIVATE
  files/Keychain.cpp
  files/Keychain.hpp
  files/LiveBrokers.cpp
  files/LiveBrokers.hpp
  files/LiveController.cpp
  files/LiveController.hpp
  files/LiveDialogs.cpp
  files/LiveDialogs.hpp
  files/LiveLink.hpp
  files/MainWindowLive.cpp)
target_link_libraries(mitcad PRIVATE qt6keychain)

if(WIN32)
  # Runs the installer once Mitcad has quit (update/UpdaterWindows.cpp): no
  # Qt, the C++ runtime linked in, so that it runs from the temp folder. It
  # hashes the installer with the system's CNG (bcrypt) before it runs it
  # (mitcad#603).
  add_executable(mitcad-updater WIN32 update/UpdaterWindows.cpp update/UpdaterChecks.hpp)
  set_target_properties(mitcad-updater PROPERTIES MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
  target_link_libraries(mitcad-updater PRIVATE shell32 advapi32 bcrypt mitcad_warnings)
  add_dependencies(mitcad mitcad-updater)
  # The programs still running from the installation (mitcad#1454): the
  # updater asks the MCP bridges to end and names what runs when the
  # installer refuses to replace files in use. What still runs it offers to
  # end in a task dialog (mitcad#1584): comctl32 6 is loaded at run time,
  # user32 asks MitCad's windows to close.
  target_sources(mitcad-updater PRIVATE update/RunningPrograms.hpp)
  target_link_libraries(mitcad-updater PRIVATE user32)
endif()

# A mixed installation at start-up (mitcad#1454): the OCCT DLLs loaded
# against this build's stamp (cmake/OcctBuildStamp.cmake), with the
# programs still running from bin; Windows only, nothing elsewhere.
target_sources(mitcad PRIVATE update/BuildStamp.hpp update/InstallationCheck.cpp update/InstallationCheck.hpp
               update/RunningPrograms.hpp)
mitcad_occt_build_stamp(mitcad)

if(APPLE)
  # The helper is copied out of the signed bundle before that bundle is replaced.
  add_executable(mitcad-updater update/UpdaterMacos.cpp)
  target_link_libraries(mitcad-updater PRIVATE mitcad_warnings)
  set_target_properties(mitcad-updater PROPERTIES RUNTIME_OUTPUT_DIRECTORY "$<TARGET_FILE_DIR:mitcad>")
  add_dependencies(mitcad mitcad-updater)
  qt_add_resources(mitcad macos_updater PREFIX /update BASE update FILES update/UpdaterMacos.sh)
endif()

# The parameter table's numbers on a shared decimal axis (mitcad#566).
target_sources(mitcad PRIVATE
  browser/DecimalAlign.cpp
  browser/DecimalAlign.hpp
  browser/DecimalAlignDelegate.cpp
  browser/DecimalAlignDelegate.hpp)

# Suppress When and Show When (mitcad#809); the option mappings of the
# Material and Appearance tools' fx (mitcad#861, mitcad#1059) in plain Qt
# Core.
target_sources(mitcad PRIVATE
  browser/Bindings.cpp
  browser/Bindings.hpp
  browser/OptionMapping.cpp)
# Configurations (mitcad#807): the Configurations window, the
# Configuration bar in the browser and the configurations' JSON; the Rules
# page is mitcad#808's (browser/ConfigurationRulesPage.cpp).
target_sources(mitcad PRIVATE
  browser/ConfigurationBar.cpp
  browser/ConfigurationBar.hpp
  browser/ConfigurationRulesPage.cpp
  browser/ConfigurationsData.cpp
  browser/ConfigurationsData.hpp
  browser/ConfigurationsDialog.cpp
  browser/ConfigurationsDialog.hpp)
# Bindings at a glance (mitcad#862): the design's bindings in words, the
# fx card of the browser's and the timeline's badges, and the
# Configurations window's Bindings tab.
target_sources(mitcad PRIVATE
  browser/BindingList.cpp
  browser/BindingList.hpp
  browser/BindingsCard.cpp
  browser/BindingsCard.hpp
  browser/ConfigurationBindingsPage.cpp
  browser/ConfigurationBindingsPage.hpp)
# A Build mount's timeline cell (mitcad#4578): the list of what the mount
# contains, above the cell.
target_sources(mitcad PRIVATE
  browser/MountCard.cpp
  browser/MountCard.hpp)
# The mounts of one operation and a mount's items in words, for the strip,
# the History list and the list on hover (mitcad#7328).
target_sources(mitcad PRIVATE
  browser/MountRows.cpp
  browser/MountRows.hpp)

if(BUILD_TESTING)
  # Unit tests of the application's own helpers, on Qt's offscreen platform
  # (no window); Qt's DLLs are not next to the test on Windows.
  qt_add_executable(test_app tests/test_app.cpp)
  # The run in parts with each entry point's time (mitcad#5182): plain Qt
  # Core.
  target_sources(test_app PRIVATE tests/UnitTestRun.cpp tests/UnitTestRun.hpp)
  # Numbers typed with a decimal comma or point (mitcad#2).
  target_sources(test_app PRIVATE framework/Numbers.cpp)
  # The sketch tools' precision cursor with its tool icons (mitcad#3); the
  # icons' dark variants ask the theme.
  target_sources(test_app PRIVATE framework/Cursors.cpp framework/Icons.cpp framework/Theme.cpp)
  qt_add_resources(test_app test_icons PREFIX / FILES ${MITCAD_ICONS})
  # 3D Print's slicers and file names (mitcad#13).
  target_sources(test_app PRIVATE files/Print3d.cpp files/Print3d.hpp)
  target_sources(test_app PRIVATE framework/Dialogs.cpp framework/Dialogs.hpp)
  # The AppImage's desktop file and icons in the user's data folder.
  target_sources(test_app PRIVATE framework/DesktopEntry.cpp framework/DesktopEntry.hpp)
  # The rendered view's exposure and view transforms (mitcad#47): plain Qt
  # Gui.
  target_sources(test_app PRIVATE render/RenderImage.cpp render/RenderImage.hpp)
  # The render device's choice and the CPU's fallback (mitcad#50): plain
  # C++.
  target_sources(test_app PRIVATE render/RenderDevices.cpp render/RenderDevices.hpp)
  # A renderer thread's escaping exception in words (mitcad#2686): plain C++.
  target_sources(test_app PRIVATE render/RenderThreadGuard.cpp render/RenderThreadGuard.hpp)
  # Which render worker starts: the picked one, the shipped one, the
  # override (mitcad#1332): plain Qt Core.
  target_sources(test_app PRIVATE render/RenderWorkerChoice.cpp render/RenderWorkerChoice.hpp)
  # Feedback and error reports (mitcad#61, mitcad#62): masking, crash files,
  # duplicate keys, the issue form's address.
  target_sources(test_app PRIVATE report/ReportText.cpp report/ReportText.hpp)
  # The addresses of Cloud projects (mitcad#89): composed and read back.
  target_sources(test_app PRIVATE files/CloudAddress.cpp files/CloudAddress.hpp)
  # The timeline search's words and filters (mitcad#179): plain Qt Core.
  target_sources(test_app PRIVATE browser/TimelineSearch.cpp browser/TimelineSearch.hpp)
  # The sketch's auto constraints while drawing (mitcad#189): plain Qt Core
  # and plane geometry.
  target_sources(test_app PRIVATE sketch/AutoConstraint.cpp sketch/AutoConstraint.hpp sketch/SketchGeometry.cpp)
  # Selection inputs' entries: a click toggles one per region (mitcad#199):
  # plain Qt Core.
  target_sources(test_app PRIVATE framework/Selection.cpp framework/Selection.hpp framework/CommandItemText.cpp)
  # When a navigation of the view ends (mitcad#214): plain C++.
  target_sources(test_app PRIVATE view/ViewNavigation.hpp)
  # Where an orthographic render's camera stands (mitcad#215): plain C++.
  target_sources(test_app PRIVATE render/RenderCamera.hpp)
  target_link_libraries(test_app PRIVATE mitcad_geometry)
  target_include_directories(test_app PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  target_link_libraries(test_app PRIVATE Qt6::Widgets Qt6::Svg mitcad_warnings)
  if(APPLE)
    target_link_libraries(test_app PRIVATE mitcad_mac_work)
    # Widget helpers used by unit tests render the same SF Symbols as the app.
    target_sources(test_app PRIVATE platform/macos/MacChrome.mm)
  endif()
  # app.unit in parts (mitcad#5182): test_app --part K/N runs the entry
  # points whose name falls into part K (tests/UnitTestRun.hpp), each part a
  # ctest of its own, app.unit-1 … app.unit-N, so that the runner places them
  # side by side; most of the whole run's time was spent waiting (timers,
  # worker threads, child processes), not computing. The parts follow from
  # the entry points' names: a new test file edits no list here.
  set(MITCAD_UNIT_TEST_PARTS 8)
  set(mitcad_unit_test_parts "")
  foreach(part RANGE 1 ${MITCAD_UNIT_TEST_PARTS})
    add_test(NAME app.unit-${part} COMMAND test_app --part ${part}/${MITCAD_UNIT_TEST_PARTS})
    list(APPEND mitcad_unit_test_parts app.unit-${part})
  endforeach()
  # The viewer opens an X display even on Qt's offscreen platform (OCCT's
  # Aspect_DisplayConnection): on Linux a hidden one of its own, so that the
  # test neither needs nor uses the desktop's (the release's build root has
  # none).
  set(default_shortcuts_prefix "")
  if(UNIX AND NOT APPLE)
    find_program(MITCAD_XVFB_RUN_EXECUTABLE xvfb-run)
    if(MITCAD_XVFB_RUN_EXECUTABLE)
      # Without WAYLAND_DISPLAY, or the app picks the desktop's Wayland
      # session over xvfb-run's display (mitcad#2031).
      set(default_shortcuts_prefix env -u WAYLAND_DISPLAY "${MITCAD_XVFB_RUN_EXECUTABLE}" -a -s "-screen 0 1280x1024x24")
    endif()
    # These two are often the first to start the application a check has
    # just linked: on ZFS it is read into memory in one pass first, not page
    # by page as it runs, which took up to 29 s (mitcad#7811).
    find_package(Python3 COMPONENTS Interpreter QUIET)
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND Python3_Interpreter_FOUND)
      list(APPEND default_shortcuts_prefix "${Python3_EXECUTABLE}" -I "${PROJECT_SOURCE_DIR}/tools/start-read-in.py")
    endif()
  endif()
  # These two start the application without the UI tests' libraries: their
  # session logs (the last 10 runs' stay there to be read) and component
  # libraries are in folders of their own, not those of the user who runs the
  # tests (mitcad#7812). A run fails that names a folder "logs" or
  # "libraries", as the user's are called.
  set(default_folders_used "Session log: [^\n]*[^-]logs.session-;Libraries in [^\n]*[^-]libraries[\r\n]")
  add_test(NAME app.default_shortcuts COMMAND ${default_shortcuts_prefix} $<TARGET_FILE:mitcad> --ui=qt --no-recovery --no-mcp)
  set_tests_properties(app.default_shortcuts PROPERTIES TIMEOUT 90
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;MITCAD_TEST_DEFAULT_SHORTCUTS=1;MITCAD_SETTINGS_DIR=${CMAKE_CURRENT_BINARY_DIR}/default-shortcuts-settings;MITCAD_AUTOSAVE_DIR=${CMAKE_CURRENT_BINARY_DIR}/default-shortcuts-autosave;MITCAD_DEBUG_LOG_DIR=${CMAKE_CURRENT_BINARY_DIR}/default-shortcuts-logs;MITCAD_LIBRARIES_DIR=${CMAKE_CURRENT_BINARY_DIR}/default-shortcuts-libraries;MITCAD_RESULT_STORE=off"
    FAIL_REGULAR_EXPRESSION "${default_folders_used}"
    ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  # The command layout's coverage (mitcad#1951): every registered command
  # placed in app/resources/layout/default.json or listed as on no toolbar,
  # every id there a command, every key a caption.
  add_test(NAME app.layout_coverage COMMAND ${default_shortcuts_prefix} $<TARGET_FILE:mitcad> --ui=qt --no-recovery --no-mcp)
  set_tests_properties(app.layout_coverage PROPERTIES TIMEOUT 90
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;QT_FORCE_STDERR_LOGGING=1;MITCAD_TEST_LAYOUT_COVERAGE=1;MITCAD_SETTINGS_DIR=${CMAKE_CURRENT_BINARY_DIR}/layout-coverage-settings;MITCAD_AUTOSAVE_DIR=${CMAKE_CURRENT_BINARY_DIR}/layout-coverage-autosave;MITCAD_DEBUG_LOG_DIR=${CMAKE_CURRENT_BINARY_DIR}/layout-coverage-logs;MITCAD_LIBRARIES_DIR=${CMAKE_CURRENT_BINARY_DIR}/layout-coverage-libraries;MITCAD_RESULT_STORE=off"
    FAIL_REGULAR_EXPRESSION "${default_folders_used}"
    ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  # Check renderer device policy and fallback independently of UI helpers.
  add_test(NAME app.render_devices COMMAND test_app --render-devices)
  # No print server (mitcad#1591): the print tests' QPrinters print to PDF
  # files and must not wait for the machine's printers (CUPS sets up a queue
  # for a network printer it found and waits for that printer to answer).
  set_tests_properties(${mitcad_unit_test_parts} app.render_devices PROPERTIES
    ENVIRONMENT "QT_QPA_PLATFORM=offscreen;CUPS_SERVER=/nonexistent/mitcad-test-cups.sock"
    ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()

# View > Rendered and its render worker mitcad-render (mitcad#32, mitcad#45,
# docs/rendering.md), in every build. The application has the
# client's side and links none of the renderer's libraries; only the
# worker, an executable of its own next to it, links Cycles and the rest.
include("${PROJECT_SOURCE_DIR}/cmake/Render.cmake")
target_sources(mitcad PRIVATE
  render/FrameMemory.cpp
  render/FrameMemory.hpp
  render/RenderClient.cpp
  render/RenderClient.hpp
  render/RenderDevice.cpp
  render/RenderDevice.hpp
  render/RenderEnvironmentDialog.cpp
  render/RenderEnvironmentDialog.hpp
  render/RenderLights.cpp
  render/RenderLights.hpp
  render/RenderImage.cpp
  render/RenderImage.hpp
  render/RenderMesh.cpp
  render/RenderMesh.hpp
  render/RenderMode.cpp
  render/RenderMode.hpp
  render/RenderProtocol.hpp
  render/RenderScene.cpp
  render/RenderScene.hpp
  render/Renderer.hpp)
target_include_directories(mitcad SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
# The render worker picked in Preferences (mitcad#1332): a worker the user
# built, such as an OptiX one, else the shipped one.
target_sources(mitcad PRIVATE render/RenderWorkerChoice.cpp render/RenderWorkerChoice.hpp)
# File > Render Image (mitcad#48): the final render in the worker's batch
# mode; RenderBatch is shared with mitcad-cli render.
target_sources(mitcad PRIVATE
  render/RenderBatch.cpp
  render/RenderBatch.hpp
  render/RenderImageDialog.cpp
  render/RenderImageDialog.hpp)
# The Render workspace (mitcad#2013): the stages of the Render tab, Render
# Environment's and Render Image's contents as panels, Ready to Render.
target_sources(mitcad PRIVATE
  MainWindowRender.cpp
  render/RenderEnvironmentPanel.cpp
  render/RenderEnvironmentPanel.hpp
  render/RenderImagePanel.cpp
  render/RenderImagePanel.hpp
  render/RenderReadyCheck.cpp
  render/RenderReadyCheck.hpp
  render/RenderWorkspace.cpp
  render/RenderWorkspace.hpp)
# The browser's light bulbs in every mode, outside a command's undo range
# (mitcad#295), and Create Sketch's origin planes (mitcad#844).
target_sources(mitcad PRIVATE
  framework/CommandSessionVisibility.cpp
  MainWindowVisibility.cpp)

# A same-process IOSurface display prerequisite. The production frame
# protocol and the interactive worker still use shared memory.
if(APPLE AND BUILD_TESTING)
  add_executable(test_mac_frame_surface tests/mac_frame_surface.cpp
    render/MacFrameSurface.cpp render/MacFrameDisplay.cpp render/RenderImage.cpp render/FrameMemory.cpp)
  target_include_directories(test_mac_frame_surface PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  target_compile_definitions(test_mac_frame_surface PRIVATE GL_SILENCE_DEPRECATION)
  target_link_libraries(test_mac_frame_surface PRIVATE Qt6::Gui Qt6::OpenGL TKOpenGl
    "-framework IOSurface" "-framework OpenGL" mitcad_warnings)
  add_test(NAME app.render_surface_macos COMMAND test_mac_frame_surface)
  set_tests_properties(app.render_surface_macos PROPERTIES RESOURCE_LOCK macos_desktop)
endif()

# The worker: no windows, Qt Core and Gui (QImage for --bench --output),
# OCCT for the test scene, the renderer.
add_executable(mitcad-render
  render/RenderWorker.cpp
  render/DeviceProbe.cpp
  render/DeviceProbe.hpp
  render/FrameMemory.cpp
  render/FrameMemory.hpp
  render/RenderDevices.cpp
  render/RenderDevices.hpp
  render/RenderImage.cpp
  render/RenderImage.hpp
  render/RenderMesh.cpp
  render/RenderMesh.hpp
  render/RenderProtocol.hpp
  render/RenderScene.cpp
  render/RenderScene.hpp
  render/Renderer.hpp)
# A user's own OptiX worker (mitcad#1332, cmake/RenderOptix.cmake) has a
# name of its own, so that it never replaces the shipped mitcad-render.
if(MITCAD_RENDER_OPTIX)
  set_target_properties(mitcad-render PROPERTIES OUTPUT_NAME mitcad-render-optix)
endif()
# Crash reports (mitcad#62), with the worker's functions named in their
# stacks as the application's are.
target_sources(mitcad-render PRIVATE report/CrashHandler.cpp report/CrashHandler.hpp)
mitcad_utf8_code_page(mitcad-render)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
  target_link_options(mitcad-render PRIVATE
    "LINKER:--dynamic-list=${CMAKE_CURRENT_SOURCE_DIR}/report/crash-symbols.list")
endif()
if(WIN32)
  target_link_libraries(mitcad-render PRIVATE dbghelp)
endif()
# The final render's image files (mitcad#48): PNG and JPEG through Qt,
# OpenEXR through OpenImageIO.
target_sources(mitcad-render PRIVATE render/RenderOutput.cpp render/RenderOutput.hpp)
target_include_directories(mitcad-render PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
target_include_directories(mitcad-render SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
target_compile_definitions(mitcad-render PRIVATE MITCAD_VERSION="${PROJECT_VERSION}")
target_link_libraries(mitcad-render PRIVATE
  mitcad_cycles_renderer Qt6::Gui TKMesh TKFillet TKPrim TKTopAlgo TKGeomBase TKG3d TKBRep mitcad_warnings)
# Built with the application. On macOS the worker lives in Contents/MacOS
# in the build bundle too, where the application's ordinary lookup finds it.
if(APPLE)
  target_link_libraries(mitcad-render PRIVATE mitcad_mac_work)
  set_target_properties(mitcad-render PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "$<TARGET_FILE_DIR:mitcad>"
    INSTALL_RPATH "@executable_path/../Frameworks")
  target_link_options(mitcad-render PRIVATE LINKER:-headerpad_max_install_names)
endif()
add_dependencies(mitcad mitcad-render)
if(APPLE)
  get_target_property(mitcad_frame_sources mitcad-render SOURCES)
  get_target_property(mitcad_frame_libraries mitcad-render LINK_LIBRARIES)
  get_target_property(mitcad_frame_includes mitcad-render INCLUDE_DIRECTORIES)
  get_target_property(mitcad_frame_definitions mitcad-render COMPILE_DEFINITIONS)
  add_executable(mitcad-render-service ${mitcad_frame_sources}
    render/MacRenderService.mm render/MacFrameSurface.cpp render/MacFrameMetal.mm render/MacCommandPayload.cpp)
  target_include_directories(mitcad-render-service PRIVATE ${mitcad_frame_includes})
  target_include_directories(mitcad-render-service SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
  target_compile_definitions(mitcad-render-service PRIVATE ${mitcad_frame_definitions}
    MITCAD_RENDER_RUNTIME_ENTRY MITCAD_RENDER_XPC_ENTRY)
  target_link_libraries(mitcad-render-service PRIVATE ${mitcad_frame_libraries}
    "-framework IOSurface" "-framework Foundation" "-framework Security" "-framework Metal")
  set(mitcad_render_service_dir "$<TARGET_FILE_DIR:mitcad>/../XPCServices/org.mitcad.renderer.xpc")
  set_target_properties(mitcad-render-service PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${mitcad_render_service_dir}/Contents/MacOS"
    INSTALL_RPATH "@executable_path/../../../../Frameworks")
  target_link_options(mitcad-render-service PRIVATE LINKER:-headerpad_max_install_names)
  configure_file(packaging/macos/RenderService.plist.in RenderService.plist @ONLY)
  add_custom_command(TARGET mitcad-render-service POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${CMAKE_CURRENT_BINARY_DIR}/RenderService.plist"
            "${mitcad_render_service_dir}/Contents/Info.plist"
    COMMAND /usr/bin/codesign --force --sign - "${mitcad_render_service_dir}" VERBATIM)
  target_sources(mitcad PRIVATE render/MacRenderClient.mm render/MacFrameSurface.cpp render/MacFrameDisplay.cpp render/MacCommandPayload.cpp)
  target_link_libraries(mitcad PRIVATE "-framework IOSurface" "-framework OpenGL" "-framework Security")
  set_source_files_properties(render/MacRenderService.mm render/MacRenderClient.mm render/MacFrameMetal.mm
    PROPERTIES COMPILE_OPTIONS -fblocks)
  add_dependencies(mitcad mitcad-render-service)
  set_property(TARGET mitcad APPEND PROPERTY LINK_DEPENDS "$<TARGET_FILE:mitcad-render-service>")
  # Packaging replaces this development signature with its selected identity.
  add_custom_command(TARGET mitcad POST_BUILD
    COMMAND /usr/bin/codesign --force --sign - "$<TARGET_BUNDLE_DIR:mitcad>" VERBATIM)
  include("${PROJECT_SOURCE_DIR}/cmake/MacRenderServiceTests.cmake")
  include("${PROJECT_SOURCE_DIR}/cmake/MacCommandPayloadTests.cmake")
  include("${PROJECT_SOURCE_DIR}/cmake/MacFrameMetalGlTest.cmake")
  if(BUILD_TESTING)
    add_executable(test_mac_frame_metal tests/mac_frame_metal.mm render/MacFrameMetal.mm)
    target_include_directories(test_mac_frame_metal PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
    target_compile_options(test_mac_frame_metal PRIVATE -fblocks)
    target_link_libraries(test_mac_frame_metal PRIVATE "-framework IOSurface" "-framework Foundation"
      "-framework Metal" mitcad_warnings)
    add_test(NAME app.render_surface_metal_macos COMMAND test_mac_frame_metal)
    set_tests_properties(app.render_surface_metal_macos PROPERTIES TIMEOUT 20 RUN_SERIAL TRUE SKIP_RETURN_CODE 77)
  endif()
endif()
if(APPLE AND BUILD_TESTING)
  # The renderer itself is the private embedded XPC service. Its normal
  # Qt/Cycles dependencies initialize with an untouched launchd bootstrap.
  get_target_property(mitcad_frame_probe_sources mitcad-render SOURCES)
  get_target_property(mitcad_frame_probe_libraries mitcad-render LINK_LIBRARIES)
  get_target_property(mitcad_frame_probe_includes mitcad-render INCLUDE_DIRECTORIES)
  get_target_property(mitcad_frame_probe_definitions mitcad-render COMPILE_DEFINITIONS)
  add_executable(mitcad-render-xpc-probe ${mitcad_frame_probe_sources} render/MacFrameXpcProbeService.mm)
  target_include_directories(mitcad-render-xpc-probe PRIVATE ${mitcad_frame_probe_includes})
  target_include_directories(mitcad-render-xpc-probe SYSTEM PRIVATE "${MITCAD_CGLTF_INCLUDE_DIR}")
  target_compile_definitions(mitcad-render-xpc-probe PRIVATE ${mitcad_frame_probe_definitions}
    MITCAD_RENDER_RUNTIME_ENTRY)
  target_link_libraries(mitcad-render-xpc-probe PRIVATE ${mitcad_frame_probe_libraries}
    "-framework IOSurface" "-framework Metal" "-framework Foundation" "-framework Security")
  # Retain the actual worker call graph under release ThinLTO as well; this
  # prerequisite must not reduce to a tiny Qt/Metal-only executable.
  target_link_options(mitcad-render-xpc-probe PRIVATE "LINKER:-u,_mitcad_render_runtime_main")
  set(mitcad_frame_xpc_app "${CMAKE_CURRENT_BINARY_DIR}/frame-xpc-probe.app")
  set(mitcad_frame_xpc_service "${mitcad_frame_xpc_app}/Contents/XPCServices/org.mitcad.renderer.probe.xpc")
  set_target_properties(mitcad-render-xpc-probe PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "${mitcad_frame_xpc_service}/Contents/MacOS"
    INSTALL_RPATH "@executable_path/../../../../Frameworks")
  configure_file(packaging/macos/FrameXpcProbeService.plist.in FrameXpcProbeService.plist @ONLY)
  add_custom_command(TARGET mitcad-render-xpc-probe POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${CMAKE_CURRENT_BINARY_DIR}/FrameXpcProbeService.plist"
            "${mitcad_frame_xpc_service}/Contents/Info.plist"
    COMMAND /usr/bin/codesign --force --sign - "${mitcad_frame_xpc_service}" VERBATIM)
  add_executable(test_mac_frame_xpc MACOSX_BUNDLE tests/mac_frame_xpc.mm render/MacFrameSurface.cpp render/FrameMemory.cpp)
  set_source_files_properties(render/MacFrameXpcProbeService.mm tests/mac_frame_xpc.mm
    PROPERTIES COMPILE_OPTIONS -fblocks)
  target_include_directories(test_mac_frame_xpc PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  target_link_libraries(test_mac_frame_xpc PRIVATE Qt6::Core
    "-framework IOSurface" "-framework Foundation" "-framework Security" mitcad_warnings)
  configure_file(packaging/macos/FrameXpcProbeApp.plist.in FrameXpcProbeApp.plist @ONLY)
  set_target_properties(test_mac_frame_xpc PROPERTIES OUTPUT_NAME frame-xpc-probe
    MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_BINARY_DIR}/FrameXpcProbeApp.plist")
  add_dependencies(test_mac_frame_xpc mitcad-render-xpc-probe)
  # A changed nested executable invalidates the outer seal even if the client
  # source is unchanged. Relink then sign the complete development bundle.
  set_property(TARGET test_mac_frame_xpc APPEND PROPERTY LINK_DEPENDS "$<TARGET_FILE:mitcad-render-xpc-probe>")
  add_custom_command(TARGET test_mac_frame_xpc POST_BUILD
    COMMAND /usr/bin/codesign --force --sign - "${mitcad_frame_xpc_app}" VERBATIM)
  add_test(NAME app.render_surface_xpc_macos COMMAND test_mac_frame_xpc)
  set_tests_properties(app.render_surface_xpc_macos PROPERTIES TIMEOUT 45)
endif()
# The GPU devices' kernels (mitcad#50, build-cycles.sh --cuda, --hip and
# the like) where the worker looks for them in a build folder: cycles/lib
# next to it.
if(MITCAD_CYCLES_KERNELS)
  add_custom_command(TARGET mitcad-render POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E make_directory "$<TARGET_FILE_DIR:mitcad-render>/cycles/lib"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different ${MITCAD_CYCLES_KERNELS}
            "$<TARGET_FILE_DIR:mitcad-render>/cycles/lib/"
    VERBATIM)
endif()
# Metal needs the complete source hierarchy at run time, not the flat
# compiled-kernel directory above. Keep the build bundle and installed
# bundle identical; the manifest also causes a relink/copy after a rebuild
# of the dependency prefix changes a runtime source file.
if(APPLE)
  set_property(TARGET mitcad-render APPEND PROPERTY LINK_DEPENDS "${MITCAD_CYCLES_RUNTIME}/source.sha256")
  add_custom_command(TARGET mitcad-render POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E rm -rf "$<TARGET_FILE_DIR:mitcad-render>/../Resources/cycles"
    COMMAND "${CMAKE_COMMAND}" -E copy_directory "${MITCAD_CYCLES_RUNTIME}"
            "$<TARGET_FILE_DIR:mitcad-render>/../Resources/cycles"
    VERBATIM)
endif()
# On Windows Open Image Denoise's DLLs next to it (vcpkg's come with
# vcpkg's applocal step).
if(MITCAD_OIDN_DLLS)
  add_custom_command(TARGET mitcad-render POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different ${MITCAD_OIDN_DLLS} "$<TARGET_FILE_DIR:mitcad-render>"
    VERBATIM)
endif()
# Likewise the oneAPI kernels' library and the SYCL runtime (mitcad#7165). On
# Linux the build's run path finds them in the prefix.
if(WIN32 AND MITCAD_CYCLES_ONEAPI_RUNTIME)
  add_custom_command(TARGET mitcad-render POST_BUILD
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different ${MITCAD_CYCLES_ONEAPI_RUNTIME} "$<TARGET_FILE_DIR:mitcad-render>"
    VERBATIM)
endif()
if(BUILD_TESTING)
  # The worker renders the test scene headless (no display needed).
  add_test(NAME app.render_worker
           COMMAND mitcad-render --bench 160x120 --samples 4
                   --output "${CMAKE_CURRENT_BINARY_DIR}/render-worker-test.png")
  set_tests_properties(app.render_worker PROPERTIES PASS_REGULAR_EXPRESSION "render-bench 160x120 samples 4")
  # Scene updates change only what changed (mitcad#49).
  add_test(NAME app.render_updates COMMAND mitcad-render --update-test)
  # In an environment of the render settings (mitcad#47): the outdoor sky
  # as the background, a polished ground at a height.
  add_test(NAME app.render_worker_environment
           COMMAND mitcad-render --bench 160x120 --samples 4
                   --environment "{\"environment\": {\"preset\": \"outdoor\", \"sun_elevation\": 0.4}, \"background\": {\"mode\": \"environment\"}, \"ground\": {\"reflections\": true, \"height\": -5}}"
                   --output "${CMAKE_CURRENT_BINARY_DIR}/render-worker-environment-test.png")
  set_tests_properties(app.render_worker_environment PROPERTIES
    PASS_REGULAR_EXPRESSION "render-bench 160x120 samples 4" FAIL_REGULAR_EXPRESSION "render-environment")
  # Render devices (mitcad#50). A device that is not there: the CPU
  # renders, and says why.
  add_test(NAME app.render_worker_fallback
           COMMAND mitcad-render --bench 64x48 --samples 2 --device NO_SUCH_DEVICE)
  set_tests_properties(app.render_worker_fallback PROPERTIES PASS_REGULAR_EXPRESSION
    "render-fallback There is no render device \"NO_SUCH_DEVICE\"; rendering on the CPU.*render-bench 64x48 samples 2.*render-device CPU")
  # A device that fails while it renders (the test hook fails the first
  # one, also the CPU): the CPU renders the same scene and view again.
  add_test(NAME app.render_worker_device_failure COMMAND mitcad-render --bench 64x48 --samples 2)
  set_tests_properties(app.render_worker_device_failure PROPERTIES
    ENVIRONMENT "MITCAD_RENDER_TEST_DEVICE_FAILURE=simulated device failure"
    PASS_REGULAR_EXPRESSION "render-fallback Rendering on the CPU: .* failed \\(simulated device failure\\).*render-bench 64x48 samples 2.*render-device CPU")
  # An exception that escapes Cycles' session thread (mitcad#2686: a GPU's
  # working memory that cannot be allocated, std::bad_alloc) ends the
  # worker with words and its own exit status, not abort() and a crash.
  # The log line records the render device, the stage the renderer reached
  # and the memory figures.
  add_test(NAME app.render_worker_thread_exception COMMAND mitcad-render --bench 64x48 --samples 2)
  set_tests_properties(app.render_worker_thread_exception PROPERTIES
    ENVIRONMENT "MITCAD_RENDER_TEST_THREAD_EXCEPTION=bad_alloc"
    PASS_REGULAR_EXPRESSION "render-thread-failed there was not enough memory to render \\(std::bad_alloc: .* render device .+ stage .+ Cycles memory [0-9]+ MiB in use, peak [0-9]+ MiB.* host memory [0-9]+ MiB free of [0-9]+ MiB"
    FAIL_REGULAR_EXPRESSION "Crash report|abort")
  # Open Image Denoise's own view of the GPUs (mitcad#202): its devices,
  # then a line per GPU (none without one).
  add_test(NAME app.render_worker_probe_denoiser COMMAND mitcad-render --probe-denoiser)
  set_tests_properties(app.render_worker_probe_denoiser PROPERTIES
    PASS_REGULAR_EXPRESSION "render-denoiser-probe Open Image Denoise [0-9.]+ finds: [^\r\n]*CPU")
  # The best GPU against the CPU: the same test scene, images close to each
  # other (8-bit sRGB: mean difference, 99th percentile). Skipped without a
  # GPU device (a machine without one, or a build without GPU devices).
  add_test(NAME app.render_worker_gpu
           COMMAND mitcad-render --bench 320x240 --samples 64 --device auto --compare cpu --tolerance 2:24
                   --output "${CMAKE_CURRENT_BINARY_DIR}/render-worker-gpu-test.png")
  set_tests_properties(app.render_worker_gpu PROPERTIES SKIP_RETURN_CODE 77
    PASS_REGULAR_EXPRESSION "render-compare (CUDA|OPTIX|HIP|METAL|ONEAPI) ")
  add_test(NAME app.render_required_metal_contract
    COMMAND "${CMAKE_COMMAND}" "-DWORKER=$<TARGET_FILE:mitcad-render>"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/render-required-metal-test.cmake")
  set_tests_properties(app.render_required_metal_contract PROPERTIES TIMEOUT 60)
  # Check completed denoising independently of render-device capabilities.
  if(APPLE)
    foreach(mode cpu failure cpu_previews failure_previews metal previews)
      add_test(NAME app.render_denoiser_${mode}
        COMMAND "${CMAKE_COMMAND}" "-DWORKER=$<TARGET_FILE:mitcad-render>" "-DMODE=${mode}"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/render-denoiser-test.cmake")
      set_tests_properties(app.render_denoiser_${mode} PROPERTIES
        TIMEOUT 220 SKIP_REGULAR_EXPRESSION "SKIP: Metal OIDN unavailable")
    endforeach()
  endif()
  # Each takes seconds; a hung GPU (mitcad#146) fails them in two minutes,
  # not at ctest's default of 25.
  set_tests_properties(app.render_worker app.render_updates app.render_worker_environment
                       app.render_worker_fallback app.render_worker_device_failure app.render_worker_gpu
                       app.render_worker_probe_denoiser app.render_worker_thread_exception
    PROPERTIES TIMEOUT 120)
  # On Windows the worker finds Qt's DLLs through PATH, as app.unit does.
  if(WIN32)
    set_tests_properties(app.render_worker app.render_updates app.render_worker_environment
                         app.render_worker_fallback app.render_worker_device_failure app.render_worker_gpu
                         app.render_worker_probe_denoiser app.render_worker_thread_exception
                         app.render_required_metal_contract
      PROPERTIES ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # The maps of a texture set (mitcad#314): generated normal, roughness,
  # metalness and occlusion maps on the test block change its image, or
  # leave it as it is where they equal what they replace.
  add_test(NAME app.render_texture_maps
           COMMAND mitcad-render --maps-test "${CMAKE_CURRENT_BINARY_DIR}/render-texture-maps")
  set_tests_properties(app.render_texture_maps PROPERTIES TIMEOUT 120 PASS_REGULAR_EXPRESSION "render-maps ok")
  if(WIN32)
    set_tests_properties(app.render_texture_maps PROPERTIES
      ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
  # Material swaps in a running session (mitcad#538): a body's material
  # changed to and from textured ones, back and forth, renders in it (not
  # black), as a renderer that starts with it; an image that cannot be read
  # any more when its material comes back is warned of.
  add_test(NAME app.render_material_swap
           COMMAND mitcad-render --swap-test "${CMAKE_CURRENT_BINARY_DIR}/render-material-swap")
  set_tests_properties(app.render_material_swap PROPERTIES TIMEOUT 180 PASS_REGULAR_EXPRESSION "render-swap ok")
  if(APPLE)
    add_test(NAME app.render_material_swap_metal
      COMMAND mitcad-render --swap-test "${CMAKE_CURRENT_BINARY_DIR}/render-material-swap-metal" --device metal)
    set_tests_properties(app.render_material_swap_metal PROPERTIES
      TIMEOUT 180 SKIP_RETURN_CODE 77 PASS_REGULAR_EXPRESSION "render-swap ok")
  endif()
  if(WIN32)
    set_tests_properties(app.render_material_swap PROPERTIES
      ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()

# The interface languages (mitcad#1460): the language chosen at start-up and
# its catalogues, built from app/translations and copied beside mitcad
# (cmake/Translations.cmake, before the bundle, which carries them).
target_sources(mitcad PRIVATE framework/Language.cpp framework/Language.hpp framework/ProgramFile.hpp)
# The model's messages in the interface language (mitcad#1284): matched to
# their templates (ModelMessageTemplates.cpp, generated from core/ by
# tools/translations) and translated in the context ModelMessage.
target_sources(mitcad PRIVATE framework/ModelMessages.cpp framework/ModelMessages.hpp
               framework/ModelMessageTemplates.cpp)
include("${PROJECT_SOURCE_DIR}/cmake/Translations.cmake")

# Insert › Component from Web (mitcad#1579, GitHub mitcad/Mitcad#191,
# app/COMMANDS.md "Component from Web"): an embedded browser with the user's
# own sites whose downloads of the formats MitCad imports, and zips of them,
# come into the design as components. The browser is the Chromium Embedded
# Framework (CEF, BSD-3-Clause, with Chromium's components under their
# licences), in the web browser component: the module mitcad-webbrowser, its
# subprocess helper and CEF's runtime, a package of its own per platform that
# MitCad downloads on first use and verifies with the release key; never
# part of the installers, the AppImage or the disk image. mitcad links
# nothing of CEF and starts without the component. What MitCad decides
# without the browser (the format filter, the name and part number, the
# sites, the temporary folders, the component's installation and checks)
# is in mitcad itself; the component is built by
# app/webbrowser/CMakeLists.txt, a directory of its own, where a CEF
# distribution is.
target_sources(mitcad PRIVATE
  webbrowser/BrowserComponent.cpp
  webbrowser/BrowserComponent.hpp
  webbrowser/BrowserComponentDownload.cpp
  webbrowser/BrowserComponentDownload.hpp
  webbrowser/BrowserComponentInstall.cpp
  webbrowser/BrowserComponentInstall.hpp
  webbrowser/BrowserModuleLoad.cpp
  webbrowser/BrowserModuleLoad.hpp
  webbrowser/ComponentBrowserHost.hpp
  webbrowser/ComponentWebFiles.cpp
  webbrowser/ComponentWebFiles.hpp
  webbrowser/MainWindowComponentWeb.cpp
  webbrowser/BrowserDiagnostics.cpp
  webbrowser/BrowserDiagnostics.hpp
  webbrowser/TutorialPageRules.cpp
  webbrowser/TutorialPageRules.hpp
  # The engine's files read ahead on Linux (mitcad#7276).
  webbrowser/BrowserReadAhead.cpp
  webbrowser/BrowserReadAhead.hpp)
# Whether the component's Chromium can start on this Windows (mitcad#2802):
# Windows' version read from kernelbase.dll's version resource, as Chromium
# reads it, before CEF starts.
target_sources(mitcad PRIVATE
  webbrowser/BrowserWindowsVersion.cpp
  webbrowser/BrowserWindowsVersion.hpp)
if(WIN32)
  target_link_libraries(mitcad PRIVATE version)
endif()
add_subdirectory(webbrowser)
# In-app tutorials (mitcad#2012, docs/tutorials.md): the guide step shown in
# a design window (one engine for a tutorial page's bridge and live MCP's
# ui_guide), the tutorial pane on the web browser component's module and the
# Start page's choice of the tutorial to start (mitcad#2346).
target_sources(mitcad PRIVATE
  tutorials/GuideBindings.cpp
  tutorials/GuideBindings.hpp
  tutorials/GuideDemonstration.cpp
  tutorials/GuideDemonstration.hpp
  tutorials/GuideStep.cpp
  tutorials/GuideStep.hpp
  tutorials/MainWindowGuide.cpp
  tutorials/MainWindowTutorials.cpp
  tutorials/TutorialChoice.cpp
  tutorials/TutorialChoice.hpp
  tutorials/TutorialGuide.cpp
  tutorials/TutorialGuide.hpp
  tutorials/TutorialSources.cpp
  tutorials/TutorialSources.hpp)
# The tutorial pane's places (mitcad#2367): left, right or centred, the
# move animated unless the system asks for reduced motion.
target_sources(mitcad PRIVATE
  framework/PaneMotion.cpp
  framework/PaneMotion.hpp
  tutorials/TutorialPlace.hpp)
# The guide's callout moved by hand for its step (mitcad#3133).
target_sources(mitcad PRIVATE tutorials/GuideCalloutPlace.hpp)
# Windows Explorer's thumbnails of designs (mitcad#1695): the thumbnail
# handler mitcad-thumbnails.dll; Windows only.
if(WIN32)
  add_subdirectory(thumbnails)
endif()

if(APPLE)
  # Configure the bundle after its render worker exists, so its
  # install rules include the worker, denoiser module and their libraries.
  option(MITCAD_3DXWARE_PREVIEW "Build a separately identified 3DxWare test application" OFF)
  include(packaging/macos/Bundle.cmake)
  # Finder's thumbnails of designs (mitcad#1696): the Quick Look extension
  # MitCadThumbnails.appex in the bundle's PlugIns.
  if(NOT MITCAD_3DXWARE_PREVIEW)
    include("${PROJECT_SOURCE_DIR}/cmake/MacQuickLook.cmake")
  endif()
endif()

# The browser's and the timeline's places logged again when they move (mitcad#262).
target_sources(mitcad PRIVATE framework/PlaceWatcher.hpp)
# The side panels' trees' common indentation (mitcad#393).
target_sources(mitcad PRIVATE framework/PanelTree.hpp)
# The hover of a tangent chain in Fillet, Chamfer and the face tools (mitcad#290).
target_sources(mitcad PRIVATE framework/CommandSessionHover.cpp)
# A new feature's operation and objects follow what the model chooses from
# the preview until the user picks them: Extrude's automatic operation
# (mitcad#289).
target_sources(mitcad PRIVATE framework/CommandSessionAuto.cpp)
# Texture sources in Edit Appearances (mitcad#315, app/materials): the
# TextureSource interface and its registry, local texture folders, the
# browser's grid, Use's command, Preferences' Textures group.
target_sources(mitcad PRIVATE
  materials/FolderTextureSource.cpp
  materials/FolderTextureSource.hpp
  materials/TextureBrowser.cpp
  materials/TextureBrowser.hpp
  materials/TexturePreferences.cpp
  materials/TexturePreferences.hpp
  materials/TextureSource.cpp
  materials/TextureSource.hpp
  materials/TextureUse.cpp
  materials/TextureUse.hpp)
# Poly Haven as an online texture source (mitcad#313, app/materials): the
# requests of the texture sources on the internet (Qt Network; files of a
# folder for UI tests) and the source. The unit tests give it a fake
# fetcher and never use the network.
target_sources(mitcad PRIVATE
  materials/PolyHavenTextureSource.cpp
  materials/PolyHavenTextureSource.hpp
  materials/TextureFetcher.cpp
  materials/TextureFetcher.hpp)
# The BUILD tab: frames of slot profiles with their connectors, panels and
# linear parts, the cut list and the parts list (mitcad#375, app/COMMANDS.md
# "BUILD"); QPdfWriter of Qt Gui writes the lists' PDFs.
target_sources(mitcad PRIVATE
  build/BuildCatalog.cpp
  build/BuildCatalog.hpp
  build/BuildLists.cpp
  build/BuildLists.hpp
  build/BuildModel.cpp
  build/BuildModel.hpp
  build/BuildParts.cpp
  build/Connections.cpp
  build/Connections.hpp
  build/DesignRead.cpp
  build/DesignRead.hpp
  build/OccurrenceComponents.cpp
  build/OccurrenceComponents.hpp
  build/FastenerClashes.cpp
  build/FastenerClashes.hpp
  commands/BuildCommands.cpp)
# The edit panel of a derived part: a BUILD part, or a component inserted
# with options (mitcad#1812, app/COMMANDS.md "Derived Component").
target_sources(mitcad PRIVATE commands/DerivedPartCommands.cpp)
# BUILD's End Cap: plates closing profiles' and tubes' ends (mitcad#2243,
# app/COMMANDS.md "End Cap").
target_sources(mitcad PRIVATE
  commands/BuildEndCapCommand.cpp
  commands/BuildEndCapCommand.hpp)
# BUILD's Trim/Extend: the ends of several profiles cut to one face
# (mitcad#8196, app/command-notes/trim-extend.md).
target_sources(mitcad PRIVATE
  commands/BuildTrimExtendCommand.cpp
  commands/BuildTrimExtendCommand.hpp)
# BUILD's Frame Plate: base plates, end plates, splice plates and gussets of
# a steel frame (mitcad#7286, app/command-notes/frame-plate.md).
target_sources(mitcad PRIVATE
  commands/BuildFramePlateCommand.cpp
  commands/BuildFramePlateCommand.hpp)
# The part picker's data (mitcad#418, app/library): the user's favourite
# parts and groups in the settings, the picker's order, the library parts
# the design uses (the model's `library_usage` query) and the groups' tree
# (mitcad#527).
target_sources(mitcad PRIVATE
  library/PartFavourites.cpp
  library/PartFavourites.hpp
  library/PartGroups.cpp
  library/PartGroups.hpp
  library/PartRegions.cpp
  library/PartRegions.hpp
  library/PartSuppliers.cpp
  library/PartSuppliers.hpp
  library/PartUnits.cpp
  library/PartUnits.hpp
  library/UsedParts.cpp
  library/UsedParts.hpp)
# The part picker (mitcad#418, app/library): the library's parts as a grid
# of pictures with favourites and the design's parts, a floating window for
# the part-choosing commands and Insert from Library's results.
target_sources(mitcad PRIVATE
  library/PartPicker.cpp
  library/PartPicker.hpp)
# The selected component's details and the tiles' pictures, read outside the
# UI thread (mitcad#7269).
target_sources(mitcad PRIVATE
  library/SelectedDetails.cpp
  library/SelectedDetails.hpp
  library/TilePictures.cpp
  library/TilePictures.hpp)
# Options of configurable components in the pickers and Edit Options…
# (mitcad#810): the `configure` answers read and the JSON sent (plain Qt
# Core), and the choosers.
target_sources(mitcad PRIVATE
  library/EditOptionsPanel.cpp
  library/EditOptionsPanel.hpp
  library/OptionChooser.cpp
  library/OptionChooser.hpp
  library/PartOptions.cpp
  library/PartOptions.hpp)
# The suppliers' articles of a library part's row as a table behind a
# button (mitcad#979): Insert from Library, Library Components and Edit Options….
target_sources(mitcad PRIVATE
  library/SupplierPartsDialog.cpp
  library/SupplierPartsDialog.hpp)
# The suppliers' shops (mitcad#950): the region and the shops chosen in
# Preferences (its Suppliers page), and the product links of the
# suppliers' part numbers (the model's `supplier_shops`, `supplier_links`).
target_sources(mitcad PRIVATE
  library/SupplierPreferences.cpp
  library/SupplierPreferences.hpp
  library/SupplierShops.cpp
  library/SupplierShops.hpp)
# My Part Numbers (mitcad#6168): the user's own list of suppliers' part
# numbers on Preferences' Suppliers page, its import and export (the
# library commands my_part_numbers, import_my_part_numbers,
# remove_my_part_numbers).
target_sources(mitcad PRIVATE
  library/MyPartNumbers.cpp
  library/MyPartNumbers.hpp)
# The web viewer's pages (mitcad#423, app/web, app/COMMANDS.md "Web
# page"): a design as one self-contained HTML file, File > Export > Web
# page. The viewer's files (app/web/viewer, its libraries in
# third_party/three) are resources under :/web-viewer/<repository path>,
# found by a glob that may find none (pageHtml then names the file the
# build lacks).
target_sources(mitcad PRIVATE
  web/DocumentContext.hpp
  web/WebBodies.cpp
  web/WebGlb.cpp
  web/WebGlb.hpp
  web/WebPage.cpp
  web/WebPage.hpp
  web/WebPageHtml.cpp)
# File > Export's glTF types (mitcad#1826): the page's bodies and the
# component tree as a .glb or .gltf file of the page's writer.
target_sources(mitcad PRIVATE
  web/GltfExport.cpp
  web/GltfExport.hpp)
# A library component's 3D view for MitCad Cloud (mitcad#8141), and the
# library sent with the views of its components.
target_sources(mitcad PRIVATE
  library/LibrarySending.cpp
  library/LibrarySending.hpp
  web/ComponentView.cpp
  web/ComponentView.hpp)
file(GLOB_RECURSE MITCAD_WEB_VIEWER_FILES CONFIGURE_DEPENDS
  "${PROJECT_SOURCE_DIR}/app/web/viewer/*" "${PROJECT_SOURCE_DIR}/third_party/three/*")
if(MITCAD_WEB_VIEWER_FILES)
  foreach(web_viewer_file IN LISTS MITCAD_WEB_VIEWER_FILES)
    file(RELATIVE_PATH web_viewer_alias "${PROJECT_SOURCE_DIR}" "${web_viewer_file}")
    set_source_files_properties("${web_viewer_file}" PROPERTIES QT_RESOURCE_ALIAS "${web_viewer_alias}")
  endforeach()
  qt_add_resources(mitcad web_viewer PREFIX /web-viewer FILES ${MITCAD_WEB_VIEWER_FILES})
endif()
# A project's web viewer (mitcad#423, app/web): File > Project > Web Viewer
# and Update Web Viewer, the Save that updates a design's page, the web/
# folder's index and designs.json (the pages: web/WebPage.hpp).
target_sources(mitcad PRIVATE
  web/MainWindowWeb.cpp
  web/ProjectWeb.cpp
  web/ProjectWeb.hpp)
# The orientation cube and its Home button in glass of their own
# (mitcad#430).
target_sources(mitcad PRIVATE
  view/ViewCube.cpp
  view/ViewCube.hpp
  view/AxisLetters.cpp
  view/AxisLetters.hpp)
# The orientation cube's face names and their height (mitcad#3131).
target_sources(mitcad PRIVATE
  view/ViewCubeLabel.cpp
  view/ViewCubeLabel.hpp)
# The card at the top of the view while Create Sketch waits for a plane
# (mitcad#474).
target_sources(mitcad PRIVATE
  view/ModeBanner.cpp
  view/ModeBanner.hpp)
# File > Export Drawing (mitcad#471, app/COMMANDS.md "Drawing"): its dialog
# and the choices it keeps (settings group drawing); the model writes the
# file (export_drawing).
target_sources(mitcad PRIVATE
  files/DrawingDialog.cpp
  files/DrawingDialog.hpp
  files/DrawingSettings.cpp
  files/DrawingSettings.hpp
  files/MainWindowDrawing.cpp)
# Drawings kept in the design (mitcad#707, app/COMMANDS.md "Drawings"): a
# drawing opened over the 3D view, its sheet painted from the model's
# drawing query, its tools as declarative definitions, the main window's
# Create Drawing and open and close.
target_sources(mitcad PRIVATE
  drawings/DrawingSheetView.cpp
  drawings/DrawingSheetView.hpp
  drawings/DrawingTemplates.cpp
  drawings/DrawingTemplates.hpp
  drawings/DrawingTools.cpp
  drawings/DrawingTools.hpp
  drawings/DrawingWorkspace.cpp
  drawings/DrawingWorkspace.hpp
  drawings/MainWindowDrawings.cpp)
# Drawing templates of the user's own (mitcad#1625): the title block editor
# on the sheet and a sheet's custom size in Create Drawing and Sheet….
target_sources(mitcad PRIVATE
  drawings/SheetSizeRows.cpp
  drawings/SheetSizeRows.hpp
  drawings/TitleBlockEditor.cpp
  drawings/TitleBlockEditor.hpp)
# Parameters in a drawing's texts (mitcad#2483): {param:Name} in a Text, a
# Note or a title block field, and Insert Parameter… in their editors' menus.
target_sources(mitcad PRIVATE
  drawings/ParameterInsert.cpp
  drawings/ParameterInsert.hpp
  drawings/ParameterReferences.cpp
  drawings/ParameterReferences.hpp)
# Sketch text from font files: Preferences' Fonts page and the font
# chooser of Edit Text (mitcad#473).
target_sources(mitcad PRIVATE
  sketch/FontFiles.cpp
  sketch/FontFiles.hpp)
# The sketch's origin and its x and y axes as picks for constraints and
# dimensions (mitcad#500).
target_sources(mitcad PRIVATE sketch/SketchAxes.cpp)
# The text a pick inside a letter or its counter stands for (mitcad#1369):
# Edit Text and Edit QR Code from a text's region.
target_sources(mitcad PRIVATE sketch/SketchTextPicks.cpp)
# Sketch Move/Copy (mitcad#1563): Point to Point's points picked with the
# sketch's snaps while the panel runs, Translate's handle, and the places
# they name and the objects' middle.
target_sources(mitcad PRIVATE sketch/SketchPlaces.cpp sketch/SketchCommandPicks.cpp)
# Chains of sketch curves: Offset's Chain Selection and a double-click on a
# curve, its closed loop or open chain (mitcad#1541).
target_sources(mitcad PRIVATE
  sketch/SketchChains.cpp
  sketch/SketchChains.hpp)
# Mount frames of any part and Place Part (mitcad#525, app/COMMANDS.md
# "Component libraries"): a library part placed by its frame on a face, a
# hole or a grid; the frames a manifest lists.
target_sources(mitcad PRIVATE
  commands/MountCommands.cpp
  commands/MountCommands.hpp
  library/MountFrames.cpp
  library/MountFrames.hpp
  library/KeptThreads.hpp
  library/KeptThreadsNote.cpp
  library/KeptThreadsNote.hpp
  library/ModeledThreadsPreview.cpp
  library/ModeledThreadsPreview.hpp
  library/PlacedLooks.cpp
  library/PlacedLooks.hpp)
# A timber frame's openings (mitcad#519, app/COMMANDS.md "Timber"): their
# rows, text form and checks, and the Openings window that edits them
# beside Wall's, Floor / Roof's and Timber Frame's panels.
target_sources(mitcad PRIVATE
  build/OpeningsWindow.cpp
  build/OpeningsWindow.hpp
  build/TimberOpenings.cpp
  build/TimberOpenings.hpp)
# The joint highlight (mitcad#523): a selected joint's sides, frames and
# occurrences in the view, from the `joints` query.
target_sources(mitcad PRIVATE
  MainWindowJointHighlight.cpp
  framework/JointHighlight.cpp
  framework/JointHighlight.hpp)
# Move Face (mitcad#531): its summary line ("MoveFace1: 2 faces of Body1,
# translate (...) mm"), for the panel, the log and the selection card.
target_sources(mitcad PRIVATE
  commands/MoveFaceText.cpp
  commands/MoveFaceText.hpp
  MainWindowMoveFace.cpp)
# Feature inputs where they were (mitcad#957): a selected or hovered
# Fillet's or Chamfer's picked edges as lines, from `feature_inputs`.
target_sources(mitcad PRIVATE
  MainWindowFeatureInputs.cpp)
# The Projects panel's rows (mitcad#529): compact marks for their state, a
# name elided in the middle.
target_sources(mitcad PRIVATE
  projects/ProjectRowText.cpp
  projects/ProjectRowText.hpp)
# File > Open from Project (mitcad#530): the projects browsed as folders,
# their designs searched by name.
target_sources(mitcad PRIVATE
  projects/ProjectBrowser.cpp
  projects/ProjectBrowser.hpp
  projects/ProjectBrowserData.cpp
  projects/ProjectBrowserData.hpp)
# The view's fit of a design's first bodies, once per design (mitcad#467;
# not again after every body was hidden and one shown).
target_sources(mitcad PRIVATE view/FirstBodiesFit.hpp)
# Bodies posed for a moment (a drag, an animation), only those that moved
# given to the view (mitcad#7018).
target_sources(mitcad PRIVATE view/PosedBodies.hpp)
# Section Analysis off the UI thread (mitcad#438): the section worker's
# rounds, and the window's clips, view and measurement through them.
target_sources(mitcad PRIVATE
  MainWindowSection.cpp
  framework/SectionWorker.cpp
  framework/SectionWorker.hpp)
# Section Analysis and Hide Above Sketch over a feature preview
# (mitcad#943): a preview's bodies clipped by the view's clip, the caps of
# a cut body.
target_sources(mitcad PRIVATE
  framework/SectionPreview.cpp
  framework/SectionPreview.hpp)

# Native scheduling, pool initialization and exception-safe QoS restoration
# (mitcad#556). No windows or renderer performance campaign.
if(APPLE AND BUILD_TESTING)
  add_executable(test_mac_work tests/mac_work.cpp
    framework/ModelWorker.cpp framework/ModelWorker.hpp
    framework/SectionWorker.cpp framework/SectionWorker.hpp)
  set_target_properties(test_mac_work PROPERTIES AUTOMOC ON)
  target_link_libraries(test_mac_work PRIVATE mitcad_mac_work mitcad_ffi mitcad_geometry mitcad_warnings)
  add_test(NAME app.macos_work COMMAND test_mac_work)
  set_tests_properties(app.macos_work PROPERTIES TIMEOUT 60)
endif()
# Fillet's and Chamfer's handles (mitcad#534): where the arrows of a
# rounding's radius and of a bevel's distances stand on an edge.
target_sources(mitcad PRIVATE
  commands/ChamferHandles.cpp
  commands/ChamferHandles.hpp)
# The patterns' Direction Type and Distance Type (mitcad#545): the panels'
# choices as the definitions' `symmetric` and `distance_type`, the length
# row's label, the options in the log.
target_sources(mitcad PRIVATE
  commands/PatternOptions.cpp
  commands/PatternOptions.hpp)

# The sketches a command shows for its time (mitcad#546): an edited
# feature's, as if their light bulbs were on, until its panel closes.
target_sources(mitcad PRIVATE view/CommandSketches.hpp)

# Change Parameters while a sketch or a feature is being created or edited
# (mitcad#564): SKETCH > MODIFY's entry, the parameter table's commands
# through an open panel's session, the panel's title row button.
target_sources(mitcad PRIVATE
  MainWindowParameterEdits.cpp
  framework/CommandPanelHeader.cpp
  framework/CommandSessionParameters.cpp
  framework/ParameterEdits.cpp
  framework/ParameterEdits.hpp)

# Expression fields' parameter suggestions while typing, the fx browser,
# name = value and Add User Parameter (mitcad#567, mitcad#568): feature
# panels, sketch dimensions and tool values, the parameter table.
target_sources(mitcad PRIVATE
  framework/ParameterSuggest.cpp
  framework/ParameterSuggest.hpp
  framework/ParameterField.cpp
  framework/ParameterField.hpp)

# Immutable edit-operation policy and manual override of delayed replies
# (mitcad#575): plain Qt Core, shared with the command session.
target_sources(mitcad PRIVATE framework/AutoOperationPolicy.hpp)

# Auto-update of the library sources (mitcad#576, app/COMMANDS.md "Component
# libraries"): the sources' settings (plain Qt Core) and the background fetch
# at start-up.
target_sources(mitcad PRIVATE
  files/LibraryAutoUpdate.cpp
  files/LibraryAutoUpdate.hpp
  files/LibrarySettings.cpp)

# The selection card's Create row (mitcad#619, app/COMMANDS.md "What the
# framework does"): up to four CREATE commands that fit the selection,
# Extrude first, under the selection's text.
target_sources(mitcad PRIVATE
  framework/SelectionCreate.cpp
  framework/SelectionCreate.hpp
  MainWindowSelectionCreate.cpp)

# The updates' test hooks (mitcad#921, docs/updates.md#the-test-hooks): the
# update source read as a release (MITCAD_UPDATE_TEST_HOOKS 0) and as a
# test build (1), whatever this build's option, with the tests' variables
# set; a manifest signed with their key by mitcad-release is refused by the
# release and accepted by the test build.
if(BUILD_TESTING AND TARGET mitcad-release)
  foreach(mitcad_update_build IN ITEMS release hooks)
    add_executable(test_update_source_${mitcad_update_build} tests/update_source.cpp update/UpdateSettings.cpp
      update/UpdateSettings.hpp)
    target_include_directories(test_update_source_${mitcad_update_build} PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
    target_compile_definitions(test_update_source_${mitcad_update_build} PRIVATE
      MITCAD_VERSION="${PROJECT_VERSION}" MITCAD_UPDATE_KEY="${mitcad_update_keys}"
      MITCAD_TRIAL_KEY="${mitcad_trial_keys}")
    target_link_libraries(test_update_source_${mitcad_update_build} PRIVATE Qt6::Core mitcad_ffi mitcad_warnings)
    add_dependencies(test_update_source_${mitcad_update_build} mitcad-release)
    add_test(NAME app.update_source_${mitcad_update_build}
      COMMAND test_update_source_${mitcad_update_build} "$<TARGET_FILE:mitcad-release>")
    set_tests_properties(app.update_source_${mitcad_update_build} PROPERTIES TIMEOUT 120
      ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
  target_compile_definitions(test_update_source_release PRIVATE MITCAD_UPDATE_TEST_HOOKS=0)
  target_compile_definitions(test_update_source_hooks PRIVATE MITCAD_UPDATE_TEST_HOOKS=1)
endif()

# Print Analysis (mitcad#620, app/COMMANDS.md "Print Analysis"): the panel's
# settings (group print_analysis), the definition, the queries and their
# answers in words; the shown analysis' overlay in the window and the view.
target_sources(mitcad PRIVATE
  MainWindowPrintAnalysis.cpp
  commands/PrintAnalysis.cpp
  commands/PrintAnalysis.hpp
  view/PrintOverlay.cpp
  view/PrintOverlay.hpp)

target_sources(mitcad PRIVATE framework/TestDriverManipulators.cpp)
target_sources(mitcad PRIVATE framework/TestDriverChrome.cpp)
target_sources(mitcad PRIVATE framework/MacToolButtonStyle.cpp framework/MacToolButtonStyle.hpp
               framework/TestDriverMacControls.cpp)
target_sources(mitcad PRIVATE framework/TestDriverDialogs.cpp platform/MacDialogs.hpp)


# Measure's history (mitcad#648, app/COMMANDS.md "Measure's history"): the
# rows kept while the design is open and their list in the Measure panel.
target_sources(mitcad PRIVATE
  MainWindowMeasureHistory.cpp
  commands/MeasureHistory.cpp
  commands/MeasureHistory.hpp
  commands/MeasureHistoryView.cpp
  commands/MeasureHistoryView.hpp)

# Print settings and materials (mitcad#640, mitcad#654, mitcad#655;
# app/COMMANDS.md "Materials and print settings"): the key table's
# categories and values, the shared settings form and its fields, the
# Materials window, the profile editor, the import's summary and Details…,
# the command panel's note row (3D Print's update bar and import line) and
# Show Build Volume in the view.
target_sources(mitcad PRIVATE
  framework/NoteRow.cpp
  framework/NoteRow.hpp
  print/PrintKeys.cpp
  print/PrintKeys.hpp
  print/LibraryChanges.cpp
  print/LibraryChanges.hpp
  print/ComboHeading.cpp
  print/ComboHeading.hpp
  print/LibraryChangesBar.cpp
  print/LibraryChangesBar.hpp
  print/LibraryPlaceList.cpp
  print/LibraryPlaceList.hpp
  print/LibraryPlaces.cpp
  print/LibraryPlaces.hpp
  print/PrintLibrary.cpp
  print/PrintLibrary.hpp
  print/SettingField.cpp
  print/SettingField.hpp
  print/SettingsForm.cpp
  print/SettingsForm.hpp
  print/SlicerDefaultChoice.cpp
  print/SlicerDefaultChoice.hpp
  print/PrintImportSummary.cpp
  print/PrintImportSummary.hpp
  print/ImportDetailsDialog.cpp
  print/ImportDetailsDialog.hpp
  print/MaterialsDialog.cpp
  print/MaterialsDialog.hpp
  print/ProfilesDialog.cpp
  print/ProfilesDialog.hpp
  print/OwnSettingsDialog.cpp
  print/OwnSettingsDialog.hpp
  view/BuildVolume.cpp)
# The models the print managers work through (mitcad#704, mitcad#1135):
# the open design's, or with no design open one of their own on the
# user's and the project's libraries.
target_sources(mitcad PRIVATE
  print/PrintItemsHost.cpp
  print/PrintItemsHost.hpp)
# The print patterns' icons in the settings' drop-downs (mitcad#7112).
target_sources(mitcad PRIVATE
  print/PatternIcons.cpp
  print/PatternIcons.hpp)
# Import from Slicer (mitcad#829): the one import of 3D Print and the
# print managers, its file dialog, line and Details…; the
# presets of an installed slicer to tick (mitcad#830).
target_sources(mitcad PRIVATE
  print/SlicerImport.cpp
  print/SlicerImport.hpp
  print/SlicerPresetsDialog.cpp
  print/SlicerPresetsDialog.hpp)

# The nozzle each filament of a print plate prints with (mitcad#6676): Plate
# Settings' rows, and the plate asked for after an import.
target_sources(mitcad PRIVATE
  print/NozzleAssignments.cpp
  print/NozzleAssignments.hpp
  print/NozzlePlatesDialog.cpp
  print/NozzlePlatesDialog.hpp)

# Purge volumes on filament changes (mitcad#705): 3D Print's table of the
# filament slots.
target_sources(mitcad PRIVATE
  print/PurgeVolumesDialog.cpp
  print/PurgeVolumesDialog.hpp)

# Filament changes at planes, faces and heights in Send to Slicer
# (mitcad#1643): the panel's section, the Filament Change window and the
# view's print colours and rings.
target_sources(mitcad PRIVATE
  files/MainWindowFilamentChanges.cpp
  print/FilamentChangeDialog.cpp
  print/FilamentChangeDialog.hpp
  view/FilamentChangeOverlay.cpp)

# A filament's variants per printer and nozzle (mitcad#1054): the Variants
# tab of the Materials window.
target_sources(mitcad PRIVATE
  print/MaterialVariantsPage.cpp
  print/MaterialVariantsPage.hpp)

# A material's appearances (mitcad#1055): the appearance picker, a button
# with the swatch that opens the appearance library as a popover.
target_sources(mitcad PRIVATE
  print/AppearancePicker.cpp
  print/AppearancePicker.hpp)

# Placement by picked geometry (mitcad#656, app/COMMANDS.md "Placement by
# picked geometry"): the placement input every part placed by a pick
# shares, its plane geometry, and Gear Pair and Belt Drive.
target_sources(mitcad PRIVATE
  commands/DriveCommands.cpp
  commands/PlaceGeometry.cpp
  commands/PlaceGeometry.hpp
  commands/PlaceInputs.cpp
  commands/PlaceInputs.hpp)

# Measurement objects (mitcad#649, app/COMMANDS.md "Measurement objects"):
# Keep in the Measure panel, the browser's Measurements, the dimensions
# over the view, View > Export Snapshot and the measurements over Render
# Image's image.
target_sources(mitcad PRIVATE
  MainWindowMeasurements.cpp
  view/MeasurementDrawing.cpp
  view/MeasurementDrawing.hpp
  view/MeasurementOverlay.cpp
  view/MeasurementOverlay.hpp
  view/Snapshot.cpp
  view/SnapshotDialog.cpp
  view/SnapshotDialog.hpp
  view/ViewSnapshot.cpp
  # View › Quick Snapshot (mitcad#5432): the view saved without a dialog
  # as the next numbered file; Save… of the Render workspace numbers too.
  view/QuickSnapshot.cpp
  view/QuickSnapshot.hpp
  framework/NumberedFileName.cpp
  framework/NumberedFileName.hpp
  # File > Export Turntable (mitcad#2523): frames through the turned
  # camera, the video by the FFmpeg program; the scene of Render Image
  # shared with its rendered frames.
  render/ShownScene.cpp
  render/ShownScene.hpp
  view/Turntable.cpp
  view/Turntable.hpp
  view/TurntableDialog.cpp
  view/TurntableDialog.hpp
  view/TurntableExport.cpp
  # Export Turntable's Preview (mitcad#5433): the frames' cameras on the view.
  view/TurntablePreviewView.cpp
  # View › Turntable (mitcad#3249): the live view turned on and on by the
  # same camera, at each frame the view draws.
  view/LiveTurntable.hpp
  view/LiveTurntableView.cpp
  view/ViewTurntable.cpp
  # Annotations (mitcad#702): their window, editor and dialogs, and the
  # view's clicks and drags on them.
  MainWindowAnnotations.cpp
  view/AnnotationDialogs.cpp
  view/AnnotationDialogs.hpp
  view/AnnotationsWindow.cpp
  view/AnnotationsWindow.hpp)
# The annotations' technical lettering (mitcad#902, an ISO 3098 type B style
# font in third_party/fonts/iso-lettering, LGPL-3.0 with the font exception):
# a file of its own beside the executables, loaded at run time
# (measurementFontFamily), never linked in. A macOS bundle takes it into
# Resources/fonts (packaging/macos/Bundle.cmake). Without the file the
# annotations take the UI's font.
set(MITCAD_LETTERING "${PROJECT_SOURCE_DIR}/third_party/fonts/iso-lettering/lettering.ttf")
if(EXISTS "${MITCAD_LETTERING}")
  if(NOT APPLE)
    add_custom_command(TARGET mitcad POST_BUILD
      COMMAND "${CMAKE_COMMAND}" -E make_directory "$<TARGET_FILE_DIR:mitcad>/fonts"
      COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${MITCAD_LETTERING}" "$<TARGET_FILE_DIR:mitcad>/fonts/lettering.ttf"
      VERBATIM)
  endif()
  if(BUILD_TESTING)
    add_custom_command(TARGET test_app POST_BUILD
      COMMAND "${CMAKE_COMMAND}" -E make_directory "$<TARGET_FILE_DIR:test_app>/fonts"
      COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${MITCAD_LETTERING}" "$<TARGET_FILE_DIR:test_app>/fonts/lettering.ttf"
      VERBATIM)
  endif()
else()
  message(STATUS "No annotation lettering (${MITCAD_LETTERING}): the annotations take the UI's font")
endif()

# Navigation settings and actual camera input (mitcad#688).
target_sources(mitcad PRIVATE framework/TestDriverNavigation.cpp)

# Text-based formula assistance and the shared larger editor (mitcad#668).
target_sources(mitcad PRIVATE framework/FormulaEditor.cpp framework/FormulaEditor.hpp
                 framework/TestDriverFormula.cpp)

# Isolated assistant setup plans, quoting and atomic configuration writes.
if(BUILD_TESTING)
  add_executable(test_assistant_client tests/assistant_client.cpp)
  target_link_libraries(test_assistant_client PRIVATE Qt6::Core mitcad_warnings)
  mitcad_utf8_code_page(test_assistant_client)
  add_dependencies(mitcad test_assistant_client)
endif()

# Copy, Cut and Paste of sketch geometry (mitcad#788): the sketch fragment
# on the clipboard and the Paste tool.
target_sources(mitcad PRIVATE sketch/SketchClipboard.cpp sketch/SketchClipboard.hpp)
# Copy, Cut and Paste in a 3D sketch, and a 2D sketch's copy pasted into
# one (mitcad#1661).
target_sources(mitcad PRIVATE sketch/Sketch3dClipboard.cpp)
# Sketch blocks (mitcad#2110): Create, Insert, Explode and Edit Block, and
# an instance picked as one.
target_sources(mitcad PRIVATE sketch/SketchBlocks.cpp MainWindowSketchBlocks.cpp)

# Redefine Sketch Plane (mitcad#787): a sketch moved to another plane or
# face and placed there by an offset, a move, a rotation and a flip.
target_sources(mitcad PRIVATE commands/SketchPlaneCommands.cpp)

# Image references (mitcad#782, app/COMMANDS.md "Image references"): the
# Image Reference panel, the images drawn in the view and their
# calibration by two points clicked on them.
target_sources(mitcad PRIVATE
  MainWindowImageReferences.cpp
  view/ImageCalibration.cpp
  view/ImageCalibration.hpp
  view/ImageDepthOrder.cpp
  view/ImageDepthOrder.hpp
  view/ImageReferenceView.cpp
  view/ImageReferences.cpp
  view/ImageReferences.hpp)

# HEIF images of image references: view/ImageFile.* decodes an image
# reference's file, the formats other than HEIF through Qt, HEIF through
# view/HeifDecoder.* (mitcad#1304): the operating system's decoder, in
# every build, MitCad shipping none: ImageIO on macOS, WIC with the
# system's HEIF decoder on Windows (windowscodecs, ole32), the
# distribution's libheif loaded at run time on Linux and the BSDs (QLibrary;
# never linked or shipped, no header needed). A build with MITCAD_HEIF (the
# top CMakeLists.txt, off by default, releases included; mitcad#850) links
# libheif with its HEVC decoder libde265 from vcpkg instead (the manifest's
# feature `heif`, without encoders); libheif and libde265 are LGPL: shared
# libraries only, never linked statically (docs/development.md, "Licence
# policy").
set(mitcad_heif_sources view/ImageFile.cpp view/ImageFile.hpp view/HeifDecoder.cpp view/HeifDecoder.hpp
    platform/PlatformHeif.hpp)
if(WIN32)
  list(APPEND mitcad_heif_sources platform/windows/HeifWic.cpp)
  set(mitcad_heif_platform_libraries windowscodecs ole32)
elseif(APPLE)
  list(APPEND mitcad_heif_sources platform/macos/HeifImageIO.mm)
  set_source_files_properties(platform/macos/HeifImageIO.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
  set(mitcad_heif_platform_libraries "-framework ImageIO" "-framework CoreGraphics" "-framework CoreFoundation"
      "-framework Foundation")
else()
  list(APPEND mitcad_heif_sources platform/unix/HeifUnix.cpp view/HeifLibrary.cpp view/HeifLibrary.hpp)
  set(mitcad_heif_platform_libraries "")
endif()
target_sources(mitcad PRIVATE ${mitcad_heif_sources})
if(mitcad_heif_platform_libraries)
  target_link_libraries(mitcad PRIVATE ${mitcad_heif_platform_libraries})
endif()
if(MITCAD_HEIF)
  find_package(libheif CONFIG REQUIRED)
  if(TARGET libheif::heif)
    set(mitcad_heif_target libheif::heif)
  elseif(TARGET heif)
    set(mitcad_heif_target heif)
  else()
    message(FATAL_ERROR "libheif's CMake package has no target heif")
  endif()
  get_target_property(mitcad_heif_type ${mitcad_heif_target} TYPE)
  if(NOT mitcad_heif_type STREQUAL "SHARED_LIBRARY")
    message(FATAL_ERROR "libheif (LGPL) must be a shared library, not ${mitcad_heif_type}: use a dynamic vcpkg triplet")
  endif()
  # A Debug build links libheif's release library, as OCCT's (the top
  # CMakeLists.txt, MITCAD_OCCT_RELEASE_IN_DEBUG). Its debug one put vcpkg's
  # debug/lib before lib in the executable's RUNPATH, and the loader then
  # took OCCT's debug libraries, which have the same names as the release
  # ones: every OCCT computation several times slower (the UI tests'
  # previews and recomputes ran out of time, mitcad#850). Since mitcad#7017
  # OCCT's release folder is first in every RUNPATH, whatever is linked.
  if(MITCAD_OCCT_RELEASE_IN_DEBUG AND NOT WIN32)
    get_target_property(mitcad_heif_imported ${mitcad_heif_target} ALIASED_TARGET)
    if(NOT mitcad_heif_imported)
      set(mitcad_heif_imported ${mitcad_heif_target})
    endif()
    set_target_properties(${mitcad_heif_imported} PROPERTIES MAP_IMPORTED_CONFIG_DEBUG "Release")
  endif()
  # libde265, which only libheif links: a shared library too, when its
  # package names a target to check.
  find_package(libde265 CONFIG QUIET)
  foreach(mitcad_de265_target IN ITEMS libde265::de265 de265 libde265)
    if(TARGET ${mitcad_de265_target})
      get_target_property(mitcad_de265_type ${mitcad_de265_target} TYPE)
      if(NOT mitcad_de265_type STREQUAL "SHARED_LIBRARY")
        message(FATAL_ERROR "libde265 (LGPL) must be a shared library, not ${mitcad_de265_type}")
      endif()
    endif()
  endforeach()
  target_link_libraries(mitcad PRIVATE ${mitcad_heif_target})
  target_compile_definitions(mitcad PRIVATE MITCAD_HEIF=1)
  if(BUILD_TESTING)
    target_link_libraries(test_app PRIVATE ${mitcad_heif_target})
    target_compile_definitions(test_app PRIVATE MITCAD_HEIF=1)
  endif()
endif()

# The rule block editor of the Configurations window (mitcad#808,
# app/COMMANDS.md "The rule block editor"): a rule's blocks and their JSON,
# the native canvas and palette, and the Rules page that
# browser/ConfigurationRulesPage.cpp puts in the window.
target_sources(mitcad PRIVATE
  configurations/RuleBlocks.cpp
  configurations/RuleBlocks.hpp
  configurations/RuleCanvas.cpp
  configurations/RuleCanvas.hpp
  configurations/RulesPage.cpp
  configurations/RulesPage.hpp)

# Tables of a design (mitcad#667, docs/table-lookups.md): the Tables tab of
# Change Parameters.
target_sources(mitcad PRIVATE browser/TablesPage.cpp browser/TablesPage.hpp)

# Card widths and windows within the visible screen (mitcad#818): the test
# steps of both frontends, and in the AppKit frontend the cards' width
# handles and the secondary windows' scrolling body and screen fitting.
target_sources(mitcad PRIVATE framework/TestDriverWindowFit.cpp)
if(APPLE AND MITCAD_MACOS_NATIVE_UI)
  target_sources(mitcad PRIVATE
    platform/macos/NativeCardWidths.hpp platform/macos/NativeCardWidths.mm
    platform/macos/NativeWindowFit.hpp platform/macos/NativeWindowFit.mm)
  set_source_files_properties(platform/macos/NativeCardWidths.mm platform/macos/NativeWindowFit.mm
    PROPERTIES COMPILE_OPTIONS -fobjc-arc)
endif()

# The Sketch page of Preferences (mitcad#860): the first dimension that
# scales the whole sketch to it.
target_sources(mitcad PRIVATE sketch/SketchPreferences.cpp sketch/SketchPreferences.hpp)
# Hide a sketch when a feature uses it (mitcad#2393, mitcad#3414): the
# choice and its setting, read by the unit test used_sketch_hiding.
target_sources(mitcad PRIVATE sketch/UsedSketchHiding.cpp sketch/UsedSketchHiding.hpp)

# 3D mice (mitcad#951, docs/rendering.md "Navigation"): the view's mapping
# and the controller, the camera's side in OcctViewer, and the platform
# backends, including optional routes through an installed 3DxWare driver.
target_sources(mitcad PRIVATE
  platform/SpaceMouseDevice.hpp
  platform/SpaceMouseDriverReports.hpp
  view/SpaceMouseButtons.hpp
  view/SpaceMouseCamera.hpp
  view/SpaceMouseController.cpp
  view/SpaceMouseController.hpp
  view/SpaceMouseNavigation.hpp
  view/SpaceMouseSheet.hpp
  view/SpaceMouseTiming.hpp
  view/SpaceMouseView.cpp
  view/SpaceMouseWheelGuard.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE
    platform/windows/SpaceMouseWindows.cpp
    platform/windows/SpaceMouse3DxWare.cpp
    platform/windows/SpaceMouse3DxWare.hpp)
  # HID device names and the system Program Files path for the optional driver.
  target_link_libraries(mitcad PRIVATE hid shell32)
elseif(APPLE)
  target_sources(mitcad PRIVATE
    platform/macos/SpaceMouseMac.cpp
    platform/macos/SpaceMouse3DxWare.cpp
    platform/macos/SpaceMouse3DxWare.hpp
    platform/StoredSettingsMove.hpp
    platform/macos/StoredSettingsMove.cpp)
  if(MITCAD_3DXWARE_PREVIEW)
    target_compile_definitions(mitcad PRIVATE MITCAD_3DXWARE_PREVIEW)
  endif()
  target_link_libraries(mitcad PRIVATE "-framework IOKit" "-framework CoreFoundation")
else()
  target_sources(mitcad PRIVATE platform/unix/SpaceMouseSpnav.cpp)
  if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    target_sources(mitcad PRIVATE
      platform/unix/SpaceMouseMagellan.cpp
      platform/unix/SpaceMouseMagellan.hpp)
  endif()
endif()
# The three-finger scroll on Windows (mitcad#3624): a precision touchpad's
# HID reports through Raw Input, the slide handed to the view as Linux's
# platforms hand it; inline stubs elsewhere.
target_sources(mitcad PRIVATE platform/PrecisionTouchpad.hpp platform/PrecisionTouchpadReports.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/PrecisionTouchpadWindows.cpp)
  # HidP_* and the touchpad setting's registry value.
  target_link_libraries(mitcad PRIVATE hid advapi32)
endif()
# The AI chat panel (mitcad#947, docs/ai-chat.md): the user's own agent
# through its own interface (agent/ChatAgent.hpp; Claude Code, Codex), the
# Qt panel, its approvals enforced by the live server (mcp/ChatGate.hpp),
# one undo step per message and the history per design. The chat's own
# logic is Rust (core/mcp/src/chat.rs, agent_chat through the bridge).
target_sources(mitcad PRIVATE
  agent/ChatAgent.hpp
  agent/ChatController.cpp agent/ChatController.hpp
  agent/ChatHistoryStore.cpp agent/ChatHistoryStore.hpp
  agent/ChatLogic.hpp
  agent/ChatPanel.cpp agent/ChatPanel.hpp
  agent/ChatPreferences.cpp agent/ChatPreferences.hpp
  agent/ChatSettings.cpp agent/ChatSettings.hpp
  agent/ClaudeCodeAgent.cpp agent/ClaudeCodeAgent.hpp
  agent/CodexAgent.cpp agent/CodexAgent.hpp
  agent/MainWindowChat.cpp
  mcp/ChatGate.hpp)
# Check again's decisions (mitcad#1155): plain functions of the readiness.
target_sources(mitcad PRIVATE agent/AccountCheck.hpp)
# API endpoints and local models in the chat (phase 2 of mitcad#947): the
# Anthropic API, Ollama, LM Studio and a custom OpenAI-compatible endpoint,
# whose tool loop runs in MitCad (core/mcp/src/chat/api.rs) over Qt Network
# and the chat's own connection to the live listener; their keys in the
# keychain (QtKeychain, as files/Keychain.cpp).
target_sources(mitcad PRIVATE agent/ApiAgent.cpp agent/ApiAgent.hpp)
# A custom command over the Agent Client Protocol in the chat (mitcad#1198).
target_sources(mitcad PRIVATE agent/AcpAgent.cpp agent/AcpAgent.hpp)
# What Claude Code, Codex and a custom command share (mitcad#6469): the
# program started, read, given its time to end and ended.
target_sources(mitcad PRIVATE agent/ProgramAgent.cpp agent/ProgramAgent.hpp)
# Sign in Again (mitcad#1585): the agent's own sign-out and sign-in in a
# terminal window, the terminal and the script chosen by plain functions.
target_sources(mitcad PRIVATE agent/SignInCommands.hpp agent/SignInTerminal.cpp agent/SignInTerminal.hpp)
# The AppKit frontend's Chat card (mitcad#1075): the same panel through the
# presenter bridge, in a card whose host keeps the conversation's end in
# sight.
if(APPLE AND MITCAD_MACOS_NATIVE_UI)
  target_sources(mitcad PRIVATE platform/macos/NativeChatCard.hpp platform/macos/NativeChatCard.mm)
  set_source_files_properties(platform/macos/NativeChatCard.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
endif()
if(BUILD_TESTING)
  # The chat's UI tests' scripted agent (tools/ui-chat-test.py): Claude
  # Code's stream-json (as `claude`), Codex's app server (as `codex`) or the
  # Agent Client Protocol (as `acp-test-agent`, mitcad#1198) on stdin and
  # stdout, the real bridge as its MCP server; no AI. It is never installed.
  add_executable(test_chat_agent tests/chat_test_agent.cpp)
  target_link_libraries(test_chat_agent PRIVATE Qt6::Core mitcad_warnings)
  mitcad_utf8_code_page(test_chat_agent)
  add_dependencies(mitcad test_chat_agent)
endif()

# A stored view's height set as OCCT's camera scale through the view's
# aspect (mitcad#959): OcctViewer::setCamera restores named views and Home
# at any aspect; the unit tests use OCCT's cameras (TKService).
target_sources(mitcad PRIVATE view/CameraHeight.hpp)
# Perspective with Orthographic Faces (mitcad#2473): orthographic while the
# camera looks along a face direction, the height at the target kept.
target_sources(mitcad PRIVATE view/FaceProjection.hpp)
# Create Sketch and the Construct commands ask whether to activate the
# component of a picked face, plane or edge (mitcad#960, app/COMMANDS.md
# "Activating the picked component"): the decision and the question, and
# the main window's side.
target_sources(mitcad PRIVATE
  browser/ActivateQuestion.cpp
  browser/ActivateQuestion.hpp
  MainWindowActivate.cpp)
# A feature that changes the picked body (Fillet, Chamfer, Shell, ...) on
# another component's body activates that component without a question
# (mitcad#1634, app/COMMANDS.md "Activating the picked component"): the
# command table and the decisions, plain Qt Core.
target_sources(mitcad PRIVATE browser/ActivateOnPick.cpp browser/ActivateOnPick.hpp)
# A feature's build state on the timeline and the selection card
# (mitcad#961): the cell's fill, its status ring inside the selection's and
# the status badge that stays in every state; plain Qt Gui.
target_sources(mitcad PRIVATE browser/FeatureStatus.cpp browser/FeatureStatus.hpp)
# The notices' levels and their one presentation per level (mitcad#1040,
# docs/ui-conventions.md "Messages and severity"): word, icon, color role,
# highlight box fill and lifetime, shared by Qt and AppKit; plain Qt Gui.
target_sources(mitcad PRIVATE framework/NoticeLevel.cpp framework/NoticeLevel.hpp)
# The sketch points' markers and the overlay's highlights with the markers over
# them (mitcad#946): plain Qt Gui, painted into images in the test.
target_sources(mitcad PRIVATE sketch/PointMarkers.cpp sketch/PointMarkers.hpp)
# Commands pinned to the toolbar (mitcad#1001, app/COMMANDS.md "Pinned
# commands"): the user's pins per tab, kept in the settings; the Ribbon
# shows each as a button in its own group (mitcad#1084).
target_sources(mitcad PRIVATE framework/ToolbarPins.cpp framework/ToolbarPins.hpp)
# Dogbone in the SOLID tab's MODIFY group (mitcad#1011): relief cuts at a
# body's inside corners.
target_sources(mitcad PRIVATE commands/DogboneCommands.cpp)
# The Tool choice of the commands that ask for a cutter (mitcad#7226).
target_sources(mitcad PRIVATE commands/CutterChoice.cpp commands/CutterChoice.hpp)
# Kerf Cuts in the Solid tab's Modify group (mitcad/Mitcad#964): kerfs cut
# into a board so that it bends to a radius.
target_sources(mitcad PRIVATE commands/KerfCutsCommands.cpp)
# Bend Board, right after Kerf Cuts: bends a board the Kerf Cuts cut around
# each kerf.
target_sources(mitcad PRIVATE commands/BendBoardCommands.cpp)
# The result lines of both panels.
target_sources(mitcad PRIVATE commands/BoardResultLines.cpp commands/BoardResultLines.hpp)
# Flatten Board and Bend Again, right after Bend Board: a bent board
# switched between its two shapes, also from its row in the Browser.
target_sources(mitcad PRIVATE commands/BoardSwitchCommands.cpp commands/BoardSwitchCommands.hpp
               browser/BrowserBoard.hpp)
# Mortise and Tenon: a tenon on one body's end face and its mortise in
# another body (mitcad#1012).
target_sources(mitcad PRIVATE commands/MortiseTenonCommands.cpp)
# The part picker's stars (mitcad#1014): the tile's empty star on a disc of
# its own over the picture, visible on the selected tile; plain Qt Gui,
# painted into images in the test.
target_sources(mitcad PRIVATE library/PartStar.cpp library/PartStar.hpp)
# The browser's hover (mitcad#1022, app/COMMANDS.md "Browser"): a body's,
# component's or occurrence's row under the pointer highlights its bodies
# in the view, drawn again from their presentations (OcctViewer).
target_sources(mitcad PRIVATE MainWindowBrowserHover.cpp)
# The Sketch Palette's Create section (mitcad#1027, app/COMMANDS.md "The
# Sketch Palette's Create section"): the user's most used sketch tools,
# chosen from the Sketch tab's pins and the tools' starts counted in the
# settings.
target_sources(mitcad PRIVATE sketch/PaletteCreateTools.cpp sketch/PaletteCreateTools.hpp)
# Remembered values of command panels (mitcad#1028, app/COMMANDS.md
# "Remembered values"): a new Fillet or Chamfer starts with the sizes of
# the last OK, kept in the local settings.
target_sources(mitcad PRIVATE framework/RememberedValues.cpp framework/RememberedValues.hpp)
target_sources(mitcad PRIVATE framework/PanelDefaults.cpp framework/PanelDefaults.hpp)
# The Configuration panel (mitcad#1020, app/COMMANDS.md "The left column"):
# the Configuration bar in a left panel of its own between Projects and the
# browser, a Floating card or a Docked dock.
target_sources(mitcad PRIVATE browser/MainWindowConfigurationPanel.cpp)

# Material ▸ in the view's and the Browser's context menus (mitcad#1046,
# app/COMMANDS.md "Material ▸ in the context menus"): the design's
# materials, the library materials assigned last (kept in the settings)
# and More…; a pick assigns as the Materials window's Assign does.
target_sources(mitcad PRIVATE browser/BrowserMaterialMenu.cpp print/MaterialMenuChoices.cpp
               print/MaterialMenuChoices.hpp)
# The Make tab (mitcad#1049, app/COMMANDS.md "The Make tabs"): the Annotate
# group's panels, Assign Material…, Export Face as DXF…, the selected
# body's card with its material and print settings, and the Browser's
# markers of the bodies that differ from their component.
target_sources(mitcad PRIVATE MainWindowMake.cpp print/MakeBodyCard.cpp print/MakeBodyCard.hpp)

# The Material and Appearance tools (mitcad#1059, app/COMMANDS.md "Material
# and Appearance tools"): pick it with the picker button, pick the bodies,
# OK; the fx binds it to an option. The Materials and Appearances windows
# only manage the libraries.
target_sources(mitcad PRIVATE commands/MaterialCommands.cpp commands/MaterialBinding.cpp
               commands/MaterialBinding.hpp browser/LibraryPicker.cpp browser/LibraryPicker.hpp)

# The left column (mitcad#1020): Projects, Configuration and Browser share
# its height (framework/ColumnShare.hpp, also FloatingLayout's); in the
# AppKit frontend the Configuration card and the dragged boundaries.
target_sources(mitcad PRIVATE framework/ColumnShare.hpp)
if(APPLE AND MITCAD_MACOS_NATIVE_UI)
  target_sources(mitcad PRIVATE platform/macos/NativeColumnSplit.hpp platform/macos/NativeColumnSplit.mm)
  set_source_files_properties(platform/macos/NativeColumnSplit.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
endif()

# The navigation bar at the bottom of the view (mitcad#1086, app/COMMANDS.md
# "The view"): Look At, Fit, Visual Style, Layout Grid and Snap to Grid, the
# View menu's own actions; a card in the Floating layout, in the status bar
# in the Docked layout.
target_sources(mitcad PRIVATE view/NavigationBar.cpp view/NavigationBar.hpp MainWindowNavigationBar.cpp)

# The message band and the session's message history (mitcad#1042,
# docs/ui-conventions.md "The message band"): what the band shows of the
# status line's messages and for how long, its stub and the history's
# panel; the Docked status bar's button opens the same history.
target_sources(mitcad PRIVATE framework/MessageLog.cpp framework/MessageLog.hpp framework/MessageBand.cpp
               framework/MessageBand.hpp)
# The AppKit frontend's band above the timeline and its history (mitcad#1098),
# drawing the same MessageLog.
if(APPLE AND MITCAD_MACOS_NATIVE_UI)
  target_sources(mitcad PRIVATE platform/macos/NativeMessageBand.hpp platform/macos/NativeMessageBand.mm)
  set_source_files_properties(platform/macos/NativeMessageBand.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
endif()

# Convert Mesh's panel in the SOLID tab's MODIFY group (mitcad#1082): a mesh
# body made a faceted or an analytic solid.
target_sources(mitcad PRIVATE commands/ConvertMeshCommands.cpp)
# Mesh tools for reverse engineering (mitcad#1871).
target_sources(mitcad PRIVATE commands/MeshToolsCommands.cpp)
# Mesh tools that change a mesh's shape: Smooth, Combine, Offset and Shell,
# Align, Plane Cut (mitcad#2515).
target_sources(mitcad PRIVATE commands/MeshShapeCommands.cpp)

# File › Print… (mitcad#1089, app/COMMANDS.md "Print"): a drawing's sheets
# each on a page of its size, a sketch or a cut sheet at 1:1 tiled over
# pages or fitted to one, the BUILD lists as their PDF lays them out;
# QPrinter and the system's print dialog of Qt PrintSupport.
target_sources(mitcad PRIVATE
  printing/PaperPrint.cpp
  printing/PaperPrint.hpp
  printing/SketchPicture.cpp
  printing/SketchPicture.hpp
  printing/PrintPanel.cpp
  printing/PrintPanel.hpp
  printing/MainWindowPaperPrint.cpp)
target_link_libraries(mitcad PRIVATE Qt6::PrintSupport)

# The Center of Mass marker (mitcad#1094, app/COMMANDS.md "Center of
# Mass"): Center of Mass in the Inspect group, the browser's row under
# Origin, and the marker drawn in the view at the design's center of mass.
target_sources(mitcad PRIVATE MainWindowCenterOfMass.cpp view/CenterOfMass.cpp view/CenterOfMass.hpp
               view/CenterOfMassView.cpp)

# The quick-access group (mitcad#1090, app/COMMANDS.md "The quick-access
# group"): the commands the user chose from the File, Edit, View and Tools
# menus, in the Floating title row and the Docked toolbar; the File menu's
# Open, Close, Save, Save As and Exit as registry commands.
target_sources(mitcad PRIVATE framework/QuickAccess.cpp framework/QuickAccess.hpp
               framework/QuickAccessGroup.cpp framework/QuickAccessGroup.hpp
               files/FileCommands.cpp files/FileCommands.hpp)

# Send to Slicer's Printer and Process picker (mitcad#1108, app/COMMANDS.md
# "Send to Slicer"): the printers grouped by vendor and the processes by
# their printer, short names and the source of each row, in the panel's
# searchable picker (browser/LibraryPicker).
target_sources(mitcad PRIVATE print/ProfilePickerRows.cpp print/ProfilePickerRows.hpp)

# Comments for AI agents (mitcad#1119, app/COMMANDS.md "Comments"): Add
# Comment, the numbered pins over the view, the Comments panel and the
# Agents may resolve comments preference.
target_sources(mitcad PRIVATE MainWindowComments.cpp view/Comments.cpp view/Comments.hpp
               view/CommentPinOverlay.cpp view/CommentPinOverlay.hpp view/QuickTodo.cpp view/QuickTodo.hpp view/CommentsWindow.cpp
               view/CommentsWindow.hpp)

# Images on comments and replies (mitcad#2011, app/COMMANDS.md "Comments"):
# Attach Image…, Capture and Annotate's markup editor over the view, the
# thumbnails' viewer.
target_sources(mitcad PRIVATE view/CommentImages.cpp view/CommentImages.hpp view/CommentMarkup.cpp
               view/CommentMarkup.hpp)

# Send to Slicer's material rows (mitcad#1141, app/COMMANDS.md "Send to
# Slicer"): a row per filament, each a searchable material picker with the
# FDM plastics first, grouped by where the materials live.
target_sources(mitcad PRIVATE print/SlicerMaterialRows.cpp print/SlicerMaterialRows.hpp)

# Save Component as Design's guard (mitcad#1148): the file chosen is not the
# open design's own or a linked component's, however its path is spelled.
target_sources(mitcad PRIVATE files/SaveComponentTarget.cpp files/SaveComponentTarget.hpp)

# Lengths in the design's unit (mitcad#1165, app/COMMANDS.md "Length
# defaults in the design's unit"): commands' length defaults as a sensible
# value of the unit, the Browser's sheet-rules row and Measure's values.
target_sources(mitcad PRIVATE framework/LengthUnits.cpp framework/LengthUnits.hpp)

# Multiple documents in one process, presented as windows or document tabs
# (mitcad#1172). Each MainWindow retains its own DocumentSession.
target_sources(mitcad PRIVATE WindowManager.cpp WindowManager.hpp DocumentFrame.cpp DocumentFrame.hpp ViewerVisibility.cpp
               framework/TestDriverDocuments.cpp)
if(BUILD_TESTING)
  # Autosave's destructor marks the shutdown's steps (mitcad#2275).
  target_sources(test_app PRIVATE files/Autosave.cpp framework/AppSettings.cpp framework/ShutdownSteps.cpp
                 framework/ShutdownSteps.hpp)
endif()

# Insert another open document through the shared saved-design insertion workflow (mitcad#1172).
target_sources(mitcad PRIVATE files/MainWindowOpenDesign.cpp)

# Add Print Value… on the Make tab's body card (mitcad#1178, app/COMMANDS.md
# "The selected body's card"): the settings a body can take as its own,
# grouped and named as the Properties window shows them, in a searchable
# picker.
target_sources(mitcad PRIVATE print/PrintValueChoices.cpp print/PrintValueChoices.hpp print/PrintValuePicker.cpp
               print/PrintValuePicker.hpp)

# ui_screenshot's encoded-image budget (mitcad#1188): max_bytes, the
# bounded downscaling and the encodings.
target_sources(mitcad PRIVATE mcp/ScreenshotBudget.cpp mcp/ScreenshotBudget.hpp)

# Materials' mechanical, thermal and printing values in the design's units,
# the bundled material dataset's browser (mitcad#1213): the Materials
# window's General tab and New ▾ › Browse Material Dataset….
target_sources(mitcad PRIVATE print/MaterialProperties.cpp print/MaterialProperties.hpp)
# Their Rubber group (mitcad#6862): a rubber's law, the values it is given by
# and what the model makes of them.
target_sources(mitcad PRIVATE print/RubberLaw.cpp print/RubberLaw.hpp print/RubberProperties.cpp
               print/RubberProperties.hpp)

# The layout grid in the design's length unit (mitcad#1210, app/COMMANDS.md
# "Layout grid"): the automatic spacing's metric and inch series, the major
# lines, Grid Settings' fixed spacing converted to and from mm.
target_sources(mitcad PRIVATE view/GridSpacing.cpp view/GridSpacing.hpp)

# The arrow keys turn the 3D view by Preferences › Navigation's step while
# it has the keyboard (mitcad#1211, app/COMMANDS.md "Arrow keys"): the
# camera's turn about the mouse orbit's centre.
target_sources(mitcad PRIVATE view/CameraTurn.hpp)

# Up and Down and the mouse wheel step a value field's number (mitcad#1254,
# app/COMMANDS.md "Stepping a value"): the command panel's value fields and
# the sketch's value fields, through framework/ParameterField.cpp.
target_sources(mitcad PRIVATE framework/ValueStep.cpp framework/ValueStep.hpp)

# The Start tab (mitcad#1258, GitHub mitcad/Mitcad#125, app/COMMANDS.md "The
# Start tab"): the ribbon's START tab shows the Start page over the 3D view:
# quick actions, the recent designs with the previews a save writes, their
# pins and search, the resources, Show start page at launch.
target_sources(mitcad PRIVATE MainWindowStart.cpp files/RecentDesigns.cpp files/RecentDesigns.hpp
               files/StartPage.cpp files/StartPage.hpp)

# ui_command's listing of the commands an agent may run and the nearest ids
# to an unknown one (mitcad#1269, docs/mcp.md): the command registry as
# live MCP shows it.
target_sources(mitcad PRIVATE mcp/UiCommandList.cpp mcp/UiCommandList.hpp)

# Envelope's panel in the SOLID tab's CREATE menu (mitcad#1276): a light
# outer skin of a component, an occurrence or bodies.
target_sources(mitcad PRIVATE commands/EnvelopeCommands.cpp)

# An orbit goes on past the edge of the screen (mitcad#1281, GitHub
# mitcad/Mitcad#139): the cursor jumps to the opposite edge, which the view
# does not see (OcctViewer::wrapOrbitCursor).
target_sources(mitcad PRIVATE view/OrbitWrap.hpp)

# The Start page's project browser (mitcad#1301, app/COMMANDS.md "The Start
# tab"): Recent, Pinned and the projects on the left, a project's breadcrumb,
# folders and design cards on the right, one search over every project and
# the recent list, the row and folder remembered.
target_sources(mitcad PRIVATE files/StartBrowser.cpp files/StartBrowser.hpp files/StartCardDrag.hpp)

# The places of the model's notices (mitcad#1327, docs/ui-conventions.md
# "Messages and severity"): painted in the view while the pointer is over a
# notice (the command panel's message, a Timeline item, a Browser row, the
# message band, the Docked status line).
target_sources(mitcad PRIVATE framework/NoticePlaces.cpp framework/NoticePlaces.hpp MainWindowNoticeHover.cpp)

# Preferences › Display › Always show corners in drawings and its dot size
# (mitcad#1338, app/COMMANDS.md "Drawings"): every corner of an open
# drawing's views as a dot on the screen.
target_sources(mitcad PRIVATE drawings/DrawingPreferences.cpp drawings/DrawingPreferences.hpp)

# Preferences › Display › Small circles (mitcad#879, app/COMMANDS.md
# "Small circles"): the view's small circles meshed by their size
# (Adaptive) or with the view's angle (Full detail); a change re-meshes the
# open designs' shown bodies.
target_sources(mitcad PRIVATE view/SmallCirclesPreference.cpp view/SmallCirclesPreference.hpp
                              MainWindowDisplayMeshes.cpp)

# A read of the model while a job computes it, out of an event handler
# (mitcad#1360, GitHub mitcad/Mitcad#156, app/COMMANDS.md "Background
# computation"): the application's notify() logs the ModelBusy and drops
# the event instead of ending the application.
target_sources(mitcad PRIVATE framework/Application.cpp framework/Application.hpp framework/ModelBusy.hpp)

# The layout and pictures of the Preferences pages whose list takes the
# page's height, for the UI tests (mitcad#1394).
target_sources(mitcad PRIVATE framework/PreferencesPageLayout.hpp)

# The Preferences dialog's pages in a width narrower than their rows, and the
# pictures of a line beside its setting (mitcad#8166).
target_sources(mitcad PRIVATE framework/PreferencesRowLayout.cpp framework/PreferencesRowLayout.hpp
                              view/LineSample.hpp)

# The arcs the sketch Line tool draws by a drag from a curve's end
# (mitcad#1393, app/COMMANDS.md "The line tool's arcs and Midpoint Line"):
# tangent or normal by the drag, placed by the cursor and the typed radius
# and sweep.
target_sources(mitcad PRIVATE sketch/LineArcs.cpp sketch/LineArcs.hpp)

# Where a circle or an arc drawn or dragged touches another one of the sketch
# (mitcad#8098), for its Tangent.
target_sources(mitcad PRIVATE sketch/CurveContact.cpp sketch/CurveContact.hpp)

# Linked designs while their holder is open (mitcad#1416, app/COMMANDS.md
# "Linked designs"): Open Linked Design, Update Link and Update All Links,
# the notice of an edit refused on a linked component, and the message
# band's "<file> changed" with Update when a linked file changes on disk or
# is saved in another tab.
target_sources(mitcad PRIVATE files/MainWindowLinks.cpp files/LinkedFiles.cpp files/LinkedFiles.hpp
                              files/LinkWatcher.cpp files/LinkWatcher.hpp files/ChangedLinks.cpp
                              files/ChangedLinks.hpp)

# Ctrl (Cmd on macOS) held alone hides a feature command's preview while its
# inputs are picked, and its release shows it again (mitcad#1421,
# app/COMMANDS.md "Holding Ctrl hides the preview").
target_sources(mitcad PRIVATE framework/CommandSessionHold.cpp framework/PreviewHold.cpp framework/PreviewHold.hpp)

# A cut's preview: red what the bodies it cuts lose, its whole tool a
# neutral outline (mitcad#6251, app/COMMANDS.md "What a cut's preview marks
# red").
target_sources(mitcad PRIVATE framework/CommandSessionCut.cpp)

# The step a dragged arrow handle rounds its value to (mitcad#1431,
# app/COMMANDS.md "withManipulator"): the zoom's step, or a finer one from
# the size of the geometry the handle works on; Place's click rounds by the
# same rule.
target_sources(mitcad PRIVATE framework/HandleStep.cpp framework/HandleStep.hpp)

# The Docked layout's docks hidden from their close button or the window's
# menu of its panels and shown again from the View menu (mitcad#1455): the
# test steps dock-title-context, expect-popup-entries, dock-close and
# expect-dock.
target_sources(mitcad PRIVATE framework/TestDriverDocks.cpp)

# The interface walked in another language (mitcad#1473): the test steps
# walk-commands, walk-menus and walk-context-menus.
target_sources(mitcad PRIVATE framework/TestDriverWalk.cpp framework/WalkSettle.hpp)

# A pick on a feature's preview names the face, edge or vertex of the body
# before the feature that a changed one comes from; one the preview made is
# refused with a hint that Ctrl held shows the part's own (mitcad#1458,
# app/COMMANDS.md "Picks on the preview").
target_sources(mitcad PRIVATE framework/CommandSessionPreviewPicks.cpp)

# Preferences › Display › Interface size (mitcad#1495, GitHub
# mitcad/Mitcad#194, app/COMMANDS.md "Interface size"): the whole UI at
# 100 to 200 %, Qt's scale factor set before the application object at the
# next start; the test step expect-interface-size (TestDriverChrome.cpp).
target_sources(mitcad PRIVATE framework/InterfaceSize.cpp framework/InterfaceSize.hpp)

# Preferences › Display › Text size, Icon size and Font (mitcad#1556, GitHub
# mitcad/Mitcad#207, app/COMMANDS.md "Text size, Icon size and Font"): the
# application font at 80 to 200 % and in a chosen family, the fixed icon
# sizes through uiIconSize, at the next start; the test step
# expect-text-icon-size (TestDriverChrome.cpp).
target_sources(mitcad PRIVATE framework/UiSizes.cpp framework/UiSizes.hpp)
# Icon size for the icons Qt's style sizes (mitcad#1561): the application's
# style inside IconSizeStyle, a proxy that multiplies the style's icon pixel
# metrics; WindowStyle's own style and the macOS ones derive from it.
target_sources(mitcad PRIVATE framework/IconSizeStyle.cpp framework/IconSizeStyle.hpp)
# 3D sketches (mitcad#1524, app/COMMANDS.md "3D sketches"): Create
# Sketch's 2D or 3D choice, the 3D sketch's editing context (its frame,
# points, curves, references and badges in the view, the 3D Sketch
# Palette) and the 2D tools disabled in it.
target_sources(mitcad PRIVATE
  MainWindowSketch3d.cpp
  sketch/Sketch3dController.cpp
  sketch/Sketch3dController.hpp
  sketch/Sketch3dModel.cpp
  sketch/Sketch3dModel.hpp
  sketch/Sketch3dPalette.cpp
  sketch/Sketch3dPalette.hpp)
# The 3D sketch's drawing tools (mitcad#1525, app/COMMANDS.md "3D sketch
# drawing tools"): placement on the temporary planes, axes and normal,
# snaps, typed values, arcs and splines, committed as sketch3d commands.
target_sources(mitcad PRIVATE
  sketch/Sketch3dDraw.cpp
  sketch/Sketch3dDraw.hpp
  sketch/Sketch3dSnaps.cpp
  sketch/Sketch3dTools.cpp)
# The plane-bound drawing tools (mitcad#1550): circles, the ellipse,
# rectangles, polygons and the text on the active XY, YZ or ZX plane.
target_sources(mitcad PRIVATE sketch/Sketch3dShapes.cpp)
# Editing a 3D sketch (mitcad#1526, app/COMMANDS.md "3D sketch editing"):
# relations and dimensions from the selection and their palette list,
# Fix, Unfix, Detach, Attach and Replace Reference, dragging points,
# curves and tangent handles, Delete with Dependents.
target_sources(mitcad PRIVATE
  sketch/Sketch3dEdit.cpp
  sketch/Sketch3dEdit.hpp
  sketch/Sketch3dEditing.cpp)
# A 3D sketch's Fillet (mitcad#1548, app/COMMANDS.md "3D sketch Fillet"):
# corners picked by their point or two lines, a typed or dragged radius
# previewed, each corner one sketch3d.fillet.
target_sources(mitcad PRIVATE
  sketch/Sketch3dFillet.cpp
  sketch/Sketch3dFillet.hpp
  sketch/Sketch3dFilletTool.cpp)
# A 3D sketch's Trim, Extend, Break, Split at Point and Offset (mitcad#6979,
# app/command-notes/sketch3d-curve-tools.md): the commands and their
# previews, Trim's drag, Offset's chain.
target_sources(mitcad PRIVATE
  sketch/Sketch3dCut.cpp
  sketch/Sketch3dCut.hpp
  sketch/Sketch3dCutTool.cpp)
# Pipe and Sweep along 3D sketches (mitcad#1527, app/COMMANDS.md "Pipe and
# Sweep along 3D sketches"): the typed path, the kept direction, path
# pieces, a whole-sketch pick's route and the panel's route listing.
target_sources(mitcad PRIVATE
  commands/SpatialPaths.cpp
  commands/SpatialPaths.hpp)

# A sketch edit refused for conflicting constraints (mitcad#1566,
# app/COMMANDS.md "Conflicting constraints"): the message shown without the
# model's ids line, the constraints and dimensions that block the change
# painted in the view while it shows.
target_sources(mitcad PRIVATE sketch/SketchConflict.cpp sketch/SketchConflict.hpp)

# Commands pinned to the navigation bar (mitcad#1589, app/COMMANDS.md
# "Pinned to the navigation bar"): the user's pins for every workspace, kept
# in the settings, Edit Parameters by default; the navigation bar shows each
# after a separator at its end.
target_sources(mitcad PRIVATE framework/NavigationBarPins.cpp framework/NavigationBarPins.hpp)

# Where the sketch overlay's constraint symbols go (mitcad#1594): a row of
# symbols moves clear of the dimensions' texts, the rows before it and the
# curves, so that a symbol never covers a curve and takes its clicks.
target_sources(mitcad PRIVATE sketch/GlyphRows.cpp sketch/GlyphRows.hpp)

# The hidden menu bar and Enter's repeat (mitcad#1620, app/COMMANDS.md "The
# hidden menu bar", "Enter repeats the last command"): Preferences › Display
# › Show the menu bar, the ☰ button before Undo and Redo, Alt showing the
# bar for its menus; the widgets that take Enter themselves.
target_sources(mitcad PRIVATE framework/MenuBarReveal.cpp framework/MenuBarReveal.hpp framework/EnterRepeat.cpp
               framework/EnterRepeat.hpp)

# The BUILD lists' tables as CSV and as an aligned plain-text table, with
# CRLF line ends (mitcad#1641, app/COMMANDS.md "BUILD"): Copy as Text and
# Save as Text… beside the CSV and PDF buttons.
target_sources(mitcad PRIVATE build/ListTables.cpp build/ListTables.hpp)
# Lists as pages (mitcad#1089, mitcad#2095): the BUILD lists and the
# Keyboard and Mouse Overview's cheat sheet as PDF and print.
target_sources(mitcad PRIVATE build/ListPages.cpp build/ListPages.hpp)

# The project picker's New Folder (mitcad#1649, app/COMMANDS.md "Project
# picker"): a folder made in the chosen project, named in place.
target_sources(mitcad PRIVATE projects/PickerNewFolder.cpp projects/PickerNewFolder.hpp)

# The Start page's rounded backdrop (mitcad#1439, app/COMMANDS.md "The Start
# tab"): inset from the view's edges with the floating cards' radius, the
# view's background around it.
target_sources(mitcad PRIVATE files/StartBackdrop.cpp files/StartBackdrop.hpp)

# The command search's ranking (mitcad#1681, framework/CommandSearchRank):
# a sketch tool that matches best outside a sketch brings a row saying how
# to open one, and no weaker match is selected.
target_sources(mitcad PRIVATE framework/CommandSearchRank.cpp framework/CommandSearchRank.hpp)

# Sketch mode's list of the sketch's points, curves, constraints and
# dimensions in creation order, in the timeline's place (mitcad#1492).
target_sources(mitcad PRIVATE
  sketch/SketchItemList.cpp
  sketch/SketchItemList.hpp)
# The default 3D view (mitcad#1698, app/COMMANDS.md "A new design shows
# its origin, seen from the default view"): Home and a new design
# (mitcad#1809) look a few degrees off the isometric view, so that
# the origin planes' edges do not lie on top of each other.
target_sources(mitcad PRIVATE view/DefaultView.hpp)

# The 3D view's pick list (mitcad#1703, app/COMMANDS.md "Selection"): a
# press held still lists everything under the pointer, nearest first.
target_sources(mitcad PRIVATE view/PickList.cpp view/PickList.hpp view/PickListView.cpp)
# The design window's size, place and state kept between starts (mitcad#1710,
# GitHub mitcad/Mitcad#283, app/COMMANDS.md "The window's size and place"):
# saved when a design window closes and at quit, restored for the first
# window, fitted to the connected screens; a new window at the last size,
# cascaded (WindowManager::createWindow); the test steps expect-window-place,
# expect-window-on-screen and expect-window-covers-screen (mitcad#3392,
# TestDriverWindowFit.cpp).
target_sources(mitcad PRIVATE framework/WindowPlace.cpp framework/WindowPlace.hpp)

# Flex (mitcad#1713, app/COMMANDS.md "Flex"): the command that lays a wire,
# cable, hose or strip through the model by clicks, and the route it keeps
# while it is laid (nodes, end ports, the item of the panel); its unit
# tests in tests/unit/flex_route.cmake.
target_sources(mitcad PRIVATE commands/FlexCommands.cpp commands/FlexRoute.cpp commands/FlexRoute.hpp)

# Editing a Flex item directly in the 3D view (mitcad#1713, app/COMMANDS.md
# "Flex editing"): a selected item's nodes as handles, dragged along and
# between faces, onto end ports and into space with a live preview, nodes
# added at the ends and between, deleted, a flat section's twist ring.
target_sources(mitcad PRIVATE
  MainWindowFlexEdit.cpp
  flex/FlexEdit.cpp
  flex/FlexEdit.hpp
  flex/FlexEditController.cpp
  flex/FlexEditController.hpp
  flex/FlexRope.cpp
  flex/FlexRope.hpp)

# Let It Hang (mitcad#1713, app/COMMANDS.md "Hanging cables"): a panel with
# the design's direction of gravity, the length, the damping and the end
# pins, and a Flex item let hang in the view, its nodes pinned or let go,
# dragged by any point, settling until it rests and kept there on OK.
target_sources(mitcad PRIVATE
  MainWindowGravity.cpp
  commands/GravityCommands.cpp
  gravity/GravityController.cpp
  gravity/GravityController.hpp
  gravity/GravityLogic.cpp
  gravity/GravityLogic.hpp)

# CAM (mitcad#1013, app/COMMANDS.md "The CNC group"): the Make tab's CNC
# group (New Setup, the operations' panels, Generate, Simulate, Post
# Process…, Machines and Tools…), the Browser's CAM folder and the
# toolpaths in the 3D view.
target_sources(mitcad PRIVATE
  cam/CamMachinesDialog.cpp
  cam/CamMachinesDialog.hpp
  cam/CamToolEditor.cpp
  cam/CamToolEditor.hpp
  cam/CamLibrariesDialog.cpp
  cam/CamLibrariesDialog.hpp
  cam/CamLibraryItems.cpp
  cam/CamLibraryItems.hpp
  cam/CamLibraryPanel.cpp
  cam/CamLibraryPanel.hpp
  cam/CamSavePlace.cpp
  cam/CamSavePlace.hpp
  cam/CamLibraryPick.cpp
  cam/CamLibraryPick.hpp
  cam/CamToolLibraryDialog.cpp
  cam/CamToolLibraryDialog.hpp
  cam/CamManualCode.cpp
  cam/CamManualCode.hpp
  cam/CamHoles.cpp
  cam/CamHoles.hpp
  cam/CamCuttingDataPage.cpp
  cam/CamCuttingDataPage.hpp
  cam/CamOperationSections.cpp
  cam/CamOperationSections.hpp
  cam/CamEdgeFill.cpp
  cam/CamEdgeFill.hpp
  cam/CamPanelTabs.cpp
  cam/CamPanelTabs.hpp
  cam/CamTabPositions.cpp
  cam/CamTabPositions.hpp
  cam/CamPatterns.cpp
  cam/CamPatterns.hpp
  cam/CamPlayback.cpp
  cam/CamPlayback.hpp
  cam/CamToolSolid.cpp
  cam/CamToolSolid.hpp
  cam/CamTable.cpp
  cam/CamTable.hpp
  cam/CamMachineTable.cpp
  cam/CamMachineTable.hpp
  cam/CamPlayerDock.cpp
  cam/CamPlayerDock.hpp
  cam/CamLengthBox.hpp
  cam/CamMessages.cpp
  cam/CamMessages.hpp
  cam/CamUnitTexts.cpp
  cam/CamUnitTexts.hpp
  cam/CamSimulateDialog.cpp
  cam/CamSimulateDialog.hpp
  cam/CamFeedColor.hpp
  cam/CamToolpaths.cpp
  cam/CamToolpaths.hpp
  cam/MainWindowCam.cpp
  view/CamToolpathOverlay.cpp)
# Simulate's stock (mitcad#1013, phase 3): the height grid of cam_simulate
# as a surface shaded by the material left, and its overlay in the view.
target_sources(mitcad PRIVATE
  cam/CamStock.cpp
  cam/CamStock.hpp
  cam/CamStockWords.cpp
  cam/CamStockWords.hpp
  cam/MainWindowCamPlayer.cpp
  cam/MainWindowCamStock.cpp
  cam/MainWindowCamTurning.cpp
  view/CamStockOverlay.cpp
  view/StockShine.cpp
  view/CamTableOverlay.cpp
  view/CamToolSolidOverlay.cpp)
# The cutters a milling operation's panel offers and starts with
# (mitcad#2590): the ones its toolpath's generator takes.
target_sources(mitcad PRIVATE cam/CamToolFit.cpp cam/CamToolFit.hpp)
# Thread Milling's, Trace's and Deburr's own rows in their operation panels.
target_sources(mitcad PRIVATE cam/CamDeburrPanel.cpp cam/CamDeburrPanel.hpp)
target_sources(mitcad PRIVATE cam/CamThreadMillPanel.cpp cam/CamThreadMillPanel.hpp)
target_sources(mitcad PRIVATE cam/CamTracePanel.cpp cam/CamTracePanel.hpp)
target_sources(mitcad PRIVATE cam/CamTexturePanel.cpp cam/CamTexturePanel.hpp)
# Make Hole Operations… (hole recognition HR2).
target_sources(mitcad PRIVATE cam/CamHolePlanDialog.cpp cam/CamHolePlanDialog.hpp)
target_sources(mitcad PRIVATE cam/CamTemplateDialog.cpp cam/CamTemplateDialog.hpp)
# The setup sheet's pictures (setup sheets SS4).
target_sources(mitcad PRIVATE cam/CamSheetPictures.cpp cam/CamSheetPictures.hpp)
# Sanity Check's report and what a session keeps for it (mitcad#8011).
target_sources(mitcad PRIVATE cam/CamSanityDialog.cpp cam/CamSanityDialog.hpp cam/MainWindowCamSanity.cpp)
# Simulate's section view (I8).
target_sources(mitcad PRIVATE cam/CamSection.cpp cam/CamSection.hpp)
# Router Edge milling (mitcad#2604, step 7): the CNC group's panel that mills
# a Router Edge's cut with its own router bit.
target_sources(mitcad PRIVATE cam/MainWindowCamRouter.cpp)
# Toolpath patterns (PT2): the Pattern panel on a mill setup's operations.
target_sources(mitcad PRIVATE cam/MainWindowCamPattern.cpp)
# Machines and Tools…' libraries edited in place and its tool table
# (mitcad#2839, app/COMMANDS.md "The CNC group"): search, sort, several
# tools copied, moved, renumbered and edited at once, tool files.
target_sources(mitcad PRIVATE cam/CamToolTable.cpp cam/CamMachinesShared.cpp cam/CamMachinesShared.hpp)
# Live MCP's input tools (mitcad#1735, docs/mcp.md "Clicks, keys and
# dialogs"): ui_click and ui_type post mouse and key events to the window,
# ui_dialog opens a window ui_command refuses for viewing, reads it and
# closes it; only in a run started with --mcp-folder.
target_sources(mitcad PRIVATE MainWindowMcpInput.cpp mcp/DialogWatch.cpp mcp/DialogWatch.hpp
               mcp/UiKeys.cpp mcp/UiKeys.hpp)
# Preferences › Display › Origin planes and the resize handles of
# construction planes and axes (mitcad#1748, GitHub mitcad/Mitcad#273 and
# #279, app/COMMANDS.md "Origin planes and the size of construction
# geometry"): the origin at a size on the screen or in millimetres, in the
# Corner or Centred style; a selected construction plane's or axis's
# handles set the size the model keeps with it (set_datum_display_size).
target_sources(mitcad PRIVATE view/OriginPreference.cpp view/OriginPreference.hpp view/DatumHandles.cpp
                              view/DatumHandles.hpp MainWindowOrigin.cpp)
# Show Dimensions of a sketch's row (mitcad#1772, GitHub mitcad/Mitcad#306,
# app/COMMANDS.md "Show Dimensions outside sketch mode"): a shown sketch's
# dimensions drawn over the view outside sketch mode, as sketch mode draws
# them.
target_sources(mitcad PRIVATE sketch/ShownDimensions.cpp sketch/ShownDimensions.hpp)
# Forms (mitcad#1757, app/COMMANDS.md "Form"): Form in the SOLID tab's
# CREATE menu, a body shaped by an editable control cage; Edit Form, the
# panel a Form's double-click opens, with its cage drawn and picked over
# the view.
target_sources(mitcad PRIVATE commands/FormCommands.cpp commands/FormCage.cpp commands/FormCage.hpp
                              view/FormCageOverlay.cpp view/FormCageOverlay.hpp MainWindowForm.cpp)
# The orbit's center (mitcad#1791, GitHub mitcad/Mitcad#300,
# app/COMMANDS.md "The orbit's center"): Preferences › Navigation's Orbit
# center (Model or Cursor) and a fixed center set from the view's context
# menu, with its marker and its test steps.
target_sources(mitcad PRIVATE view/OrbitCenterView.cpp framework/TestDriverOrbitCenter.cpp)
# Pointer moves faster than the view's frames (mitcad#8159): the test step
# pointer-frames.
target_sources(mitcad PRIVATE framework/TestDriverPointerFrames.cpp view/FrameQueue.hpp)
# The graphics card's time on a navigation's frames (mitcad#8168), for the
# log's View navigation cost line.
target_sources(mitcad PRIVATE view/FrameGpuTimer.hpp)
# Preferences › Display › Selection color and Selected line width
# (mitcad#1803, GitHub mitcad/Mitcad#309, app/COMMANDS.md "Selection color
# and line width"): the colour the view and sketch mode draw the selection
# in, and the selection's and the hover's line widths, scaled by the
# device pixel ratio.
target_sources(mitcad PRIVATE view/SelectionLook.cpp view/SelectionLook.hpp)
# The Properties window (mitcad#1816, app/COMMANDS.md "Physical
# Properties"): several bodies as a summary and a table with equal bodies
# merged, one body's values in three groups, even units and Copy's text.
target_sources(mitcad PRIVATE commands/PropertiesReport.cpp commands/PropertiesReport.hpp)
# Fill Cavity in the SOLID tab's MODIFY group (mitcad#1818): a closed pocket
# of a body filled up to a plane.
target_sources(mitcad PRIVATE commands/FillCavityCommands.cpp)
# Sketches on cylindrical and conical faces (mitcad#1768, app/COMMANDS.md
# "Sketches on curved faces"): Create Sketch and Redefine Sketch Plane on
# such a face, the sketch's points, curves, previews and profiles drawn on
# the face by the model's map, and the pointer met with the face through
# the `sketch_surface` query's rays.
target_sources(mitcad PRIVATE sketch/SketchSurface.cpp sketch/SketchSurface.hpp)
# The Docked layout's Command panel's width (mitcad#1825, GitHub
# mitcad/Mitcad#336, app/COMMANDS.md "The Command panel's width"): at least
# 300 px times the larger of Text size and Icon size, dragged wider by its
# edge and remembered (commandPanel/dockWidth).
target_sources(mitcad PRIVATE framework/CommandDockWidth.cpp framework/CommandDockWidth.hpp)
# Joint, As-Built Joint, Rigid Group and Constraint Set on picks under
# another component than the active one (mitcad#1856, app/COMMANDS.md "The
# component that holds the picks"): the question that offers the component
# holding every pick, its preference, and the main window's side.
target_sources(mitcad PRIVATE browser/JointHolderQuestion.cpp browser/JointHolderQuestion.hpp
               MainWindowJointHolder.cpp)
# Edit Parameters sorted by a column (mitcad#1866, GitHub mitcad/Mitcad#338):
# the rows' keys (numbers in the common unit of their kind, texts in
# natural order, boxes on or off) and their order within a group.
target_sources(mitcad PRIVATE browser/ParameterSort.cpp browser/ParameterSort.hpp)
# Preferences › Export Settings and Import Settings (mitcad#1889, GitHub
# mitcad/Mitcad#357, app/COMMANDS.md "Exporting and importing settings"):
# the groups of settings in a `.mitcad-settings` file, and the dialogs,
# the question and the import applied as Preferences applies a change.
target_sources(mitcad PRIVATE framework/SettingsTransfer.cpp framework/SettingsTransfer.hpp
               view/PreferencesTransfer.cpp)

# One update for the whole application (mitcad#1890): the update's row,
# which every main window's bar shows; a window that closes takes only its
# own bar along.
target_sources(mitcad PRIVATE update/UpdateRow.cpp update/UpdateRow.hpp)

# Version work off the UI thread (mitcad#1895, app/COMMANDS.md "Remote
# repositories"): one queue per project folder for the tasks that reach its
# server, local version commands run aside, the sync state in words.
target_sources(mitcad PRIVATE files/VersionQueue.cpp files/VersionQueue.hpp files/SyncState.cpp
               files/SyncState.hpp)

# Every session's log on disk with its rotation, the hang marker and the
# crash dumps beside the logs (mitcad#1896).
target_sources(mitcad PRIVATE
  framework/HangWatchdog.cpp
  framework/HangWatchdog.hpp
  framework/HangDumpHelper.cpp
  framework/HangDumpHelper.hpp
  framework/TestLoaderLock.cpp
  framework/TestLoaderLock.hpp
  framework/SessionLog.cpp
  framework/SessionLog.hpp)

# The shutdown's steps in the session log, timed by the hang marker
# (mitcad#2275, GitHub mitcad/Mitcad#573); the web browser module reaches
# them through the header-only ShutdownModuleStep.hpp.
target_sources(mitcad PRIVATE framework/ShutdownSteps.cpp framework/ShutdownSteps.hpp
               framework/ShutdownModuleStep.hpp)

# The busy mark beside a command panel's OK and Cancel while its preview
# computes (mitcad#1907, GitHub mitcad/Mitcad#361), in place of a message
# line that resized the panel.
target_sources(mitcad PRIVATE framework/BusyMark.cpp framework/BusyMark.hpp)

# The unit Number of a parameter without a unit (mitcad#1920, GitHub
# mitcad/Mitcad#378): Add User Parameter's Unit lists and the parameters
# table's Unit column.
target_sources(mitcad PRIVATE framework/ParameterUnits.cpp framework/ParameterUnits.hpp)

# Preferences › Display › Toolbar labels (mitcad#1936, GitHub
# mitcad/Mitcad#356): the ribbon's buttons with a short label under each
# icon, the setting and its notifier.
target_sources(mitcad PRIVATE framework/RibbonLabels.cpp framework/RibbonLabels.hpp)

# The command layout (mitcad#1951, app/COMMANDS.md "The layout file"): the
# toolbar's tabs and groups and the menu bar's menus as one JSON file, read
# once at the start, with the user's layer over it; plain Qt Core.
target_sources(mitcad PRIVATE framework/CommandLayout.cpp framework/CommandLayout.hpp)
qt_add_resources(mitcad command_layout PREFIX /layout BASE resources/layout FILES resources/layout/default.json)

# Sketch curves picked in the Browser (mitcad#1978): a sketch's curves as
# rows under its row while a command's active input takes sketch curves,
# named in words, the pointer over one painting it in the view.
target_sources(mitcad PRIVATE MainWindowBrowserCurves.cpp browser/SketchCurveRows.cpp browser/SketchCurveRows.hpp)

# The Boost development button (mitcad#1990, app/COMMANDS.md "Boost
# development"): a pill in the Floating top bar and the Docked tabs' row
# that opens the project's Ko-fi page, its × and Preferences' setting.
target_sources(mitcad PRIVATE framework/BoostButton.cpp framework/BoostButton.hpp)

# The Drawing workspace's Drawings card (mitcad#1990, app/COMMANDS.md "The
# Drawings card"): the design's drawings and their sheets in place of the
# Browser's card while a drawing is open (Floating).
target_sources(mitcad PRIVATE drawings/DrawingsPanel.cpp drawings/DrawingsPanel.hpp)

# Sheet parts by material and process (mitcad#1939): the process profile's
# command filter, Finger Joint, T-Nut Slot, Kerf Bend, Flat Pack, Glue Flap
# and Standard Box.
target_sources(mitcad PRIVATE commands/SheetProcessCommands.cpp commands/SheetProcess.hpp)

# A sketch text wrapped in its frame and typed in lines (mitcad#2029,
# GitHub mitcad/Mitcad#453): the Text tool's frame, Edit Text's Wrap in
# Frame and the line breaks of its Text box.
target_sources(mitcad PRIVATE sketch/TextCommands.cpp sketch/TextCommands.hpp)

# The dedicated graphics card on Windows computers with two (mitcad#2743,
# GitHub mitcad/Mitcad#818): mitcad.exe exports NvOptimusEnablement and
# AmdPowerXpressRequestHighPerformance, which the NVIDIA and AMD drivers
# read to start it on the high-performance GPU; Windows' per-app Graphics
# settings still decide over them. Since mitcad#2874 (GitHub
# mitcad/Mitcad#924) the file holds 0 and the start sets them only on a
# computer with two graphics cards, one NVIDIA or AMD, or as
# MITCAD_GPU_PREFERENCE says (platform/GpuPreference.hpp; its decision is
# tested in app.unit). The ctest reads the built executable's export table
# and checks both, with the value 0 in the file.
target_sources(mitcad PRIVATE platform/GpuPreference.cpp platform/GpuPreference.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/HighPerformanceGpu.cpp)
  # The graphics cards, read through SetupAPI and the configuration manager.
  target_link_libraries(mitcad PRIVATE setupapi cfgmgr32)
  if(BUILD_TESTING)
    add_executable(test_gpu_preference_exports tests/gpu_preference_exports.cpp)
    target_link_libraries(test_gpu_preference_exports PRIVATE mitcad_warnings)
    add_test(NAME app.windows-gpu-preference-exports COMMAND test_gpu_preference_exports $<TARGET_FILE:mitcad>)
    set_tests_properties(app.windows-gpu-preference-exports PROPERTIES
      PASS_REGULAR_EXPRESSION "ok: NvOptimusEnablement = 0.*ok: AmdPowerXpressRequestHighPerformance = 0"
      FAIL_REGULAR_EXPRESSION "FAIL:")
  endif()
endif()

# app.unit's test files (mitcad#1925): each tests/<file>.cpp registers its
# entry point (tests/UnitTests.hpp) and its sources in tests/unit/<file>.cmake,
# included here, after every variable they may use, in sorted order: a new
# test file edits no shared list.
if(BUILD_TESTING)
  file(GLOB mitcad_unit_test_files CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/tests/unit/*.cmake")
  list(SORT mitcad_unit_test_files)
  foreach(mitcad_unit_test_file IN LISTS mitcad_unit_test_files)
    include("${mitcad_unit_test_file}")
  endforeach()
  # A new tests/unit/*.cmake adds headers that AUTOMOC must read
  # (mitcad#3325). The autogen step reruns when a file of its depfile
  # changes, CMake's list files among them, but a new file is in none of
  # them: test_app linked without the new headers' moc output. The list of
  # the test files is written to a list file of its own, rewritten only
  # when the list changes (file(CONFIGURE)), and included, so that it is in
  # the depfile and a new or removed test file reruns the step.
  # (AUTOGEN_TARGET_DEPENDS only orders the step with Ninja's depfiles.)
  list(JOIN mitcad_unit_test_files "\n#   " mitcad_unit_test_lines)
  file(CONFIGURE OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/mitcad-unit-test-files.cmake"
       CONTENT "# The app.unit test files (mitcad#3325), written by app/CMakeLists.txt:\n#   ${mitcad_unit_test_lines}\n" @ONLY)
  include("${CMAKE_CURRENT_BINARY_DIR}/mitcad-unit-test-files.cmake")
endif()

# The app's tests that link parts of the application without Qt Widgets, in
# two bundles (mitcad#2497, cmake/TestBundles.cmake): test_app_view (the
# view's meshes and lines, previews, drag proxies) and test_app_services
# (paths, the chat's logic, API agents, the web browser component's
# packages). Each ctest runs one test in a process of its own
# (`test_app_view <test> [arguments]`); each test is registered in
# tests/bundled/<test file's stem>.cmake, included here, after every
# variable and target they use. test_chat_agent, test_assistant_client and
# the platforms' own tests stay programs of their own: UI tests run them.
if(BUILD_TESTING)
  foreach(bundle IN ITEMS view services)
    mitcad_add_test_bundle(test_app_${bundle})
    target_include_directories(test_app_${bundle} PRIVATE "${CMAKE_CURRENT_SOURCE_DIR}")
  endforeach()
  # The API agent's paths are UTF-8 on Windows, as the application's.
  mitcad_utf8_code_page(test_app_services)
  mitcad_include_bundled_tests("${CMAKE_CURRENT_SOURCE_DIR}/tests/bundled")
endif()

# Panelize in the SOLID tab's MODIFY group (mitcad#2005, app/COMMANDS.md
# "Panelize"): a body's planar faces split off as panels of one thickness.
target_sources(mitcad PRIVATE commands/PanelizeCommands.cpp)

# A selection input's picks listed by name on demand, each highlighted in
# the view on hover (mitcad#2064, GitHub mitcad/Mitcad#473): the lists'
# open state, the picks' words and the hovered row.
target_sources(mitcad PRIVATE framework/InputPicks.cpp framework/InputPicks.hpp)

# The Docked layout's docks kept between starts (mitcad#2070, GitHub
# mitcad/Mitcad#451, app/COMMANDS.md "The window's size and place"): their
# arrangement and the floating docks' frames saved at quit, restored in the
# first window (a floating dock whose screen is gone back in its dock), a
# new window's floating docks where the window it opens from has them
# (mitcad#3900), Restore Default Layout; the test steps
# dock-float, dock-area and expect-dock-area (TestDriverDocks.cpp).
target_sources(mitcad PRIVATE MainWindowDocks.cpp framework/DockState.cpp framework/DockState.hpp)

# Preferences' search (mitcad#2074, GitHub mitcad/Mitcad#450): the field
# above the page list, the index made from the pages' widgets, the counts
# and the matches painted.
target_sources(mitcad PRIVATE framework/PreferencesSearch.cpp framework/PreferencesSearch.hpp)

# The sketch's value fields over the view (mitcad#2086, GitHub
# mitcad/Mitcad#485): their style sheet, selected text in the accent with
# AccentText.
target_sources(mitcad PRIVATE sketch/SketchFieldStyle.cpp sketch/SketchFieldStyle.hpp)

# A sketch dimension's value over the view (mitcad#6956): its text, box and
# frame in each state, light or dark as the value fields, read by the unit
# test dimension_label_look.
target_sources(mitcad PRIVATE sketch/DimensionLabelLook.cpp sketch/DimensionLabelLook.hpp)

# A sketch constraint or dimension refused for a conflict with one blocking
# item (mitcad#2090, GitHub mitcad/Mitcad#475, app/COMMANDS.md "Conflicting
# constraints"): the message's Replace button, which swaps that item out in
# one undo step while the sketch is as it was refused.
target_sources(mitcad PRIVATE sketch/SketchReplace.cpp)

# Linux natively on Wayland (mitcad#2031, GitHub mitcad/Mitcad#434): Qt's
# platform chosen at start (Wayland in a Wayland session, X11 elsewhere,
# Qt's EGL integration on X11) and the start-up's Display platform: line.
# OCCT's port draws through EGL on Linux (third_party/vcpkg-ports, its
# config sets OpenCASCADE_WITH_EGL): the 3D view then attaches to Qt's EGL
# context and surface (MITCAD_OCCT_EGL, OcctViewer.cpp). An OCCT built for
# GLX keeps the hidden GLX window and X11 everywhere.
target_sources(mitcad PRIVATE framework/DisplayPlatform.cpp framework/DisplayPlatform.hpp)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND OpenCASCADE_WITH_EGL)
  find_package(OpenGL REQUIRED COMPONENTS EGL)
  target_compile_definitions(mitcad PRIVATE MITCAD_OCCT_EGL)
  target_link_libraries(mitcad PRIVATE OpenGL::EGL)
endif()

# The Rib's and Web's Draft Angle (mitcad#2102, GitHub mitcad/Mitcad#488):
# its input right after Thickness and `draft_angle` written only when not 0.
target_sources(mitcad PRIVATE commands/RibDraft.cpp commands/RibDraft.hpp)

# Folders of the Browser's component and body rows (mitcad#2103, GitHub
# mitcad/Mitcad#491, app/COMMANDS.md "Folders in the Browser"): the
# occurrences of a component by folder, New Folder's name and the folder
# commands the row menus and drops run.
target_sources(mitcad PRIVATE browser/BrowserOrder.cpp browser/BrowserOrder.hpp)

# The Discord button (mitcad#2123, app/COMMANDS.md "Discord"): a pill right
# of the Boost development button that opens MitCad's Discord server, the
# action help.discord (Help › MitCad on Discord); since mitcad#2159 in
# Discord's blurple with Discord's logo mark (third_party/brand-marks, its
# source and terms in its README; the resource :/brand/discord-mark.svg),
# its × and Preferences' setting.
target_sources(mitcad PRIVATE framework/DiscordButton.cpp framework/DiscordButton.hpp)
# Boundary Fill (mitcad#2149, app/COMMANDS.md "Boundary Fill"): the space
# solids, surfaces and planes close off filled, its closed regions picked
# by their dots in the view; home Solid › Create, again in Surface › Modify.
target_sources(mitcad PRIVATE commands/BoundaryFillCommands.cpp)

set(MITCAD_DISCORD_MARK "${PROJECT_SOURCE_DIR}/third_party/brand-marks/discord-mark.svg")
set_source_files_properties("${MITCAD_DISCORD_MARK}" PROPERTIES QT_RESOURCE_ALIAS "discord-mark.svg")
qt_add_resources(mitcad brand_marks PREFIX /brand FILES "${MITCAD_DISCORD_MARK}")


# The design window's native windows (mitcad#2152, GitHub mitcad/Mitcad#529):
# the test steps expect-design-native and expect-screen-beside-cards, which
# app.ui-windows-space-mouse-3dxware runs with the 3DxWare runtime's
# stand-in (MITCAD_TEST_3DXWARE).
target_sources(mitcad PRIVATE framework/TestDriverNativeWindows.cpp)

# The hatch over Section Analysis' caps (mitcad#2146, app/COMMANDS.md
# "Section Analysis"): lines in the section plane itself, cut at the caps'
# triangulation, read by the unit test section_hatch.
target_sources(mitcad PRIVATE view/SectionHatch.cpp view/SectionHatch.hpp)

# Preferences › General › Extrude starts with (mitcad#2164, GitHub
# mitcad/Mitcad#496, app/COMMANDS.md "Extrude"): Automatic or New Body, read
# when a new Extrude starts (CommandSession::startAutoOperation).
target_sources(mitcad PRIVATE framework/ExtrudeStartPreference.cpp framework/ExtrudeStartPreference.hpp)

# Extend to Meet (mitcad#2178, app/COMMANDS.md "Extend to Meet"): two lines
# or arcs extended or shortened to one shared corner point, the results the
# model chooses from for the tool's preview and its Tab.
target_sources(mitcad PRIVATE sketch/ExtendToMeet.cpp sketch/ExtendToMeet.hpp)

# Draft Analysis (mitcad#2166, GitHub mitcad/Mitcad#535, app/COMMANDS.md
# "Draft Analysis"): the definition, the draft_analysis query and its answer
# in words, and the three classes the view draws over the bodies.
target_sources(mitcad PRIVATE commands/DraftAnalysis.cpp commands/DraftAnalysis.hpp)

# Selection sets (mitcad#2192, GitHub mitcad/Mitcad#493, app/COMMANDS.md
# "Selection Sets"): what of a selection or of Browser rows a set takes, as
# the model's members, for Create Selection Set and a set's row menu.
target_sources(mitcad PRIVATE browser/SelectionSets.cpp browser/SelectionSets.hpp)

# The UI test driver's steps by area (mitcad#2173): each file has its steps'
# specs and their chain, TestDriver.cpp the common steps and the helpers the
# areas share (TestDriverSupport.hpp). The check's UI test selection gives a
# test that declares TestDriver.cpp only the area files whose steps it uses.
target_sources(mitcad PRIVATE
  framework/TestDriverSupport.hpp
  framework/LinePixels.hpp
  framework/TestDriverDocumentWindows.cpp
  framework/TestDriverModel.cpp
  framework/TestDriverViewShapes.cpp
  framework/TestDriverViewPixels.cpp
  framework/TestDriverViewCamera.cpp
  framework/TestDriverNativeControls.cpp
  framework/TestDriverSketch.cpp
  framework/TestDriverPointer.cpp
  framework/TestDriverPicks.cpp
  framework/TestDriverWidgets.cpp
  framework/TestDriverCommands.cpp
  framework/TestDriverEnvironment.cpp
  framework/TestDriverFiles.cpp)

# Save of a new design (mitcad#2183, app/COMMANDS.md "Save"): On this
# computer or To a project, asked when a remote project is known, with
# Remember my choice and Preferences › General › Save of a new design;
# the question is read by the unit test new_design_save.
target_sources(mitcad PRIVATE files/NewDesignSave.cpp files/NewDesignSave.hpp)

# An expression checked while it is typed (mitcad#2181): Add User
# Parameter's field and Edit Parameters' Expression cells show the model's
# words and mark the unknown name in the field.
target_sources(mitcad PRIVATE framework/ExpressionCheck.hpp)

# Cell Grid in the SOLID tab's CREATE group (mitcad#2238): sketch profiles
# filled with cells and cut from bodies.
target_sources(mitcad PRIVATE commands/CellGridCommands.cpp)

# Scripts and macros (mitcad#2245, app/COMMANDS.md "Macros and scripts"):
# File › Export Timeline as Script…, Tools › Macro's recorder (the commands
# DocumentSession notes), Save Macro… and Run Script…; the recorder's rules
# are read by the unit test macro_recorder.
target_sources(mitcad PRIVATE framework/MacroRecorder.cpp framework/MacroRecorder.hpp files/MainWindowScripts.cpp)

# Favorite Parameters (mitcad#2203, GitHub mitcad/Mitcad#547, app/COMMANDS.md
# "Favorite Parameters"): the starred parameters' rows, the card's content with
# its fields and sliders, and the main window's card, dock and MANAGE toggle.
target_sources(mitcad PRIVATE
  browser/FavoriteParameterRows.cpp
  browser/FavoriteParameterRows.hpp
  browser/FavoriteParametersCard.cpp
  browser/FavoriteParametersCard.hpp
  browser/MainWindowFavoriteParameters.cpp)

# Cancel Sketch, and every sketch edit as one undo step at Finish Sketch
# (mitcad#2225).
target_sources(mitcad PRIVATE MainWindowSketchCancel.cpp)

# Point clouds and Point Cloud Deviation (mitcad#2240, app/COMMANDS.md
# "Point Clouds", "Point Cloud Deviation"): Insert > Point Cloud and Move
# Point Cloud, the clouds drawn in the view, and the analysis' definition,
# query and words with its coloured points over the bodies.
target_sources(mitcad PRIVATE MainWindowPointClouds.cpp view/PointClouds.cpp view/PointClouds.hpp
                              view/PointCloudView.cpp commands/PointCloudDeviation.cpp
                              commands/PointCloudDeviation.hpp)

# Decals (mitcad#2244, app/COMMANDS.md "Decals"): Insert › Decal's panel,
# the decals drawn on their faces in the view, and the meshes and
# materials the renderer draws them with.
target_sources(mitcad PRIVATE
  MainWindowDecals.cpp
  render/RenderDecals.cpp
  render/RenderDecals.hpp
  view/DecalView.cpp
  view/Decals.cpp
  view/Decals.hpp)

# MitCad Cloud projects (mitcad#1957): sign-in, Open from and New Project in
# MitCad Cloud, uploads, edit locks, rights and live events through the
# core's cloud commands (core/cloud); the sign-in's refresh token in the
# keychain (QtKeychain, as files/Keychain.cpp).
target_sources(mitcad PRIVATE
  cloud/CloudClient.cpp
  cloud/CloudClient.hpp
  cloud/CloudChoice.cpp
  cloud/CloudChoice.hpp
  cloud/CloudController.cpp
  cloud/CloudController.hpp
  cloud/CloudDialogs.cpp
  cloud/CloudDialogs.hpp
  cloud/MainWindowCloud.cpp)
# Feedback and error reports through MitCad Cloud (mitcad#1961): Send to
# MitCad Cloud with Who Sees It, the outbox, Help › My Reports.
target_sources(mitcad PRIVATE
  report/MyReportsDialog.cpp
  report/MyReportsDialog.hpp
  report/ReportCloud.cpp)
# MitCad Cloud's address (--cloud-service, shown when it is not the
# default) and the app as an identity (mitcad-cloud#36): the keychain's
# entries per address and secret.
target_sources(mitcad PRIVATE
  cloud/CloudService.cpp
  cloud/CloudService.hpp
  cloud/CloudServiceAddress.cpp)
# The secrets on their way into the keychain, also while MitCad quits
# (mitcad#6839).
target_sources(mitcad PRIVATE
  cloud/CloudSecrets.cpp
  cloud/CloudSecrets.hpp)
# MitCad Cloud off until turned on (mitcad#2322): the preference, the
# terms' acceptance and the notifier.
target_sources(mitcad PRIVATE
  cloud/CloudConsent.cpp
  cloud/CloudConsent.hpp)
# Preferences › MitCad Cloud (mitcad#2322): Connect to MitCad Cloud, the
# account, the service and the terms.
target_sources(mitcad PRIVATE
  cloud/CloudPreferences.cpp
  cloud/CloudPreferences.hpp)
# The Start page's Community row (mitcad#2335, app/COMMANDS.md "The Start
# tab"): the community's gallery, its search and a publication's details
# with Copy to My Projects, through the core's community commands.
target_sources(mitcad PRIVATE
  cloud/CloudCommunity.cpp
  cloud/CloudCommunity.hpp
  cloud/CommunityData.cpp
  cloud/CommunityData.hpp
  files/CommunityTagLayout.cpp
  files/CommunityTagLayout.hpp
  files/StartCommunity.cpp
  files/StartCommunity.hpp)
# Insert from Community (mitcad#2360, app/COMMANDS.md "Insert from
# Community"): a window of its own (mitcad#4070) of the Community's
# published parts, a part fetched into the cache of Community parts and
# inserted linked with its license and attribution in its properties.
target_sources(mitcad PRIVATE
  cloud/CommunityInsertDialog.cpp
  cloud/CommunityInsertDialog.hpp
  cloud/CommunityPart.cpp
  cloud/CommunityPart.hpp
  cloud/CommunityPicker.cpp
  cloud/CommunityPicker.hpp
  cloud/MainWindowCommunityInsert.cpp)
# Open from the Start page's Community (mitcad#2978, app/COMMANDS.md "The
# Start tab"): a publication's design read-only in a tab of its own, from
# the cache of Community parts.
target_sources(mitcad PRIVATE
  cloud/MainWindowCommunityOpen.cpp)
# The Start page's projects grouped by where they live (mitcad#2336,
# app/COMMANDS.md "The Start tab"): the groups, cloud folders opened in
# place, reorganizing in MitCad Cloud and each group's add card.
target_sources(mitcad PRIVATE
  cloud/CloudSpaces.cpp
  cloud/CloudSpaces.hpp
  cloud/SpaceData.cpp
  cloud/SpaceData.hpp
  files/StartAddCard.cpp
  files/StartAddCard.hpp
  files/StartProjectCard.cpp
  files/StartProjectCard.hpp
  files/PublicationFiles.cpp
  files/PublicationFiles.hpp
  files/StartGroups.cpp
  files/StartGroups.hpp)
# The MitCad Cloud card's Activity (mitcad#2347, app/COMMANDS.md "The Start
# tab"): the account's newest activity on its own things, through the core's
# activity commands.
target_sources(mitcad PRIVATE
  cloud/CloudActivity.cpp
  cloud/CloudActivity.hpp
  files/StartActivity.cpp
  files/StartActivity.hpp)
# Git projects follow their remote by themselves (mitcad#2348, app/COMMANDS.md
# "Remote repositories"): the background sync of the listed git projects.
target_sources(mitcad PRIVATE
  files/BackgroundSync.cpp
  files/BackgroundSync.hpp
  files/BackgroundSyncText.cpp
  files/BackgroundSyncText.hpp)
# A MitCad Cloud project's picture (mitcad#2357, app/COMMANDS.md "MitCad
# Cloud projects"): each save writes .mitcad/preview.png when it changed,
# uploaded with the save.
target_sources(mitcad PRIVATE
  cloud/CloudPreview.cpp
  cloud/CloudPreview.hpp)
# MitCad links (mitcad#2403, app/COMMANDS.md "MitCad links"): Open in
# MitCad's mitcad://cloud/open read by the core's strict parser, the
# forwarding socket of a later start (Qt Network's local socket),
# Preferences › Links and the window's confirmation and opening.
target_sources(mitcad PRIVATE
  cloud/CloudLinkData.cpp
  cloud/CloudLinkData.hpp
  cloud/CloudLinkPanel.cpp
  cloud/CloudLinkPanel.hpp
  cloud/CloudLinks.cpp
  cloud/CloudLinks.hpp
  cloud/MainWindowCloudLinks.cpp)
# MitCad Cloud tutorial links and courses (mitcad#2401, app/COMMANDS.md
# "MitCad links"): mitcad://cloud/tutorial's lesson, its course installed
# from the service's package and the lesson started; the Start page
# tutorials' Sources › Update part for the courses from MitCad Cloud; the
# installed courses' lessons read apart from any list that shows them
# (CloudCourses).
target_sources(mitcad PRIVATE
  cloud/CloudCourses.cpp
  cloud/CloudCourses.hpp
  cloud/MainWindowCloudTutorials.cpp)
# Whether MitCad Cloud links reach this MitCad (mitcad#2450, app/COMMANDS.md
# "Links reaching this MitCad"): the mitcad:// scheme's handler checked and
# registered for the user (the registry's Classes on Windows, xdg-mime and a
# desktop file on Linux, NSWorkspace through platform/MacChrome.hpp on
# macOS), the start's question and Preferences › Links' status line.
target_sources(mitcad PRIVATE
  cloud/LinkScheme.cpp
  cloud/LinkScheme.hpp
  cloud/LinkSchemeSystem.cpp
  cloud/MainWindowLinkScheme.cpp)
if(WIN32)
  # SHChangeNotify after a registration.
  target_link_libraries(mitcad PRIVATE shell32)
endif()
# Move Project to MitCad Cloud… (mitcad#2467, app/COMMANDS.md "MitCad Cloud
# projects"): what of a local project goes (its designs, listed with their
# folders) and what stays on this computer, and the words of the dialog and
# of the band's notice after the move.
target_sources(mitcad PRIVATE
  cloud/MoveProject.cpp
  cloud/MoveProject.hpp)
# The Projects panel lists the open projects only (mitcad#2469,
# app/COMMANDS.md "Projects panel"): the projects with a design open in any
# window or tab, in the order they were opened.
target_sources(mitcad PRIVATE projects/OpenProjects.cpp projects/OpenProjects.hpp)
# Suggest with AI in MitCad Cloud's publish forms (mitcad#2609,
# app/COMMANDS.md "The Start tab"): the chat message of the publish forms'
# button and what live MCP's cloud_publish_suggest fills in the open form.
target_sources(mitcad PRIVATE
  cloud/PublishSuggest.cpp
  cloud/PublishSuggest.hpp)
# A project's storage as one choice (mitcad#2628, app/COMMANDS.md "Local and
# Git projects"): Local, Git and, while it is on, MitCad Cloud in New Project
# and Project Settings, and what changing it does.
target_sources(mitcad PRIVATE
  files/ProjectStorage.cpp
  files/ProjectStorage.hpp)
# One Open and one Save As (mitcad#2628, app/COMMANDS.md "Open and Save
# As"): File › Open…'s places (This computer, Projects, MitCad Cloud, Git
# address) with Read-only, Save As…'s places (This computer, a project,
# MitCad Cloud), and File › Open Recent's designs and projects with their
# kinds; read by the unit test place_dialogs.
target_sources(mitcad PRIVATE
  files/MainWindowOpenSave.cpp
  files/PlaceDialogs.cpp
  files/PlaceDialogs.hpp
  files/RecentEntries.cpp
  files/RecentEntries.hpp)
# The File menu of mitcad#2628 (app/COMMANDS.md "The File menu"): the
# Project submenu named after the project and its kind, one Sync per kind,
# Close Project, Export… for every kind of file, and the account indicator
# beside the project indicator (Sign In, Sign Out, Turn on MitCad Cloud).
target_sources(mitcad PRIVATE
  files/ProjectMenu.cpp
  files/ProjectMenu.hpp
  files/MainWindowProjectMenu.cpp
  cloud/AccountIndicator.cpp
  cloud/AccountIndicator.hpp)
# Refine with AI in Send Feedback (mitcad#2626, app/COMMANDS.md "Feedback"):
# the chat message of the form's button for a wish and what live MCP's
# feedback_refine fills in the open form.
target_sources(mitcad PRIVATE
  report/FeedbackRefine.cpp
  report/FeedbackRefine.hpp)
# Work that arrives while a command is open (mitcad#2281,
# docs/ui-conventions.md): a Component from Web download or files dropped on
# the window, at once beside an inspection, else waiting until the open
# command closes.
target_sources(mitcad PRIVATE files/MainWindowArrivals.cpp)

# Exploded views (mitcad#2113, app/COMMANDS.md "Exploded views"): Explode's
# panel with its steps, Auto Explode and the play bar, Explode Step, the
# Browser's Exploded Views and the view shown exploded with its trail lines.
target_sources(mitcad PRIVATE
  MainWindowExplode.cpp
  commands/ExplodeCommands.cpp
  motion/ExplodeViewDialog.cpp
  motion/ExplodeViewDialog.hpp
  view/ExplodeTrailOverlay.cpp)

# Move/Copy of a component picked inside a sub-assembly (mitcad#2302,
# app/COMMANDS.md "Move/Copy"): the component the move works in and the
# occurrence whose placement is its frame.
target_sources(mitcad PRIVATE commands/MoveTarget.cpp commands/MoveTarget.hpp)

# The graphics check at start on Linux (mitcad#2292, GitHub mitcad/Mitcad#586,
# framework/GraphicsStart.hpp): the window's OpenGL context and surface
# checked before any window, a lower format where the driver refuses the
# viewport's, and a start again on X11 with GLX where none works, so that
# the window and its panels draw instead of a black window.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND OpenCASCADE_WITH_EGL)
  target_sources(mitcad PRIVATE framework/GraphicsStart.cpp framework/GraphicsStart.hpp)
  # The program's own eglGetProcAddress, which Qt's libraries must find before
  # libEGL's (mitcad#8180, framework/X11WindowSurface.hpp).
  target_sources(mitcad PRIVATE framework/X11WindowSurface.cpp framework/X11WindowSurface.hpp)
  target_link_options(mitcad PRIVATE "LINKER:--export-dynamic-symbol=eglGetProcAddress")
  target_link_libraries(mitcad PRIVATE ${CMAKE_DL_LIBS})
endif()

# The accessibility tree as a client reads it, and the log line that names
# the process reading it through UI Automation (mitcad#2227).
target_sources(mitcad PRIVATE framework/AccessibleTree.cpp framework/AccessibleTree.hpp
               framework/AccessibilityClients.cpp framework/AccessibilityClients.hpp)
if(WIN32)
  # CoGetCallerTID; the processes with UI Automation loaded.
  target_link_libraries(mitcad PRIVATE ole32 psapi)
endif()
if(BUILD_TESTING AND WIN32)
  # The UI Automation client of app.ui-windows-accessible-tree: one bulk
  # read of the window's whole tree, timed.
  add_executable(mitcad-uia-walk tests/uia_walk.cpp)
  target_link_libraries(mitcad-uia-walk PRIVATE ole32 oleaut32)
endif()

# Drawings over the whole view that the view draws itself in its overlay
# layer, not widgets over it (mitcad#2296): sketch mode's overlay and the
# dimensions shown outside sketch mode.
target_sources(mitcad PRIVATE view/ViewPaintLayer.cpp view/ViewPaintLayer.hpp)

# Split Body's tools of other components (mitcad#2299, GitHub mitcad/Mitcad#588,
# app/COMMANDS.md "Split Body"): a face or body picked in another
# component's occurrence goes into `tool_links`, and an edit shows it there.
target_sources(mitcad PRIVATE commands/SplitToolLinks.cpp commands/SplitToolLinks.hpp)

# The import progress's timeline item (mitcad#2331): the items done so far
# plus one against the file's count, never going back, with the current
# item's name and component; read by the unit test import_item_progress.
target_sources(mitcad PRIVATE files/ImportItemProgress.cpp files/ImportItemProgress.hpp)

# Edit in Place (mitcad#2321, GitHub mitcad/Mitcad#598, app/COMMANDS.md
# "Linked designs"): a linked component's design edited inside the assembly
# that holds it, saved to its own file.
target_sources(mitcad PRIVATE files/MainWindowEditInPlace.cpp)

# View › Toolbar Panel (mitcad#2426, GitHub mitcad/Mitcad#571, app/COMMANDS.md
# "Toolbar panel hidden"): the toolbar panel hidden in every window, kept
# between starts, and revealed by a rest of the pointer at the view's top edge.
target_sources(mitcad PRIVATE MainWindowToolbarPanel.cpp framework/ToolbarPanelReveal.cpp
               framework/ToolbarPanelReveal.hpp)

# The timeline's History list (mitcad#2427, GitHub mitcad/Mitcad#581,
# Preferences › Display › Timeline): the timeline as rows under the Browser,
# painted with the Browser's rows (BrowserRows.hpp), and the window's panel
# moved there.
target_sources(mitcad PRIVATE
  browser/BrowserRows.hpp
  browser/TimelineHistoryList.cpp
  browser/TimelineHistoryList.hpp
  browser/MainWindowTimelineList.cpp)

# A command panel's line of a list of values (mitcad#2421, GitHub
# mitcad/Mitcad#671, app/COMMANDS.md "A list's values in a narrow panel"):
# on one line while every field can be read, else each value on a line of
# its own.
target_sources(mitcad PRIVATE framework/ListLineLayout.cpp framework/ListLineLayout.hpp)

# File › Drawing Book… (mitcad#2448, GitHub mitcad/Mitcad#687, app/COMMANDS.md
# "Drawing book"): drawings of the design and of its linked designs chosen,
# ordered and kept with the design, printed as one job with an optional
# cover page; the cover is read by the unit test drawing_book.
target_sources(mitcad PRIVATE
  drawings/DrawingBookDialog.cpp
  drawings/DrawingBookDialog.hpp
  printing/BookCover.cpp
  printing/BookCover.hpp
  printing/MainWindowDrawingBook.cpp)

# Point cloud tools (mitcad#2516, app/COMMANDS.md "Point Cloud Tools"):
# Align Point Cloud, Filter Point Cloud and Reconstruct Mesh.
target_sources(mitcad PRIVATE commands/PointCloudTools.cpp commands/PointCloudTools.hpp)

# Minimum Radius (mitcad#2518, app/COMMANDS.md "Minimum Radius"): the
# definition, the min_radius_analysis query and its answer in words, and the
# marker and faces under the limit the view draws over the bodies.
target_sources(mitcad PRIVATE commands/MinRadiusAnalysis.cpp commands/MinRadiusAnalysis.hpp)
# Construction sets (mitcad#2514, GitHub mitcad/Mitcad#656, app/COMMANDS.md
# "Construction Sets"): New Construction Set and Deactivate Construction
# Set in the Surface tab's Construct group; the Browser's rows are
# BrowserPanel's and BrowserController's.
target_sources(mitcad PRIVATE MainWindowConstructionSets.cpp)

# Inspect › Minimum Distance (mitcad#2519, app/COMMANDS.md "Minimum
# Distance"): the definition, the minimum_distance query and its answer in
# words, and the line between the closest points the view draws.
target_sources(mitcad PRIVATE commands/MinimumDistance.cpp commands/MinimumDistance.hpp)

# Inspect › Continuity Analysis (mitcad#2521, app/COMMANDS.md "Continuity
# Analysis"): the edge_continuity query of the picked edges, faces and
# bodies, its answer in words and the edges by the class they reach; read
# by the unit test continuity_analysis.
target_sources(mitcad PRIVATE commands/ContinuityAnalysis.cpp commands/ContinuityAnalysis.hpp)

# Surface quality analyses (mitcad#2517, app/COMMANDS.md "Zebra", "Curvature
# Map", "Isocurve Analysis", "Environment Map"): the definitions, the
# surface_analysis query and its answer in words, and what the view draws
# over the faces.
target_sources(mitcad PRIVATE commands/SurfaceAnalysis.cpp commands/SurfaceAnalysis.hpp)

# Curvature Comb (mitcad#2520, app/COMMANDS.md "Curvature Comb"): the
# curvature_comb query and its answer as teeth, envelope and inflection
# points (read by the unit test curvature_comb), Inspect > Curvature Comb and
# sketch mode's Curvature comb option.
target_sources(mitcad PRIVATE commands/CurvatureComb.cpp commands/CurvatureComb.hpp
               commands/CurvatureCombCommand.cpp commands/CurvatureCombCommand.hpp)

# Nesting Flat Patterns and a cut sheet's plasma program (mitcad#2553,
# app/COMMANDS.md "Nest Flat Patterns and the cutting program"): Laser's
# Nest Flat Patterns… dialog, and the Cut Sheet tab's Nest Components…,
# Show Cutting Paths and Cutting Program… (DrawingWorkspace's members in a
# file of their own).
target_sources(mitcad PRIVATE drawings/CutSheetCutting.cpp drawings/NestFlatPatternsDialog.cpp
  drawings/NestFlatPatternsDialog.hpp)

# The Saw tab's tools (app/command-notes/saw-plan.md): Convert Solids to
# Sheet Parts…, Saw Plan… and Find Savings…, and a saw plan's panel in the
# drawing workspace.
target_sources(mitcad PRIVATE saw/ConvertSolidsDialog.cpp saw/SawPlanDialog.cpp saw/SawSavingsDialog.cpp
  saw/SawText.hpp saw/SawTools.cpp saw/SawTools.hpp drawings/SawPlanPanel.cpp)

# What the session log says for a window on Linux whose widgets over the 3D
# view were not seen (mitcad#2031, GitHub mitcad/Mitcad#434): the start-up's
# Graphics environment: line (the session, the graphics cards, the render
# offload and scaling variables; read by the unit test graphics_environment)
# and the Painted:, Frame presented with: and Paint check lines of the
# widgets over the view when the window shows and the Start page is left.
target_sources(mitcad PRIVATE framework/GraphicsEnvironment.cpp framework/GraphicsEnvironment.hpp
               framework/PaintWatch.cpp framework/PaintWatch.hpp)
# Wood Joint in the Build tab's Connect group (mitcad#2604): a woodworking joint
# between two parts by its Type (wood_joint features; Mortise and Tenon and
# Dogbone through their own commands' inputs).
target_sources(mitcad PRIVATE commands/WoodJointCommands.cpp)

# Inspect › Accessibility Analysis (mitcad#2638, app/COMMANDS.md
# "Accessibility Analysis"): the definition, the accessibility_analysis query
# and its answer as rows, words and the faces the view draws by class.
target_sources(mitcad PRIVATE commands/AccessibilityAnalysis.cpp commands/AccessibilityAnalysis.hpp)

# Midsurface in the Surface tab's Create group (mitcad#2643): the mid-surface
# of a thin-walled solid as a surface body (midsurface features).
target_sources(mitcad PRIVATE commands/MidsurfaceCommands.cpp)

# Weld in the Build tab's Connect group (mitcad#2644): a fillet, groove, spot or
# stake weld between two parts in the 3D model (weld features); the Welds list
# is a tab of BUILD's lists (build/BuildLists.cpp).
target_sources(mitcad PRIVATE commands/WeldCommands.cpp)
# Invert Selection in the Edit menu and the view's context menu (mitcad#2647,
# app/COMMANDS.md "Invert Selection"): the selection's kinds shown and not
# selected, in a command the active input's picks.
target_sources(mitcad PRIVATE MainWindowInvertSelection.cpp)

# Parameter forms (mitcad#2691, docs/parameter-forms.md, app/COMMANDS.md
# "Parameter forms"): the `form` query read into plain data (read by the
# unit test parameter_form), the form panel built from it, and Form
# Properties… of a user parameter or a parameter group; Edit Parameters'
# Form tab shows the panel.
target_sources(mitcad PRIVATE
  forms/FormData.cpp
  forms/FormData.hpp
  forms/FormPage.cpp
  forms/FormPage.hpp
  forms/FormPropertiesDialog.cpp
  forms/FormPropertiesDialog.hpp
  forms/HeldEdits.cpp
  forms/HeldEdits.hpp
  forms/ParameterForm.cpp
  forms/ParameterForm.hpp)
# The forms of configurable designs where they are inserted (mitcad#2691,
# docs/parameter-forms.md places 2 and 3): Edit Options' and Insert from
# Library's `form` queries, edits and commands (plain Qt Core, read by the
# unit test component_form).
target_sources(mitcad PRIVATE
  library/ComponentForm.cpp
  library/ComponentForm.hpp)

# Split for Print Bed on 3D Print's Prepare group (mitcad#2691,
# app/COMMANDS.md "Split for Print Bed"): a body cut into pieces that fit
# the printer's bed, joined by pins or dovetails.
target_sources(mitcad PRIVATE commands/SplitForBedCommands.cpp)
# The Projects panel's folded folders and Collapse All (mitcad#2619, GitHub
# mitcad/Mitcad#691): the folders closed by hand or by Collapse All, kept on
# this computer by project and folder (read by the unit test project_folds).
target_sources(mitcad PRIVATE projects/ProjectFolds.cpp projects/ProjectFolds.hpp)

# Shaft Spline in Solid › Create › Machine Elements (mitcad#2646): ISO 4156,
# DIN 5480 and ISO 14 splines on shafts and in bores (shaft_spline features).
target_sources(mitcad PRIVATE commands/ShaftSplineCommands.cpp)

# Shaft Groove after it (mitcad#6397): retaining ring grooves and keyways cut
# to the size of the shaft or the bore (shaft_groove features).
target_sources(mitcad PRIVATE commands/ShaftGrooveCommands.cpp)

# A component's variants in the Browser (mitcad#2691,
# docs/parameter-forms.md "Per-occurrence options"): their occurrences
# under one row, each with its own values (read by the unit test
# browser_variants).
target_sources(mitcad PRIVATE browser/BrowserVariants.cpp browser/BrowserVariants.hpp)
# The Notebook's rows and menus in the Browser (mitcad#8137).
target_sources(mitcad PRIVATE browser/BrowserNotebook.cpp browser/BrowserNotebook.hpp)
# A page beside the view, its editor, the marks of pages and Named Places in
# the view, Search in the Notebook, and Plan and Run (mitcad#8137).
target_sources(mitcad PRIVATE notebook/MainWindowNotebook.cpp notebook/MainWindowNotebookAssistant.cpp
               notebook/NotebookPins.cpp notebook/NotebookPins.hpp notebook/NotebookSearch.cpp
               notebook/NotebookSearch.hpp notebook/NotebookSharing.hpp notebook/PagePanel.cpp
               notebook/PagePanel.hpp notebook/PageText.cpp notebook/PageText.hpp
                              notebook/LinkOffer.cpp notebook/LinkOffer.hpp)
# The hidden-edge styles' dashes laid on the edges themselves (mitcad#2661,
# GitHub mitcad/Mitcad#752): a pan or an orbit carries them with the body.
target_sources(mitcad PRIVATE view/AnchoredDashes.cpp view/AnchoredDashes.hpp view/HiddenEdgeLines.cpp
               view/HiddenEdgeLines.hpp)

# Thickness Analysis (mitcad#2639, app/COMMANDS.md "Thickness Analysis"): the
# definition, the thickness_analysis query and its answer in words, and the
# faces colored by their walls, the markers and the legend the view draws.
target_sources(mitcad PRIVATE commands/ThicknessAnalysis.cpp commands/ThicknessAnalysis.hpp)

# Missing files of an .iam import (mitcad#2658, app/COMMANDS.md "Missing
# files of an assembly"): the Missing Files dialog before the import, the
# folders it searched (remembered), and Locate Missing File… of an empty
# component.
target_sources(mitcad PRIVATE files/IamMissingFiles.cpp files/IamMissingFiles.hpp files/MissingFilesDialog.cpp
               files/MissingFilesDialog.hpp files/MainWindowMissingFiles.cpp)

# Linked designs whose file is not there (mitcad#7826,
# app/command-notes/missing-linked-files.md): their Browser mark, Locate
# Missing File… and Resolve Missing Links….
target_sources(mitcad PRIVATE files/MissingLinks.cpp files/MissingLinks.hpp files/MissingLinksDialog.cpp
               files/MissingLinksDialog.hpp files/MainWindowMissingLinks.cpp)

# The Library Manager and Submit to Community Library (mitcad#2776,
# app/COMMANDS.md "Library Manager"): the Community library of MitCad Cloud
# as plain data (read by the unit test cloud_library_data), the tree
# placement picker, the manager with its Submit dialog, and the window's
# commands.
target_sources(mitcad PRIVATE cloud/CloudLibraryData.cpp cloud/CloudLibraryData.hpp cloud/CommunityCatalogue.cpp
               cloud/CommunityCatalogue.hpp library/GroupPicker.cpp library/GroupPicker.hpp
               library/LibraryManager.cpp library/LibraryManager.hpp files/MainWindowLibraryManager.cpp)
# Insert from Library's Community components (mitcad#4070): their pictures
# before the library is fetched, kept on this computer (Qt Network).
target_sources(mitcad PRIVATE cloud/LibraryPreviews.cpp cloud/LibraryPreviews.hpp)
# Votes on and reports of a Community component (mitcad#1962), under its
# details in Insert from Library.
target_sources(mitcad PRIVATE cloud/ComponentReportDialog.cpp cloud/ComponentReportDialog.hpp cloud/ComponentVotes.cpp
               cloud/ComponentVotes.hpp)
# Options on tool cards (mitcad#2778, app/COMMANDS.md "Edit Options"): Edit
# Options as a command panel with a live preview, opened by the Browser's
# gear and Edit Options…, and a configurable part's options on Place
# Component's card.
target_sources(mitcad PRIVATE MainWindowComponentOptions.cpp commands/EditOptionsCommand.cpp
               commands/EditOptionsCommand.hpp library/PlacingOptions.cpp library/PlacingOptions.hpp
               library/RowDetails.cpp library/RowDetails.hpp library/SupplierPartsRequest.hpp)
# Measure over a modeling command (mitcad#2769, GitHub mitcad/Mitcad#823,
# app/COMMANDS.md "Measure during a command"): the command set aside with its
# inputs and preview until Measure closes.
target_sources(mitcad PRIVATE MainWindowOverCommand.cpp)

# Gear Drive in the Build tab's Place group (mitcad#2608, app/COMMANDS.md
# "Gear Drive"): a planetary set, a gear train, a rack and pinion or a bevel
# pair placed as components on joints with motion links (add_gear_drive),
# and opened again on a drive whose member is selected (edit_gear_drive).
target_sources(mitcad PRIVATE commands/BuildGearDriveCommand.cpp commands/BuildGearDriveCommand.hpp)
# The part grid's look (mitcad#2727): a selected tile as the accent's inset band
# under its name in the text colour, and the search field's row (read by the
# unit test part_grid_look).
target_sources(mitcad PRIVATE library/PartGridLook.cpp library/PartGridLook.hpp)
# An angle dimension's value placed out of the view while its arc crosses
# the view (mitcad#2809, GitHub mitcad/Mitcad#872): drawn and picked on the
# arc's part in the view, its placed value kept.
target_sources(mitcad PRIVATE sketch/DimensionReach.cpp sketch/DimensionReach.hpp)

# The Simulate workspace (mitcad#1335, app/COMMANDS.md "The Simulate workspace"):
# simulation studies set up from panels, checked and solved through the
# model's commands, and their results in color in the 3D view.
target_sources(mitcad PRIVATE simulate/MainWindowSimulate.cpp simulate/SimulationResults.cpp
               simulate/SimulationResults.hpp view/SimulationResultsOverlay.cpp)
# Simulation is experimental: New Study's and Test Flight's warning, and the
# short line where results are read.
target_sources(mitcad PRIVATE simulate/ExperimentalNotice.cpp simulate/ExperimentalNotice.hpp)
# Cards over the 3D view painted into images: Print Analysis' marker and
# legend and the simulation results' legend (mitcad#1335).
target_sources(mitcad PRIVATE view/ViewCard.cpp view/ViewCard.hpp)
# The frame rate in the 3D view's corner (mitcad#7962); its numbers and place
# read by the unit test navigationTimingTests.
target_sources(mitcad PRIVATE view/FrameRate.hpp view/FrameRateLine.cpp view/FrameRateLine.hpp)
# The Simulate workspace's labels and legend over the 3D view (mitcad#6074):
# the labels as such cards beside their points, and where they and the legend
# go, read by the unit test view_label_place.
target_sources(mitcad PRIVATE view/ViewLabels.cpp view/ViewLabels.hpp view/ViewLabelPlace.cpp
               view/ViewLabelPlace.hpp)
# Modal and buckling studies in the Simulate workspace (mitcad#3276, app/COMMANDS.md
# "The Simulate workspace"): Study Settings, the modes' labels and the mode
# shapes' animation.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateModes.cpp simulate/ModeShapes.cpp
               simulate/ModeShapes.hpp)
# The Simulate workspace's units (mitcad#3283): a study's values shown in the
# design's unit system (N, MPa, mm or lbf, psi, in).
target_sources(mitcad PRIVATE simulate/SimulationUnits.cpp simulate/SimulationUnits.hpp)

# Insert Board (mitcad#2648, app/COMMANDS.md "Circuit boards"): a .kicad_pcb
# board linked with its components from Insert › Insert Board…, File ›
# Import, File › Open and a drop; the Insert Board dialog and its log line.
target_sources(mitcad PRIVATE files/BoardInsert.cpp files/BoardInsert.hpp files/MainWindowBoard.cpp)

# Mesh bodies shaded with their sharp edges kept (mitcad#2795, GitHub
# mitcad/Mitcad#855): a display copy of their triangles with a normal per
# smooth group (mitcad_bridge/mesh_shading.h).
target_sources(mitcad PRIVATE view/MeshShading.cpp view/MeshShading.hpp)

# Which sketch curves and points Convert to Unlinked Sketch Geometry takes
# (mitcad#2840, GitHub mitcad/Mitcad#906): the model's own test, read by the
# unit test sketch_convertible.
target_sources(mitcad PRIVATE sketch/SketchConvertible.cpp)

# The Docked layout's Command dock shown for a command's panel while closed
# (mitcad#2857, GitHub mitcad/Mitcad#918, app/COMMANDS.md "The Command dock
# shown for a command's panel"), and closed again by OK or Cancel.
target_sources(mitcad PRIVATE MainWindowCommandDock.cpp)

# The Start page's design cards in the Cards view (mitcad#2862, GitHub
# mitcad/Mitcad#909): the name across the top beside the pin star, a missing
# file's warning, its location and Remove each in a place of their own.
target_sources(mitcad PRIVATE files/StartCardLayout.cpp files/StartCardLayout.hpp)

# An edited loft's ends keep what the Loft and Surface Loft panels do not
# show (mitcad#2885, app/COMMANDS.md "Loft"), such as the imported fit of a
# Direction end; read by the unit test loft_kept_ends.
target_sources(mitcad PRIVATE commands/LoftEnds.cpp commands/LoftEnds.hpp)

# A configurable two-key shortcut whose keys start a configurable three-key
# one waits a moment for the third key (mitcad#2900, GitHub
# mitcad/Mitcad#754, docs/user-guide.md "Commands and shortcuts").
target_sources(mitcad PRIVATE framework/ShortcutSequenceWait.cpp framework/ShortcutSequenceWait.hpp)

# The Chat panel's conversation keeps its end in view while it is followed
# (mitcad#2961, GitHub mitcad/Mitcad#946, docs/ai-chat.md "Messages"): a
# reply's start and its streamed text; scrolled back, the place is held.
target_sources(mitcad PRIVATE framework/EndFollower.cpp framework/EndFollower.hpp)

# The pick list of sketch editing (mitcad#2957, GitHub mitcad/Mitcad#966,
# app/COMMANDS.md "Selection"): a press held still on overlapping curves of
# the edited sketch lists them; which ones in sketch/SketchPickList, read by
# the unit test sketch_pick_list.
target_sources(mitcad PRIVATE sketch/SketchPickList.cpp sketch/SketchPickList.hpp sketch/SketchPickListView.cpp)

# Trace Image (mitcad#2674, app/COMMANDS.md "Trace Image"): an image
# reference on the sketch's plane traced into sketch curves; its pointer
# in the view is the command's (CommandDef::sketchPointer).
target_sources(mitcad PRIVATE commands/TraceImageCommands.cpp)

# Casework in the Build tab's Place group (mitcad#2604, app/COMMANDS.md
# "Casework"): a cabinet, a box or a drawer of wooden panels joined by Wood
# Joints, the model's add_casework.
target_sources(mitcad PRIVATE commands/CaseworkCommand.cpp)

# Router Edge in the Solid tab's Modify group (mitcad#2604, step 6,
# app/COMMANDS.md "Router Edge"): a router bit's profile along edges of a
# face or a groove along a path on it.
target_sources(mitcad PRIVATE commands/RouterEdgeCommand.cpp)

# The preferences read only at a start (mitcad#3008, GitHub mitcad/Mitcad#998,
# app/COMMANDS.md "Restart for startup-only preferences"): what this run
# started with, compared with a change in Preferences to ask once whether to
# restart; read by the unit test startup_preferences.
target_sources(mitcad PRIVATE framework/StartupPreferences.cpp framework/StartupPreferences.hpp)

# Measure's dimension line, end marks and guides over the view (mitcad#2989,
# GitHub mitcad/Mitcad#988, app/COMMANDS.md "Measure"): drawn and logged from
# their usable parts only, so that an edge without a curve never throws out
# of the viewer; read by the unit test measurement_wire.
target_sources(mitcad PRIVATE view/MeasurementWire.cpp view/MeasurementWire.hpp)

# Preferences › Display › Compact view (mitcad#3093, GitHub mitcad/Mitcad#916,
# docs/ui-conventions.md "The orientation cube's corner"): the setting and its
# notifier, which every window's Floating layout follows.
target_sources(mitcad PRIVATE framework/CompactView.cpp framework/CompactView.hpp)

# The Parameters window's message line after the empty row's refused draft
# is typed in again (mitcad#3049, GitHub mitcad/Mitcad#1070): the draft's own
# refusal goes, another row's line stays; read by the unit test
# parameter_draft_message.
target_sources(mitcad PRIVATE browser/ParameterDraftMessage.cpp browser/ParameterDraftMessage.hpp)

# Sketch curves' dashes laid on the curves (mitcad#3076, GitHub
# mitcad/Mitcad#1082 and #1085): a pan carries a construction line's dashes
# and a centre line's dash-dots with the curve, and the view's curve, halo,
# copies and highlights and the sketch overlay's hover and selection cut the
# same pieces; read by the unit test sketch_dashes.
target_sources(mitcad PRIVATE view/SketchDashes.cpp view/SketchDashes.hpp view/SketchDashLines.cpp
               view/SketchDashLines.hpp)

# A command panel's choice tile (mitcad#427; mitcad#3104, GitHub
# mitcad/Mitcad#1093): its picture's size per input, its name and line
# wrapped whole with its height following its width; read by the unit test
# choice_tile_button.
target_sources(mitcad PRIVATE framework/ChoiceTileButton.cpp framework/ChoiceTileButton.hpp)

# Where a pattern's elements are (mitcad#3050, mitcad#3144, app/COMMANDS.md
# "A pattern's arrows at its original"): the Suppressed dots at the copies,
# the Direction arrows and the Total Angle ring from the original's place
# the model reports; read by the unit test pattern_seed.
target_sources(mitcad PRIVATE commands/PatternPlaces.cpp commands/PatternPlaces.hpp)

# Circuit boards' 3D model folders (mitcad#3110, app/COMMANDS.md "Circuit
# boards: 3D model folders for variables"): Preferences › Assembly's folders
# for the variables of boards' model paths, handed to the model.
target_sources(mitcad PRIVATE files/BoardModelFolders.cpp files/BoardModelFolders.hpp)

# View › Full Screen (mitcad#3100, GitHub mitcad/Mitcad#937, app/COMMANDS.md
# "Full Screen"): the design's window in the system's full screen and back,
# F11 on Windows and Linux giving way to a key the user bound.
target_sources(mitcad PRIVATE MainWindowFullScreen.cpp)

# The 3D view's own EGL context on X11 with GLX draws on a graphics card where
# one answers rather than on a software renderer (mitcad#3052, GitHub
# mitcad/Mitcad#1022, framework/ViewRendererChoice.hpp); read by the unit test
# view_renderer_choice.
if(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND OpenCASCADE_WITH_EGL)
  target_sources(mitcad PRIVATE framework/ViewRendererChoice.cpp framework/ViewRendererChoice.hpp)
endif()

# Component color palettes and a color per component (mitcad#3134, GitHub
# mitcad/Mitcad#1072 and #263, app/COMMANDS.md "Component color palettes"):
# Preferences › Display › Component colors saved and put in effect, every
# window told; the Browser's Color ▸ menu of a component; read by the unit
# test component_palettes.
target_sources(mitcad PRIVATE view/ComponentColorsPreference.cpp view/ComponentColorsPreference.hpp
                              browser/BrowserColorMenu.cpp)

# Inspect › Check Geometry (mitcad#3113, app/COMMANDS.md "Check Geometry"): the
# check_geometry query of the picked bodies and its findings as rows that
# paint and frame what they are about; read by the unit test check_geometry.
target_sources(mitcad PRIVATE commands/CheckGeometry.cpp commands/CheckGeometry.hpp)

# Show Surrounding Bodies in the 3D view's context menu (mitcad#3114, GitHub
# mitcad/Mitcad#989, app/COMMANDS.md "Show Surrounding Bodies"): each clicked
# body occurrence's toggle of the hidden bodies within 1 mm of it, the
# design's visibility as it is; the toggles read by the unit test
# surrounding_reveals.
target_sources(mitcad PRIVATE
  MainWindowSurrounding.cpp
  framework/SurroundingReveals.cpp
  framework/SurroundingReveals.hpp)

# Where Used… of a parameter (mitcad#3112, GitHub mitcad/Mitcad#955,
# app/COMMANDS.md "Where Used of a parameter"): the read-only window that
# Edit Parameters' rows, every value field and a sketch dimension open;
# read by the unit test where_used.
target_sources(mitcad PRIVATE framework/WhereUsedDialog.cpp framework/WhereUsedDialog.hpp)

# The Simulate workspace's thermal conditions (mitcad#3277): Temperature,
# Convection, Heat Flux, Heat Generation and Radiation panels.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateThermal.cpp)

# Nonlinear studies in the Simulate workspace (mitcad#3279, app/COMMANDS.md "The
# Simulate workspace"): Nonlinear Settings, Plasticity, Convergence,
# Load–Displacement, the solve's steps and the animation over them.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateNonlinear.cpp simulate/NonlinearSteps.cpp
               simulate/NonlinearSteps.hpp)

# The Simulate workspace's contacts that open and slide and bolt preload
# (mitcad#3278): the Contact and Bolt Preload panels.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateContacts.cpp)

# Show Mesh and the study's report in the Simulate workspace (mitcad#3352,
# app/COMMANDS.md "The Simulate workspace: mesh, markers and the report"): Show
# Mesh, Save Report… (HTML or PDF) and Print Report….
target_sources(mitcad PRIVATE simulate/MainWindowSimulateReport.cpp)

# The Simulate workspace's beams and shells (mitcad#3280): the Beam or Shell
# panel.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateBeams.cpp)
# The simulation's GPU preference (mitcad#3282): whether the solver may use
# the GPU, on Preferences' General page.
target_sources(mitcad PRIVATE simulate/SimulationPreferences.cpp simulate/SimulationPreferences.hpp)
# Why the GPU stopped or was full during a solve, for the log (mitcad#3882).
target_sources(mitcad PRIVATE simulate/GpuFaultLog.hpp)
# New Setup's Program Units from the design's length unit (mitcad#3314,
# GitHub mitcad/Mitcad#894): read by the unit test cam_program_units.
target_sources(mitcad PRIVATE cam/CamProgramUnits.hpp)

# Preferences › General › Default distance (mitcad#3245, GitHub
# mitcad/Mitcad#854, app/COMMANDS.md "Default distance"): the length the
# independent distance fields of new command panels start with
# (InputDef::withDefaultDistance, CommandSession::setDefaults); read by the
# unit test default_distance.
target_sources(mitcad PRIVATE framework/DefaultDistance.cpp framework/DefaultDistance.hpp)

# The Sketch Palette's filter of constraint symbols and projected geometry
# (mitcad#3239, GitHub mitcad/Mitcad#1104, app/COMMANDS.md "The Sketch
# Palette's symbol filter"): Filter and Remove Filter beside Show
# constraints, the list of the sketch's symbol types; its state read by the
# unit test symbol_filter.
target_sources(mitcad PRIVATE sketch/SymbolFilter.cpp sketch/SymbolFilter.hpp sketch/PaletteSymbolFilter.cpp)

# Preferences › Display › Default transparency (mitcad#3250, GitHub
# mitcad/Mitcad#898, app/COMMANDS.md "Transparent bodies and components"):
# how see-through the bodies and components marked Transparent are drawn,
# saved and every window told.
target_sources(mitcad PRIVATE view/TransparencyPreference.cpp view/TransparencyPreference.hpp)

# The pick list of a drawing's annotation tools (mitcad#3190, GitHub
# mitcad/Mitcad#1099, app/COMMANDS.md "The Dimension tool's pick list"): a
# press held still on a view lists the edges and corners within reach, so
# that one lying on another body's can be chosen; the list is the 3D
# view's (view/PickList).
target_sources(mitcad PRIVATE drawings/DrawingPickList.cpp)

# The active component's origin (mitcad#3322, app/COMMANDS.md "The active
# component's origin"): drawn and picked where its first occurrence places
# it, the root's pale, an Origin folder under every component's occurrence
# in the Browser; read by the unit test component_origin.
target_sources(mitcad PRIVATE browser/ComponentOrigin.cpp browser/ComponentOrigin.hpp)

# A sketch's origin chosen on its plane (mitcad#3204, GitHub mitcad/Mitcad#775,
# app/COMMANDS.md "A sketch's origin on its plane"): the `origin` Create
# Sketch and Redefine Sketch Plane send for a picked vertex, edge or
# construction point or a planar face's center; read by the unit test
# sketch_origin.
target_sources(mitcad PRIVATE sketch/SketchOrigin.cpp sketch/SketchOrigin.hpp)

# Preferences › Sketch › Custom style for fully constrained curves
# (mitcad#3201, GitHub mitcad/Mitcad#746, app/COMMANDS.md "Fully constrained
# curves' style"): their colour and line width of the user's own, without
# the outline, in every view.
target_sources(mitcad PRIVATE view/ConstrainedCurveLook.cpp view/ConstrainedCurveLook.hpp)

# The tool families' variants (mitcad#3202, GitHub mitcad/Mitcad#750,
# app/COMMANDS.md "The Sketch Palette's tool families"): the Sketch
# Palette's Create and Modify sections grouped as the Sketch toolbar's, a
# family button with its variants' menu for Lines, Rectangles, Circles and
# Arcs, and the chosen variants remembered and shared with the toolbar's
# split buttons as two options below the groups; the store read by the unit
# test tool_variants.
target_sources(mitcad PRIVATE framework/ToolVariants.cpp framework/ToolVariants.hpp sketch/PaletteFamilyButton.cpp
               sketch/PaletteFamilyButton.hpp)

# Smooth wheel zoom (mitcad#3367): a detented wheel's steps glide over the
# next frames to the zoom they give one by one (OcctViewer::glideWheelZoom);
# read by the unit test wheel_zoom_glide.
target_sources(mitcad PRIVATE view/WheelZoomGlide.hpp)

# Preferences › General › Sort menus alphabetically (mitcad#3260, GitHub
# mitcad/Mitcad#1001, app/COMMANDS.md "Sorted menus"): the toolbar's group
# menus and the view's context menu from A to Z within each section, the
# setting and its notifier; read by the unit test menu_sort.
target_sources(mitcad PRIVATE framework/MenuSort.cpp framework/MenuSort.hpp)

# Preferences › Display › High-contrast pointer (mitcad#3368,
# app/COMMANDS.md "The high-contrast pointer"): the 3D view's arrow and the
# sketch tools' precision cross easier to see, saved and every window told;
# read by the unit test high_contrast_pointer.
target_sources(mitcad PRIVATE view/PointerPreference.cpp view/PointerPreference.hpp)

# A field's preference link (mitcad#3246, GitHub mitcad/Mitcad#857,
# app/COMMANDS.md "A field's preference link"): the settings button after a
# command panel field or a Sketch Palette option that a saved preference
# gives its value or starting value, and the one mapping from fields to
# settings; read by the unit test preference_links.
target_sources(mitcad PRIVATE framework/PreferenceLinks.cpp framework/PreferenceLinks.hpp framework/KeyboardStop.cpp
               framework/KeyboardStop.hpp)

# Set All to Transparent in the Browser's context menus (mitcad#3286, GitHub
# mitcad/Mitcad#901, app/COMMANDS.md "Set All to Transparent"): a row's group
# drawn see-through for the view alone, the design's Transparent settings
# and Undo as they are; the groups read by the unit test group_see_through.
target_sources(mitcad PRIVATE
  MainWindowGroupSeeThrough.cpp
  framework/GroupSeeThrough.cpp
  framework/GroupSeeThrough.hpp)

# The Docked panels' arrangement in Export Settings and Import Settings
# (mitcad#3258, GitHub mitcad/Mitcad#971, app/COMMANDS.md "Exporting and
# importing settings"): each known panel's side, place and visibility, no
# Qt state or screens; kept at quit and for the export, taken by the next
# start's first window after an import; read by the unit test
# dock_layout_transfer.
target_sources(mitcad PRIVATE framework/DockLayoutTransfer.cpp framework/DockLayoutTransfer.hpp)

# A cut list's timber sections as its Nominal column shows them, the
# header naming no unit when US lumber is listed by its name (mitcad#3372,
# follow-up of mitcad#3210); read by the unit test timber_sections.
target_sources(mitcad PRIVATE build/TimberSections.cpp build/TimberSections.hpp)

# Preferences › Display › Hidden edge style (mitcad#3313, GitHub
# mitcad/Mitcad#825, app/COMMANDS.md "The hidden edge style"): Wide, Normal
# or Close Dashes or a Solid Line for the edges behind faces in the
# hidden-edge styles, saved and every window told; read by the unit test
# hidden_edge_style.
target_sources(mitcad PRIVATE view/HiddenEdgeStylePreference.cpp view/HiddenEdgeStylePreference.hpp)

# Edit Parameters grouped by model location or by parameter name
# (mitcad#3255, GitHub mitcad/Mitcad#957, app/COMMANDS.md "Parameters
# grouped by model location or by name"): the model's parameter_locations
# answer read, the headings and uses of both views, their labels and order,
# and the choice kept per design; read by the unit test parameter_locations.
target_sources(mitcad PRIVATE browser/ParameterLocations.cpp browser/ParameterLocations.hpp)

# Preferences › General › Click adds to the selection in the 3D view
# (mitcad#3242, GitHub mitcad/Mitcad#822, app/COMMANDS.md "Click adds to the
# selection in the 3D view"): the setting and the rule of what a click does
# with the selection, which MainWindow::onPicked follows; read by the unit
# test click_selection.
target_sources(mitcad PRIVATE view/ClickSelection.cpp view/ClickSelection.hpp)

# The Docked layout's floating Browser and Command panels as windows the
# system can tile and resize (mitcad#3259, GitHub mitcad/Mitcad#999,
# app/COMMANDS.md "Floating panels the system tiles"): the system's title
# bar and borders once a panel floats, the main window's shortcuts lent while
# its window is active; read by the unit test floating_panel_window.
target_sources(mitcad PRIVATE framework/FloatingPanelWindow.cpp framework/FloatingPanelWindow.hpp)

# Material on a component's bodies (mitcad#3365, GitHub mitcad/Mitcad#1131,
# app/COMMANDS.md "Material on a component's bodies"): the model's
# material_targets answer read, the question asked before a pick replaces
# mixed materials or bindings, and the Material tool's material chosen from
# it; read by the unit test material_targets.
target_sources(mitcad PRIVATE print/MaterialTargets.cpp print/MaterialTargets.hpp)

# Scene-aware navigation over live MCP (mitcad#3224, GitHub
# mitcad/Mitcad#934, docs/mcp.md "Scene-aware navigation"): ui_camera's
# stream of poses applied at most one per drawn frame (view/LatestPose.hpp),
# what moved the camera for the camera resource, and ui_pick and ui_bounds.
target_sources(mitcad PRIVATE view/CameraMotionView.cpp view/LatestPose.hpp MainWindowMcpNavigation.cpp)

# Live MCP's ui_navigate (mitcad#3226, docs/mcp.md "Navigating with six
# axes"): six axes given to the 3D mouse's navigation
# (SpaceMouseController::navigate, read by the unit test
# space_mouse_navigate), stopping at zero axes or 100 ms without a call.
target_sources(mitcad PRIVATE MainWindowMcpNavigate.cpp)

# The orientation cube's place (mitcad#3347, GitHub mitcad/Mitcad#1117,
# app/COMMANDS-2.md "The orientation cube"): the corner moved anywhere in the
# 3D view by its handle or with Space held, snapped to the view's edges and
# remembered for the application; the place resolved against the cards.
target_sources(mitcad PRIVATE OcctViewerCubePlace.cpp view/CubePlace.cpp view/CubePlace.hpp)
# The constraints and dimensions of the sketch curve or point the pointer
# rests on, highlighted and shown also where the Sketch Palette hides them,
# and Hide/Show Constraints and Dimensions (A) in sketches (mitcad#3205,
# GitHub mitcad/Mitcad#782, app/COMMANDS.md "The hover's constraints and
# dimensions"); the model's part read by the unit test sketch_hover_reveal.
target_sources(mitcad PRIVATE sketch/HoverReveal.cpp sketch/HoverReveal.hpp sketch/SketchHoverReveal.cpp)
# Cycle Bodies (mitcad#3251, GitHub mitcad/Mitcad#900 and #903,
# app/COMMANDS.md "Cycle Bodies"): N steps through the shown body placements
# in the Browser's order, each selected and revealed; View › Body Cycle's step
# choice draws see-through looks for the view alone.
target_sources(mitcad PRIVATE MainWindowBodyCycle.cpp framework/BodyCycle.cpp framework/BodyCycle.hpp)
# Where a click hit a picked entity kept with it (mitcad#3410, GitHub
# mitcad/Mitcad#1152, app/COMMANDS.md "The leader's point from a right click
# and a repick"): the context menu's right click fills the point of the same
# entity selected without one, and a leader annotation's Pick clicked again
# moves its point; read by the unit test hit_points.
target_sources(mitcad PRIVATE view/HitPoints.cpp view/HitPoints.hpp)

# Preferences › Display › Brightness in Dark (mitcad#3285, GitHub
# mitcad/Mitcad#1114, app/COMMANDS.md "Shaded brightness in the dark
# theme"): how brightly the 3D view lights the shaded bodies while the
# theme is dark, saved and every window told.
target_sources(mitcad PRIVATE view/ShadedBrightnessPreference.cpp view/ShadedBrightnessPreference.hpp)

# The origin planes' names (mitcad#3284, GitHub mitcad/Mitcad#1088,
# app/COMMANDS.md "Names of the origin planes"): Preferences › Display ›
# Origin planes › Names…, a name of the user's own for XY, XZ and YZ that the
# Browser, the commands' picked items and the view's pick list show; read by
# the unit test origin_plane_names.
target_sources(mitcad PRIVATE view/OriginPlaneNames.cpp view/OriginPlaneNames.hpp)

# Mouse gestures (mitcad#3225, GitHub mitcad/Mitcad#968, app/COMMANDS.md
# "Mouse gestures"): the right drag released in one of eight directions runs
# the command Preferences › Navigation gives it; the directions, settings and
# tracker in view/MouseGestures.hpp, the guide drawn during the drag; read by
# the unit test mouse_gestures and the UI test mouse-gestures.
target_sources(mitcad PRIVATE view/MouseGestures.hpp view/MouseGestureGuide.cpp view/MouseGestureGuide.hpp)

# A submenu kept open while the pointer leaves the menu straight from its
# entry (mitcad#3505, app/COMMANDS.md "A submenu kept open while the pointer
# leaves from its entry"): the ☰ menu's File and the other menus; read by
# the unit test submenu_stray_pointer.
target_sources(mitcad PRIVATE framework/SubmenuKeeper.cpp framework/SubmenuKeeper.hpp)

# File › Project › Export Drawing Pack… (mitcad#3493, app/COMMANDS.md
# "Export Drawing Pack"): designs of the project read without a window, as
# their saved files or saved versions, and their STEP, 3MF, drawing PDF,
# face DXF and Flat Pattern DXF files written into one folder with the
# pack's prefix and date and time; the shared part (files/DrawingPack.*) is
# mitcad-cli pack's too; the dialog read by the unit test drawing_pack.
target_sources(mitcad PRIVATE files/DrawingPack.cpp files/DrawingPack.hpp files/DrawingPackItems.cpp
               files/DrawingPackItems.hpp files/DrawingPackDialog.cpp files/DrawingPackDialog.hpp
               files/MainWindowDrawingPack.cpp)

# The Units dialog's Design length unit and Sketch length decimal places
# (mitcad#3401, app/COMMANDS.md "Sketch length decimal places"): each
# length unit's places kept while another is chosen, the ones changed sent
# with the unit as one set_units; the sketch readouts' texts with them
# (header only); read by the unit test sketch_length_decimals.
target_sources(mitcad PRIVATE browser/UnitsDialog.cpp browser/UnitsDialog.hpp sketch/SketchLengthText.hpp)

# Editing the Bill of Materials (mitcad#3538, app/COMMANDS.md "Editing the Bill
# of Materials"): its Part Number, Supplier and property cells set the row's
# owner's Property Sets value, in the design or, in the Project scope, in any
# design of the project (read and changed in its window or its saved file), and
# the project's part numbering; the shared part read by the unit test project_bom.
target_sources(mitcad PRIVATE build/ProjectBom.cpp build/ProjectBom.hpp files/MainWindowProjectBom.cpp)

# The preset of a new design (mitcad#3547, app/COMMANDS.md "Design presets' question and icons"): the
# question with Remember my choice that Quick New and the Projects panel ask, and the presets' icons and
# names of the design lists and the Browser's Root row; read by the unit test new_design_preset.
target_sources(mitcad PRIVATE files/NewDesignPreset.cpp files/NewDesignPreset.hpp files/DesignPresetIcons.hpp)
# A drawing dimension's tolerance typed in the sheet's length unit (mitcad#3420):
# the Annotation Tolerance dialog's unit, read by the unit test tolerance_unit.
target_sources(mitcad PRIVATE view/ToleranceUnit.cpp view/ToleranceUnit.hpp)

# Component activation action (mitcad#3417, GitHub mitcad/Mitcad#1151,
# Preferences › Assembly): when a switch of the active component folds and
# opens the Browser's rows (header only; BrowserPanel::foldForActivation
# does the folds); read by the unit test browser_activation_action.
target_sources(mitcad PRIVATE browser/ActivationFollow.hpp)

# Extrude's Flip Start Offset (mitcad#3416, app/COMMANDS.md "Flip Start Offset"):
# a value field's sign reversed in its expression's text, a number with its
# unit, a formula with its parameters; read by the unit test reversed_sign.
target_sources(mitcad PRIVATE commands/ReversedSign.cpp commands/ReversedSign.hpp)

# One sketch dimension label per offset distance (mitcad#3468, GitHub
# mitcad/Mitcad#1179): which dimensions sketch mode and Show Dimensions
# draw; read by the unit test sketch_offset_labels.
target_sources(mitcad PRIVATE sketch/SketchOffsetLabels.cpp)

# Curvature Comb kept as an analysis and the 3D sketch's live comb
# (mitcad#3636, app/COMMANDS.md "Curvature Comb"): the definition, its query
# and its overlay (read by the unit test curvature_comb_analysis) and
# Sketch3dController's comb.
target_sources(mitcad PRIVATE commands/CurvatureCombAnalysis.cpp commands/CurvatureCombAnalysis.hpp
               sketch/Sketch3dComb.cpp)

# Linked component editing from the Browser (mitcad#3617, app/COMMANDS.md
# "Linked component editing from the Browser"): the linked design a row or a
# refused edit stands for and the source commands offered for it (read by
# the unit test linked_source_3617), and the message's second button of the
# linked-source notice.
target_sources(mitcad PRIVATE files/LinkedSource.cpp files/LinkedSource.hpp framework/MessageButton.hpp)

# Out-of-date whole-assembly views (mitcad#3649, GitHub mitcad/Mitcad#1244):
# what a view's marker on the sheet, its sheet tab, its panel and the
# Drawings card say of the placements it does not show (header only).
target_sources(mitcad PRIVATE drawings/StaleView.hpp)

# View › Panels › Timeline and Timeline in Separate Window (mitcad#3663,
# GitHub mitcad/Mitcad#1238, app/COMMANDS.md "The Timeline hidden, revealed
# and in a window of its own"): the Timeline hidden in every window by its
# key, its strip revealed at the view's bottom edge, and in a window of its
# own the system tiles (the Floating layout's TimelineWindow, its place read
# by the unit test timeline_window_place).
target_sources(mitcad PRIVATE browser/MainWindowTimelinePanel.cpp browser/TimelineWindow.cpp
               browser/TimelineWindow.hpp browser/TimelineWindowPlace.hpp)

# Panel layouts and design tags (mitcad#3634, GitHub mitcad/Mitcad#1232,
# app/COMMANDS.md "Panel layouts and design tags"): the captured Docked
# panel layouts and the designs' own arrangements, the open designs' tag
# colors on their tabs and floating panels, and Preferences › Display ›
# Panel layouts; read by the unit test panel_layouts.
target_sources(mitcad PRIVATE MainWindowPanelLayouts.cpp framework/PanelLayouts.cpp framework/PanelLayouts.hpp
               framework/DesignTags.cpp framework/DesignTags.hpp view/PanelLayoutsPreference.cpp
               view/PanelLayoutsPreference.hpp)

# A typed Angle of a Line chain's first line kept as its angle dimension from the
# sketch's x axis (mitcad#3598, app/COMMANDS.md "The first line's typed angle"):
# its value and expression, read by the unit test line_axis_angle.
target_sources(mitcad PRIVATE sketch/LineAxisAngle.cpp sketch/LineAxisAngle.hpp)

# Point Cloud Display (mitcad#3533, GitHub mitcad/Mitcad#1173, app/COMMANDS.md
# "Point Cloud Display"): a point cloud's point size, colors, opacity and clip
# for the window's session (a box, a slab about a plane, the open 2D sketch's
# plane), read by the unit test point_cloud_display.
target_sources(mitcad PRIVATE MainWindowPointCloudDisplay.cpp view/PointCloudDisplay.cpp view/PointCloudDisplay.hpp)

# Point picks in close-up (mitcad#3544, GitHub mitcad/Mitcad#1191, app/COMMANDS.md
# "Point picks in close-up"): Move/Copy's Origin Point and Target Point mark the
# point a click takes, and a press held still shows a close-up twice as large
# beside the pick list; its place read by the unit test pick_close_up.
target_sources(mitcad PRIVATE view/PickCloseUp.cpp view/PickCloseUp.hpp view/PickCloseUpPlace.cpp
               view/PickCloseUpPlace.hpp view/PointPickCueView.cpp)

# CNC › Setup › Nest Parts… and Export Nest PDF… (mitcad#3362, GitHub
# mitcad/Mitcad#1127, app/COMMANDS.md "Nest Parts"): the parts laid out on
# stock sheets by the model's nest_parts with a setup per sheet, and the
# job's PDF with a page per sheet.
target_sources(mitcad PRIVATE cam/MainWindowCamNest.cpp cam/NestPartsDialog.cpp cam/NestPartsDialog.hpp)

# WebP, SVG and PDF references in the chat (mitcad#3550, GitHub
# mitcad/Mitcad#1193, docs/ai-chat.md "Pictures of your own"): decoded (WebP
# through Qt's image plugin of the qtimageformats module) or rendered (SVG
# through Qt SVG, a PDF file's chosen pages through Qt PDF) into the
# message's PNG or JPEG pictures; read by the unit test chat_references.
# Qt PDF (the qtpdf module, LGPL-3.0 as Qt, linked dynamically; it holds
# PDFium, BSD-3-Clause) is optional: a Qt without it builds, and the panel
# then says that this build cannot read PDF files. Whether the build is
# configured with Qt PDF and the WebP plugin, which its tests then require
# (mitcad#5480): cmake/ChatReferenceFormats.cmake.
include("${PROJECT_SOURCE_DIR}/cmake/ChatReferenceFormats.cmake")
target_sources(mitcad PRIVATE agent/ChatReferences.cpp agent/ChatReferences.hpp)
mitcad_chat_reference_formats(mitcad)

# Measure's live readout in the view (mitcad#3551, GitHub mitcad/Mitcad#1200,
# app/COMMANDS.md "Measure's readout in the view"): the signed components as
# axis-colored lines, the marks 1 and 2 and the callouts over the view, with
# hover both ways, drags and Copy; the readout read by the unit test
# measure_readout.
target_sources(mitcad PRIVATE framework/MeasureReadout.cpp framework/MeasureReadout.hpp view/MeasureReadoutOverlay.cpp
               view/MeasureReadoutOverlay.hpp)
# A line chart in a panel's note row (mitcad#3354, framework/NoteChart.hpp):
# the Simulate workspace's Load–Displacement curve drawn; read by the unit test
# note_chart.
target_sources(mitcad PRIVATE framework/NoteChart.cpp framework/NoteChart.hpp)

# Start action (mitcad#3546, GitHub mitcad/Mitcad#1198, app/COMMANDS.md
# "Start action"): what an ordinary launch does after the Start page shows,
# Preferences › General's choice; read by the unit test start_action.
target_sources(mitcad PRIVATE files/StartAction.cpp files/StartAction.hpp)

# A slow start (mitcad#8097, app/command-notes/start-up.md): the log's line of
# where its time went, the splash screen, and a second start that hands over
# to the MitCad still starting; read by the unit test startup.
target_sources(mitcad PRIVATE framework/StartupTimes.cpp framework/StartupTimes.hpp framework/StartupSplash.cpp
               framework/StartupSplash.hpp cloud/StartupHandover.cpp cloud/StartupHandover.hpp)

# The piece Trim removes and Break splits off around a pick (mitcad#3681,
# app/COMMANDS.md "Trim"): the model's rule (crossing curves and the sketch
# points lying on the curve) for the tools' preview; read by the unit test
# sketch_trim_piece against the model's cases.
target_sources(mitcad PRIVATE sketch/TrimPiece.cpp sketch/TrimPiece.hpp)

# Measure's sketch curves (mitcad#3702, GitHub mitcad/Mitcad#1227, app/COMMANDS.md
# "Measure's sketch curves, chains and coordinates"): a curve's facts off the
# shape the view shows, the Design or Sketch frame and a chain's order; read
# by the unit test measure_curves.
target_sources(mitcad PRIVATE framework/MeasureCurves.cpp framework/MeasureCurves.hpp)

# The parts nested on the visible nest setups' sheets in the 3D view
# (mitcad#3698, app/COMMANDS.md "Nest Parts"): drawn where the nest places
# them and picked as their sources.
target_sources(mitcad PRIVATE cam/MainWindowCamNestView.cpp)

# The copies of a component's body drawn instanced (mitcad#3742,
# docs/architecture.md, the bodies' display): one shared presentation per body
# and look, a placement per copy, one displayed object per set.
target_sources(mitcad PRIVATE view/InstancedCopies.cpp view/InstancedCopies.hpp)

# Blend Surface's sides, each one body's edges (mitcad#3822, GitHub
# mitcad/Mitcad#1321, app/COMMANDS.md "Surface Loft and Blend Surface between
# two lugs"): the field to correct named, and two bodies' edges selected before
# the command split between First Edges and Second Edges; read by the unit
# test blend_sides.
target_sources(mitcad PRIVATE commands/BlendSides.cpp commands/BlendSides.hpp)

# Recent Commands' Pinned and Recent icon grids (mitcad#3803, app/COMMANDS.md
# "Recent Commands' Pinned and Recent grids"): the pins, the starts counted
# for Most used, and the grid of icons above the search field.
target_sources(mitcad PRIVATE framework/RecentCommandGrid.cpp framework/RecentCommandGrid.hpp
               framework/CommandIconGrid.cpp framework/CommandIconGrid.hpp)

# A disabled shortcut pressed says why in the message band, with Open
# Keyboard Shortcuts on its conflicts (mitcad#3804, GitHub
# mitcad/Mitcad#1282, app/COMMANDS.md "Disabled shortcuts"); read by the
# unit test disabled_shortcut_notice.
target_sources(mitcad PRIVATE framework/DisabledShortcutNotice.cpp framework/DisabledShortcutNotice.hpp)

# Export Turntable's content animation (mitcad#3840, GitHub mitcad/Mitcad#1265,
# app/COMMANDS.md "Export Turntable: an exploded view or a motion study"):
# the frames' times and Follow the Parts' framing (read by the unit test
# turntable_animation), and the window's poses of an exploded view or a
# motion study at a frame's time.
target_sources(mitcad PRIVATE MainWindowTurntable.cpp view/TurntableAnimation.cpp view/TurntableAnimation.hpp)

# Preferences › Display › Body edge color and Body edge width (mitcad#3839,
# GitHub mitcad/Mitcad#1235, app/COMMANDS.md "Body edge color and width"):
# the colour and width of the bodies' plain edges in the modeling view, saved
# and every window told; read by the unit test body_edge_look.
target_sources(mitcad PRIVATE view/BodyEdgeLook.cpp view/BodyEdgeLook.hpp)

# Recent Commands' place (mitcad#3849, app/COMMANDS.md "Recent Commands:
# Keep visible and its place"): centred until moved by its handle, then
# where it was dropped, fitted to the connected screens; read by the unit
# test command_search_place.
target_sources(mitcad PRIVATE framework/CommandSearchPlace.cpp framework/CommandSearchPlace.hpp)

# What Show Unconstrained Profile Curves says of a sketch whose constraints
# conflict or whose solve failed (mitcad#3915, app/COMMANDS.md "Show
# Unconstrained Profile Curves"); read by the unit test
# sketch_profile_verdict.
target_sources(mitcad PRIVATE sketch/SketchProfileVerdict.cpp sketch/SketchProfileVerdict.hpp)

# The Hole panel's user presets (mitcad#3865, app/COMMANDS.md "Hole: user
# presets and heat-set inserts"): named sets of its choices and values in the
# user's profile; read by the unit test hole_presets.
target_sources(mitcad PRIVATE commands/HolePresets.cpp commands/HolePresets.hpp)

# Symmetry Check (mitcad#3867, app/COMMANDS.md "Symmetry Check"): the
# definition, the symmetry_check query and its answer in words, and the
# faces by class (symmetric, asymmetric, unique) with the legend and the
# hover the view draws; read by the unit test symmetry_check.
target_sources(mitcad PRIVATE commands/SymmetryCheck.cpp commands/SymmetryCheck.hpp)

# The orientation cube's Pan and Zoom controls (mitcad#3794, GitHub
# mitcad/Mitcad#1307, app/COMMANDS.md "The orientation cube's Pan and Zoom
# controls"): dragged with the left button they pan or zoom the view about
# the free area's middle, in every mouse mapping.
target_sources(mitcad PRIVATE OcctViewerCubeNavigate.cpp)

# Print Regions on 3D Print's Prepare group (mitcad#3837, app/COMMANDS.md
# "Print Regions"): areas of a body picked by angle, height, lasso and brush
# for multicolour printing, or split into closed pieces.
target_sources(mitcad PRIVATE commands/PrintRegionsCommands.cpp)

# The search once the typing pauses (mitcad#3997, app/COMMANDS-2.md
# "Component picker"): Browse Components' and the component picker's search
# field; read by the unit test typing_pause.
target_sources(mitcad PRIVATE library/TypingPause.cpp library/TypingPause.hpp)

# The 3D mouse's Orbit center Selection (mitcad#4007, GitHub
# mitcad/Mitcad#1359, docs/user-guide.md "3D mouse"): Object mode turns about
# the selected faces, edges, points, bodies and components (their centre in
# view/SpaceMouseOrbitCenter.hpp, read by the unit test
# space_mouse_orbit_center).
target_sources(mitcad PRIVATE MainWindowSpaceMouseOrbit.cpp view/SpaceMouseOrbitCenter.hpp)

# The newest finished render of a design window (mitcad#4089, GitHub
# mitcad/Mitcad#1420, docs/rendering.md "Final render"): Render Image and
# the Render workspace's Output stage share it, so Save… in either writes
# the newest render; read by the unit test last_render.
target_sources(mitcad PRIVATE render/LastRender.cpp render/LastRender.hpp)

# The tooltips of the 3D view and the Browser's rows (mitcad#4105, GitHub
# mitcad/Mitcad#1418, app/COMMANDS.md "Tooltips of the 3D view"): kept while
# the pointer stays on the hovered item and never in the way of a click; read
# by the unit test view_tooltip.
target_sources(mitcad PRIVATE view/ViewToolTip.cpp view/ViewToolTip.hpp)

# The library looks' texture sets on the internet (mitcad#4092, GitHub
# mitcad/Mitcad#1197, docs/user-guide.md "The library's textures"): fetched
# from Poly Haven or ambientCG when a look is set, kept in the texture cache
# and embedded in the design (embed_library_texture); ambientCG's zips
# unpacked with the bridge's zip reader (TextureZip.cpp). Read by the unit
# tests ambientcg_source and library_textures.
target_sources(mitcad PRIVATE
  MainWindowLibraryTextures.cpp
  materials/AmbientCgTextureSource.cpp
  materials/AmbientCgTextureSource.hpp
  materials/LibraryTextures.cpp
  materials/LibraryTextures.hpp
  materials/TextureZip.cpp)

# Curve Through Points (mitcad#4130, GitHub mitcad/Mitcad#1353,
# app/COMMANDS.md "Curve Through Points"): a spline or a straight path with
# corner radii through points picked in order, without a sketch; Solid ›
# Create › Curves after Composite Curve.
target_sources(mitcad PRIVATE commands/CurveThroughPointsCommand.cpp)

# Curve on Face's insert of a point clicked on the curve between two, also on
# a face of another component (mitcad#4145, mitcad#4183); read by the unit
# test curve_on_face_insert.
target_sources(mitcad PRIVATE commands/CurveOnFaceInsert.cpp commands/CurveOnFaceInsert.hpp)

# What Pattern's Pattern to Follow takes (mitcad#4206, app/COMMANDS.md
# "Refused queries of items no longer there"): a pattern, not a feature the
# model refuses; read by the unit test pattern_follow.
target_sources(mitcad PRIVATE commands/PatternFollow.cpp commands/PatternFollow.hpp)

# Whether the main window's frames reach the screen on Windows (mitcad#2874,
# mitcad#3502, mitcad#3565; GitHub mitcad/Mitcad#924): the presentation path
# in the session log ("Present diagnostics", "Present state", "Screen
# check") and the MITCAD_DIAG_* switches (platform/PresentDiagnostics.hpp,
# docs/user-guide.md "Diagnosing a window that does not draw").
# -DMITCAD_GPU_EXPORTS=OFF builds a diagnostic mitcad.exe without the
# NvOptimusEnablement and AmdPowerXpressRequestHighPerformance exports, as
# 0.77.0 was (its export test is then not run).
option(MITCAD_GPU_EXPORTS "Export the dedicated-GPU requests from mitcad.exe (Windows)" ON)
target_sources(mitcad PRIVATE platform/PresentDiagnostics.hpp platform/ScreenVerdict.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/PresentDiagnostics.cpp)
  if(NOT MITCAD_GPU_EXPORTS)
    set_source_files_properties(platform/windows/HighPerformanceGpu.cpp PROPERTIES
      COMPILE_DEFINITIONS MITCAD_NO_GPU_EXPORTS)
    if(BUILD_TESTING)
      set_tests_properties(app.windows-gpu-preference-exports PROPERTIES DISABLED TRUE)
    endif()
  endif()
endif()

# The lines of linked designs read again, as Update Link and a model
# command's answer give them (mitcad#4253: Edit Options or a parameter
# edit that dropped a placement's own value); read by the unit test
# link_lines.
target_sources(mitcad PRIVATE files/LinkLines.cpp files/LinkLines.hpp)

# A drawing tool's value fields kept off the geometry it previews, with a
# leader to their value when moved (mitcad#4283, GitHub
# mitcad/Mitcad#1439); read by the unit test sketch_field_clearance.
target_sources(mitcad PRIVATE sketch/FieldClearance.cpp sketch/FieldClearance.hpp)

# The drawing Dimension tool's right-click menu over a circle, an arc or a
# round face (mitcad#4285, GitHub mitcad/Mitcad#1402, app/COMMANDS.md
# "Drawing Dimension: Tangent Near and Tangent Far"): Center, Tangent Near
# and Tangent Far, as a sketch's Dimension offers them.
target_sources(mitcad PRIVATE drawings/DrawingTangentMenu.cpp)

# BUILD's lists' tables (the cut list, the Sheet Metal list, the Welds
# list) in the design's length unit (mitcad#4287, GitHub mitcad/Mitcad#1455):
# plain Qt Core, read by the unit test list_tables.
target_sources(mitcad PRIVATE build/CutListTables.cpp build/CutListTables.hpp)

# BUILD's Mount Component: any component on a profile, its holes cut into
# the profile (mitcad#4345, app/COMMANDS.md "Mount Component").
target_sources(mitcad PRIVATE commands/BuildMountCommand.cpp commands/BuildMountCommand.hpp)

# Preferences › Sketch › Add constraints while drawing (mitcad#4341): the
# setting SketchOp reads; plain Qt Core.
target_sources(mitcad PRIVATE sketch/DrawingConstraints.cpp sketch/DrawingConstraints.hpp)

# The sketch snap markers (mitcad#4442, docs/ui-conventions.md "Sketch snap
# markers"): their shape per snap kind, thin and of one scale, for the 2D
# and 3D sketch overlays.
target_sources(mitcad PRIVATE sketch/SnapMarkers.cpp sketch/SnapMarkers.hpp)

# Where a component's finished sketch is drawn and picked (mitcad#4455,
# app/COMMANDS.md "A finished sketch stays where it was made"): where it
# was made, inside the isolation; read by the unit test sketch_place.
target_sources(mitcad PRIVATE browser/SketchPlace.cpp browser/SketchPlace.hpp)

# The eyes of joint rows and of Joints folders in the Browser (mitcad#4351,
# GitHub mitcad/Mitcad#1497): the commands a click runs; plain Qt Core.
target_sources(mitcad PRIVATE browser/JointEyes.cpp browser/JointEyes.hpp)

# The 2D sketch editor's readouts at the view's lower corner (mitcad#4493,
# GitHub mitcad/Mitcad#1573, app/COMMANDS.md "Sketch readouts in the app's
# theme"): the app theme's colors and one shared width; read by the unit
# test sketch_readouts.
target_sources(mitcad PRIVATE sketch/SketchReadouts.cpp sketch/SketchReadouts.hpp)

# Preferences › Sketch › Profile fill (mitcad#4496, GitHub mitcad/Mitcad#1507,
# app/COMMANDS.md "Profile fill"): the colour and the opacity of every
# sketch's regions in the view.
target_sources(mitcad PRIVATE view/ProfileFillLook.cpp view/ProfileFillLook.hpp)

# Dragged user parameters in the Parameters table (mitcad#4501, GitHub
# mitcad/Mitcad#1570): the group a row takes them into, for the drop frame
# and the move alike, and the frame's place; plain Qt Core, read by the
# unit test parameter_drop.
target_sources(mitcad PRIVATE browser/ParameterDrop.cpp browser/ParameterDrop.hpp)

# The Simulate workspace's glyphs, probes and sections (mitcad#3881, app/COMMANDS.md
# "The Simulate workspace: glyphs, probes and sections"): the supports', loads' and
# contacts' glyphs in the view (read by the unit test simulation_glyphs),
# probes picked in Results and a section plane through the results.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateGlyphs.cpp simulate/SimulationGlyphs.cpp
               simulate/SimulationGlyphs.hpp view/SimulationGlyphsOverlay.cpp)

# Topology studies in the Simulate workspace (mitcad#3281, app/COMMANDS.md "The
# Simulate workspace: topology studies"): Topology Settings, Optimization History,
# Show Shape, Make Body and the shape shown while the solve iterates.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateTopology.cpp)

# The studies' Show eyes in the Browser and the results that follow the
# current study (mitcad#5924, app/COMMANDS.md "Simulation results: a Show eye
# on each study").
target_sources(mitcad PRIVATE simulate/MainWindowSimulateEyes.cpp)
# Which study a name is (mitcad#7414).
target_sources(mitcad PRIVATE simulate/MainWindowSimulateStudies.cpp)

# Preferences › Display › Show hints in the message band (mitcad#4535,
# GitHub mitcad/Mitcad#1486, app/COMMANDS.md "Hints in the message band"):
# the saved choice and its notifier, which every window's MessageCenter
# follows; plain Qt Core, read by the unit test message_band_hints.
target_sources(mitcad PRIVATE framework/MessageBandHints.cpp framework/MessageBandHints.hpp)

# Preferences › Display › Keep messages in the band (mitcad#6253,
# app/COMMANDS.md "How long the message band keeps a message"): the saved
# choice and its notifier, which every window's MessageCenter follows; plain
# Qt Core, read by the unit test message_band_time.
target_sources(mitcad PRIVATE framework/MessageBandTime.cpp framework/MessageBandTime.hpp)

# Keep the selection after a constraint (mitcad#4537, GitHub
# mitcad/Mitcad#1543, app/COMMANDS.md "The selection kept across sketch
# constraints"): the setting the constraints and Construction (X) read;
# plain Qt Core.
target_sources(mitcad PRIVATE sketch/KeepSelection.cpp sketch/KeepSelection.hpp)

# Every open design within reach (mitcad#4515, GitHub mitcad/Mitcad#1557,
# app/COMMANDS.md "Open Designs and the design switch"): the open designs'
# list after the design tabs, Next and Previous Design in recently used
# order, Next and Previous Tab; the order, the keys and the preference
# without widgets in framework/DesignSwitch.
target_sources(mitcad PRIVATE OpenDesignsPopup.cpp OpenDesignsPopup.hpp files/MainWindowDesignSwitch.cpp
               framework/DesignSwitch.cpp framework/DesignSwitch.hpp)

# Warnings at the pointer and Show Warning History (mitcad#4510, GitHub
# mitcad/Mitcad#1576, app/COMMANDS.md "Warnings at the pointer"): the
# preference, the notice's place and the pointer's origin; read by the unit
# test pointer_notice.
target_sources(mitcad PRIVATE framework/PointerNotice.cpp framework/PointerNotice.hpp MainWindowPointerNotice.cpp)

# Preferences › Sketch › Projected line width (mitcad#4536, GitHub
# mitcad/Mitcad#1491, app/COMMANDS.md "Projected curves' line width"): how
# wide projected sketch curves are drawn in every view.
target_sources(mitcad PRIVATE view/ProjectedCurveWidth.cpp view/ProjectedCurveWidth.hpp)

# Numbers stacked in the rows of one card on a shared decimal axis
# (mitcad#4540, docs/ui-conventions.md "18. Alignment"): Measure's result
# card and its callouts in the view; read by the unit tests
# result_rows_column and measure_readout.
target_sources(mitcad PRIVATE framework/AlignedValues.cpp framework/AlignedValues.hpp)

# Tools › Libraries › Thread Library… (mitcad#4520, app/COMMANDS.md "Thread
# Library"): the thread lists of My library and This project, their sizes,
# import and export, and the design's uses with newer sizes.
target_sources(mitcad PRIVATE files/ThreadLibraryDialog.cpp files/ThreadLibraryDialog.hpp)

# Isolate on a selection set's row and on the Browser rows selected with a
# row (mitcad#4572): the items the menus take and what isolating them
# shows; plain Qt.
target_sources(mitcad PRIVATE browser/IsolationTargets.cpp browser/IsolationTargets.hpp)

# The Parameters window's Search across its tabs (mitcad#4492, GitHub
# mitcad/Mitcad#1572, app/COMMANDS.md "Edit Parameters: User Parameters and
# Model Parameters tabs"): the Form's and the Tables' matches; plain Qt
# Core, read by the unit test parameters_search.
target_sources(mitcad PRIVATE browser/ParametersSearch.cpp browser/ParametersSearch.hpp)

# Paper Units of Drawing settings (mitcad#4580, GitHub mitcad/Mitcad#1598,
# app/COMMANDS.md "Drawing settings: Paper Units"): the paper lengths shown
# and typed in the drawing's, the sheet's or the design's unit, kept in mm;
# read by the unit test drawing_paper_units.
target_sources(mitcad PRIVATE drawings/PaperUnits.cpp drawings/PaperUnits.hpp)

# Paths of curves from different sources (mitcad#4568, MitCad Cloud feedback
# report 1802, app/COMMANDS.md "Paths of curves from different sources"):
# why several picks are no one path, the same whichever came first, and
# Composite Curve named where the input takes curve features; plain Qt
# Core, read by the unit test path_sources.
target_sources(mitcad PRIVATE commands/PathSources.cpp commands/PathSources.hpp)

# Saved Loft and Surface Loft features edited in their panels (mitcad#4625,
# GitHub mitcad/Mitcad#1608, app/COMMANDS.md "Editing saved lofts"): each
# path's own chain flag and direction, the saved sections' boundaries, and
# the input that still blocks an edit, in words; plain Qt Core, read by the
# unit test loft_edit.
target_sources(mitcad PRIVATE commands/LoftEdit.cpp commands/LoftEdit.hpp)

# The selection card's totals, Mass and Material and the lines it shows
# (mitcad#4624, MitCad Cloud feedback report 1821, app/COMMANDS.md "The
# selection card's totals, Mass and Material"): Preferences › Display ›
# Selection card and what the card adds up; plain Qt Core, read by the unit
# test selection_totals.
target_sources(mitcad PRIVATE framework/SelectionCardFields.cpp framework/SelectionCardFields.hpp
               framework/SelectionTotals.cpp framework/SelectionTotals.hpp)

# The pick at a line's or arc's middle in the constraint tools (mitcad#4629,
# GitHub mitcad/Mitcad#1605, app/COMMANDS.md "Coincident and Midpoint at
# curves' middles"): Coincident takes the midpoint in either order; plain
# Qt Core, read by the unit test sketch_middle_pick.
target_sources(mitcad PRIVATE sketch/MiddlePick.cpp sketch/MiddlePick.hpp)

# Sorting and quick filters in the Bill of Materials window (mitcad#4627,
# MitCad Cloud feedback report 1831): which rows the table shows and in
# which order, with Find in Design's name matcher, which moved to a file of
# its own; plain Qt Core, read by the unit test bom_sort_filter.
target_sources(mitcad PRIVATE build/BomSortFilter.cpp build/BomSortFilter.hpp browser/NameMatcher.cpp
               browser/NameMatcher.hpp)

# Plane color and Construction curve color (mitcad#4680, GitHub
# mitcad/Mitcad#1616, app/COMMANDS.md "Plane color and Construction curve
# color"): the two colours of the user's own, their settings and the
# windows' notifier.
target_sources(mitcad PRIVATE view/PlaneAndConstructionColors.cpp view/PlaneAndConstructionColors.hpp)

# Measured Parameter (mitcad#4708, GitHub mitcad/Mitcad#1590, app/COMMANDS.md
# "Make Parameter from Measure"): the panel Edit Feature opens on the
# feature Measure's Make Parameter… adds; registered with the Inspect
# commands, hidden in the UI.
target_sources(mitcad PRIVATE commands/MeasuredParameterCommand.cpp commands/MeasuredParameterCommand.hpp)

# Draft's Type (mitcad#4618, app/COMMANDS.md "Draft: Parting Line"): Fixed
# Plane or Parting Line, the inputs each shows, the type a saved draft opens
# in and the parting line's options in the definition.
target_sources(mitcad PRIVATE commands/DraftType.cpp commands/DraftType.hpp)

# Cycling the sketch tool families (mitcad#4711, GitHub mitcad/Mitcad#1606,
# app/COMMANDS.md "Cycling the sketch tool families"): Cycle Lines, Cycle
# Rectangles, Cycle Circles, Cycle Arcs, Next Sketch Tool and Previous
# Sketch Tool, the family's split button showing the variant that runs; the
# order and the steps in plain Qt Core, read by the unit test
# sketch_tool_cycle.
target_sources(mitcad PRIVATE MainWindowSketchCycle.cpp sketch/SketchToolCycle.cpp sketch/SketchToolCycle.hpp
               framework/HeldKeyWatch.cpp framework/HeldKeyWatch.hpp)

# Light sources of the modeling view (mitcad#4698, GitHub mitcad/Mitcad#1630,
# app/COMMANDS.md "Light sources of the modeling view"): the Main light,
# Backlight, Fill light and Ambient light the view lights shaded bodies with,
# Preferences › Display's section and its Preview; the lights and the Preview
# are read by the unit test view_lighting.
target_sources(mitcad PRIVATE view/ViewLighting.cpp view/ViewLighting.hpp view/LightingPreview.cpp
               view/LightingPreview.hpp view/PreferencesLightSources.cpp)

# Anaglyph 3D on and off with the height at the target kept (mitcad#4773):
# the stereo switch goes through the perspective, as View › Camera's does.
target_sources(mitcad PRIVATE view/StereoProjection.hpp)

# Knurl in Solid › Modify after Shell (mitcad#4614, app/COMMANDS.md
# "Knurl"): knurled bands of DIN 82 / ISO 13444 on cylindrical faces.
target_sources(mitcad PRIVATE commands/KnurlCommands.cpp)

# A command panel's Help button (mitcad#4943, app/COMMANDS.md "Help in the
# command panels"): the User Guide at the command's section, the sections
# by command id beside the commands (read by the unit test guide_sections
# and the ctest repo.guide-sections).
target_sources(mitcad PRIVATE MainWindowPanelHelp.cpp commands/GuideSections.cpp commands/GuideSections.hpp)
# The guide is one file per chapter (mitcad#5699, docs/user-guide/*.md):
# the build writes which chapter has each heading (GuideChapters.inc,
# commands/guide-chapters.cmake), so that the Help button opens the
# section's chapter file however the sections move. The unit test
# guide_sections reads it too (tests/unit/guide_sections.cmake). The chapters
# of unfinished features (mitcad#7998), which the guide's contents do not
# list, are in docs/user-guide/experimental/.
file(GLOB mitcad_guide_chapters CONFIGURE_DEPENDS "${CMAKE_CURRENT_SOURCE_DIR}/../docs/user-guide/*.md"
     "${CMAKE_CURRENT_SOURCE_DIR}/../docs/user-guide/experimental/*.md")
add_custom_command(
  OUTPUT "${CMAKE_CURRENT_BINARY_DIR}/guide-chapters/GuideChapters.inc"
  COMMAND "${CMAKE_COMMAND}" "-DGUIDE_DIR=${CMAKE_CURRENT_SOURCE_DIR}/../docs/user-guide"
          "-DOUTPUT=${CMAKE_CURRENT_BINARY_DIR}/guide-chapters/GuideChapters.inc"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/commands/guide-chapters.cmake"
  DEPENDS ${mitcad_guide_chapters} "${CMAKE_CURRENT_SOURCE_DIR}/commands/guide-chapters.cmake"
  COMMENT "The User Guide's chapter of each heading"
  VERBATIM)
add_custom_target(mitcad_guide_chapters DEPENDS "${CMAKE_CURRENT_BINARY_DIR}/guide-chapters/GuideChapters.inc")
add_dependencies(mitcad mitcad_guide_chapters)
target_include_directories(mitcad PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/guide-chapters")

# The 2D drafting command line (mitcad#4735, app/COMMANDS.md "2D drafting:
# the command line"): a field over the core's command state machine with
# the prompt's options as links; read by the unit test draft_command_line.
target_sources(mitcad PRIVATE drawings/DraftCommandLine.cpp drawings/DraftCommandLine.hpp)

# The 2D drafting command line under a drawing's sheet (mitcad#4735,
# app/COMMANDS.md "2D drafting: the command line in a drawing"):
# DrawingWorkspace's members in a file of their own, the model's
# drafting_command_line its backend; read by the UI tests of
# tools/ui-scripts/drafting-command-line.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceDraft.cpp)

# 2D drafting snaps on a drawing's sheet (mitcad#4738, app/COMMANDS.md
# "2D drafting: snaps and tracking"): the model's drafting_snap asked as
# the pointer moves while a drafting command asks for a point, its marker,
# hint and tracking lines drawn over the sheet; read by the UI tests of
# tools/ui-scripts/drafting-snaps.mitcad-ui.
target_sources(mitcad PRIVATE drawings/DraftSnap.cpp drawings/DraftSnap.hpp)
# Layers, line types and the Properties palette of 2D drafting (mitcad#4743,
# app/COMMANDS.md "2D drafting: layers and the Properties palette"): the
# reusable layer list, and DrawingWorkspace's sections in a file of their own,
# read by the UI tests of tools/ui-scripts/drafting-layers.mitcad-ui (Linux,
# Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftLayerList.cpp drawings/DraftLayerList.hpp
               drawings/DrawingWorkspaceLayers.cpp)
# The 2D drafting Model tab and drafting view (mitcad#4737, app/COMMANDS.md
# "2D drafting: the Model tab and the drafting view"): the model's
# drafting_view tiles kept by chunk token and painted with QPainter, the
# Model tab's drawing area, the sheet's drafting overlay and the command
# line's Zoom and Pan on it; read by the unit test drafting_tiles and the
# UI tests of tools/ui-scripts/drafting-model-tab.mitcad-ui.
target_sources(mitcad PRIVATE
  drawings/DraftingCanvas.cpp
  drawings/DraftingCanvas.hpp
  drawings/DraftingTiles.cpp
  drawings/DraftingTiles.hpp
  drawings/DrawingSheetViewDraft.cpp)
# The 2D drafting snap toggles (owner's decisions of 14.12.2026,
# app/COMMANDS.md "2D drafting: snaps and tracking"): Snaps, Ortho, Polar
# and Tracking as status buttons under the drafting command line and as
# F3, F8, F10 and F11 in the drafting spaces; read by the UI tests of
# tools/ui-scripts/drafting-snaps.mitcad-ui.
target_sources(mitcad PRIVATE drawings/DraftSnapToggles.cpp drawings/DraftSnapToggles.hpp)
# 2D drafting selection and grips (mitcad#4739, app/COMMANDS.md "2D
# drafting: selection and grips"): the model's drafting_select and
# drafting_selection in the Model tab's drawing area and at a sheet's
# selection prompts, the highlight and grips drawn, Grip Edit from a grip,
# the Classic drafting selection preference; read by the unit test
# draft_selection and the UI tests of
# tools/ui-scripts/drafting-selection.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftSelection.cpp drawings/DraftSelection.hpp
               drawings/DrawingWorkspaceSelect.cpp)
# The same on a sheet with no command running (mitcad#7453,
# app/command-notes/drafting-on-a-sheet.md): placed symbols and the other
# entities of its paper space hovered, selected, dragged and erased; read by
# the UI tests of tools/ui-scripts/symbols-sheet-7453.mitcad-ui (Linux,
# Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceSheetSelect.cpp)
# Texts, multileaders and tables of 2D drafting (mitcad#4744, app/COMMANDS.md
# "2D drafting: texts, multileaders and tables"): the text styles' fonts
# for the drafting tiles, the in-place text editor and DrawingWorkspace's
# members in a file of their own; read by the unit test draft_text and the
# UI tests of tools/ui-scripts/drafting-text.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/DraftFonts.cpp drawings/DraftFonts.hpp drawings/DraftTextEditor.cpp
               drawings/DraftTextEditor.hpp drawings/DrawingWorkspaceText.cpp)
# Shape fonts and their substitution in 2D drafting (mitcad#4903,
# app/COMMANDS.md "2D drafting: shape fonts and their substitution"): the
# user's font folders and font map given to the model, and a drawing's
# font substitutions reported once as a status line warning whose row in
# the message history opens Font Substitutions; read by the UI tests of
# tools/ui-scripts/drafting-fonts.mitcad-ui.
target_sources(mitcad PRIVATE drawings/DraftFontReport.cpp drawings/DrawingWorkspaceFonts.cpp)
# The constraints of 2D drafting on the canvas (mitcad#4753, app/COMMANDS.md
# "2D drafting: constraints"): the geometric constraints' symbols (the
# sketch's strokes, sketch/ConstraintSymbolStrokes.hpp), the dynamic
# dimensional constraints and the fully constrained and conflicting ones
# drawn on the Model tab and over a sheet's paper space, picked, deleted
# and edited in place; read by the UI tests of
# tools/ui-scripts/drafting-constraints.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftConstraintMarks.cpp drawings/DraftConstraintMarks.hpp
               drawings/DrawingWorkspaceConstraints.cpp sketch/ConstraintSymbolStrokes.hpp)

# Mirror, Rectangular Pattern and Circular Pattern in a 3D sketch
# (mitcad#4707, app/COMMANDS.md "Mirror and patterns in a 3D sketch"): the
# panels the SKETCH tab's Mirror and patterns open in a 3D sketch.
target_sources(mitcad PRIVATE commands/Sketch3dPatternCommands.cpp)

# The selection card's model reads off the UI thread (mitcad#4944, MitCad
# Cloud feedback report 1932, app/COMMANDS.md "The selection card's reads off
# the UI thread"): only what a shown line needs, read on the model's worker
# while the card shows at once; plain Qt Core, read by the unit test
# selection_card_reads.
target_sources(mitcad PRIVATE framework/SelectionCardReads.cpp framework/SelectionCardReads.hpp)

# Preferences › Display › Anti-aliasing (mitcad#5002, GitHub
# mitcad/Mitcad#1649, app/COMMANDS.md "The 3D view's anti-aliasing in
# Preferences"): Auto, Off, 2x, 4x or 8x for the 3D view's multisampling,
# saved on this computer and every window told; read by the unit test
# viewport_samples.
target_sources(mitcad PRIVATE view/ViewportAntialiasingPreference.cpp view/ViewportAntialiasingPreference.hpp)

# Shortcuts by the key's position with a non-Latin keyboard layout (mitcad#5001,
# GitHub mitcad/Mitcad#1682, app/COMMANDS.md "Shortcuts with a non-Latin
# keyboard layout"): the Latin key at a Cyrillic or other letter's place,
# for ShortcutSequenceWait, DisabledShortcutNotice and CommandSession's keys.
target_sources(mitcad PRIVATE framework/KeyPosition.cpp framework/KeyPosition.hpp)

# Dimension halos kept off the sketch curves (mitcad#4948, Cloud report #1912,
# app/COMMANDS.md "Sketch curves visible under dimensions"): a halo that
# reaches a curve painted into a layer the curves' strokes are cut out of;
# read by the unit test sketch_dimension_halo_curves.
target_sources(mitcad PRIVATE sketch/DimensionHaloCurves.cpp sketch/DimensionHaloCurves.hpp)

# The top bar's shared caret (mitcad#5008, docs/ui-conventions.md "12. The
# top bar"): the ˅ the open designs' list button and the compact project,
# account and assistant indicators draw.
target_sources(mitcad PRIVATE framework/CompactCaret.cpp framework/CompactCaret.hpp)

# A design's purchased items in the application (mitcad#5005, app/COMMANDS.md
# "Purchased items in the application"): Add Purchased Item… and its dialog,
# the Bill of Materials window's editing of their rows and the Browser's
# Purchased Items folder; the fields and commands (plain Qt Core) read by the
# unit test purchased_items.
target_sources(mitcad PRIVATE build/PurchasedItems.cpp build/PurchasedItems.hpp build/PurchasedItemDialog.cpp
               build/PurchasedItemDialog.hpp)

# Appearance ▸ in the view's and the Browser's context menus (mitcad#4924,
# app/COMMANDS-3.md "Appearance › in the context menus"): the design's
# appearances, the recent ones, the library's by class and More…; a pick
# assigns as the Appearance tool's OK does, in one undo step.
target_sources(mitcad PRIVATE browser/BrowserAppearanceMenu.cpp)

# The text of a chat row of the user's own with real line breaks
# (mitcad#4958): the message, the pictures line and the delivery state on
# lines of their own.
target_sources(mitcad PRIVATE agent/ChatRowText.cpp agent/ChatRowText.hpp)

# Insert Component of several designs at once and the project picker shown
# from earlier reads (mitcad#5090, app/COMMANDS.md "Insert Component of
# several designs"): the picker's rows and what is chosen among them (plain
# Qt Widgets), and the projects as the last reads found them (plain Qt
# Core), read by the unit tests picker_rows and projects_read_cache.
target_sources(mitcad PRIVATE projects/PickerRows.cpp projects/PickerRows.hpp projects/ProjectsReadCache.cpp
               projects/ProjectsReadCache.hpp)

# A project's design policy and own design presets (mitcad#4973,
# app/COMMANDS.md "A project's design policy and own presets"): the own
# presets handed to the model, the project's policy read for New Design and
# given to open designs, and Project Settings' Design policy section.
target_sources(mitcad PRIVATE files/OwnDesignPresets.cpp files/OwnDesignPresets.hpp
               files/ProjectDesignPolicySection.cpp files/ProjectDesignPolicySection.hpp)

# Support Regions on 3D Print's Prepare group (mitcad#4406, GitHub
# mitcad/Mitcad#1535, app/COMMANDS.md "Support Regions"): faces and
# projected sketch profiles of a body marked as support enforcers or
# blockers, written as the slicers' support painting in 3MF.
target_sources(mitcad PRIVATE commands/SupportRegionsCommands.cpp)

# The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700,
# app/COMMANDS-3.md "Hide/Show of the selection"): a press on a row's eye
# dragged over other rows' eyes sets them all, one undo step; the rows' rules
# (plain Qt Core, read by the unit test eye_swipe) and the controller's side.
target_sources(mitcad PRIVATE browser/EyeSwipe.cpp browser/EyeSwipe.hpp browser/BrowserEyeSwipe.cpp)

# Wrap Body in Solid › Modify after Scale (mitcad#5024, app/COMMANDS.md "Wrap
# Body"): bodies bent round an axis parallel to a neutral face.
target_sources(mitcad PRIVATE commands/WrapBodyCommands.cpp)

# View › Zoom to Scale… (mitcad#5164, GitHub mitcad/Mitcad#1691,
# app/COMMANDS.md "Zoom to Scale"): the view zoomed so that the design shows
# at a typed scale on the physical screen, from the system's or a calibrated
# screen density (Screen Calibration, also in Preferences › Display); the
# densities and the arithmetic (plain Qt Core) read by the unit test
# screen_scale and the UI test zoom-to-scale.
target_sources(mitcad PRIVATE view/ScreenScale.cpp view/ScreenScale.hpp view/ZoomToScale.cpp view/ZoomToScale.hpp)

# A shown sketch's entities and their copies through the bodies drawn by a
# few batch objects per layer, each entity still picked and highlighted as
# its own object (mitcad#5257); read by the UI test ui-dense-dxf.
target_sources(mitcad PRIVATE view/SketchEntityBatch.cpp view/SketchEntityBatch.hpp)

# Pop-ups over a full-screen window on Windows (mitcad#4097, GitHub
# mitcad/Mitcad#1394, app/COMMANDS.md "Full Screen on Windows: pop-ups over
# the window"): Qt's border in full screen for every window, through its
# private Windows interfaces (Qt6::GuiPrivate: its own package from Qt 6.9,
# part of Qt6::Gui's before); nothing elsewhere.
target_sources(mitcad PRIVATE platform/WindowsFullScreen.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/WindowsFullScreen.cpp)
  find_package(Qt6 QUIET COMPONENTS GuiPrivate)
  target_link_libraries(mitcad PRIVATE Qt6::GuiPrivate)
endif()

# Outside programs started with the user's environment (mitcad#4099, GitHub
# mitcad/Mitcad#1401, app/COMMANDS.md "Outside programs get the user's
# environment"): the slicer, a test's browser and the desktop's tools get the
# user's QT_SCALE_FACTOR and the rest back, without MitCad's own changes; the
# unit test outside_program (plain Qt Core).
target_sources(mitcad PRIVATE framework/OutsideProgram.cpp framework/OutsideProgram.hpp)

# The system's own keyboard layouts typed by the UI tests (mitcad#5001,
# app/COMMANDS.md "Shortcuts with a non-Latin keyboard layout: the system's own
# layouts"): the driver step key-layout types keys at their places as the
# system's Russian or Ukrainian layout data types them; the unit test
# keyboard_layout_input checks KeyPosition's tables against the same data.
include("${PROJECT_SOURCE_DIR}/cmake/KeyboardLayoutInput.cmake")
mitcad_keyboard_layout_input(mitcad)

# A sketch's work steps above the timeline (mitcad#5214, GitHub
# mitcad/Mitcad#1705, app/COMMANDS-2.md "The sketch's work steps in the
# timeline's place"): Preferences › Display › Sketch steps, the edited
# sketch's steps above the timeline it leaves in sight, and a sketch's steps
# above its cell or row outside sketch mode; the window read by the UI test
# sketch-steps-above.
target_sources(mitcad PRIVATE browser/MainWindowSketchSteps.cpp)

# Select Parent and Select Child (mitcad#5212, app/COMMANDS.md "Select Parent
# and Select Child"): the selection stepped up to its bodies and components
# and back, by the commands, the selection card's arrows and Ctrl+Shift+wheel;
# the rule, the stack and the wheel's notches (header-only) read by the unit
# test selection_step and the UI test selection-step.
# Alt and Alt+Shift pick the whole body or component by the same rule
# (mitcad#8142); Windows' language change on Alt+Shift refused after a click.
target_sources(mitcad PRIVATE MainWindowSelectionStep.cpp framework/SelectionStep.hpp
  platform/InputLanguageHold.cpp platform/InputLanguageHold.hpp)

# A body's edges against the other bodies' faces (mitcad#5232, docs/architecture.md
# "Edges against other bodies' faces"): each body's number in the stencil where its
# faces are the nearest, its edges drawn over its own faces with their offset and
# over the others' at their own depth; OCCT's structures made by the view's driver.
target_sources(mitcad PRIVATE view/BodyStencil.cpp view/BodyStencil.hpp)

# A submenu that fills itself from the model as it opens (Material ▸ and
# Appearance ▸ of the context menus, mitcad#5273): filled after Qt has
# opened it when its reads would wait; read by the unit test
# menu_delayed_fill.
target_sources(mitcad PRIVATE framework/MenuFill.cpp framework/MenuFill.hpp)

# A cut's context seen where it places the cut's component (mitcad#5413,
# docs/architecture.md "Extrude target conversion"): Extrude and Revolve from
# a sketch seen through another component's occurrence (a linked design's
# sketch in the root), and stored scopes saved with such a context repaired;
# plain Qt Core, read by the unit test cut_context.
target_sources(mitcad PRIVATE commands/CutContext.cpp commands/CutContext.hpp)

# The end of the user's session asks nothing (mitcad#5442,
# framework/SessionEnd.hpp): every modified design's recovery copy written
# and kept, the windows closed without questions; open dialogs and windows
# placed again when the screens change (framework/ScreenChanges.hpp, read by
# the unit test screen_changes). The Windows end-session messages in
# platform/windows/SessionEndMessage.cpp.
target_sources(mitcad PRIVATE
  framework/SessionEnd.cpp
  framework/SessionEnd.hpp
  framework/ScreenChanges.cpp
  framework/ScreenChanges.hpp
  platform/SessionEndMessage.hpp)
if(WIN32)
  target_sources(mitcad PRIVATE platform/windows/SessionEndMessage.cpp)
endif()

# Movement levels of components (mitcad#5279, GitHub mitcad/Mitcad#1701,
# app/COMMANDS.md "Mode: Play, Joints and Full"): the Assemble group's Mode
# button and its levels, their ceiling (read-only, the root's design policy;
# plain Qt Core, read by the unit test movement_levels) and the window's side.
target_sources(mitcad PRIVATE MainWindowMovement.cpp motion/MovementLevels.cpp motion/MovementLevels.hpp)

# An open's UI-thread part lets the event loop turn without the user's input
# while it draws a large design (mitcad#5372, framework/BusyTurns.hpp): no
# Not Responding window, no hang watchdog line. The project lists' file
# rows ask the system's icon once per file type (projects/FileTypeIcon.hpp).
target_sources(mitcad PRIVATE framework/BusyTurns.cpp framework/BusyTurns.hpp
  projects/FileTypeIcon.cpp projects/FileTypeIcon.hpp)
# A file or a link from outside waits while a design opens, and a step that
# meets a computing model is dropped in MitCad's own frame (mitcad#6763).
target_sources(mitcad PRIVATE framework/DeliveryWait.cpp framework/DeliveryWait.hpp
  framework/ModelBusyDrop.hpp)

# The window selection's box while it is dragged (mitcad#5419, app/COMMANDS.md
# "The window selection's outline in the 3D view"): one look, solid to the
# right and dashed to the left in the selection's colour, for the 3D view's
# rubber band and the drawing sheet's box (header-only).
target_sources(mitcad PRIVATE view/WindowBoxLook.hpp)

# Menu rows that leave their menu open (mitcad#5424, Cloud report #2078): the
# Selection Filters menu's filter rows, Unrestricted and Select All Filters
# ticked and unticked with one opening of the menu; read by the unit test
# menu_keep_open and the UI test selection-filters-menu.
target_sources(mitcad PRIVATE framework/MenuKeepOpen.cpp framework/MenuKeepOpen.hpp)

# Paths along curves of another component (mitcad#5438, mitcad#5456,
# app/COMMANDS.md "Path links in the Loft panel and an edited Sweep's
# auxiliary curve"): the `datum_links` the Pipe, Sweep and Loft panels write
# for picks in another component, the picks put back where they were picked
# on edit, and an edited feature's auxiliary curve's link kept; plain Qt
# Core, read by the unit test path_links_edit.
target_sources(mitcad PRIVATE commands/PathLinks.cpp commands/PathLinks.hpp)

# Edit Named View… (mitcad#5476, Cloud report #2111): a named view's Pitch,
# Yaw and Roll as numbers, opened from its Browser row; the angles' math in
# view/ViewAngles.hpp (unit test view_angles, UI test named-view-angles).
target_sources(mitcad PRIVATE view/EditNamedView.cpp view/EditNamedView.hpp view/ViewAngles.hpp)

# A live MCP client's socket is deleted only once the call running inside
# its readyRead has returned (mitcad#5466, mcp/SocketLifetime.hpp): a client
# that closes its connection while a model call waits for its job no longer
# frees the socket under Qt's emission. Plain Qt Network, read by the unit
# test mcp_socket_lifetime.
target_sources(mitcad PRIVATE mcp/SocketLifetime.cpp mcp/SocketLifetime.hpp)

# Circle and arc dimensions under Auto (mitcad#5479, Cloud report #2116): a
# slot's end arc gets a diameter, the slot's width, like a circle; read by
# Sketch Dimension and the unit test circle_dimension_choice.
target_sources(mitcad PRIVATE sketch/CircleDimensionChoice.cpp sketch/CircleDimensionChoice.hpp)

# Joints and motion links named after their type (mitcad#5485, GitHub
# mitcad/Mitcad#1751): Preferences > Assembly's check boxes and the options
# the Joint and Motion Link commands send with them.
target_sources(mitcad PRIVATE commands/JointNaming.cpp commands/JointNaming.hpp)

# Straight curve features as lines, points and sketch circles for frames
# (mitcad#5478, Cloud report #2114): what the Construct group's Line inputs,
# Coordinate System's Origin and axes and Move/Copy's frame axes take; read
# by the unit test frame_picks.
target_sources(mitcad PRIVATE commands/FramePicks.cpp commands/FramePicks.hpp)

# A custom table's panel and its cells and rows on the sheet (mitcad#5430,
# app/COMMANDS.md "Drawing: Bold, Italic, Underline and Custom Table"), and
# the Bold, Italic and Underline check boxes of the drawing panels; the
# reporter's table built by the UI test drawing-custom-table.
target_sources(mitcad PRIVATE drawings/DrawingTablePanel.cpp)

# Inspection balloons, fiducials and inspection tables on the sheet
# (mitcad#6963, app/command-notes/inspection-balloons.md): their tools'
# clicks, their panels' rows and the cells typed in place; run by the UI
# test ui-drawing-inspection.
target_sources(mitcad PRIVATE drawings/DrawingInspection.cpp)

# Pages of the Notebook on the sheet (mitcad#8137,
# app/command-notes/notebook-page.md): the tool's choices, a page's panel and
# its frame's drag.
target_sources(mitcad PRIVATE drawings/DrawingNotebookPage.cpp)

# The Parameter Table on the sheet (mitcad#8220,
# app/command-notes/parameter-table.md): Rows and the checked list of the
# design's parameters, in the tool's options and in a table's panel; run by
# the UI test ui-drawing-parameter-table.
target_sources(mitcad PRIVATE drawings/DrawingParameterTable.cpp)

# The Property Sets window's and the Annotations window's cells in the
# interface's words (mitcad#5575): units with ² and ³, the Type and Source
# columns' labels, the root named as the Browser names it, and an
# annotation's colour as a swatch; read by the unit test
# annotation_colour_cell.
target_sources(mitcad PRIVATE browser/PropertyTexts.cpp browser/PropertyTexts.hpp view/AnnotationColourCell.cpp
                              view/AnnotationColourCell.hpp)

# Sketch interop of 2D drafting (mitcad#4754, app/COMMANDS.md "2D drafting:
# sketch interop"): what the clipboard holds of sketch and drafting
# geometry, the latest copy of either kept for a session whose clipboard
# cannot be written; a sketch's Copy carries its curves as a drafting clip
# for PasteClip, and a sketch's Paste takes a drawing's copy. Read by the
# unit test sketch_drafting_clip and the UI tests of
# tools/ui-scripts/drafting-sketch-interop.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE sketch/SketchClipboardData.cpp)

# Plot to the system's printer (mitcad#4756, app/COMMANDS.md "2D drafting:
# plot to the system's printer"): Plot typed on the drafting command line
# and File › Print… of a drawing print its sheets as Export Drawing writes
# them with their plot settings through Qt PrintSupport; read by the unit
# test drafting_print and the UI tests of
# tools/ui-scripts/drafting-plot.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspacePlot.cpp printing/MainWindowDraftPlot.cpp)

# External references loaded when a DXF file opens (mitcad#5192,
# app/COMMANDS.md "2D drafting: external references loaded on opening"):
# the references not found, or in a loop, said once as a status line
# warning with their count; read by the UI tests of
# tools/ui-scripts/drafting-xref-open.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftXrefReport.cpp drawings/DraftXrefReport.hpp)

# The backgrounds of 2D drafting (mitcad#5227, app/COMMANDS.md "2D
# drafting: the backgrounds"): Preferences › Display's Model space
# background, Sheet paper and Around the sheet, kept in the user's settings
# and carried by Export Settings, the ink and the marks following the color
# drawn, every open drawing painted again at once; read by the unit test
# drafting_tiles and the UI tests of
# tools/ui-scripts/drafting-background.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftBackground.cpp drawings/DraftBackground.hpp
               drawings/DrawingWorkspaceBackground.cpp)

# U, Undo and Redo typed on the drafting command line (mitcad#5228,
# app/COMMANDS.md "2D drafting: the command line's history, Undo and Redo
# typed"): the window's own Undo and Redo do what the command line asks.
# Read by the unit test draft_command_line and the UI tests of
# tools/ui-scripts/drafting-command-history.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/MainWindowDraftUndo.cpp)

# Raster images of 2D drafting (mitcad#5219, app/COMMANDS.md "2D drafting:
# images and PDF underlays"): each image of the drafting tiles found as
# the model last found it or against the design's folder, decoded once
# into a pyramid of resolutions and painted from the level the view needs,
# clipped, adjusted and faded; read by the unit test draft_images and the
# UI tests of tools/ui-scripts/drafting-images.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/DraftImages.cpp drawings/DraftImages.hpp)

# Write Block of 2D drafting (mitcad#5223, app/COMMANDS.md "2D drafting:
# Write Block"): the Drawing tab's Write Block… starts the command line's
# Write Block, its file asked for in the save dialog; read by the UI tests
# of tools/ui-scripts/drafting-wblock.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceWblock.cpp)

# Recover of a damaged DXF or DWG file (mitcad#5229, app/COMMANDS.md "2D
# drafting: Recover of a damaged drawing file"): File › Open of a .dxf or
# .dwg the reader refuses offers Recover, and Recover typed on the drafting
# command line names such a file; either opens it as a new design read
# with the model's recover, what was mended said on the status line. Read
# by the bundled test draft_autosave and the UI tests of
# tools/ui-scripts/drafting-recover.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftRecoverReport.cpp drawings/DraftRecoverReport.hpp
                              drawings/DrawingWorkspaceRecover.cpp files/MainWindowDraftRecover.cpp)

# Named views of 2D drafting (mitcad#5226, app/COMMANDS.md "2D drafting:
# named views"): the window shown given to View's Save, a view restored on
# its Model tab or sheet, the sheet panel's Named Views list and the Model
# tab's window written as the DXF file's active view; read by the UI tests
# of tools/ui-scripts/drafting-named-views.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceViews.cpp)

# The Model tab's ribbon (mitcad#5348, app/COMMANDS.md "2D drafting: the
# Model tab's ribbon"): the DRAFTING tab in the DRAWING tab's place while
# the drawing's Model tab shows its model space, its buttons the drafting
# commands as typed on the command line; read by the UI tests of
# tools/ui-scripts/drafting-sheet-ribbon.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceRibbon.cpp drawings/MainWindowDrafting.cpp)

# Live previews of the 2D drafting commands (mitcad#5542, app/COMMANDS.md
# "2D drafting: live previews"): the rubber band from the step's base point
# and the model's drafting_preview after each snap answer, drawn on the
# sheet's paper space and the Model tab under the snap; read by the unit
# test draft_preview and the UI tests of
# tools/ui-scripts/drafting-preview.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftPreview.cpp drawings/DraftPreview.hpp
                              drawings/DrawingWorkspacePreview.cpp)

# The drawing panel without a sideways scroll bar (mitcad#5543,
# app/COMMANDS.md "2D drafting: the drawing panel's layers, defaults and
# selection"): the Layer Properties dialog, the Model tab's defaults with
# nothing selected and the Properties section's header (type filter,
# Quick Select, Select Objects), with the choices they share with the
# Layers section; read by the UI tests of
# tools/ui-scripts/drafting-panel-5543.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceDefaults.cpp drawings/DraftChoices.hpp)

# Items in lines that wrap at their width only where they do not fit in one
# (mitcad#5543, docs/ui-conventions.md "Tool buttons in a panel"): the
# drawing panel's layer tools and the Render library's filter chips; read
# by the UI tests of tools/ui-scripts/drafting-panel-5543.mitcad-ui.
target_sources(mitcad PRIVATE framework/FlowLayout.cpp framework/FlowLayout.hpp)

# The table of a list edited one row at a time (mitcad#7196, app/COMMANDS-3.md
# "Rows edited one at a time"): every column inside the panel.
target_sources(mitcad PRIVATE framework/FittedColumns.cpp framework/FittedColumns.hpp)
# And a value box beside the rows' dots in the view.
target_sources(mitcad PRIVATE framework/ClearBeside.cpp framework/ClearBeside.hpp)

# The model space on a sheet (mitcad#5584, app/COMMANDS.md "2D drafting:
# the model space on a sheet"): Plot to Sheet on the Model tab and Model
# Space View on a sheet, commands of the app's own on the drafting command
# line, and a model space viewport's Scale, frame handles and inside (pan
# and zoom) on the sheet; the placing's arithmetic in ViewportPlacing
# (app.unit tests/viewport_placing.cpp); read by the UI tests of
# tools/ui-scripts/drafting-plot-to-sheet-5584.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspacePlotToSheet.cpp drawings/DrawingWorkspaceViewport.cpp
                              drawings/ViewportPlacing.cpp drawings/ViewportPlacing.hpp)

# Edit Parameters' column widths (mitcad#5572): every header's room, the
# numeric columns as wide as their header and values, Comment the free
# width; the unit test parameter_columns.
target_sources(mitcad PRIVATE browser/ParameterColumns.cpp browser/ParameterColumns.hpp)

# The Sketch Palettes' folding section headings in the Floating layout
# (mitcad#5526, app/COMMANDS.md "Folding Sketch Palette sections"): each
# section folds under its heading and stays as left, one setting per
# section; Qt Widgets and the theme, read by the unit test
# palette_sections.
target_sources(mitcad PRIVATE sketch/PaletteSections.cpp sketch/PaletteSections.hpp)

# The Start page's Resources named and drawn by their commands' definitions
# (mitcad#5576, files/StartResources.hpp); read by the Start page.
target_sources(mitcad PRIVATE files/StartResources.cpp files/StartResources.hpp)

# A popup's text field and the system's input method (mitcad#5556, GitHub
# mitcad/Mitcad#1763, app/COMMANDS.md "Popup text fields and the input
# method"): Command Search and Recent Commands activated where the system
# allows it (the Bill of Materials' column filter is a field in its own
# window since mitcad#5646); read by the unit test
# popup_input_focus and the UI test tools/ui-popup-input-method-test.sh.
target_sources(mitcad PRIVATE framework/PopupInputFocus.cpp framework/PopupInputFocus.hpp)

# The directions the sketch drawing tools infer, tested at the pointer
# (mitcad#5638, app/COMMANDS.md "Horizontal and vertical on a coarse grid"):
# Line, Midpoint Line and the straight slots; read by the unit test
# pointer_direction.
target_sources(mitcad PRIVATE sketch/PointerDirection.cpp sketch/PointerDirection.hpp)

# What is drawn on a drawing's sheet picked and snapped to (mitcad#5553):
# the Dimension tool, Centerline and Center Mark on the sheet's lines, arcs
# and circles, the sheet's drawing tools snapping to them; the answers'
# words and the nearer snap read by the unit test sheet_drawn_picks.
target_sources(mitcad PRIVATE drawings/DrawingSheetDrawn.cpp drawings/SheetDrawnPicks.cpp
                              drawings/SheetDrawnPicks.hpp)

# Publish to Library's preview: the bodies alone, fitted, without the
# view's overlays, and Insert from Library's attribution without a folder of
# this computer (mitcad#5612); read by the UI test library-preview.
target_sources(mitcad PRIVATE view/LibraryPreview.cpp files/LibraryAttribution.cpp files/LibraryAttribution.hpp)

# A sketch entity's pick place for the UI tests' "Sketch entity ... at" lines
# (MITCAD_LOG_PICKS only) and whether a sketch display shape's edges have
# curves (mitcad#5659, GitHub mitcad/Mitcad#1782): an edge without a curve is
# left out of the sketch's display and of the log instead of aborting the app
# as Extrude starts; read by the unit test sketch_entity_pick.
target_sources(mitcad PRIVATE sketch/SketchEntityPick.cpp sketch/SketchEntityPick.hpp)

# View › Show's kinds in one subassembly and Display States in the Browser
# (mitcad#5530, GitHub mitcad/Mitcad#1759, app/COMMANDS.md "Show in
# Subassembly and Display States"): a component row's Show in Subassembly ▸,
# the root's Display States folder and a named view's Display State ▸.
target_sources(mitcad PRIVATE browser/BrowserDisplayStates.cpp)

# Display States for render shots, drawing views and File › Export
# (mitcad#5547, GitHub mitcad/Mitcad#1759, app/COMMANDS.md "Display States
# for shots, drawing views and Export"): a render through a shot with a
# Display State writes its scene from the model, the scene mitcad-cli render
# shares (render/DocumentScene, also in tools/cli/CMakeLists.txt).
target_sources(mitcad PRIVATE render/DocumentScene.cpp render/DocumentScene.hpp)

# Insert SVG placed by its corners (mitcad#5709, GitHub mitcad/Mitcad#1784):
# the panel that draws the chosen drawing where it goes, with a handle at
# each corner, and inserts it on OK; read by the UI test svg.
target_sources(mitcad PRIVATE files/MainWindowSvgPlace.cpp)

# The pick place searches of the UI test driver's step in progress
# (mitcad#5766, framework/PickSearchNotes.hpp): each search's cost, added to
# the step's slow line, so that the check's table of the UI tests' slow steps
# shows what the searches took.
target_sources(mitcad PRIVATE framework/PickSearchNotes.cpp framework/PickSearchNotes.hpp)

# Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809, app/COMMANDS.md
# "Dependencies of a design object"): the read-only window of what an
# object is made from and what is made from it, from the Browser's, the
# Timeline's and the view's menus; read by the unit test dependencies_dialog.
target_sources(mitcad PRIVATE browser/DependenciesDialog.cpp browser/DependenciesDialog.hpp)
# What its chosen row uses of an object, drawn and framed in the view
# (mitcad#7005).
target_sources(mitcad PRIVATE
  MainWindowUsedGeometry.cpp
  framework/BodyParts.cpp
  framework/BodyParts.hpp
  framework/ShownGeometry.hpp
  view/FramedCorners.hpp)

# The timed parts of the UI test driver's step in progress (mitcad#5772,
# framework/StepTimings.hpp, header only): each ScopedTiming of the UI thread
# while a driver runs, added to the step's slow line beside its pick place
# searches.
target_sources(mitcad PRIVATE framework/StepTimings.hpp)

# The geometry of a hovered constraint symbol (mitcad#5820, GitHub
# mitcad/Mitcad#1821, app/COMMANDS.md "The hovered symbol's geometry"): the
# points and curves of the one constraint, Fix or joint symbol under the
# pointer, highlighted in the hover's colour; read by the unit test
# sketch_symbol_hover.
target_sources(mitcad PRIVATE sketch/SymbolHover.cpp sketch/SymbolHover.hpp)

# A body of the open design in the orientation cube's place (mitcad#5825,
# app/COMMANDS.md "A body as the orientation cube"): a copy of its shape
# meshed coarsely, centred and fitted, each triangle given the nearest of the
# cube's 26 directions (view/ViewCube.cpp draws and picks it); read by the
# unit test cube_body and the UI test cube-body. Its copy kept for every
# design and the next start (mitcad#6379), read by them too.
target_sources(mitcad PRIVATE view/CubeBody.cpp view/CubeBody.hpp view/CubeBodyKeep.cpp view/CubeBodyKeep.hpp)

# Insert Block's chooser (mitcad#5810, app/COMMANDS.md "2D drafting: Insert
# Block's chooser"): the drawing's blocks and a DXF, DWG or MitCad file's,
# the one chosen given to the command line's Insert; read by the UI tests of
# tools/ui-scripts/drafting-blocks.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceInsertBlock.cpp)

# Hide construction geometry of finished sketches (mitcad#5841, GitHub
# mitcad/Mitcad#1835, app/COMMANDS.md "Hide construction geometry of
# finished sketches"): the setting and its rule, read by the unit test
# finished_construction, and the window's part that leaves the construction
# curves of the sketches not edited out of the view; read by the UI test
# tools/ui-sketch-hide-construction-test.sh.
target_sources(mitcad PRIVATE sketch/FinishedConstruction.cpp sketch/FinishedConstruction.hpp
               MainWindowFinishedConstruction.cpp)

# A new drawing view's preview while it is placed (mitcad#5931, app/COMMANDS.md
# "Previews of views being placed"): the model's drawing_view_preview asked
# once for each set of a view tool's options and picks, moved with the
# pointer by the sheet (ViewPlacingPreview), Preferences › Display › Preview
# drawing views while placing; read by the unit test view_placing_preview.
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceViewPreview.cpp drawings/ViewPlacingPreview.cpp
                              drawings/ViewPlacingPreview.hpp)

# Recognize Threads in the Browser's menu of an imported body (mitcad#5749,
# app/COMMANDS.md "Recognize Threads"): its threads modelled as grooves
# listed with their sizes and converted to cosmetic threads.
target_sources(mitcad PRIVATE browser/RecognizeThreads.cpp browser/RecognizeThreads.hpp browser/RecognizedThreadText.cpp
                               browser/RecognizedThreadText.hpp)

# AI assistant content (mitcad#5776): the store of the user's approvals, the
# review, the editor of Project and Design Instructions, the chat's
# Instructions view and the window's part (agent/MainWindowAgentContent.cpp).
target_sources(mitcad PRIVATE
  agent/AgentContent.cpp agent/AgentContent.hpp agent/PrivateMark.hpp
  agent/AgentContentDialogs.cpp agent/AgentContentDialogs.hpp
  agent/ChatInstructionsView.cpp agent/ChatInstructionsView.hpp
  agent/MainWindowAgentContent.cpp)
# Project Settings' Project instructions for AI assistants (mitcad#5776): a
# shared setting recorded as a version, edited with Share with AI assistants.
target_sources(mitcad PRIVATE files/ProjectInstructionsSection.cpp files/ProjectInstructionsSection.hpp)
# Instructions for AI assistants and MitCad Cloud (mitcad#5776): Publish
# Design's choices with their preview, and the warning before a project
# with instructions of unknown origin opens.
target_sources(mitcad PRIVATE agent/CloudInstructions.cpp agent/CloudInstructions.hpp)

# Insert Sheet Parts… and its panel (mitcad#5795): sheet parts, each in a
# component of its own, from a DXF, DWG or SVG drawing of flat parts.
target_sources(mitcad PRIVATE files/MainWindowSheetParts.cpp)

# The command panel's selection chip in its own palette's colours, the
# warning's too (mitcad#5965); the shapes of a notice's points, segments and
# boxes where their occurrence or body places them (mitcad#5965: a failed
# Affected components row of a moved occurrence), read by the unit test
# cut_target_moved_point.
target_sources(mitcad PRIVATE framework/SelectChipStyle.cpp framework/SelectChipStyle.hpp
               framework/NoticePlaceShapes.cpp framework/NoticePlaceShapes.hpp)

# Warn when no component is grounded (mitcad#6027, app/COMMANDS.md "Warn
# when no component is grounded"): Preferences › Assembly's setting, the
# rule an open applies and its message.
target_sources(mitcad PRIVATE browser/GroundedWarning.cpp browser/GroundedWarning.hpp)

# Drawing sketches (mitcad#5811, app/COMMANDS.md "Drawing sketches"): a
# view's parametric sketch opened for editing on the sheet from Drawing
# Sketch or the Drawings card, Finish Sketch and Cancel Sketch, and its eye.
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceSketch.cpp)

# Leaders and offsets between a sheet's views and a model space view placed
# by a point (mitcad#5816, app/COMMANDS.md "Drawings: linked leaders,
# offsets and plots placed by a point"): Linked Leader, View Offset, Place
# by Point and Edit Link, commands of the app's own on the drafting command
# line, on the model's add_drawing_link and its siblings.
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceViewLinks.cpp)

# A loft's matching points, tangent sections, connection lines and section
# sketches in the Loft and Surface Loft panels (mitcad#4669, app/COMMANDS.md
# "Loft matching points, tangent sections and section sketches").
target_sources(mitcad PRIVATE commands/LoftPanelExtras.cpp commands/LoftPanelExtras.hpp)

# Asking before keeping a change that moves components off assembly
# constraints that hold now (mitcad#5818, GitHub mitcad/Mitcad#1828,
# app/COMMANDS.md "Asking before moving components off assembly
# constraints"): the window's side of the model's refusal and the Question
# dialog naming the constraint rows; read by the UI test constraint-question.
target_sources(mitcad PRIVATE MainWindowConstraintQuestion.cpp motion/ConstraintBreakQuestion.cpp
  motion/ConstraintBreakQuestion.hpp)

# The Quick Select and Image Adjust dialogs of 2D drafting (mitcad#5453,
# app/COMMANDS.md "2D drafting: the Quick Select and Image Adjust dialogs"),
# read by the UI test tools/ui-scripts/drafting-dialogs.mitcad-ui (Linux,
# Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftQuickSelectDialog.cpp drawings/DraftQuickSelectDialog.hpp
               drawings/DraftImageAdjustDialog.cpp drawings/DraftImageAdjustDialog.hpp
               drawings/DrawingWorkspaceSelectDialogs.cpp)

# The editing overlays of an open drawing sketch (mitcad#5832, app/COMMANDS.md
# "Drawing sketches: editing overlays on the sheet"): its dimmed and free
# curves, its constraint marks and dimension values, its points as handles
# drawn over the sheet; read by the UI test
# tools/ui-drawing-sketch-overlays-test.sh.
target_sources(mitcad PRIVATE drawings/DrawingSketchOverlay.cpp drawings/DrawingSketchOverlay.hpp)

# The left button and Esc while a sketch tool's own handler computes
# (mitcad#6161, app/COMMANDS.md "A release or Esc while a sketch tool
# computes"); read by the unit test sketch_tool_turn.
target_sources(mitcad PRIVATE sketch/ToolTurn.hpp)

# Send to a manufacturing service (mitcad#2043, app/COMMANDS.md "Send to a
# manufacturing service"): the services, one entry each; their commands, which
# pack the selected bodies into a Zip and open the quote page; a file shown in
# the system's file manager.
target_sources(mitcad PRIVATE files/ManufacturingServices.cpp files/ManufacturingServices.hpp
               files/MainWindowSendToService.cpp framework/ShowFile.cpp framework/ShowFile.hpp)

# What a drawing view is named in the sheet's lines, on a view that cannot
# be drawn, in the annotation dialogs and in the list of several selected
# items (mitcad#6224, app/COMMANDS.md "A model space view's name in the
# sheet's lines"; header only).
target_sources(mitcad PRIVATE drawings/ViewName.hpp)

# Surface types of faces (mitcad#5960, app/COMMANDS.md "Surface Type
# Analysis"): Measure's titles of every face and edge type, and Surface
# Type Analysis' definition, query, answer in words and faces by class with
# the legend the view draws; read by the unit test surface_type_analysis.
target_sources(mitcad PRIVATE commands/SurfaceTypeAnalysis.cpp commands/SurfaceTypeAnalysis.hpp)

# The Design sketch editor on the drawing sheet (mitcad#5845, app/COMMANDS.md
# "Drawing sketches: the Design sketch editor on the sheet"): the view a 2D
# sketch is edited in as an interface (sketch/SketchView.hpp) that the 3D view
# and the sheet provide, the sheet's sketch controller and host, the map of a
# drawing sketch onto the sheet (read by the unit test sketch_sheet_map), and
# the window's Sketch tab and Sketch Palette for it; the UI tests
# tools/ui-drawing-sketch-editor-test.sh and, for the keys and the commands
# with a panel (mitcad#6318), ui-drawing-sketch-panels; the drawing's other tools beside it (mitcad#6819),
# ui-drawing-sketch-other-tools, and its own sketch tools (mitcad#6816),
# ui-drawing-sketch-line-types.
target_sources(mitcad PRIVATE sketch/SketchView.hpp view/OcctViewerSketchView.cpp drawings/DrawingSketchEditor.cpp
               drawings/DrawingSketchEditor.hpp drawings/SketchSheetMap.cpp drawings/SketchSheetMap.hpp
               drawings/MainWindowDrawingSketch.cpp)
# The open drawing sketch's own commands and undo steps (mitcad#6820), read
# by the unit test drawing_sketch_session; the UI test
# ui-drawing-sketch-two-windows.
target_sources(mitcad PRIVATE drawings/SketchSession.cpp)

# Input while a job holds the model (mitcad#6114): the presses of a sketch
# and the drafting command line's inputs wait for it in their order, the
# drawing workspace's queued calls after it; the rules of framework/
# InputTurn.hpp are read by the unit test input_turn.
target_sources(mitcad PRIVATE framework/InputTurn.hpp sketch/WaitingPresses.cpp sketch/WaitingPresses.hpp)

# Order List… of the Bill of Materials (mitcad#6166, app/COMMANDS.md "Order
# List"): the parts shown as one supplier's order, its CSV and the articles
# chosen; OrderList is read by the unit test order_list, the window by the
# UI test order-list.
target_sources(mitcad PRIVATE build/OrderList.cpp build/OrderList.hpp build/OrderListDialog.cpp
  build/OrderListDialog.hpp)

# Settings sync (mitcad#1959, app/COMMANDS.md "Settings sync"): the
# application's settings through sync profiles of MitCad Cloud, the Sync page
# of Preferences with its preview, the settings in words and an
# organization's locks on their pages; SettingNames and SettingLocks are read
# by the unit test settings_sync_1959.
target_sources(mitcad PRIVATE
  cloud/SettingLocks.cpp cloud/SettingLocks.hpp
  cloud/SettingNames.cpp cloud/SettingNames.hpp
  cloud/SettingsSync.cpp cloud/SettingsSync.hpp
  cloud/SyncPreferences.cpp cloud/SyncPreferences.hpp
  cloud/ChoiceList.cpp cloud/ChoiceList.hpp
  cloud/SyncPreviewDialog.cpp cloud/SyncPreviewDialog.hpp)

# The font chooser of Edit Text and of the V-Carve's typed text
# (mitcad#6177, app/COMMANDS.md "V-Carve's font chooser").
target_sources(mitcad PRIVATE commands/FontInput.cpp commands/FontInput.hpp)

# The drafting command line's history shown over the drawing area
# (mitcad#5239, app/COMMANDS.md "2D drafting: the command history shown"):
# F2 or the button at the command line's end; read by the unit test
# draft_command_line and the UI tests of
# tools/ui-scripts/drafting-command-history.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/DraftCommandHistory.cpp drawings/DraftCommandHistory.hpp)

# Project body references as construction (mitcad#5897, GitHub
# mitcad/Mitcad#1834, app/COMMANDS.md "Body references as construction
# geometry"): the setting SketchOp::projectBody reads; plain Qt Core. The check
# box with a wrapping text the Sketch Palette shares with the command panels.
target_sources(mitcad PRIVATE sketch/BodyReferenceConstruction.cpp sketch/BodyReferenceConstruction.hpp
                              framework/WrappedCheckText.hpp)

# Point Alignment's setting (mitcad#8066, app/COMMANDS.md "Sketch: level and
# plumb with acquired points"): plain Qt Core, read by the unit test
# settings_defaults_6355 too.
target_sources(mitcad PRIVATE sketch/PointAlignmentSetting.cpp sketch/PointAlignmentSetting.hpp)

# AltGr's characters in text fields (mitcad#5457, app/COMMANDS.md "AltGr's
# characters in text fields"): a key that types a character with AltGr
# (Windows: Ctrl and Alt) is the focused text field's, never a shortcut's;
# read by the unit test text_field_keys.
target_sources(mitcad PRIVATE framework/TextFieldKeys.cpp framework/TextFieldKeys.hpp)

# File › Revert (mitcad#6256, app/COMMANDS.md "File › Revert"): the design's
# file read again in place of its unsaved changes; its command is in
# files/FileCommands.cpp, read by the unit test quick_access.
target_sources(mitcad PRIVATE files/MainWindowRevert.cpp)

# How long a slice of a large selection's highlights works (mitcad#5721;
# header-only).
target_sources(mitcad PRIVATE view/HighlightSlice.hpp)

# The Plot Style Table editor (mitcad#5328, app/COMMANDS.md "2D drafting: the
# Plot Style Table editor"): a drawing's plot style tables, their styles left
# and the chosen style's settings right; read by the unit test
# plot_style_table_dialog and the UI tests of
# tools/ui-scripts/drafting-plot-style-editor.mitcad-ui (Linux, Windows,
# macOS).
target_sources(mitcad PRIVATE drawings/PlotStyleTableDialog.cpp drawings/PlotStyleTableDialog.hpp)

# Move/Copy in a 3D sketch (mitcad#6144, app/COMMANDS.md "Move/Copy in a 3D
# sketch"): the panel on the model's sketch3d.move, and the points picked for
# it with the sketch's snaps.
target_sources(mitcad PRIVATE commands/Sketch3dMoveCommand.cpp sketch/Sketch3dCommandPicks.cpp
  sketch/Sketch3dMove.cpp sketch/Sketch3dMove.hpp)

# The refresh after a roll of the timeline, read in the roll's job
# (mitcad#5714, app/COMMANDS.md "The refresh after a roll read in its job"):
# the snapshot, the shown sketches with their entities' shapes and their
# profiles' faces; RollReads is read by the unit test roll_reads.
target_sources(mitcad PRIVATE MainWindowRollReads.cpp framework/RollReads.cpp framework/RollReads.hpp
               framework/ProfileFaces.cpp framework/ProfileFaces.hpp)

# The formatting toolbar above 2D drafting's in-place text editor
# (mitcad#5248, app/COMMANDS.md "2D drafting: the text editor's formatting
# toolbar"); read by the unit test draft_text and the UI tests of
# tools/ui-scripts/drafting-mtext-rich.mitcad-ui (Linux, Windows, macOS).
target_sources(mitcad PRIVATE drawings/DraftTextToolbar.cpp drawings/DraftTextToolbar.hpp)

# Trial versions (mitcad#5973, docs/updates.md "Trial versions"): the
# identity file beside the program, the preferences taken from the release
# once, and the updates from the trial's channel in MitCad Cloud; read by
# the unit tests trial_identity (a program of its own), trial_offer and
# trial_settings and by tools/ui-trial-test.sh.
target_sources(mitcad PRIVATE
  framework/TrialIdentity.hpp
  framework/TrialIdentityFile.cpp
  framework/TrialIdentityFile.hpp
  framework/TrialSettings.cpp
  framework/TrialSettings.hpp
  framework/Unfinished.hpp
  framework/UnfinishedStart.cpp
  framework/UnfinishedStart.hpp
  update/TrialCloud.hpp
  update/TrialOffer.cpp
  update/TrialOffer.hpp
  update/UpdateControllerTrial.cpp
  cloud/MainWindowTrial.cpp)

# Flatten in Surface › Modify after Unstitch (mitcad#6260, app/COMMANDS.md
# "Flatten"): faces of a body laid flat as one surface body.
target_sources(mitcad PRIVATE commands/FlattenCommands.cpp)

# Print Strength studies (mitcad#5986, app/COMMANDS.md "The Simulate
# workspace: Print Strength"): Print Settings with each value's source and
# Use in Print Settings; read by the UI test simulate-print-strength.
target_sources(mitcad PRIVATE simulate/MainWindowSimulatePrint.cpp)

# Optimize Infill (mitcad#6068, app/COMMANDS.md "The Simulate workspace:
# Optimize Infill"): its panel, a solve's report and Use in Print Settings of
# the zones, read by the UI test simulate-optimize-infill; an optimized
# infill in words, read by the unit test infill_results; and the panel of an
# Infill Zones feature.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateInfill.cpp simulate/InfillResults.cpp
               simulate/InfillResults.hpp commands/InfillZonesCommands.cpp)

# The target Lightest (mitcad#6645, app/command-notes/simulate-lightest.md):
# the rows and the words Topology Settings and Optimize Infill share, read by
# the unit test lightest_results and the UI test simulate-lightest.
target_sources(mitcad PRIVATE simulate/LightestInputs.cpp simulate/LightestInputs.hpp
               simulate/LightestResults.cpp simulate/LightestResults.hpp)

# Elastic supports, point masses, liquids and loads on a sketch's area
# (mitcad#6151, app/COMMANDS.md "The Simulate workspace: elastic supports,
# point masses, liquids and areas"), read by the UI test simulate-conditions.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateConditions.cpp simulate/SimulationConditions.hpp)

# Flow studies (mitcad#6074, mitcad#6123, app/COMMANDS.md "The Simulate
# workspace: flow studies"): their numbers, tables and curves in words and
# units, what they draw beside the bodies, the panels every kind shares
# (Results, Design Parameters, Keep Result, Compare Results, Parameter Range),
# a table in a panel's note row, and the Propeller, Wind Turbine, Fan and Pump
# tabs; read by the unit test flow_study and the UI tests simulate-propeller,
# simulate-wind-turbine, fan-generator and simulate-pump.
target_sources(mitcad PRIVATE simulate/FlowStudy.cpp simulate/FlowStudy.hpp simulate/FlowScene.cpp
               simulate/FlowScene.hpp simulate/FlowStudyPanels.cpp simulate/FlowStudyPanels.hpp
               simulate/FlowStudyCompare.cpp simulate/RotorPanels.cpp simulate/RotorPanels.hpp
               simulate/MainWindowSimulatePropeller.cpp simulate/MainWindowSimulateWindTurbine.cpp
               simulate/MainWindowSimulateFan.cpp simulate/MainWindowSimulatePump.cpp view/FlowSceneOverlay.cpp framework/NoteTable.cpp
               framework/NoteTable.hpp)

# Airflow studies (mitcad#6076, app/COMMANDS.md "The Simulate workspace:
# Airflow"): Wind, Airflow Results and the flow while it is solved, read by
# the UI test simulate-airflow; the streamlines, vortices, dots and words
# without a window, read by the unit test airflow_results; the vortices and
# the moving dots in the view.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateAirflow.cpp simulate/AirflowResults.cpp
               simulate/AirflowResults.hpp view/AirflowOverlay.cpp)

# External Flow Results' streamline look and its charts of the pressure around
# a section and of a result along a path (mitcad#8145,
# app/command-notes/simulate-airflow-curves.md), read by the unit test
# flow_study and the UI test simulate-airflow.
target_sources(mitcad PRIVATE simulate/AirflowCurves.cpp simulate/AirflowCurves.hpp)

# The chart and the mark of a result along a path, of every study's Results
# panel and the report (mitcad#8145), read by the unit tests
# simulation_results and flow_study and the UI tests simulate-airflow and
# simulate-overlays.
target_sources(mitcad PRIVATE simulate/PathCurve.cpp simulate/PathCurve.hpp)

# Loudspeaker studies (mitcad#7998, app/command-notes/simulate-loudspeaker.md):
# Drivers, Driver Data, Box, Loudspeaker Settings, Crossover, Fit to Target,
# Loudspeaker Results and Save Response, read by the UI test
# simulate-loudspeaker; the curves, numbers and pictures without a window,
# read by the unit test loudspeaker_text.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateLoudspeaker.cpp
               simulate/MainWindowSimulateLoudspeakerDriver.cpp
               simulate/MainWindowSimulateLoudspeakerCrossover.cpp
               simulate/MainWindowSimulateLoudspeakerResults.cpp simulate/LoudspeakerText.cpp
               simulate/LoudspeakerText.hpp)

# Aerodynamics studies and Test Flight (mitcad#6073, mitcad#6077,
# app/COMMANDS.md "The Simulate workspace: Aircraft"): the set-up panels,
# Results with its live sliders, Flight Modes and Test Flight; the results in
# words, the lift band and the sections read, read by the unit test
# aero_results; the ground, the cameras, the keys and a flight mode's motion,
# read by the unit test flight_math; read by the UI test
# simulate-aerodynamics.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateAircraftLoad.cpp) # mitcad#8144
target_sources(mitcad PRIVATE simulate/MainWindowSimulateAero.cpp simulate/MainWindowSimulateAeroResults.cpp
               simulate/MainWindowSimulateFlight.cpp simulate/AeroResults.cpp simulate/AeroResults.hpp
               simulate/AircraftSections.cpp simulate/AircraftSections.hpp simulate/FlightMath.cpp
               simulate/FlightMath.hpp simulate/FlightDock.cpp simulate/FlightDock.hpp view/FlightView.cpp)
# Test Flight's gamepad (mitcad#6634), through an SDL 3 loaded at run time
# (nothing of it is linked), read by the unit test flight_gamepad.
target_sources(mitcad PRIVATE platform/Gamepad.cpp platform/Gamepad.hpp)
# The SDL 3 the Windows and macOS packages bring (mitcad#7318).
include("${PROJECT_SOURCE_DIR}/cmake/Gamepad.cmake")

# Load cases, forces by geometry, reactions and the mesh before the solve
# (mitcad#6149, app/COMMANDS.md "The Simulate workspace: load cases, forces by
# geometry, reactions and the mesh before the solve"): Load Cases, the
# Direction and Load Case choices of the loads' panels, Results' reactions,
# Generate Mesh and Mesh Settings' estimate, read by the UI test
# simulate-loads; the cases in words and the reactions as a table, read by the
# unit test load_cases.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateLoadCases.cpp simulate/MainWindowSimulateDirection.cpp
               simulate/MainWindowSimulateReactions.cpp simulate/MainWindowSimulateMesh.cpp
               simulate/LoadCases.cpp simulate/LoadCases.hpp)

# Thermal studies over time (mitcad#6152, app/COMMANDS.md "The Simulate
# workspace: thermal studies over time"): Thermal Settings, the conditions'
# inputs over time, Results at a time and its animation, Temperature over
# Time, read by the UI test simulate-thermal-over-time; the times' units,
# tables, lines and curves without a window, read by the unit test
# thermal_times.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateTransient.cpp simulate/ThermalTimes.cpp
               simulate/ThermalTimes.hpp)

# Fatigue studies (mitcad#6150, app/COMMANDS.md "The Simulate workspace:
# Fatigue"): Load Cycles, Fatigue Settings and Fatigue Results, read by the UI
# test simulate-fatigue; the lives, the factors and the S-N chart in words,
# tables and points, read by the unit test fatigue_results.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateFatigue.cpp simulate/FatigueResults.cpp
               simulate/FatigueResults.hpp)

# Entering sketch mode on a dense drawing with progress and Cancel
# (mitcad#6364, app/COMMANDS.md "Opening a dense sketch: progress and
# Cancel"): the sketch read and loaded on the worker before the window
# changes.
target_sources(mitcad PRIVATE MainWindowSketchEntry.cpp sketch/PreparedSketch.hpp)

# The Symbol Library (mitcad#6225, app/COMMANDS.md "The Symbol Library"): Add
# Symbol's card and the quick search, Export as Symbol's card, the Symbol
# Library window, and their sides in the window, a sketch and a drawing;
# read by the unit test symbol_library and the UI tests symbols-sketch and
# symbols-drawing.
target_sources(mitcad PRIVATE symbols/MainWindowSymbols.cpp
               symbols/SymbolBrowser.cpp symbols/SymbolBrowser.hpp
               symbols/SymbolCard.cpp symbols/SymbolCard.hpp
               symbols/SymbolExportCard.cpp symbols/SymbolExportCard.hpp
               symbols/SymbolLibraryDialog.cpp symbols/SymbolLibraryDialog.hpp
               symbols/SymbolList.cpp symbols/SymbolList.hpp
               symbols/SymbolPicture.cpp symbols/SymbolPicture.hpp
               symbols/SymbolTexts.cpp symbols/SymbolTexts.hpp
               sketch/SketchSymbols.cpp drawings/DrawingWorkspaceSymbols.cpp)

# What a study's mesh, its refinement and its time steps say of the results
# in the Results panel (mitcad#sim-mend-mesh), read by the unit test
# mesh_notes.
target_sources(mitcad PRIVATE simulate/MeshNotes.cpp simulate/MeshNotes.hpp)

# The geometry the axis of a pin, a moment, a bearing load or a rotation
# follows (app/COMMANDS.md "The Simulate workspace: axes that follow the
# design"), read by the unit test axis_reference.
target_sources(mitcad PRIVATE simulate/AxisReference.cpp simulate/AxisReference.hpp)

# Inspect › Interference's result (mitcad#6392, app/COMMANDS.md
# "Interference: pairs whose overlap could not be computed"): the rows of
# the pairs that overlap and the warning about those without an answer; read
# by the unit test interference_result.
target_sources(mitcad PRIVATE commands/InterferenceResult.cpp commands/InterferenceResult.hpp)

# Interference over a motion (mitcad#7238,
# app/command-notes/interference-motion.md): its rows, read by the unit test
# interference_motion, its inputs, and the slider that marks a motion's bad
# ranges.
target_sources(mitcad PRIVATE commands/InterferenceMotion.cpp commands/InterferenceMotion.hpp
               commands/InterferenceMotionInputs.cpp commands/InterferenceMotionInputs.hpp
               framework/MarkedSlider.cpp framework/MarkedSlider.hpp)

# Interference's Accept Overlap… and Edit… (mitcad#7242): the note, the
# placements and the limits of an accepted overlap.
target_sources(mitcad PRIVATE commands/AcceptOverlapDialog.cpp commands/AcceptOverlapDialog.hpp)

# Print Appearance on 3D Print's Prepare group (mitcad#6169, app/COMMANDS.md
# "Print Appearance"): the appearances' height images as relief in the 3D
# print; its picks, settings, texts and overlay (plain Qt) are read by the
# unit test print_appearance_view.
target_sources(mitcad PRIVATE MainWindowPrintAppearance.cpp commands/PrintAppearanceView.cpp
               commands/PrintAppearanceView.hpp commands/AppearanceRow.hpp)

# The point a constraint takes where a point of the sketch lies on a derived
# offset's computed point (mitcad#6428, GitHub mitcad/Mitcad#1896,
# app/COMMANDS.md "Constraints at an offset's computed point"); read by the
# unit test sketch_offset_point_pick.
target_sources(mitcad PRIVATE sketch/OffsetPointPick.cpp sketch/OffsetPointPick.hpp)

# The orientation cube's logged places asked at few of the corner's cells
# (mitcad#6429, MITCAD_LOG_ORIENTATION_CUBE in app/COMMANDS-2.md).
target_sources(mitcad PRIVATE view/PickGrid.hpp)

# The joints' free motions as Drive Joint and Motion Link read them, without
# the degrees of freedom (mitcad#6427).
target_sources(mitcad PRIVATE commands/JointMotions.cpp commands/JointMotions.hpp)

# The sketch's own point held where a derived offset computes one, taken by
# the constraint tools, Sketch Dimension and Equal Spacing (mitcad#6424);
# read by the unit test sketch_offset_points.
target_sources(mitcad PRIVATE sketch/OffsetPoints.cpp sketch/OffsetPoints.hpp)

# A body refused as the orientation cube (mitcad#6510, app/COMMANDS.md "A
# body as the orientation cube"): why it was refused and the error the user
# is told; read by the unit test cube_body_choice.
target_sources(mitcad PRIVATE view/CubeBodyChoice.cpp view/CubeBodyChoice.hpp)

# The control polygon segments of Control Point Splines: the constraint
# tools' picks and the sketch snaps (mitcad#6573, app/COMMANDS.md "Snaps and
# point constraints on control polygon segments").
target_sources(mitcad PRIVATE sketch/PolygonSegments.cpp)

# A direction marker's arrow over the view and the normal of a selected or
# hovered construction plane (mitcad#6564, GitHub mitcad/Mitcad#1910,
# app/COMMANDS.md "The plane normal marker"); the drawing is read by the unit
# test pointing_marker.
target_sources(mitcad PRIVATE framework/PointingMarker.cpp framework/PointingMarker.hpp
               view/PlaneNormalMarkers.cpp view/PlaneNormalMarkers.hpp)

# The Copy and Paste keys of components and bodies (mitcad#6585,
# app/COMMANDS.md "The Copy and Paste keys of components and bodies"), from
# the 3D view and the Browser; run by the UI test model-clipboard-keys.
target_sources(mitcad PRIVATE MainWindowClipboardKeys.cpp)

# The sketch overlay's laid out dimensions and symbols, kept while nothing
# they depend on changes (mitcad#6625); read by the unit test
# sketch_overlay_layouts.
target_sources(mitcad PRIVATE sketch/OverlayLayouts.hpp)

# Which sketch curves the commands' inputs take (mitcad#6628, app/COMMANDS.md
# "Sketch curves under the pointer"): the sketch's type and the curves that
# bound its profiles, read once for each state of the model; read by the
# unit test sketch_curve_picks.
target_sources(mitcad PRIVATE commands/SketchCurvePicks.cpp commands/SketchCurvePicks.hpp)

# The undo steps of an action taken back without a trace on Redo, or joined
# into one (mitcad#6469, app/COMMANDS.md "Taking back a half-done action").
target_sources(mitcad PRIVATE framework/UndoSteps.cpp framework/UndoSteps.hpp)

# The Weld panel's figure and reference values (mitcad#6571, app/COMMANDS.md
# "Figures in panels"): a note row's dimensioned figure and the weld's
# sections by its type; read by the unit test weld_figure.
target_sources(mitcad PRIVATE framework/NoteFigure.cpp framework/NoteFigure.hpp
               commands/WeldFigure.cpp commands/WeldFigure.hpp)

# The default material for new designs (mitcad#6570, app/COMMANDS.md "Default
# material for new designs"): the setting, given up when its material is gone,
# read by the unit test new_design_material, and Preferences' box.
target_sources(mitcad PRIVATE files/NewDesignMaterial.cpp files/NewDesignMaterial.hpp
               view/NewDesignMaterialBox.cpp view/NewDesignMaterialBox.hpp)

# How far a study's meshing is, in the status line's words (mitcad#6747,
# app/COMMANDS.md "The Simulate workspace: how far a meshing is"); read by
# the unit test meshing_text.
target_sources(mitcad PRIVATE simulate/MeshingText.cpp simulate/MeshingText.hpp)

# The name Make Parameter… asks for in Measure, checked while it is typed
# (mitcad#6560, GitHub mitcad/Mitcad#1916, app/COMMANDS.md "Make Parameter
# from Measure"); read by the unit test parameter_name_dialog.
target_sources(mitcad PRIVATE framework/ParameterNameDialog.cpp framework/ParameterNameDialog.hpp)

# An airfoil's profile rows (mitcad#6184, app/COMMANDS.md "Airfoil profile
# rows"): designation, values in percent and trailing edge, shared by the
# sketch's Airfoil and a wing's root and tip; read by the unit test
# airfoil_inputs.
target_sources(mitcad PRIVATE commands/AirfoilInputs.cpp commands/AirfoilInputs.hpp)
# The other NACA families in them (mitcad#6187).
target_sources(mitcad PRIVATE commands/AirfoilFamilies.cpp commands/AirfoilFamilies.hpp)

# Wing (mitcad#6185, app/COMMANDS.md "Wing"): Solid › Create after Pipe, a
# solid wing panel from a root and a tip airfoil (wing features).
target_sources(mitcad PRIVATE commands/WingCommand.cpp)
# Its rows and definition, of one panel or several sections (mitcad#7196);
# read by the unit test wing_sections.
target_sources(mitcad PRIVATE commands/WingSections.cpp commands/WingSections.hpp)

# Airfoil and Edit Airfoil in sketches (mitcad#6184, app/COMMANDS.md
# "Airfoils in sketches").
target_sources(mitcad PRIVATE commands/SketchAirfoilCommands.cpp)

# The memory a large selection's highlights leave behind, given back to the
# system once they are gone (mitcad#6488).
target_sources(mitcad PRIVATE view/SelectionMemory.cpp view/SelectionMemory.hpp)

# The snapshot's key from the answers' own text (mitcad#6624, app/COMMANDS.md
# "The window waits less after an edit"); read by the unit test snapshot_key.
target_sources(mitcad PRIVATE browser/SnapshotKey.hpp framework/QueryAnswer.hpp)

# Cosmetic threads in the view, a part's rings made once and placed for its
# occurrences, those of linked designs and library components read off the UI
# thread (mitcad#6716, app/COMMANDS.md "Cosmetic threads of linked
# components"); view/ThreadRings is read by the unit test thread_rings.
target_sources(mitcad PRIVATE
  MainWindowThreads.cpp
  view/ThreadRings.cpp
  view/ThreadRings.hpp
  view/ThreadRingsOverlay.cpp)

# Vibration studies (mitcad#6852, app/COMMANDS.md "The Simulate workspace:
# vibration studies"): Shaking, Frequencies and Damping and Vibration Results, read by
# the UI test simulate-vibration; the largest values, the peaks and the curves
# in words, tables and points, read by the unit test vibration_results; the
# probes picked in a Results panel, shared with Results.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateVibration.cpp simulate/VibrationResults.cpp
               simulate/VibrationResults.hpp simulate/PickedProbes.cpp simulate/PickedProbes.hpp)

# A design's modeless windows hidden and shown with its tab (mitcad#6691,
# GitHub mitcad/Mitcad#1932, app/COMMANDS.md "A design's windows go with its
# tab"); read by the unit test design_windows.
target_sources(mitcad PRIVATE framework/DesignWindows.cpp framework/DesignWindows.hpp browser/EditSight.cpp
               browser/EditSight.hpp)

# A value field's text and commits while the model computes (mitcad#6850,
# app/COMMANDS.md "Typing opens the value editor at the handle"); read by
# the unit test value_field_text.
target_sources(mitcad PRIVATE framework/ValueFieldText.hpp)

# Parts of a group that write no depth (mitcad#6673): Draft Analysis' shaded
# classes and the hidden edges' dashes, which the bodies' edges are drawn over
# (view/PrintOverlay.cpp, view/HiddenEdgeLines.cpp).
target_sources(mitcad PRIVATE view/DepthWrite.cpp view/DepthWrite.hpp)

# The Gravity panel's direction, also one along no axis (mitcad#6634); read by
# the unit test simulation_gravity.
target_sources(mitcad PRIVATE simulate/GravityDirection.hpp)

# The Snap Fit's inputs and figures in Plastic Feature (mitcad#6982,
# app/command-notes/snap-fit.md): several points, the handle on the face, the
# catch square to a wall, the mating body's window.
target_sources(mitcad PRIVATE commands/SnapFitFigure.cpp commands/SnapFitFigure.hpp
               commands/SnapFitInputs.cpp commands/SnapFitInputs.hpp)

# A check box and its label on one line where a command panel's rows are
# under their labels (mitcad#6893, app/COMMANDS.md "The card's own rows laid
# out as its options form's"); read by the unit test check_row.
target_sources(mitcad PRIVATE framework/CheckRow.cpp framework/CheckRow.hpp)

# A mesh's count of elements in words (mitcad#6951, app/COMMANDS.md "The
# Simulate workspace: load cases, forces by geometry, reactions and the mesh
# before the solve"), and the status line of a solve
# (app/command-notes/solve-status-line.md).
target_sources(mitcad PRIVATE simulate/MeshCountText.cpp simulate/MeshCountText.hpp simulate/SolvingText.cpp
               simulate/SolvingText.hpp)

# The pictures of a simulation study's report (mitcad#6974,
# app/command-notes/simulate-report-pictures.md): what they include, the color
# bar with its values, and a view as a PDF or an SVG; read by the unit test
# report_picture.
target_sources(mitcad PRIVATE simulate/ReportPicture.cpp simulate/ReportPicture.hpp)
# The report on the pages of a PDF or a printer (mitcad#7830): its figures and
# tables within the page; read by the unit test report_pages.
target_sources(mitcad PRIVATE simulate/ReportPages.cpp simulate/ReportPages.hpp)

# What Windows knows of a session that ended without a trace of its own
# (mitcad#7060), for the next start's log; read by the unit test
# process_end_reports.
target_sources(mitcad PRIVATE framework/EndRecord.cpp framework/EndRecord.hpp)
# The ends no handler of the process is called for (fail-fast exits, a
# corrupt heap; mitcad#7060): the crash module mitcad-crash.dll beside the
# programs, which Windows Error Reporting loads into its own process
# (report/CrashModule.cpp). System DLLs only, the C++ runtime linked in:
# that process does not look for DLLs in MitCad's folder.
if(WIN32)
  target_sources(mitcad PRIVATE report/CrashMemory.hpp report/FailFastReport.hpp)
  add_library(mitcad-crash MODULE
    report/CrashModule.cpp
    report/CrashMemory.hpp
    report/FailFastReport.hpp
    report/CrashModule.def)
  set_target_properties(mitcad-crash PROPERTIES
    PREFIX ""
    MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>"
    LIBRARY_OUTPUT_DIRECTORY "$<TARGET_FILE_DIR:mitcad>"
    RUNTIME_OUTPUT_DIRECTORY "$<TARGET_FILE_DIR:mitcad>")
  target_link_libraries(mitcad-crash PRIVATE dbghelp mitcad_warnings)
  add_dependencies(mitcad mitcad-crash)
  add_dependencies(mitcad-render mitcad-crash)
endif()

# Folding (mitcad#6759, app/command-notes/folding.md): a sheet part between its
# flat pattern and its finished shape: the panel under the view, the stage
# drawn in place of the body and the sheet_folding query's answer, which the
# unit test sheet_folding_stage reads.
target_sources(mitcad PRIVATE
  sheet/FoldingDock.cpp
  sheet/FoldingDock.hpp
  sheet/FoldingStage.cpp
  sheet/FoldingStage.hpp
  sheet/MainWindowFolding.cpp
  view/SheetStageOverlay.cpp)

# A topology study's shape and iterations in words (mitcad#6973,
# app/command-notes/simulate-range-and-estimate-texts.md); read by the unit
# test optimized_shape_text.
target_sources(mitcad PRIVATE simulate/OptimizedShapeText.cpp simulate/OptimizedShapeText.hpp)

# The Results panel's note on the shown range (mitcad#7146).
target_sources(mitcad PRIVATE simulate/ResultsRangeNote.cpp simulate/ResultsRangeNote.hpp)

# Stopping a simulation where the user sees it (mitcad#6426,
# app/command-notes/simulate-stop.md): Solve turning into Cancel Solve,
# Cancel beside the progress, "Canceling …" and what a stop keeps; read by the
# UI test simulate-stop.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateCancel.cpp)

# The name field in the title row of a command's panel and of the Sketch
# Palettes (mitcad#6699, GitHub mitcad/Mitcad#1925,
# app/command-notes/feature-name-in-panel.md): what it shows and gives, the field and its place,
# the session's and the open sketch's name; the field is read by the unit
# test feature_name_field.
target_sources(mitcad PRIVATE
  framework/FeatureName.hpp
  framework/FeatureNameField.cpp
  framework/FeatureNameField.hpp
  framework/CommandSessionName.cpp
  MainWindowSketchName.cpp)

# The faces of picked profiles, each built once however many are picked
# (mitcad#6402, app/command-notes/dense-sketch-picks.md); read by the unit test
# item_profile_faces.
target_sources(mitcad PRIVATE framework/ItemProfileFaces.hpp)

# The component of a command's profiles' sketch, read without what the sketch
# draws (mitcad#6402, app/command-notes/dense-sketch-picks.md).
target_sources(mitcad PRIVATE commands/FeatureComponent.cpp commands/FeatureComponent.hpp)

# A dense sketch's picked regions kept as drawn, what leaves the view freed in
# slices and the Browser's curve rows taken in one step (mitcad#6402,
# app/command-notes/dense-sketch-picks.md); read by the unit tests
# region_highlights, late_release and delete_rows.
target_sources(mitcad PRIVATE
  browser/DeleteRows.hpp
  view/LateRelease.hpp
  view/RegionHighlights.hpp)

# The selection card's distance, angle and axes' and centers' distances
# between two selected items (mitcad#6968, MitCad Cloud feedback report
# 2527, app/command-notes/selection-card-pair.md): which picks, the block's
# heading and its rows; plain Qt Core, read by the unit test selection_pair.
target_sources(mitcad PRIVATE framework/SelectionPair.cpp framework/SelectionPair.hpp)

# A command panel's third button beside OK and Cancel, on a line of its own
# where the panel is too narrow (mitcad#7113,
# app/command-notes/ok-and-share.md); read by the unit test
# wrapping_button_box.
target_sources(mitcad PRIVATE framework/WrappingButtonBox.cpp framework/WrappingButtonBox.hpp)

# Rebuild Surface in Surface › Modify after Fair Surface (mitcad#6976,
# app/command-notes/rebuild-surface.md): faces with fewer control points.
target_sources(mitcad PRIVATE commands/RebuildSurfaceCommand.cpp)

# Tools › Libraries › Sheet Rules Library… (mitcad#6984, GitHub
# mitcad/Mitcad#1968, app/command-notes/sheet-rules-library.md): the window
# and its form, and the libraries' rules in the sheet commands' Rules
# choices, the Sheet Rules panel and the Browser.
target_sources(mitcad PRIVATE
  commands/SheetRulesChoices.cpp
  commands/SheetRulesChoices.hpp
  commands/SheetRulesCopy.cpp
  commands/SheetRulesCopy.hpp
  files/SheetRulesForm.cpp
  files/SheetRulesForm.hpp
  files/SheetRulesLibraryDialog.cpp
  files/SheetRulesLibraryDialog.hpp)

# The Sheet Rules' limits for the Manufacturing Check (mitcad#7292), in the
# rules' panel and in their library's form.
target_sources(mitcad PRIVATE commands/SheetLimitInputs.cpp commands/SheetLimitInputs.hpp)

# Silhouette Curve (mitcad#7003, app/command-notes/silhouette-curve.md).
target_sources(mitcad PRIVATE commands/SilhouetteCurveCommand.cpp)

# A drawing view's Convert to Base View and Convert to Projected View…
# (mitcad#6966, app/command-notes/convert-drawing-view.md).
target_sources(mitcad PRIVATE drawings/DrawingWorkspaceConvertView.cpp)

# Which highlights fill the bodies' own faces (mitcad#7104; header-only).
target_sources(mitcad PRIVATE view/BodyFills.hpp)

# A list whose rows are edited one at a time (mitcad#7196, app/COMMANDS-3.md
# "Rows edited one at a time"): a wing's sections; read by the unit test
# edited_rows.
target_sources(mitcad PRIVATE framework/EditedRows.cpp framework/EditedRows.hpp)

# Wing Structure (mitcad#7196, app/command-notes/wing-structure.md); all but
# the command read by the unit test wing_structure_inputs.
target_sources(mitcad PRIVATE
  commands/WingStructureCommand.cpp
  commands/WingStructureDefinition.cpp
  commands/WingStructureInputs.cpp
  commands/WingStructureInputs.hpp
  commands/WingStructureKeys.hpp
  commands/WingStructureParts.cpp
  commands/WingStructureParts.hpp
  commands/WingStructurePartsDefinition.cpp
  commands/WingStructureRows.hpp)

# Drop studies (mitcad#7011, app/command-notes/drop.md): Drop Test, Drop Test
# Results and the motion's player under the view, read by the UI test
# simulate-drop; the impact in words, tables and charts, read by the unit test
# drop_results.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateDrop.cpp simulate/DropResults.cpp
               simulate/DropResults.hpp simulate/DropPlayerDock.cpp simulate/DropPlayerDock.hpp)

# Parts absurdly far from the rest (mitcad#7093,
# app/command-notes/fit-far-parts.md): the group Fit frames, the depth range
# and the place the view is drawn about (mitcad_bridge/view_groups.h); the
# camera's part is read by the unit test far_groups.
target_sources(mitcad PRIVATE view/FarGroups.hpp view/FarGroupsView.cpp view/FarOrigin.hpp)

# Move to Sheet: a drawing's views moved to another of its sheets, the menu
# of the Drawings card and of the sheet (mitcad#6961,
# app/command-notes/move-views-to-sheet.md).
target_sources(mitcad PRIVATE drawings/MoveToSheet.cpp drawings/MoveToSheet.hpp)

# The default names of new simulation studies (mitcad#7166); plain Qt Core,
# read by the unit test study_names.
target_sources(mitcad PRIVATE simulate/StudyNames.cpp simulate/StudyNames.hpp)

# The Undo and Redo keys over a sketch's value field nothing is typed into
# (mitcad#7294, GitHub mitcad/Mitcad#2015,
# app/command-notes/undo-over-value-fields.md): the design's, not the
# field's; read by the unit test history_keys.
target_sources(mitcad PRIVATE framework/HistoryKeys.cpp framework/HistoryKeys.hpp)

# Setups, operations and toolpath patterns in the design's services
# (mitcad#7223): the comparison of versions, the dependencies and the
# comments (docs/cam.md, "In the design's services").
target_sources(mitcad PRIVATE
  browser/BrowserControllerCam.cpp
  browser/CamRows.cpp
  browser/CamRows.hpp
  browser/DependencyRows.cpp
  browser/DependencyRows.hpp)

# Menus that hold one entry in place of a submenu of one (mitcad#7264): the
# view's context menu's kinds, the names of a model path in Edit Parameters,
# the machines tools go to; read by the unit test short_menus.
target_sources(mitcad PRIVATE framework/KindSubmenu.cpp framework/KindSubmenu.hpp
               browser/ParameterPathMenu.cpp browser/ParameterPathMenu.hpp
               cam/ToolTargets.cpp cam/ToolTargets.hpp)

# A sketch text in the profile inputs (mitcad#7368): its letters, once all
# picked, as one entry that follows the text; test_app's profile_picks
# builds it too.
target_sources(mitcad PRIVATE framework/TextProfiles.cpp framework/TextProfiles.hpp)

# Living Hinge in Solid › Modify after Bend Again (mitcad#7214,
# app/command-notes/living-hinge.md): slits cut through a flat plate.
target_sources(mitcad PRIVATE commands/LivingHingeCommand.cpp)

# The Jog panel's figure of where its Offset is measured (mitcad#7240,
# app/command-notes/jog.md); read by the unit test jog_figure.
target_sources(mitcad PRIVATE commands/JogFigure.cpp commands/JogFigure.hpp)

# Preserve geometry or Preserve parametric history, asked for each import of
# a file with a feature history (mitcad#7372,
# app/command-notes/preserve-parametric-history.md).
target_sources(mitcad PRIVATE files/ImportHistoryChoice.cpp files/ImportHistoryChoice.hpp)

# CAM's Stock Material from the design's materials, and the cutting groups by
# name (mitcad#7215, app/command-notes/stock-material.md); plain Qt Core, read
# by the unit test cam_stock_materials.
target_sources(mitcad PRIVATE
  cam/CamStockMaterials.cpp
  cam/CamStockMaterials.hpp
  cam/CuttingGroups.cpp
  cam/CuttingGroups.hpp
  print/MachiningProperties.cpp
  print/MachiningProperties.hpp)

# The words and controls that Nest Flat Patterns, Nest Parts and the cut
# sheet's dialogs share, and their field for a length or an expression in
# the design's unit (mitcad#7222, app/command-notes/sheet-cutting.md).
target_sources(mitcad PRIVATE
  framework/LengthField.cpp
  framework/LengthField.hpp
  framework/SheetStockFields.cpp
  framework/SheetStockFields.hpp)

# The Simulate panels' fields whose unit the design gives, kept in the model's
# unit by Make Default and Repeat (mitcad#7325,
# app/command-notes/simulate-start-values.md), read by the UI test
# simulate-start-values.
target_sources(mitcad PRIVATE simulate/KeptInUnit.cpp simulate/KeptInUnit.hpp)

# Keyboard Shortcuts' commands sorted and grouped as the toolbar has them
# (mitcad#7315, app/command-notes/keyboard-shortcuts-lists.md); plain Qt
# Core, read by the unit test shortcut_dialog.
target_sources(mitcad PRIVATE framework/ShortcutGroups.cpp framework/ShortcutGroups.hpp)

# A list's header that sorts by a click and from the keyboard (mitcad#7394,
# app/command-notes/keyboard-shortcuts-lists.md); read by the unit test
# shortcut_dialog.
target_sources(mitcad PRIVATE framework/SortHeader.cpp framework/SortHeader.hpp)

# The headings of the drop-downs' lists in the secondary text's colour
# (mitcad#7265), read by the unit test picker_heading_contrast.
target_sources(mitcad PRIVATE framework/ChoiceHeading.cpp framework/ChoiceHeading.hpp)

# The view a component is shown in while its mount face is picked
# (mitcad#7326, app/COMMANDS.md "Mount Component: the flow of a new
# component"): which face, from where and how large, read by the unit test
# pick_face_view; the view's glide there and back; the window's part.
target_sources(mitcad PRIVATE view/PickFaceView.cpp view/PickFaceView.hpp view/PickFaceGlide.cpp
               build/MainWindowMountView.cpp)

# Keys in the interface's texts (mitcad#7257, app/command-notes/key-names.md):
# the keys' and modifiers' names as the system has them, and the hints and
# labels that name Extrude or Construction with its present key; read by the
# unit test command_key_texts.
target_sources(mitcad PRIVATE framework/KeyNames.hpp framework/CommandKeyTexts.cpp framework/CommandKeyTexts.hpp)

# Whether Build's Piping is there (mitcad#7161, app/command-notes/piping.md):
# a piping library for subscribers on this computer, or one MitCad Cloud
# lets the account download.
target_sources(mitcad PRIVATE cloud/PipingLibraries.cpp cloud/PipingLibraries.hpp)

# Piping (mitcad#7161, app/command-notes/piping.md): the Build tab's panel and
# its edit of a placed pipe or fitting; where the commands that place library
# components put them.
target_sources(mitcad PRIVATE
  commands/ActivePlace.cpp
  commands/ActivePlace.hpp
  commands/BuildPipingCommand.cpp
  commands/BuildPipingCommand.hpp)

# Inspect › Tolerance Stack (mitcad#7237,
# app/command-notes/tolerance-stack.md): the panel's inputs and its table,
# and its result (rows, arrows, tables), read by the unit test
# tolerance_stack.
target_sources(mitcad PRIVATE commands/ToleranceStack.cpp commands/ToleranceStack.hpp
               commands/ToleranceStackResult.cpp commands/ToleranceStackResult.hpp)

# Manufacturing Check (mitcad#7292, app/command-notes/manufacturing-check.md):
# the command, its words and tables (read by the unit test
# manufacturing_check), and its list of components and findings in the panel.
target_sources(mitcad PRIVATE MainWindowManufacturingCheck.cpp commands/ManufacturingCheckCommand.cpp
               commands/ManufacturingCheck.cpp commands/ManufacturingCheck.hpp
               commands/ManufacturingCheckView.cpp commands/ManufacturingCheckView.hpp)

# Export on Save (mitcad#7241, app/command-notes/export-on-save.md): the
# window that sets it, the files written in the background after a save and
# what this computer keeps of them.
target_sources(mitcad PRIVATE
  files/ExportOnSave.cpp
  files/ExportOnSave.hpp
  files/ExportOnSaveDialog.cpp
  files/ExportOnSaveDialog.hpp
  files/ExportOnSaveText.hpp
  files/ExportOnSaveWriter.cpp
  files/ExportOnSaveWriter.hpp
  files/MainWindowExportOnSave.cpp)

# Assembly instructions (mitcad#7285,
# app/command-notes/assembly-instructions.md): Create Drawing's kind, the
# pages' texts and a base view's Step; read by the unit test
# assembly_instructions.
target_sources(mitcad PRIVATE drawings/AssemblyInstructions.cpp drawings/AssemblyInstructions.hpp)

# The designs' saved previews in the Projects panel's rows, Show Previews
# (mitcad#7411, app/command-notes/projects-panel-previews.md): read off the UI
# thread and kept by path and file time, and the rows' icon with its slot;
# plain Qt Core and Gui, read by the unit test design_previews.
target_sources(mitcad PRIVATE projects/DesignPreviews.cpp projects/DesignPreviews.hpp)

# The timber frame panels' lines of members and splices, shown in the
# interface's language and logged in English (mitcad#7707); read by the unit
# test timber_frame_texts.
target_sources(mitcad PRIVATE build/TimberFrameTexts.cpp build/TimberFrameTexts.hpp)

# The window as macOS' accessibility clients read it (mitcad#7362, GitHub
# mitcad/Mitcad#2029, app/command-notes/macos-accessibility-clients.md): the
# correction of Qt's native elements, through Qt's private platform
# interfaces (Qt6::GuiPrivate, as in WindowsFullScreen.cpp), the UI tests'
# read of them, and the tests' client in a process of its own.
target_sources(mitcad PRIVATE platform/MacAccessibility.hpp)
if(APPLE)
  target_sources(mitcad PRIVATE platform/macos/AccessibilityGuard.mm platform/macos/AccessibilityRead.mm)
  set_source_files_properties(platform/macos/AccessibilityGuard.mm platform/macos/AccessibilityRead.mm
    PROPERTIES COMPILE_OPTIONS -fobjc-arc)
  find_package(Qt6 QUIET COMPONENTS GuiPrivate)
  target_link_libraries(mitcad PRIVATE Qt6::GuiPrivate)
  if(BUILD_TESTING)
    add_executable(mitcad-ax-walk tests/ax_walk.cpp)
    target_link_libraries(mitcad-ax-walk PRIVATE "-framework ApplicationServices" mitcad_warnings)
  endif()
endif()

# Wing Parts… (mitcad#7785, app/command-notes/wing-structure-parts.md): what a
# Wing Structure is cut from, with its files and nests; the dialog read by the
# unit test wing_parts_dialog.
target_sources(mitcad PRIVATE files/WingPartsDialog.cpp files/WingPartsDialog.hpp files/MainWindowWingParts.cpp)

# Propeller (mitcad#7254, app/command-notes/propeller.md): Solid › Create
# after Wing Structure, a hub and equal blades from sections along the radius.
target_sources(mitcad PRIVATE commands/PropellerCommand.cpp)
# The blade's rows, shared by Propeller and Fan (mitcad#8138).
target_sources(mitcad PRIVATE commands/BladeInputs.cpp commands/BladeInputs.hpp)
# Fan (mitcad#8138, app/command-notes/fan.md): Solid › Create after Propeller,
# axial fans, ducted fans and blowers.
target_sources(mitcad PRIVATE commands/FanCommand.cpp)

# The Object snap menu of 2D drafting (mitcad#7755,
# app/command-notes/object-snap-menu.md): its entries and the gesture that
# opens it, and DrawingWorkspace's members that show it; read by the unit
# test draft_snap_menu and the UI test ui-drafting-snap-menu-7755.
target_sources(mitcad PRIVATE drawings/DraftSnapMenu.cpp drawings/DraftSnapMenu.hpp
               drawings/DrawingWorkspaceSnapMenu.cpp)

# Preferences › Design › Use drop-down lists for command options (mitcad#5705,
# mitcad#7660, app/COMMANDS-3.md "withChoiceIcons"): the command panels' rows
# of icon buttons as lists of their options' names, and what tells the open
# panels; plain Qt Core.
target_sources(mitcad PRIVATE framework/ChoiceDropDowns.cpp framework/ChoiceDropDowns.hpp)

# Multiple Viewports of a 3D sketch (mitcad#7663,
# app/command-notes/multiple-viewports.md): the area the 3D view stands in
# with its four panes, the view's camera from pane to pane, the commands in
# the window; the sketch draws its overlay over each pane (Sketch3dPane).
target_sources(mitcad PRIVATE MainWindowViewPanes.cpp view/ViewPanes.cpp view/ViewPanes.hpp
               view/ViewPaneCameras.cpp view/PaneCamera.hpp sketch/Sketch3dPane.hpp)

# The passes over the selection that make the view's highlights and the
# selection card, which a pick may overtake (mitcad#7748); read by the unit
# test selection_passes.
target_sources(mitcad PRIVATE framework/SelectionPasses.hpp)

# A pick's owner kept after its pick, with the object it belongs to
# (mitcad#7824): the hovered item's and the pick list's rows'.
target_sources(mitcad PRIVATE view/HeldOwner.hpp)

# Copy Message, Copy All Messages, Copy File Path and Show Whole Message
# (mitcad#7827, app/command-notes/message-copying.md): a message's whole text
# (read by the unit test message_text), the menu of the message band, the
# Docked status line and the message history, and the status line's part.
target_sources(mitcad PRIVATE framework/MessageText.cpp framework/MessageText.hpp framework/MessageMenu.cpp
               framework/MessageMenu.hpp MainWindowMessageMenu.cpp)

# Which faces and edges the sheet metal commands take as walls, also those an
# ordinary feature named (mitcad#7820, app/command-notes/sheet-wall-picks.md).
target_sources(mitcad PRIVATE commands/SheetWallPicks.cpp commands/SheetWallPicks.hpp)

# A dense sketch's entities, regions and regions' highlights set aside as the
# command that showed them ends, and shown again by the next one (mitcad#6402,
# app/command-notes/dense-sketch-picks.md).
target_sources(mitcad PRIVATE OcctViewerSketchesAside.cpp view/DenseSketch.hpp)

# Keyboard Shortcuts open beside the work (mitcad#7828,
# app/command-notes/keyboard-shortcuts-open.md): the window's part with
# Switch to Design and the other workspaces, and Ctrl-click on a command's
# button or menu row, read by the unit test shortcut_click.
target_sources(mitcad PRIVATE MainWindowShortcuts.cpp framework/ShortcutClick.cpp framework/ShortcutClick.hpp)

# Build's Delete (mitcad#7845, app/command-notes/build-delete.md): components,
# bodies and Build operations picked by clicks and deleted in one step, and
# the session's part for an input whose picks are whole things of which the
# view has no items.
target_sources(mitcad PRIVATE commands/BuildDeleteCommand.cpp commands/BuildDeleteCommand.hpp
               framework/CommandSessionWholeThings.cpp)

# Follow the initial folder (mitcad#7912, app/command-notes/initial-folder.md):
# the folder each design was first saved in, as this computer keeps it (read
# by the unit test dialog_folders), and where Save As and Export start by it.
target_sources(mitcad PRIVATE framework/InitialFolder.cpp framework/InitialFolder.hpp
               files/MainWindowInitialFolder.cpp)

# Wing Parameter (mitcad#7785, app/command-notes/wing-parameter.md), in a file
# of its own for the unit test wing_parameter (mitcad#7926).
target_sources(mitcad PRIVATE commands/WingParameterCommand.cpp commands/WingParameterCommand.hpp)

# Linear Dimension and Radial Dimension, a size of a body's faces set to a
# value (mitcad#7919, app/command-notes/face-dimensions.md), and Fillet Radius
# (mitcad#8202, app/command-notes/fillet-radius.md).
target_sources(mitcad PRIVATE commands/FaceDimensionCommands.cpp)

# The 3D Curves menus of Solid › Create › Curves and Surface › Curves
# (mitcad#7918, app/command-notes/3d-curves-menus.md): the curve to draw
# chosen first, then the plane of its new 3D sketch.
target_sources(mitcad PRIVATE MainWindowSketch3dCurves.cpp)

# The part grid's Filters button, panel and chips, and what it says over an
# empty grid (mitcad#7929, app/command-notes/library-search.md).
target_sources(mitcad PRIVATE
  library/EmptyList.cpp
  library/EmptyList.hpp
  library/LicenseChoices.cpp
  library/LicenseChoices.hpp
  library/PartFilters.cpp
  library/PartFilters.hpp)

# What a component search asks for in the interface's language (mitcad#7930,
# app/command-notes/library-search-language.md).
target_sources(mitcad PRIVATE library/PartSearch.cpp library/PartSearch.hpp)

# How often the rendered view shows the frames that refine it (mitcad#7903,
# docs/rendering.md "Previews"; header-only).
target_sources(mitcad PRIVATE render/FramePace.hpp)

# How opaque inactive components are drawn (mitcad#8085, GitHub
# mitcad/Mitcad#2128, app/command-notes/inactive-opacity.md): the levels, and
# a component's own from its Browser row.
target_sources(mitcad PRIVATE
  MainWindowInactiveOpacity.cpp
  browser/IndividualOpacity.cpp
  framework/InactiveOpacity.hpp)

# A 3D sketch's Line limited to a face (mitcad#8106,
# app/command-notes/3d-curves-menus.md).
target_sources(mitcad PRIVATE sketch/Sketch3dFaceLimit.cpp)

# A job's progress dialog without the keyboard while the user types in another
# application (mitcad#8091, GitHub mitcad/Mitcad#2138): on X11 through Qt's
# private list of modal windows (Qt6::GuiPrivate, as in WindowsFullScreen.cpp);
# read by the UI test ui-progress-other-app.
target_sources(mitcad PRIVATE framework/JobDialogFocus.cpp framework/JobDialogFocus.hpp)
if(UNIX AND NOT APPLE)
  find_package(Qt6 QUIET COMPONENTS GuiPrivate)
  target_link_libraries(mitcad PRIVATE Qt6::GuiPrivate)
endif()

# What Connection's and Connector's pickers list where profiles meet
# (mitcad#8172, app/command-notes/build-connections.md).
target_sources(mitcad PRIVATE library/JunctionParts.cpp library/JunctionParts.hpp)

# The Object snap menu at a sketch's point prompts (mitcad#8194,
# app/command-notes/sketch-object-snap-menu.md): the drafting menu in the
# Design workspace, its checks and its actions for the next point.
target_sources(mitcad PRIVATE MainWindowSketchSnapMenu.cpp sketch/Sketch3dSnapChoices.cpp
                              sketch/SketchSnapChoices.cpp sketch/SnapChoices.hpp)

# The stress, strain and displacement read under the pointer on a study's
# results (mitcad#8205, app/command-notes/simulate-results-reading.md);
# ResultsReading.cpp is read by the unit test results_reading.
target_sources(mitcad PRIVATE simulate/MainWindowSimulateReading.cpp simulate/ResultsReading.cpp
                              simulate/ResultsReading.hpp view/SimulationReadingOverlay.cpp)

# Ground shadows and Ambient occlusion in the shaded view (mitcad#8209, GitHub
# mitcad/Mitcad#2170, app/command-notes/ground-shadows.md).
target_sources(mitcad PRIVATE view/ShadingEffects.cpp view/ShadingEffects.hpp)

# The names of new designs and their file at once (mitcad#8218,
# app/command-notes/new-design-names.md); NewDesignName.cpp is read by the
# unit test new_design_name.
target_sources(mitcad PRIVATE framework/NewDesignName.cpp framework/NewDesignName.hpp files/MainWindowNewDesign.cpp)
